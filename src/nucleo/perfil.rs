//! O perfil: salvo primeiro neste PC; o PERFIL.json do Google Drive é uma cópia.

use std::path::Path;
use std::sync::Mutex;

use md5::{Digest, Md5};
use serde_json::{json, Value};

use super::saves::drive::{self, RAIZ};
use super::{banco, conta, leituras, progresso, rede, saves, util};
use crate::motor::{motor, registrar, Aviso};

const NOME: &str = "PERFIL.json";
const EXTRA: &str = "libre.profile";
const CONTA: &str = "libre.drive.account";
const DESTAQUES: usize = 6;
const TIPOS: [(&str, &str); 5] = [("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("gif", "image/gif"), ("webp", "image/webp")];

static VEZ: Mutex<()> = Mutex::new(());

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}
fn limite(tipo: &str) -> usize {
    if tipo.contains("gif") { 20 << 20 } else { 8 << 20 }
}
fn cortar(texto: &str, letras: usize) -> String {
    texto.chars().take(letras).collect()
}
fn ligado() -> bool {
    leituras::ajustes_da_medusa()["drive"] == true
}
fn extra() -> Value {
    let e = banco::pegar("", EXTRA);
    if e.is_object() { e } else { json!({ "featured": [] }) }
}
fn mudar(campos: Value) {
    let mut e = extra();
    campos.as_object().into_iter().flatten().for_each(|(c, v)| e[c] = v.clone());
    let _ = banco::por("", EXTRA, &e);
}
fn mudar_pessoa(campos: Value) {
    let mut p = leituras::pessoa();
    campos.as_object().into_iter().flatten().for_each(|(c, v)| p[c] = v.clone());
    let _ = banco::por("", "user", &p);
}

// ---- imagens ----

fn guardar_imagem(dados: &[u8], fim: &str) -> Result<String, String> {
    let pasta = motor().pastas.dados.join("Assets");
    let arquivo = pasta.join(format!("{}.{fim}", util::codigo_novo()));
    std::fs::create_dir_all(&pasta).and_then(|_| std::fs::write(&arquivo, dados)).map_err(|e| format!("A imagem não foi guardada: {e}"))?;
    Ok(format!("local:{}", arquivo.display()))
}

fn escolhida(origem: &Value) -> Result<Value, String> {
    let Some(origem) = origem.as_str() else { return Ok(Value::Null) };
    let fim = Path::new(origem).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !TIPOS.iter().any(|(f, _)| *f == fim) {
        return Err("Formato de imagem não suportado (use PNG, JPG, GIF ou WEBP).".into());
    }
    let dados = std::fs::read(origem).map_err(|e| format!("A imagem não pôde ser lida: {e}"))?;
    if dados.len() > limite(&fim) {
        return Err(if fim == "gif" { "GIF grande demais (máximo 20 MB)." } else { "Imagem grande demais (máximo 8 MB)." }.into());
    }
    guardar_imagem(&dados, &fim).map(|u| json!(u))
}

fn para_levar(url: &Value) -> Value {
    let Some(url) = url.as_str() else { return Value::Null };
    if ["http://", "https://", "data:"].iter().any(|c| url.starts_with(c)) {
        return json!(url);
    }
    let Some(caminho) = url.strip_prefix("local:") else { return Value::Null };
    let caminho = percent_encoding::percent_decode_str(caminho).decode_utf8_lossy().into_owned();
    let fim = Path::new(&caminho).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let tipo = TIPOS.iter().find(|(f, _)| *f == fim).map_or("image/png", |(_, t)| t);
    match std::fs::read(&caminho) {
        Ok(d) if d.len() <= limite(tipo) => json!(format!("data:{tipo};base64,{}", drive::base64(&d))),
        _ => Value::Null,
    }
}

pub fn de_base64(texto: &str) -> Option<Vec<u8>> {
    let mut saida = Vec::with_capacity(texto.len() / 4 * 3);
    let (mut junto, mut quantos) = (0u32, 0);
    for b in texto.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        junto = junto << 6 | v as u32;
        quantos += 6;
        if quantos >= 8 {
            quantos -= 8;
            saida.push((junto >> quantos) as u8);
        }
    }
    Some(saida)
}

