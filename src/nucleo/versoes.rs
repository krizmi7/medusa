//! Várias versões do mesmo jogo numa única entrada da biblioteca. Ficam numa chave própria do banco: o registro do jogo só
//! aponta para o programa e as opções da versão escolhida, e o resto do launcher continua igual.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Value};

use super::{abrir, banco, instalar, leituras, partidas, util};
use crate::motor::{motor, registrar, Aviso, Motor};
use crate::sistema;

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

/// Uma mudança por vez.
fn vez() -> MutexGuard<'static, ()> {
    static VEZ: Mutex<()> = Mutex::new(());
    VEZ.lock().unwrap_or_else(|e| e.into_inner())
}

fn lugar(chave: &str) -> String {
    format!("medusa.versions:{chave}")
}

fn mesmo(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && util::juntar("", a).to_lowercase() == util::juntar("", b).to_lowercase()
}

fn jogo_de(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() || jogo["isDeleted"] == true { Err("Adicione o jogo à biblioteca primeiro.".into()) } else { Ok(jogo) }
}

/// Sem versões cadastradas, a "principal" é o programa do jogo.
fn estado(chave: &str, jogo: &Value) -> Value {
    let guardado = banco::pegar("", &lugar(chave));
    if guardado["versions"].as_array().is_some_and(|v| !v.is_empty()) {
        return guardado;
    }
    let mut novo = json!({ "versions": [], "activeId": "", "liveId": null });
    if !t(jogo, "executablePath").is_empty() {
        novo = json!({
            "versions": [{ "id": "principal", "name": "Versão principal", "executablePath": jogo["executablePath"], "launchOptions": jogo["launchOptions"], "primary": true, "addedAt": util::agora_iso() }],
            "activeId": "principal", "liveId": "principal",
        });
    }
    if guardado["downloads"].is_array() {
        novo["downloads"] = guardado["downloads"].clone();
    }
    novo
}

fn gravar(chave: &str, e: &Value) -> Result<(), String> {
    banco::por("", &lugar(chave), e)
}

fn lista(e: &Value, qual: &str) -> Vec<Value> {
    e[qual].as_array().cloned().unwrap_or_default()
}

fn codigo() -> String {
    util::codigo_novo().replace('-', "").chars().take(10).collect()
}

fn curto(nome: &str) -> String {
    nome.trim().chars().take(60).collect()
}

// ---- o que a tela mostra ----

fn situacao(item: &Value, download: &Value) -> Value {
    let com = |estado: &str, progresso: f64| json!({ "id": item["id"], "name": item["name"], "sourceName": item["sourceName"], "fileSize": item["fileSize"], "status": estado, "progress": progresso, "folder": null });
    if !t(item, "folder").is_empty() {
        let mut v = com("instalar", 1.0);
        v["folder"] = item["folder"].clone();
        return v;
    }
    if !download.is_object() || download["uri"] != item["uri"] {
        return com("interrompido", 0.0);
    }
    let progresso = download["progress"].as_f64().unwrap_or(0.0);
    if download["status"] == "error" {
        return com("erro", progresso);
    }
    if download["extracting"] == true {
        return com("extraindo", 1.0);
    }
    let mut v = com("baixando", progresso);
    if ["active", "waiting", "paused", "extracting"].contains(&t(download, "status")) {
        v["paused"] = json!(download["status"] == "paused");
    }
    v
}

fn resumo(chave: &str) -> Result<Value, String> {
    let e = estado(chave, &jogo_de(chave)?);
    let download = banco::pegar(leituras::DOWNLOADS, chave);
    let baixando: Vec<Value> = lista(&e, "downloads").iter().map(|d| situacao(d, &download)).collect();
    Ok(json!({
        "versions": e["versions"], "activeId": e["activeId"], "liveId": e["liveId"], "downloads": baixando,
        "savesIsolated": false, "savesNote": "A separação automática de saves funciona no Windows.",
    }))
}

// ---- mudanças ----

