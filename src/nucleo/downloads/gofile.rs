//! Gofile. A página dele calcula um código a partir de um programa em JavaScript; a Medusa executa esse programa num motor
//! isolado (sem rede, sem arquivos, com tempo e memória contados), como a página faz para qualquer visitante.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::Digest;

use super::http::{nome_do_endereco, Parte};
use super::sites::{chamar, pegar, t, Pedido};
use crate::motor::{motor, registrar};
use crate::nucleo::{rede, util};

const NAVEGADOR: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
const IDIOMA: &str = "en-US";
const LIMITE: &str = "download_error_gofile_quota_exceeded";

static SEGREDO: Mutex<Option<String>> = Mutex::new(None);
static CONTA: Mutex<Option<String>> = Mutex::new(None);

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn resumo(texto: &str) -> String {
    hex(&sha2::Sha256::digest(texto.as_bytes()))
}

/// O que a página da Gofile oferece ao programa dela, e mais nada.
const PAGINA: &str = r#"
var navigator = { userAgent: "MedusaNavegador", language: "MedusaIdioma" };
var appdata = {}, console = { error() {}, log() {}, warn() {} };
var crypto = { getRandomValues: (a) => a.fill(7), subtle: {} };
var window = { crypto, navigator, location: { hostname: "gofile.io", search: "" } };
var URLSearchParams = class { get() { return null } has() { return false } getAll() { return [] } toString() { return "" } };
"#;

/// O código fixo que o programa da página mistura no resumo que envia.
pub fn segredo_do_programa(programa: &str) -> Result<String, String> {
    let isolado = rquickjs::Runtime::new().map_err(|e| e.to_string())?;
    isolado.set_memory_limit(64 * 1024 * 1024);
    isolado.set_max_stack_size(1024 * 1024);
    let inicio = Instant::now();
    isolado.set_interrupt_handler(Some(Box::new(move || inicio.elapsed() > Duration::from_secs(3))));
    let contexto = rquickjs::Context::full(&isolado).map_err(|e| e.to_string())?;
    contexto.with(|c| {
        let falhou = |e: rquickjs::Error| format!("Gofile: {e} {:?}", c.catch().as_exception().and_then(|x| x.message()));
        let soltas = || {
            let mut o = rquickjs::context::EvalOptions::default();
            o.strict = false;
            o
        };
        c.eval_with_options::<(), _>(PAGINA, soltas()).map_err(falhou)?;
        c.eval_with_options::<(), _>(programa, soltas()).map_err(falhou)?;
        let texto: String = c
            .eval_with_options(
                r#"(() => {
                    if (typeof generateWT !== "function") throw new Error("generateWT não existe");
                    let visto = "";
                    _sha256 = (t) => { visto = String(t); return "0".repeat(64) };
                    generateWT("MedusaConta");
                    return visto;
                })()"#,
                soltas(),
            )
            .map_err(falhou)?;
        // navegador::idioma::conta::horário::segredo
        let resto = texto.strip_prefix("MedusaNavegador::MedusaIdioma::MedusaConta::").ok_or("Gofile WT generator format is unsupported")?;
        let segredo = resto.split_once("::").map_or("", |(_, s)| s).trim();
        if segredo.is_empty() { Err("Gofile WT secret was empty".into()) } else { Ok(segredo.into()) }
    })
}

/// Lê de novo o programa da página: só na primeira vez, ou quando o código deixa de valer.
pub fn segredo(de_novo: bool) -> Result<String, String> {
    let mut guardado = SEGREDO.lock().unwrap();
    if let Some(s) = guardado.as_ref().filter(|_| !de_novo) {
        return Ok(s.clone());
    }
    let programa = pegar("https://gofile.io/js/wt.obf.js", &[("User-Agent", NAVEGADOR), ("Accept", "application/javascript, text/javascript, */*;q=0.8"), ("Referer", "https://gofile.io/")])?
        .certo()
        .map_err(|e| format!("Failed to load Gofile WT script: {e}"))?;
    let s = segredo_do_programa(&programa.texto())?;
    *guardado = Some(s.clone());
    Ok(s)
}

fn codigo_da_pagina(conta: &str) -> Result<String, String> {
    let vez = util::agora_ms() / 1000 / 14_400;
    Ok(resumo(&format!("{NAVEGADOR}::{IDIOMA}::{conta}::{vez}::{}", segredo(false)?)))
}