fn de_la(valor: &Value) -> Value {
    let Some(v) = valor.as_str() else { return Value::Null };
    if v.starts_with("http://") || v.starts_with("https://") {
        return json!(v);
    }
    let guardar = || {
        let (tipo, dados) = v.strip_prefix("data:")?.split_once(";base64,")?;
        let fim = TIPOS.iter().find(|(_, t)| *t == tipo)?.0;
        let dados = de_base64(dados).filter(|d| !d.is_empty() && d.len() <= limite(tipo))?;
        guardar_imagem(&dados, fim).ok()
    };
    guardar().map_or(Value::Null, |u| json!(u))
}

// ---- salvar ----

pub fn salvar(p: &Value) -> Result<Value, String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut da_pessoa = json!({});
    if let Some(nome) = p["nickname"].as_str() {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err("O nickname não pode ficar vazio.".into());
        }
        da_pessoa["displayName"] = json!(cortar(nome, 64));
    }
    for (de, para) in [("avatarPath", "profileImageUrl"), ("bannerPath", "backgroundImageUrl")] {
        if let Some(v) = p.get(de) {
            da_pessoa[para] = escolhida(v)?;
        }
    }
    let mut novo = json!({});
    if let Some(v) = p.get("backgroundPath") {
        novo["background"] = escolhida(v)?;
    }
    if ["original", "escuro"].contains(&t(p, "bannerStyle")) {
        novo["bannerStyle"] = p["bannerStyle"].clone();
    }
    if let Some(ids) = p["featured"].as_array() {
        // Conquistas vindas de outro PC, sem dados aqui, continuam valendo pelo que veio no perfil.
        let (feitas, antes) = (leituras::conquistas_feitas(), extra());
        let achar = |id: &Value| [&feitas, &antes["featured"]].iter().find_map(|l| l.as_array()?.iter().find(|c| c["id"] == *id).cloned());
        novo["featured"] = ids.iter().take(DESTAQUES).filter_map(achar).collect();
    }
    if let Some(bio) = p["bio"].as_str() {
        novo["bio"] = json!(cortar(&bio.split_whitespace().collect::<Vec<_>>().join(" "), 200));
    }
    match p.get("favoriteGame") {
        Some(Value::Null) => novo["favoriteGame"] = Value::Null,
        Some(Value::String(chave)) => {
            let jogo = banco::pegar(banco::JOGOS, chave);
            if !jogo.is_object() || jogo["isDeleted"] == true {
                return Err("Esse jogo não está na biblioteca.".into());
            }
            novo["favoriteGame"] = json!({ "key": chave, "title": jogo["title"] });
        }
        _ => {}
    }
    mudar_pessoa(da_pessoa);
    novo["updatedAt"] = json!(util::agora_ms());
    mudar(novo);
    let drive = if !ligado() {
        json!({ "status": "desligado" })
    } else if !rede::conectado() {
        // Fica salvo aqui; o envio acontece sozinho quando a conexão voltar.
        json!({ "status": "pendente" })
    } else {
        match enviar() {
            Ok(()) => json!({ "status": "enviado" }),
            Err(e) => {
                registrar(&format!("ERRO: perfil não enviado ao Google Drive: {e}"));
                json!({ "status": "erro", "message": e.lines().next().unwrap_or("") })
            }
        }
    };
    Ok(json!({ "profile": leituras::perfil(), "drive": drive }))
}

// ---- enviar e baixar ----