/// O programa do jogo numa pasta: o de mesmo nome que o de agora, ou o maior.
fn programa_na_pasta(pasta: &Path, parecido: &str) -> Result<PathBuf, String> {
    fn visitar(pasta: &Path, fundo: u32, achados: &mut Vec<(PathBuf, u64)>) {
        const NAO_E: [&str; 12] = ["unins", "uninstall", "setup", "install", "crash", "report", "redist", "vcredist", "vc_redist", "dxsetup", "ue4prereq", "launcherhelper"];
        const FORA: [&str; 5] = ["_commonredist", "redist", "directx", "support", "__installer"];
        for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
            let (nome, Ok(m)) = (e.file_name().to_string_lossy().to_lowercase(), e.metadata()) else { continue };
            if m.is_dir() {
                if fundo < 2 && !FORA.contains(&nome.as_str()) {
                    visitar(&e.path(), fundo + 1, achados);
                }
            } else if nome.ends_with(".exe") && !NAO_E.iter().any(|n| nome.replace("launcher-helper", "launcherhelper").replace("launcher_helper", "launcherhelper").starts_with(n)) {
                achados.push((e.path(), m.len()));
            }
        }
    }
    let mut achados = Vec::new();
    visitar(pasta, 0, &mut achados);
    let igual = |p: &Path| Path::new(parecido).file_name().zip(p.file_name()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    if achados.iter().any(|(p, _)| igual(p)) {
        achados.retain(|(p, _)| igual(p));
    }
    achados.into_iter().max_by_key(|(_, tamanho)| *tamanho).map(|(p, _)| p).ok_or_else(|| "Nenhum executável de jogo encontrado nessa pasta.".into())
}

fn conferir(programa: &str) -> Result<(), String> {
    if !Path::new(programa).is_absolute() {
        return Err("Escolha o executável da versão.".into());
    }
    if Path::new(programa).is_file() { Ok(()) } else { Err("O executável escolhido não existe mais.".into()) }
}

fn por(chave: &str, e: &mut Value, nome: &str, programa: &str) -> Result<(), String> {
    conferir(programa)?;
    let mut versoes = lista(e, "versions");
    if versoes.iter().any(|v| mesmo(t(v, "executablePath"), programa)) {
        return Err("Essa instalação já está nas versões deste jogo.".into());
    }
    let da_pasta = Path::new(programa).parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let nome = [curto(nome), da_pasta, format!("Versão {}", versoes.len() + 1)].into_iter().find(|n| !n.is_empty()).unwrap();
    let id = codigo();
    let mut nova = json!({ "id": id, "name": nome, "executablePath": programa, "launchOptions": null, "addedAt": util::agora_iso() });
    // Jogo que ainda não tinha programa: a primeira versão passa a ser a do Jogar.
    if !versoes.iter().any(|v| v["id"] == e["activeId"]) {
        nova["primary"] = json!(versoes.is_empty());
        e["activeId"] = json!(id);
        if e["liveId"].is_null() {
            e["liveId"] = json!(id);
        }
        partidas::mudar_jogo(chave, |j| j["executablePath"] = json!(programa));
    }
    versoes.push(nova);
    e["versions"] = json!(versoes);
    registrar(&format!("versões de {chave}: {nome} ({programa})"));
    Ok(())
}

fn achar(e: &Value, id: &str) -> Result<usize, String> {
    lista(e, "versions").iter().position(|v| t(v, "id") == id).ok_or_else(|| "Versão não encontrada.".into())
}

fn apontar(chave: &str, versao: &Value) {
    partidas::mudar_jogo(chave, |j| {
        j["executablePath"] = versao["executablePath"].clone();
        if !versao["launchOptions"].is_null() {
            j["launchOptions"] = versao["launchOptions"].clone();
        }
    });
}

fn mudou() {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
}

/// Confere os downloads de versões: o que terminou vira versão na lista, ou fica "pronto para instalar".
pub fn conferir_downloads(chave: &str) {
    let _vez = vez();
    if lista(&banco::pegar("", &lugar(chave)), "downloads").is_empty() {
        return;
    }
    let Ok(jogo) = jogo_de(chave) else { return };
    let mut e = estado(chave, &jogo);
    let d = banco::pegar(leituras::DOWNLOADS, chave);
    if !matches!(t(&d, "status"), "complete" | "seeding") || d["extracting"] == true || t(&d, "folderName").is_empty() {
        return;
    }
    let pasta = Path::new(t(&d, "downloadPath")).join(t(&d, "folderName"));
    if !pasta.exists() {
        return;
    }
    let mut trocou = false;
    let mut ficam = Vec::new();
    for mut item in lista(&e, "downloads") {
        if t(&item, "folder").is_empty() && item["uri"] == d["uri"] {
            trocou = true;
            let com_instalador = leituras::achar_instalador(&pasta).is_some_and(|i| instalar::parece_instalador(&i));
            let parecido = lista(&e, "versions").iter().find(|v| v["id"] == e["activeId"]).map_or(t(&jogo, "executablePath").to_string(), |v| t(v, "executablePath").into());
            let programa = if pasta.is_dir() && !com_instalador { programa_na_pasta(&pasta, &parecido).ok() } else { None };
            if programa.is_some_and(|p| por(chave, &mut e, t(&item, "name"), &p.to_string_lossy()).is_ok()) {
                continue;
            }
            item["folder"] = json!(pasta.to_string_lossy());
        }
        ficam.push(item);
    }
    if trocou {
        e["downloads"] = json!(ficam);
        let _ = gravar(chave, &e);
        mudou();
    }
}