fn perguntar(metodo: &str, url: &str, conta: &str) -> Result<(u16, Value), String> {
    let (codigo, dono) = (codigo_da_pagina(conta)?, format!("Bearer {conta}"));
    let mut cabecalhos = vec![("User-Agent", NAVEGADOR), ("Accept", "application/json"), ("Origin", "https://gofile.io"), ("Referer", "https://gofile.io/"), ("X-Website-Token", codigo.as_str()), ("X-BL", IDIOMA)];
    if !conta.is_empty() {
        cabecalhos.push(("Authorization", &dono));
    }
    let r = chamar(Pedido { url, metodo, cabecalhos: &cabecalhos, ..Default::default() })?;
    Ok((r.estado, r.json()))
}

fn guardada() -> PathBuf {
    motor().pastas.dados.join("gofile-guest-token.json")
}

/// A conta de visitante, a mesma de sempre enquanto valer.
fn conta(nova: bool) -> Result<String, String> {
    let mut atual = CONTA.lock().unwrap();
    if !nova {
        if let Some(c) = atual.as_ref() {
            return Ok(c.clone());
        }
        let salva: Value = std::fs::read(guardada()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        if let Some(c) = salva["token"].as_str().map(str::trim).filter(|c| !c.is_empty()) {
            *atual = Some(c.into());
            return Ok(c.into());
        }
    }
    for tentativa in 0..3 {
        let (estado, r) = perguntar("POST", "https://api.gofile.io/accounts", "")?;
        if let Some(c) = r["data"]["token"].as_str().filter(|_| r["status"] == "ok") {
            let texto = format!("{:#}\n", json!({ "version": 1, "token": c, "createdAt": util::agora_ms() }));
            if let Err(e) = util::gravar_arquivo(&guardada(), texto.as_bytes()) {
                registrar(&format!("gofile: conta de visitante não guardada: {e}"));
            }
            *atual = Some(c.into());
            return Ok(c.into());
        }
        let passa = r["status"] == "error-rateLimit" || matches!(estado, 408 | 425 | 429 | 500 | 502 | 503 | 504);
        if tentativa == 2 || !passa {
            return Err(format!("Account creation failed: {}", r["status"].as_str().map_or(estado.to_string(), String::from)));
        }
        std::thread::sleep(Duration::from_secs(1 << tentativa));
    }
    Err("Account creation failed after all retries".into())
}

enum Problema {
    /// A conta de visitante não vale mais.
    Conta(String),
    Outro(String),
}

impl From<String> for Problema {
    fn from(e: String) -> Problema {
        Problema::Outro(e)
    }
}

fn pagina(id: &str, conta: &str, n: u64, senha: Option<&str>) -> Result<Value, Problema> {
    let mut url = format!("https://api.gofile.io/contents/{}?page={n}&pageSize=1000&sortField=createTime&sortDirection=-1", rede::no_endereco(id));
    if let Some(s) = senha.map(str::trim) {
        let ja_resumida = s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
        url.push_str(&format!("&password={}", if ja_resumida { s.to_lowercase() } else { resumo(s) }));
    }
    let (estado, r) = perguntar("GET", &url, conta)?;
    let situacao = t(&r, "status");
    if situacao == "error-rateLimit" || estado == 429 {
        return Err(Problema::Outro(LIMITE.into()));
    }
    let d = &r["data"];
    if situacao != "ok" || !d.is_object() {
        return Err(match situacao {
            "error-notPremium" => Problema::Conta("Gofile denied access with error-notPremium for this request/content.".into()),
            "error-wrongToken" | "error-notAuthenticated" => Problema::Conta("The Gofile token is invalid or expired.".into()),
            "error-notFound" => Problema::Outro(format!("Content not found: {id}")),
            "error-passwordRequired" => Problema::Outro(format!("Content {id} requires a password.")),
            "error-passwordWrong" => Problema::Outro(format!("Password is incorrect for content {id}.")),
            outra => Problema::Outro(format!("Gofile API returned {} for {id}.", if outra.is_empty() { "unknown" } else { outra })),
        });
    }
    if d["canAccess"] == false {
        return Err(Problema::Outro(match () {
            _ if d["password"] == true && d["passwordStatus"] == "passwordRequired" => format!("Content {id} is password protected."),
            _ if d["password"] == true && d["passwordStatus"] == "passwordWrong" => format!("Password for content {id} is incorrect."),
            _ if d["public"] == false => format!("Content {id} is private."),
            _ if d["expire"].is_number() => format!("Content {id} has expired."),
            _ => format!("Content {id} is not accessible."),
        }));
    }
    Ok(r)
}

/// O primeiro arquivo da pasta, ou das que ela tem dentro.
fn primeiro_arquivo(id: &str, conta: &str, senha: Option<&str>, vistas: &mut HashSet<String>) -> Result<Option<String>, Problema> {
    if !vistas.insert(id.into()) || vistas.len() > 200 {
        return Ok(None);
    }
    let primeira = pagina(id, conta, 1, senha)?;
    let total = primeira["metadata"]["totalPages"].as_u64().unwrap_or(1).clamp(1, 50);
    let mut paginas = vec![primeira];
    for n in 2..=total {
        paginas.push(pagina(id, conta, n, senha)?);
    }
    for p in &paginas {
        let d = &p["data"];
        match t(d, "type") {
            "file" => return Ok(d["link"].as_str().map(String::from)),
            "folder" => {}
            _ => return Err(Problema::Outro("Unsupported content type".into())),
        }
        for f in d["children"].as_object().into_iter().flat_map(|c| c.values()) {
            if let Some(link) = f["link"].as_str().filter(|_| f["type"] == "file") {
                return Ok(Some(link.into()));
            }
            if f["type"] == "folder" && f["canAccess"] != false {
                if let Some(link) = primeiro_arquivo(t(f, "id"), conta, senha, vistas)? {
                    return Ok(Some(link));
                }
            }
        }
    }
    Ok(None)
}

pub fn achar(uri: &str) -> Result<Vec<Parte>, String> {
    let sem = uri.trim().split(['?', '#']).next().unwrap_or("");
    let id = sem.split_once("://").map_or(sem, |(_, r)| r).split('/').skip(1).filter(|p| !p.is_empty()).last().ok_or("Invalid gofile URL")?;
    let senha = uri.split('#').next().and_then(|u| u.split_once('?')).and_then(|(_, q)| q.split('&').find_map(|c| c.strip_prefix("password="))).map(|s| percent_encoding::percent_decode_str(&s.replace('+', " ")).decode_utf8_lossy().into_owned()).filter(|s| !s.is_empty());

    let procurar = |c: &str| primeiro_arquivo(id, c, senha.as_deref(), &mut HashSet::new());
    let mut dono = conta(false)?;
    let link = match procurar(&dono) {
        Err(Problema::Conta(e)) => {
            // O programa da página também pode ter mudado.
            registrar(&format!("gofile: {e} Tentando com outra conta de visitante."));
            segredo(true)?;
            dono = conta(true)?;
            procurar(&dono)
        }
        r => r,
    };
    let link = match link {
        Ok(Some(l)) => l,
        Ok(None) => return Err("No file links found in folder contents".into()),
        Err(Problema::Conta(e) | Problema::Outro(e)) => return Err(e),
    };
    let biscoito = format!("accountToken={dono}");
    match chamar(Pedido { url: &link, metodo: "HEAD", cabecalhos: &[("Cookie", &biscoito)], ..Default::default() })?.estado {
        200..=299 => {}
        429 => return Err(LIMITE.into()),
        e => return Err(format!("Failed to validate download URL: {e}")),
    }
    Ok(vec![Parte { nome: nome_do_endereco(uri).or_else(|| nome_do_endereco(&link)), url: link, cabecalhos: vec![("Cookie".into(), biscoito)], ..Default::default() }])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn executa_o_programa_da_pagina() {
        let programa = r#"
            const _0x1 = ["9844d9", "4fdf"]; let parte = 0;
            function _sha256(t) { return "x" }
            function generateWT(token) {
                const lang = navigator.language || "en-US", slot = Math.floor(Date.now() / 1000 / 14400);
                if (window.location.hostname !== "gofile.io") return "";
                return _sha256(navigator.userAgent + "::" + lang + "::" + token + "::" + slot + "::" + _0x1.join(""));
            }"#;
        assert_eq!(segredo_do_programa(programa).unwrap(), "9844d94fdf");
        assert!(segredo_do_programa("var a = 1").is_err());
        assert!(segredo_do_programa("function generateWT(t) { return _sha256('outra coisa') }; var _sha256").is_err());
        // Um programa que não termina, ou que quer memória demais, é interrompido.
        let inicio = Instant::now();
        assert!(segredo_do_programa("while (true) {}").is_err());
        assert!(segredo_do_programa("let a = []; while (true) a.push('x'.repeat(100000) + a.length)").is_err());
        assert!(inicio.elapsed() < Duration::from_secs(12));
        // Não há rede nem arquivos ali dentro.
        assert_eq!(segredo_do_programa("function generateWT(t) { _sha256(['MedusaNavegador','MedusaIdioma',t,1,[typeof fetch, typeof require, typeof process, typeof XMLHttpRequest].join()].join('::')) }; var _sha256").unwrap(), "undefined,undefined,undefined,undefined");
    }
}