fn enviar() -> Result<(), String> {
    let p = leituras::perfil();
    let quando = p["updatedAt"].as_i64().unwrap_or_else(util::agora_ms);
    let mut f = json!({ "formato": "hydra-livre-perfil", "versao": 1, "nickname": p["nickname"], "avatar": para_levar(&p["avatar"]), "banner": para_levar(&p["banner"]) });
    if !t(&p, "background").is_empty() {
        f["fundo"] = para_levar(&p["background"]);
    }
    f["estilo_banner"] = p["bannerStyle"].clone();
    f["conquistas_destaque"] = p["featured"].as_array().into_iter().flatten().map(|c| {
        let mut d = json!({ "id": c["id"], "jogo": c["gameTitle"], "nome": c["displayName"] });
        if !c["description"].is_null() {
            d["descricao"] = c["description"].clone();
        }
        d["icone"] = c["icon"].clone();
        d["desbloqueada_em"] = c["unlockTime"].as_f64().filter(|q| *q > 0.0).map_or(Value::Null, |q| json!(util::iso(q as i64)));
        d
    }).collect();
    f["atualizado_em"] = json!(util::iso(quando));
    if !t(&p, "bio").is_empty() {
        f["sobre"] = p["bio"].clone();
    }
    if p["favoriteGame"].is_object() {
        f["jogo_favorito"] = json!({ "id": p["favoriteGame"]["key"], "titulo": p["favoriteGame"]["title"] });
    }
    f["progressao"] = progresso::ler().0;
    let texto = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    let resumo = saves::arquivos::hex(&Md5::digest(texto.as_bytes()));
    // O Drive já tem exatamente isto: nada a enviar.
    if extra()["remoteMd5"] != resumo.as_str() {
        conta::enviar(NOME, texto.as_bytes())?;
        registrar("perfil enviado ao Google Drive");
    }
    mudar(json!({ "updatedAt": quando, "syncedAt": quando, "remoteMd5": resumo }));
    Ok(())
}

/// Aplica o perfil do Drive quando ele for o mais novo (ou sempre, com `sempre`). Sem perfil lá, envia o daqui.
pub fn baixar(sempre: bool) -> Result<&'static str, String> {
    if !ligado() {
        return Ok("desligado");
    }
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let conhecido = extra();
    if !sempre && !t(&conhecido, "remoteMd5").is_empty() {
        // Primeiro só pergunta: se lá está o mesmo de antes, não baixa nada.
        match conta::no_drive() {
            Ok(la) if la.get(NOME) == Some(&conhecido["remoteMd5"]) => {
                if conhecido["updatedAt"].is_null() || conhecido["updatedAt"] == conhecido["syncedAt"] {
                    return Ok("em-dia");
                }
                return enviar().map(|_| "enviado");
            }
            Err(e) => registrar(&format!("perfil: a consulta rápida falhou: {e}")),
            _ => {}
        }
    }
    let texto = match drive::da_linha(&["cat".into(), format!("{RAIZ}/{NOME}")]) {
        Ok(t) => t,
        Err(f) if f.nao_existe() => String::new(),
        Err(f) => return Err(f.into()),
    };
    if texto.trim().is_empty() {
        return enviar().map(|_| "enviado");
    }
    let la: Value = serde_json::from_str(&texto).map_err(|_| "O PERFIL.json do Drive não pôde ser lido.")?;
    if la["formato"] != "hydra-livre-perfil" {
        return Err("O PERFIL.json do Drive não é da Medusa.".into());
    }
    // O XP de outros PCs entra sempre. Se o Drive não tem o deste PC, o perfil volta para lá.
    let falta_la = progresso::com_o_livro(|livro| {
        let r = livro.juntar(&la["progressao"], util::agora_ms());
        (r.0, r.1)
    });
    let (de_la_em, daqui_em) = (util::instante_de(&la["atualizado_em"]), conhecido["updatedAt"].as_i64().unwrap_or(0));
    if !sempre && daqui_em > de_la_em {
        return enviar().map(|_| "enviado");
    }
    if !sempre && daqui_em == de_la_em && daqui_em > 0 {
        return if falta_la { enviar().map(|_| "enviado") } else { Ok("em-dia") };
    }
    let nome = Some(t(&la, "nickname")).filter(|n| !n.is_empty()).map_or_else(|| leituras::perfil()["nickname"].as_str().unwrap_or("").to_string(), String::from);
    mudar_pessoa(json!({ "displayName": cortar(&nome, 64), "profileImageUrl": de_la(&la["avatar"]), "backgroundImageUrl": de_la(&la["banner"]) }));
    let mut novo = json!({
        "remoteMd5": saves::arquivos::hex(&Md5::digest(texto.as_bytes())),
        "bio": cortar(t(&la, "sobre"), 200),
        "favoriteGame": if la["jogo_favorito"]["id"].is_string() { json!({ "key": la["jogo_favorito"]["id"], "title": t(&la["jogo_favorito"], "titulo") }) } else { Value::Null },
        "featured": la["conquistas_destaque"].as_array().into_iter().flatten().take(DESTAQUES).map(|c| json!({
            "id": c["id"], "name": t(c, "id").rsplit(':').next(), "displayName": c["nome"], "description": c["descricao"], "icon": c["icone"], "gameTitle": c["jogo"],
            "unlockTime": Some(util::instante_de(&c["desbloqueada_em"])).filter(|q| *q > 0),
        })).collect::<Vec<_>>(),
        "updatedAt": de_la_em, "syncedAt": de_la_em,
    });
    // Um arquivo antigo, sem o fundo ou o estilo, não apaga os deste PC.
    if la.get("fundo").is_some() {
        novo["background"] = de_la(&la["fundo"]);
    }
    if ["original", "escuro"].contains(&t(&la, "estilo_banner")) {
        novo["bannerStyle"] = la["estilo_banner"].clone();
    }
    mudar(novo);
    registrar("perfil baixado do Google Drive");
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "perfil-baixado".into(), args: json!([]) });
    if falta_la {
        if let Err(e) = enviar() {
            registrar(&format!("perfil: o XP deste PC não voltou para o Drive: {e}"));
        }
    }
    Ok("baixado")
}