/// Antes de abrir: anota de qual versão são os saves em uso (a pasta do Google Drive depende dela).
pub fn antes_de_abrir(chave: &str, programa: &str) {
    let _vez = vez();
    let mut e = banco::pegar("", &lugar(chave));
    let versoes = lista(&e, "versions");
    let achada = versoes.iter().find(|v| mesmo(t(v, "executablePath"), programa)).or_else(|| versoes.iter().find(|v| v["id"] == e["activeId"])).map(|v| v["id"].clone());
    if let Some(id) = achada.filter(|id| *id != e["liveId"]) {
        e["liveId"] = id;
        let _ = gravar(chave, &e);
    }
}

/// As rotas /local/versions…
pub fn atender(m: &std::sync::Arc<Motor>, rota: &str, p: &Value) -> Result<Value, String> {
    if !p["shop"].is_string() || !p["objectId"].is_string() {
        return Err("Jogo inválido.".into());
    }
    let chave = &format!("{}:{}", t(p, "shop"), t(p, "objectId"));
    if rota.is_empty() {
        conferir_downloads(chave);
        return resumo(chave);
    }
    let _vez = vez();
    let jogo = jogo_de(chave)?;
    let mut e = estado(chave, &jogo);
    let id = t(p, "id");
    match rota {
        "/download" => {
            if t(p, "uri").is_empty() {
                return Err("Download inválido.".into());
            }
            let mut baixando = lista(&e, "downloads");
            baixando.retain(|d| d["uri"] != p["uri"]);
            let nome = curto(t(p, "name"));
            baixando.push(json!({
                "id": codigo(), "name": if nome.is_empty() { "Nova versão".into() } else { nome }, "uri": p["uri"], "sourceName": p["sourceName"].as_str(), "fileSize": p["fileSize"].as_str(),
                "copySaves": p["copySaves"] != false, "startedAt": util::agora_iso(), "folder": null,
            }));
            e["downloads"] = json!(baixando);
        }
        "/download/finish" => {
            let mut baixando = lista(&e, "downloads");
            let i = baixando.iter().position(|d| t(d, "id") == id).ok_or("Download de versão não encontrado.")?;
            let item = baixando.remove(i);
            por(chave, &mut e, t(&item, "name"), t(p, "executablePath"))?;
            e["downloads"] = json!(baixando);
        }
        "/download/discard" => {
            let mut baixando = lista(&e, "downloads");
            baixando.retain(|d| t(d, "id") != id);
            e["downloads"] = json!(baixando);
        }
        "/download/install" => {
            let item = lista(&e, "downloads").into_iter().find(|d| t(d, "id") == id && !t(d, "folder").is_empty()).ok_or("Essa versão ainda não terminou de baixar.")?;
            let pasta = PathBuf::from(t(&item, "folder"));
            if !pasta.exists() {
                return Err("A pasta baixada não existe mais.".into());
            }
            if let Some(instalador) = leituras::achar_instalador(&pasta) {
                // Instalada, ela entra na lista sozinha.
                let (chave, id) = (chave.clone(), id.to_string());
                instalar::instalar_versao(m, &chave.clone(), &jogo, &instalador, move |programa| {
                    let _vez = vez();
                    let mut e = estado(&chave, &banco::pegar(banco::JOGOS, &chave));
                    let mut baixando = lista(&e, "downloads");
                    let nome = baixando.iter().find(|d| t(d, "id") == id).map(|d| t(d, "name").to_string()).unwrap_or_default();
                    match por(&chave, &mut e, &nome, &programa.to_string_lossy()) {
                        Ok(()) => {
                            baixando.retain(|d| t(d, "id") != id);
                            e["downloads"] = json!(baixando);
                            let _ = gravar(&chave, &e);
                            mudou();
                        }
                        Err(e) => registrar(&format!("a versão instalada não entrou na lista: {e}")),
                    }
                });
                return Ok(json!({ "opened": "instalador" }));
            }
            let texto = pasta.to_string_lossy();
            if pasta.is_dir() { sistema::abrir(&texto)? } else { sistema::mostrar_na_pasta(&texto)? }
            return Ok(json!({ "opened": "pasta" }));
        }
        "/add" => {
            let programa = match p["folder"].as_str() {
                Some(pasta) => {
                    let ativa = lista(&e, "versions").into_iter().find(|v| v["id"] == e["activeId"]).unwrap_or_else(|| jogo.clone());
                    programa_na_pasta(Path::new(pasta), t(&ativa, "executablePath"))?.to_string_lossy().into_owned()
                }
                None => t(p, "executablePath").into(),
            };
            por(chave, &mut e, t(p, "name"), &programa)?;
        }
        "/select" => {
            let i = achar(&e, id)?;
            // As opções de abertura da versão que estava em uso ficam com ela.
            let ativa = e["activeId"].clone();
            if let Some(v) = e["versions"].as_array_mut().and_then(|l| l.iter_mut().find(|v| v["id"] == ativa)).filter(|v| mesmo(t(v, "executablePath"), t(&jogo, "executablePath"))) {
                v["launchOptions"] = jogo["launchOptions"].clone();
            }
            e["activeId"] = json!(id);
            apontar(chave, &e["versions"][i]);
        }
        "/rename" => {
            let i = achar(&e, id)?;
            let nome = curto(t(p, "name"));
            if nome.is_empty() {
                return Err("Dê um nome à versão.".into());
            }
            e["versions"][i]["name"] = json!(nome);
        }
        "/remove" => {
            let mut versoes = lista(&e, "versions");
            if versoes.len() <= 1 {
                return Err("O jogo precisa ter pelo menos uma versão.".into());
            }
            versoes.remove(achar(&e, id)?);
            // Os saves em uso continuam marcados como dela.
            if e["liveId"] == id {
                e["liveId"] = json!(format!("removida-{id}-{:x}", util::agora_ms()));
            }
            if e["activeId"] == id {
                let outra = versoes.iter().find(|v| v["primary"] == true).unwrap_or(&versoes[0]).clone();
                e["activeId"] = outra["id"].clone();
                apontar(chave, &outra);
            }
            e["versions"] = json!(versoes);
        }
        _ => return Err("pedido desconhecido".into()),
    }
    gravar(chave, &e)?;
    if abrir::preparando(chave) {
        registrar("versões mudaram com o jogo abrindo");
    }
    resumo(chave)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn versoes_de_um_jogo() {
        let _banco = banco::testes::banco_de_teste("versoes");
        let p = std::env::temp_dir().join(format!("medusa-versoes-{}", std::process::id()));
        for (a, n) in [("um/jogo.exe", 10), ("dois/bin/Jogo.exe", 20), ("dois/outro.exe", 500), ("dois/unins000.exe", 900), ("tres/grande.exe", 50), ("tres/setup_x.exe", 90)] {
            std::fs::create_dir_all(p.join(a).parent().unwrap()).unwrap();
            std::fs::write(p.join(a), vec![0u8; n]).unwrap();
        }
        let caminho = |a: &str| p.join(a).to_string_lossy().into_owned();
        assert_eq!(programa_na_pasta(&p.join("dois"), &caminho("um/jogo.exe")).unwrap(), p.join("dois/bin/Jogo.exe"));
        assert_eq!(programa_na_pasta(&p.join("tres"), "x.exe").unwrap(), p.join("tres/grande.exe"));

        let chave = "steam:9";
        let jogo = json!({ "shop": "steam", "objectId": "9", "isDeleted": false, "title": "J", "executablePath": caminho("um/jogo.exe"), "launchOptions": "-a" });
        banco::por(banco::JOGOS, chave, &jogo).unwrap();
        let mut e = estado(chave, &jogo);
        assert_eq!((e["activeId"].as_str(), lista(&e, "versions").len()), (Some("principal"), 1));
        por(chave, &mut e, "", &caminho("dois/bin/Jogo.exe")).unwrap();
        assert_eq!(e["versions"][1]["name"], "bin");
        assert!(por(chave, &mut e, "", &caminho("dois/bin/Jogo.exe")).is_err());
        gravar(chave, &e).unwrap();
        antes_de_abrir(chave, &caminho("dois/bin/Jogo.exe"));
        let e = estado(chave, &jogo);
        assert_eq!(e["liveId"], e["versions"][1]["id"]);
        apontar(chave, &e["versions"][1]);
        let j = banco::pegar(banco::JOGOS, chave);
        assert_eq!((t(&j, "executablePath"), t(&j, "launchOptions")), (caminho("dois/bin/Jogo.exe").as_str(), "-a"));

        let item = json!({ "id": "x", "uri": "u" });
        assert_eq!(situacao(&item, &Value::Null)["status"], "interrompido");
        assert_eq!(situacao(&item, &json!({ "uri": "u", "status": "paused", "progress": 0.3 }))["paused"], true);
        assert_eq!(situacao(&item, &json!({ "uri": "u", "status": "complete", "extracting": true }))["status"], "extraindo");
        let _ = std::fs::remove_dir_all(p);
    }
}
