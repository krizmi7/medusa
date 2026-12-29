//! Abrir um jogo no Windows, com as pequenas correções que alguns pedem. Nada é instalado nem mudado no jogo:
//! - substitutos: programas que o Windows tirou e alguns jogos ainda chamam (o WMIC), numa pasta no fim do PATH do jogo;
//! - ajustes: opções de abertura ligadas quando o registro do jogo mostra um erro conhecido.
//!
//! As regras ficam em resources/libre/compat/rules.json, as mesmas da Medusa até a 1.4.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::RegexBuilder;
use serde_json::{json, Value};

use super::abrir::{e_do_windows, montar_comando};
use super::alvo::Alvo;
use super::{banco, util};
use crate::motor::{motor, registrar};
use crate::sistema;

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

fn lista(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn pasta() -> PathBuf {
    motor().pastas.recursos.join("libre").join("compat")
}

fn regras() -> &'static Value {
    static REGRAS: LazyLock<Value> = LazyLock::new(|| std::fs::read(pasta().join("rules.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({})));
    &REGRAS
}

fn estado(chave: &str) -> Value {
    let v = banco::pegar("", &format!("libre.compat:{chave}"));
    if v.is_object() { v } else { json!({ "fixes": [], "disabled": [], "issues": [] }) }
}

fn tem_substituto(id: &str) -> bool {
    lista(&regras()["tools"]).any(|f| (id.is_empty() || t(f, "id") == id) && pasta().join(t(f, "file")).is_file())
}

/// Os registros que o jogo pode escrever. Vazio: não é um jogo feito na Unity.
fn registros_da_unity(programa: &Path) -> Vec<PathBuf> {
    let Some(aqui) = programa.parent() else { return Vec::new() };
    let dados = aqui.join(format!("{}_Data", programa.file_stem().unwrap_or_default().to_string_lossy()));
    if !aqui.join("UnityPlayer.dll").exists() && !dados.join("globalgamemanagers").exists() {
        return Vec::new();
    }
    let mut l = Vec::new();
    let nomes = std::fs::read_to_string(dados.join("app.info")).unwrap_or_default();
    let mut nomes = nomes.lines().map(str::trim);
    let serve = |n: &&str| !n.is_empty() && *n != "." && *n != ".." && !n.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']);
    if let (Some(empresa), Some(produto)) = (nomes.next().filter(serve), nomes.next().filter(serve)) {
        l.push(super::saves::wine::Pastas::deste_pc().low.join(empresa).join(produto).join("Player.log"));
    }
    // Unity antiga.
    l.push(dados.join("output_log.txt"));
    l
}

/// O que muda na abertura: (ambiente, argumentos).
fn ajustes(chave: &str, programa: &Path) -> (Vec<(String, String)>, Vec<String>) {
    let (mut ambiente, mut args) = (Vec::new(), Vec::new());
    let mut e = estado(chave);
    if tem_substituto("") {
        let caminho = std::env::var("PATH").unwrap_or_default();
        ambiente.push(("PATH".to_string(), format!("{};{}", caminho.trim_end_matches(';'), util::como_texto(&pasta()))));
        e["launchedWithTools"] = json!(util::agora_ms());
        let _ = banco::por("", &format!("libre.compat:{chave}"), &e);
    }
    let unity = !registros_da_unity(programa).is_empty();
    for ajuste in lista(&regras()["fixes"]).filter(|a| lista(&e["fixes"]).any(|f| f == &a["id"])) {
        if t(ajuste, "engine") != "unity" || unity {
            args.extend(lista(&ajuste["args"]).filter_map(|a| a.as_str().map(String::from)));
        }
    }
    (ambiente, args)
}

pub fn abrir(chave: &str, programa: &str, opcoes: &str, na_biblioteca: bool) -> Result<(), String> {
    let caminho = PathBuf::from(util::juntar(programa, ""));
    let aqui = caminho.parent().map(Path::to_path_buf);
    if !caminho.exists() {
        return Err("O programa do jogo não está mais neste lugar.".into());
    }
    let (mut ambiente, mais) = if na_biblioteca { ajustes(chave, &caminho) } else { Default::default() };
    let c = montar_comando(&caminho.to_string_lossy(), &[], opcoes, &[]);
    // Sem %command%, as opções vão exatamente como a pessoa escreveu, como num atalho do Windows.
    let como_escrito = !opcoes.contains("%command%") && !opcoes.contains('\'');
    let escritas: Vec<String> = if como_escrito { Some(opcoes.trim()).filter(|o| !o.is_empty()).map(String::from).into_iter().collect() } else { c.args.iter().map(|a| sistema::aspas(a)).collect() };
    let linha: Vec<String> = escritas.into_iter().chain(mais.iter().map(|a| sistema::aspas(a))).collect();
    // Atalhos, .bat e links: o Windows sabe o que fazer com cada um.
    if !e_do_windows(&c.programa) {
        return sistema::executar(&c.programa, &linha.join(" "), aqui.as_deref(), false);
    }
    let com_substitutos = !ambiente.is_empty();
    ambiente.extend(c.ambiente);
    let direto = {
        let mut comando = std::process::Command::new(&c.programa);
        use std::os::windows::process::CommandExt;
        for a in &linha {
            comando.raw_arg(a);
        }
        comando.envs(ambiente.iter().map(|(n, v)| (n, v)));
        if let Some(p) = &aqui {
            comando.current_dir(p);
        }
        sistema::abrir_programa_com_codigo(comando)
    };
    let aberto = match direto {
        Ok(a) => Some(a),
        Err(sistema::PEDE_ADMINISTRADOR) => {
            como_administrador(Path::new(&c.programa), &linha, aqui.as_deref(), com_substitutos)?;
            None
        }
        Err(e) => return Err(std::io::Error::from_raw_os_error(e).to_string()),
    };
    if !na_biblioteca {
        return Ok(());
    }
    if let Some(aberto) = aberto.filter(|_| Path::new(&c.programa) == caminho) {
        Alvo::abriu(chave, Some(aberto.pid()));
        let chave = chave.to_string();
        std::thread::spawn(move || {
            aberto.esperar();
            Alvo::abriu(&chave, None);
        });
    }
    if !registros_da_unity(&caminho).is_empty() {
        let (chave, desde) = (chave.to_string(), util::agora_ms());
        std::thread::spawn(move || {
            // Enquanto o jogo está aberto: é assim que se pega uma tela preta.
            for espera in [20, 40] {
                std::thread::sleep(Duration::from_secs(espera));
                conferir(&chave, &caminho, desde);
            }
        });
    }
    Ok(())
}

/// O jogo pede administrador, e um programa assim não recebe o ambiente da Medusa: a pasta dos substitutos sumiria do PATH e o
/// jogo começaria na pasta do Windows. `args` já vêm prontos para a linha de comando. O medusa-run.exe abre como administrador, arruma isso e abre o jogo.
fn como_administrador(programa: &Path, args: &[String], aqui: Option<&Path>, com_substitutos: bool) -> Result<(), String> {
    let ajudante = pasta().join("medusa-run.exe");
    let certo = |r: Result<sistema::Aberto, i32>| match r {
        // 0: abriu, mas não há o que seguir.
        Ok(_) | Err(0) => Ok(()),
        Err(sistema::RECUSADO) => Err("O jogo precisa de permissão de administrador e ela não foi concedida.".to_string()),
        Err(e) => Err(std::io::Error::from_raw_os_error(e).to_string()),
    };
    let junta = |l: &[String]| l.iter().map(|a| sistema::aspas(a)).collect::<Vec<_>>().join(" ");
    if !ajudante.is_file() {
        return certo(sistema::executar_e_seguir(programa, &args.join(" "), aqui, false, false));
    }
    let mut tudo = Vec::new();
    if com_substitutos {
        tudo.extend(["--path".to_string(), util::como_texto(&pasta())]);
    }
    if let Some(p) = aqui {
        tudo.extend(["--cwd".to_string(), util::como_texto(p)]);
    }
    tudo.extend(["--".to_string(), util::como_texto(programa)]);
    let linha = std::iter::once(junta(&tudo)).chain(args.iter().cloned()).collect::<Vec<_>>().join(" ");
    certo(sistema::executar_e_seguir(&ajudante, &linha, aqui, true, false))?;
    registrar(&format!("aberto como administrador: {}", programa.display()));
    Ok(())
}

/// O fim do registro (até 2 MB) e quando ele mudou.
fn fim_do_registro(arquivo: &Path) -> Option<(String, i64)> {
    const MAIOR: u64 = 2 * 1024 * 1024;
    let mut f = std::fs::File::open(arquivo).ok()?;
    let m = f.metadata().ok()?;
    f.seek(SeekFrom::Start(m.len().saturating_sub(MAIOR))).ok()?;
    let mut b = Vec::new();
    f.take(MAIOR).read_to_end(&mut b).ok()?;
    Some((String::from_utf8_lossy(&b).into_owned(), (crate::so::mudou(&m) / 1_000_000) as i64))
}

/// Lê o registro do jogo. Um erro conhecido liga o ajuste dele, e a pessoa é avisada uma vez.
pub fn conferir(chave: &str, programa: &Path, desde: i64) {
    let ultimo = registros_da_unity(programa).into_iter().filter_map(|a| fim_do_registro(&a).map(|(texto, quando)| (a, texto, quando))).max_by_key(|x| x.2);
    let Some((arquivo, texto, quando)) = ultimo.filter(|x| x.2 >= desde) else { return };
    let antes = estado(chave);
    if antes["logMtime"].as_i64() == Some(quando) && t(&antes, "logPath") == arquivo.to_string_lossy() {
        return;
    }
    let mut achados: Vec<(&Value, String)> = Vec::new();
    for regra in lista(&regras()["issues"]) {
        let Ok(procura) = RegexBuilder::new(&t(regra, "match").replace("(?!steam|unable\\b)", "")).case_insensitive(true).build() else { continue };
        let achado = procura.captures_iter(&texto).map(|c| c.get(1).map_or(String::new(), |m| m.as_str().to_string())).find(|nome| {
            // A biblioteca da Steam que falta tem outra explicação.
            let n = nome.to_lowercase();
            t(regra, "id") != "dll-missing" || !n.starts_with("steam") && n != "unable"
        });
        if let Some(nome) = achado.filter(|_| !achados.iter().any(|(r, _)| r["title"] == regra["title"])) {
            achados.push((regra, nome));
        }
    }
    let mut ligados: Vec<Value> = lista(&antes["fixes"]).cloned().collect();
    let mut ligou = false;
    for (regra, _) in achados.iter().filter(|(r, _)| r["auto"] == true) {
        let Some(ajuste) = lista(&regras()["fixes"]).find(|a| a["id"] == regra["fix"]) else { continue };
        if ligados.contains(&ajuste["id"]) || lista(&antes["disabled"]).any(|d| d == &ajuste["id"]) {
            continue;
        }
        ligados.retain(|l| !lista(&ajuste["conflicts"]).any(|c| c == l));
        ligados.push(ajuste["id"].clone());
        ligou = true;
    }
    let novos: Vec<&(&Value, String)> = achados.iter().filter(|(r, _)| !lista(&antes["issues"]).any(|i| i["id"] == r["id"])).collect();
    let mut agora = antes.clone();
    agora["fixes"] = json!(ligados);
    agora["issues"] = achados
        .iter()
        .map(|(r, nome)| json!({ "id": r["id"], "title": r["title"], "detail": t(r, "detail").replace("$1", nome), "fix": r["fix"], "tool": r["tool"], "at": quando }))
        .collect();
    agora["logPath"] = json!(arquivo.to_string_lossy());
    agora["logMtime"] = json!(quando);
    let _ = banco::por("", &format!("libre.compat:{chave}"), &agora);
    if let Some((regra, nome)) = novos.first().copied().or(achados.first().filter(|_| ligou)) {
        let resolvido = ligou || regra["tool"].as_str().is_some_and(tem_substituto);
        let texto = if resolvido { "A Medusa preparou uma correção para este jogo.".to_string() } else { t(regra, "detail").replace("$1", nome) };
        let titulo = banco::pegar(banco::JOGOS, chave)["title"].as_str().unwrap_or("").to_string();
        registrar(&format!("compatibilidade: {titulo}: {}{}", t(regra, "id"), if ligou { " (corrigido)" } else { "" }));
        sistema::notificar(motor().clone(), &json!({ "title": "Feche o jogo e abra de novo", "body": texto }));
    }
}