/// O XP mudou: marca para envio e, se der, envia agora.
pub fn mudou() {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    mudar(json!({ "updatedAt": util::agora_ms() }));
    if ligado() && rede::conectado() {
        if let Err(e) = enviar() {
            registrar(&format!("perfil: o envio fica para a próxima vez: {e}"));
        }
    }
}

/// Ao abrir a Medusa, e quando a internet volta.
pub fn ao_ligar() {
    if !ligado() || !rede::conectado() {
        return;
    }
    match baixar(false) {
        Ok(como) => {
            registrar(&format!("perfil: {como}"));
            procurar_email();
        }
        Err(e) => registrar(&format!("ERRO: perfil: {e}")),
    }
}

// ---- de quem é a conta ----

fn esconder(email: &str) -> String {
    let Some((nome, resto)) = email.split_once('@') else { return email.into() };
    let quantas = nome.chars().count().saturating_sub(2).clamp(1, 4);
    format!("{}***@{resto}", nome.chars().take(quantas).collect::<String>())
}

/// O dono do PERFIL.json é o dono da conta. Guarda só o e-mail com parte escondida.
fn procurar_email() -> Option<String> {
    let args = ["lsjson", "--metadata", "--files-only", RAIZ, "--include", NOME].map(String::from);
    let lista: Vec<Value> = drive::da_linha(&args).ok().and_then(|t| serde_json::from_str(&t).ok())?;
    let dono = lista.iter().find(|i| i["Name"] == NOME)?["Metadata"]["owner"].as_str().filter(|d| d.contains('@'))?.to_string();
    let email = esconder(&dono);
    let _ = banco::por("", CONTA, &json!({ "email": email }));
    Some(email)
}

/// O guardado aparece na hora e é conferido em segundo plano.
pub fn conta_do_drive() -> Value {
    if let Some(pronta) = leituras::conta_do_drive() {
        if pronta["email"].is_string() && rede::conectado() {
            std::thread::spawn(procurar_email);
        }
        return pronta;
    }
    json!({ "email": procurar_email(), "cached": false })
}

pub fn esquecer_conta() {
    let _ = banco::apagar("", CONTA);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn email_e_base64() {
        assert_eq!(esconder("fulano@gmail.com"), "fula***@gmail.com");
        assert_eq!(esconder("ab@x.com"), "a***@x.com");
        for texto in ["", "a", "ab", "abc", "abcd\u{ff}"] {
            assert_eq!(de_base64(&drive::base64(texto.as_bytes())).as_deref(), Some(texto.as_bytes()));
        }
        assert_eq!(de_base64("a*"), None);
    }
}
