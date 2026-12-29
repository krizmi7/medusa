//! A biblioteca: adicionar, editar e remover jogos, coleções, e mudar um jogo de pasta.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::leituras::DOWNLOADS;
use super::{banco, capas, conquistas, downloads, identificar, leituras, partidas, proton, util};
use crate::motor::{motor, registrar, Aviso, Motor};
use crate::sistema;

const FICHAS: &str = "gameShopAssets";

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}
fn na_tela(canal: &str, args: Value) {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: canal.into(), args });
}
fn ou_nada(v: &Value) -> Value {
    if v.as_str().is_some_and(|t| !t.is_empty()) { v.clone() } else { Value::Null }
}

/// A biblioteca também fica no Google Drive: ela é enviada daqui a pouco.
fn conta_mudou() {
    super::conta::depois(Duration::from_secs(60));
}

/// Muda um jogo da biblioteca. Devolve como ele ficou, ou nada se ele não existe.
fn mudar(chave: &str, f: impl FnOnce(&mut Value)) -> Value {
    partidas::mudar_jogo(chave, f);
    banco::pegar(banco::JOGOS, chave)
}

// ---- entrar e sair ----

pub fn registro_novo(loja: &Value, objeto: &Value, titulo: &Value, ficha: &Value) -> Value {
    json!({
        "title": titulo, "iconUrl": ficha["iconUrl"], "libraryHeroImageUrl": ficha["libraryHeroImageUrl"], "logoImageUrl": ficha["logoImageUrl"],
        "objectId": objeto, "shop": loja, "remoteId": null, "isDeleted": false, "playTimeInMilliseconds": 0, "lastTimePlayed": null, "addedToLibraryAt": util::agora_iso(),
    })
}

/// Um jogo do catálogo entra na biblioteca.
pub fn adicionar(a: &Value) -> Result<Value, String> {
    let chave = util::chave(a);
    let ja = banco::pegar(banco::JOGOS, &chave);
    let jogo = if ja.is_object() {
        let _ = banco::apagar(DOWNLOADS, &chave);
        let mut jogo = ja;
        jogo["isDeleted"] = json!(false);
        if jogo["addedToLibraryAt"].is_null() {
            jogo["addedToLibraryAt"] = json!(util::agora_iso());
        }
        jogo
    } else {
        registro_novo(&a[0], &a[1], &a[2], &banco::pegar(FICHAS, &chave))
    };
    banco::por(banco::JOGOS, &chave, &jogo)?;
    std::thread::spawn(move || conquistas::vigia::primeira_vez(&chave));
    super::identificar::depois();
    conta_mudou();
    Ok(Value::Null)
}

/// O programa escolhido. Um atalho do Windows vira o programa para onde ele aponta.
fn programa_certo(escolhido: &str) -> String {
    if cfg!(windows) && escolhido.to_lowercase().ends_with(".lnk") {
        let alvo = std::fs::read(escolhido).ok().and_then(|d| super::instalar::alvo_do_atalho(Path::new(""), &d));
        return alvo.map_or(escolhido.into(), |p| p.to_string_lossy().into_owned());
    }
    escolhido.into()
}

/// Um jogo adicionado pelo programa dele.
pub fn adicionar_pelo_programa(a: &Value) -> Result<Value, String> {
    let (titulo, programa) = (&a[0], programa_certo(a[1].as_str().unwrap_or("")));
    if banco::todos(banco::JOGOS).iter().any(|(_, j)| j["isDeleted"] != true && t(j, "executablePath") == programa) {
        return Err("A game with this executable path already exists in your library".into());
    }
    let objeto = json!(util::codigo_novo());
    let chave = format!("custom:{}", objeto.as_str().unwrap_or(""));
    let texto = |v: &Value| json!(v.as_str().unwrap_or(""));
    // Ícone não é capa: a capa entra em seguida, quando o jogo é identificado.
    let ficha = json!({
        "updatedAt": util::agora_ms(), "objectId": objeto, "shop": "custom", "title": titulo, "iconUrl": ou_nada(&a[2]), "libraryHeroImageUrl": texto(&a[4]),
        "libraryImageUrl": "", "logoImageUrl": texto(&a[3]), "logoPosition": null, "coverImageUrl": null, "downloadSources": [],
    });
    banco::por(FICHAS, &chave, &ficha)?;
    let mut jogo = registro_novo(&json!("custom"), &objeto, titulo, &json!({ "iconUrl": ou_nada(&a[2]), "logoImageUrl": ou_nada(&a[3]), "libraryHeroImageUrl": ou_nada(&a[4]) }));
    for (campo, valor) in [("executablePath", json!(programa)), ("launchOptions", Value::Null), ("favorite", json!(false)), ("automaticCloudSync", json!(false)), ("hasManuallyUpdatedPlaytime", json!(false))] {
        jogo[campo] = valor;
    }
    banco::por(banco::JOGOS, &chave, &jogo)?;
    identificar::depois();
    Ok(jogo)
}

fn apagar_imagens(lista: Vec<String>) {
    // Só as cópias que a própria Medusa fez.
    let nossas = motor().pastas.dados.join("Assets");
    for arquivo in lista.iter().filter_map(|u| u.strip_prefix("local:")).map(Path::new).filter(|a| a.starts_with(&nossas)) {
        let _ = std::fs::remove_file(arquivo);
    }
}

/// Sai da biblioteca. O tempo de jogo e as conquistas ficam guardados, e nenhum arquivo do jogo é tocado.
pub fn remover(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return Ok(Value::Null);
    }
    let dele = jogo["shop"] == "custom";
    let campos = if dele { ["iconUrl", "logoImageUrl", "libraryHeroImageUrl", ""] } else { ["customIconUrl", "customLogoImageUrl", "customHeroImageUrl", "customCoverImageUrl"] };
    let imagens = campos.iter().map(|c| t(&jogo, c).to_string()).collect();
    mudar(chave, |j| {
        (j["isDeleted"], j["executablePath"]) = (json!(true), Value::Null);
        if !dele {
            campos.iter().for_each(|c| j[*c] = Value::Null);
        }
    });
    apagar_imagens(imagens);
    conta_mudou();
    crate::bandeja::atualizar();
    Ok(Value::Null)
}

/// Apaga do disco o que foi baixado e tira o download da lista.
pub fn apagar_baixado(chave: &str) -> Result<Value, String> {
    let d = banco::pegar(DOWNLOADS, chave);
    if !d.is_object() {
        return Ok(Value::Null);
    }
    downloads::extrair::cancelar(chave);
    downloads::cancelar(chave);
    let nome = t(&d, "folderName").trim_matches('/');
    let pasta = d["downloadPath"].as_str().map_or_else(leituras::pasta_de_downloads, String::from);
    // Nunca a própria pasta de downloads, nem nada fora dela.
    if !nome.is_empty() && Path::new(nome).components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        let alvo = Path::new(&pasta).join(nome);
        let r = match std::fs::symlink_metadata(&alvo) {
            Ok(m) if m.is_dir() => apagar_pasta(&alvo),
            Ok(_) => std::fs::remove_file(&alvo),
            Err(_) => Ok(()),
        };
        if let Err(e) = r {
            registrar(&format!("ERRO: {} não foi apagado: {e}", alvo.display()));
            return Err(e.to_string());
        }
        let _ = std::fs::remove_file(format!("{}.meta", alvo.display()));
    }
    banco::apagar(DOWNLOADS, chave)?;
    leituras::ordem_dos_downloads();
    na_tela("on-downloads-updated", json!([]));
    let jogo = mudar(chave, |j| j["installerSizeInBytes"] = Value::Null);
    if jogo.is_object() {
        // O jogo estava na pasta apagada: a página volta a oferecer o download.
        leituras::conferir_instalado(chave, jogo);
    }
    Ok(Value::Null)
}

/// Um programa que acabou de fechar ainda pode segurar algum arquivo: insiste um pouco.
fn apagar_pasta(pasta: &Path) -> std::io::Result<()> {
    let mut r = Ok(());
    for _ in 0..5 {
        r = std::fs::remove_dir_all(pasta);
        if r.is_ok() || !pasta.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    r
}

// ---- editar ----

pub fn favorito(chave: &str, sim: bool) -> Result<Value, String> {
    por_campo(chave, "favorite", json!(sim))
}

pub fn por_campo(chave: &str, campo: &str, valor: Value) -> Result<Value, String> {
    mudar(chave, |j| j[campo] = valor);
    Ok(Value::Null)
}

pub fn opcoes_de_abertura(chave: &str, texto: &Value) -> Result<Value, String> {
    por_campo(chave, "launchOptions", if texto.as_str().is_some_and(|t| !t.trim().is_empty()) { texto.clone() } else { Value::Null })
}

pub fn tempo_de_jogo(chave: &str, segundos: &Value) -> Result<Value, String> {
    let ms = segundos.as_f64().filter(|s| *s >= 0.0).ok_or("tempo inválido")? * 1000.0;
    mudar(chave, |j| {
        j["playTimeInMilliseconds"] = json!(ms.round() as i64);
        j["hasManuallyUpdatedPlaytime"] = json!(true);
    });
    Ok(Value::Null)
}

/// Troca (ou tira) o programa do jogo.
pub fn programa(chave: &str, novo: &Value) -> Result<Value, String> {
    let novo = ou_nada(&json!(programa_certo(novo.as_str().unwrap_or(""))));
    let jogo = mudar(chave, |j| {
        j["executablePath"] = novo.clone();
        j["missingExecutablePath"] = Value::Null;
        if novo.is_null() {
            (j["installedSizeInBytes"], j["automaticCloudSync"]) = (Value::Null, json!(false));
        }
    });
    if !jogo.is_object() {
        return Ok(Value::Null);
    }
    if jogo["shop"] == "custom" {
        identificar::depois();
    }
    if let Some(programa) = novo.as_str().map(PathBuf::from) {
        let chave = chave.to_string();
        std::thread::spawn(move || {
            let Some(raiz) = pasta_do_jogo(&programa) else { return registrar(&format!("pasta do jogo não reconhecida: {}", programa.display())) };
            let tamanho = downloads::http::tamanho_da_pasta(&raiz);
            partidas::mudar_jogo(&chave, |j| {
                if j["executablePath"].as_str().map(Path::new) == Some(&programa) {
                    j["installedSizeInBytes"] = json!(tamanho);
                }
            });
        });
    }
    Ok(Value::Null)
}

pub fn escolher_proton(chave: &str, caminho: &Value) -> Result<Value, String> {
    let Some(caminho) = caminho.as_str().filter(|c| !c.is_empty()) else { return por_campo(chave, "protonPath", Value::Null) };
    let real = std::fs::canonicalize(caminho).map_or_else(|_| caminho.to_string(), |c| c.to_string_lossy().into_owned());
    if !proton::vale(&real) {
        return Err("Invalid proton path".into());
    }
    por_campo(chave, "protonPath", json!(real))
}

/// A "pasta do Windows" em que o jogo roda.
pub fn escolher_prefixo(chave: &str, pasta: &Value) -> Result<Value, String> {
    let Some(pasta) = pasta.as_str().filter(|c| !c.is_empty()) else { return por_campo(chave, "winePrefixPath", Value::Null) };
    let real = std::fs::canonicalize(pasta).map_err(|_| "Esta pasta não existe.")?;
    let certa = ["system.reg", "user.reg", "userdef.reg"].iter().all(|a| real.join(a).exists()) && ["dosdevices", "drive_c"].iter().all(|p| real.join(p).is_dir());
    if !certa {
        return Err("Esta pasta não é um prefixo do Wine. Escolha a que tem drive_c dentro.".into());
    }
    por_campo(chave, "winePrefixPath", json!(real.to_string_lossy()))
}

pub fn abrir_winetricks(m: &Motor, chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return Err("jogo desconhecido".into());
    }
    let mut c = std::process::Command::new("winetricks");
    c.env("WINEPREFIX", proton::prefixo_do_jogo(&m.pastas, t(&jogo, "winePrefixPath"), t(&jogo, "objectId")));
    let mut filho = sistema::abrir_programa(c, None)?;
    std::thread::spawn(move || filho.wait());
    Ok(json!(true))
}

// ---- nome e imagens ----

/// A imagem escolhida é copiada: a original pode ser apagada depois.
pub fn copiar_imagem(a: &Value) -> Result<Value, String> {
    let (de, tipo) = (a[0].as_str().unwrap_or(""), a[1].as_str().unwrap_or(""));
    if !["icon", "logo", "hero", "cover"].contains(&tipo) {
        return Err("Invalid asset type".into());
    }
    let pasta = motor().pastas.dados.join("Assets/custom-games");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let fim = Path::new(de).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let para = pasta.join(format!("{tipo}-{}{fim}", util::codigo_novo()));
    std::fs::copy(de, &para).map_err(|e| format!("A imagem não foi copiada: {e}"))?;
    Ok(json!(format!("local:{}", para.display())))
}

/// Nome e imagens de um jogo adicionado pelo programa.
pub fn editar_do_programa(p: &Value) -> Result<Value, String> {
    let chave = format!("{}:{}", t(p, "shop"), t(p, "objectId"));
    let antes = banco::pegar(banco::JOGOS, &chave);
    if !antes.is_object() {
        return Err("Game not found".into());
    }
    let campos = ["iconUrl", "logoImageUrl", "libraryHeroImageUrl"];
    let velhas = campos.iter().map(|c| (t(&antes, c), t(p, c))).filter(|(velha, nova)| velha != nova).map(|(v, _)| v.to_string()).collect();
    let jogo = mudar(&chave, |j| {
        j["title"] = p["title"].clone();
        for c in campos {
            j[c] = ou_nada(&p[c]);
        }
        for c in ["originalIconPath", "originalLogoPath", "originalHeroPath"] {
            if !ou_nada(&p[c]).is_null() || j[c].is_null() {
                j[c] = ou_nada(&p[c]);
            }
        }
    });
    if let Value::Object(mut ficha) = banco::pegar(FICHAS, &chave) {
        capas::sem_icone_na_capa(&mut ficha, &antes["iconUrl"]);
        ficha.insert("title".into(), p["title"].clone());
        ficha.insert("iconUrl".into(), ou_nada(&p["iconUrl"]));
        for c in ["libraryHeroImageUrl", "logoImageUrl"] {
            ficha.insert(c.into(), json!(t(p, c)));
        }
        banco::por(FICHAS, &chave, &Value::Object(ficha))?;
    }
    apagar_imagens(velhas);
    // Nome novo: procura de novo qual é o jogo na Steam.
    identificar::depois();
    Ok(jogo)
}

/// Nome e imagens de um jogo do catálogo.
pub fn editar_do_catalogo(p: &Value) -> Result<Value, String> {
    let chave = format!("{}:{}", t(p, "shop"), t(p, "objectId"));
    let antes = banco::pegar(banco::JOGOS, &chave);
    if !antes.is_object() {
        return Err("Game not found".into());
    }
    let imagens = ["customIconUrl", "customLogoImageUrl", "customHeroImageUrl", "customCoverImageUrl"];
    // O que não veio no pedido fica como estava.
    let velhas = imagens.iter().filter(|c| p.get(**c).is_some() && p[**c] != antes[**c]).map(|c| t(&antes, c).to_string()).collect();
    let jogo = mudar(&chave, |j| {
        j["title"] = p["title"].clone();
        for c in imagens.iter().chain(&["customOriginalIconPath", "customOriginalLogoPath", "customOriginalHeroPath", "customOriginalCoverPath"]) {
            if let Some(v) = p.get(*c) {
                j[*c] = v.clone();
            }
        }
    });
    let mut ficha = banco::pegar(FICHAS, &chave);
    if ficha.is_object() {
        ficha["title"] = p["title"].clone();
        banco::por(FICHAS, &chave, &ficha)?;
    }
    apagar_imagens(velhas);
    Ok(jogo)
}

// ---- conquistas ----

/// Zera as conquistas: apaga os arquivos dos emuladores e o que estava registrado. Os da própria Steam não são tocados.
pub fn zerar_conquistas(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return Ok(Value::Null);
    }
    for (_, arquivo) in conquistas::arquivos::achar(&jogo, false) {
        registrar(&format!("zerar conquistas: {}", arquivo.display()));
        std::fs::remove_file(&arquivo).map_err(|e| format!("{}: {e}", arquivo.display()))?;
    }
    conquistas::esquema::com_o_registro(chave, |r| {
        if !r.is_object() {
            return (false, ());
        }
        r["unlockedAchievements"] = json!([]);
        // Sem isto, a próxima união com o Google Drive traria de volta as conquistas apagadas agora.
        r["resetAt"] = json!(util::agora_ms());
        r.as_object_mut().unwrap().shift_remove("progress");
        (true, ())
    })?;
    conquistas::local::esquecer(chave);
    conquistas::registro::mudou_na_tela(chave);
    Ok(Value::Null)
}

// ---- coleções ----

const COLECOES: &str = "collections";

fn guardadas() -> Vec<Value> {
    banco::pegar("", COLECOES).as_array().cloned().unwrap_or_default()
}

fn nome_livre(nome: &str, menos: &str) -> Result<String, String> {
    let nome = nome.trim();
    if guardadas().iter().any(|c| t(c, "id") != menos && t(c, "name").trim().to_lowercase() == nome.to_lowercase()) {
        return Err("game/collection-name-already-in-use".into());
    }
    Ok(nome.into())
}

pub fn criar_colecao(nome: &str) -> Result<Value, String> {
    let nome = nome_livre(nome, "")?;
    let nova = json!({ "id": util::codigo_novo(), "name": nome, "createdAt": util::agora_iso() });
    let mut todas = guardadas();
    todas.push(nova.clone());
    banco::por("", COLECOES, &json!(todas))?;
    Ok(json!({ "id": nova["id"], "name": nome, "gamesCount": 0 }))
}

pub fn renomear_colecao(id: &str, nome: &str) -> Result<Value, String> {
    let nome = nome_livre(nome, id)?;
    let mut todas = guardadas();
    todas.iter_mut().filter(|c| t(c, "id") == id).for_each(|c| c["name"] = json!(nome));
    banco::por("", COLECOES, &json!(todas))?;
    Ok(Value::Null)
}

pub fn apagar_colecao(id: &str) -> Result<Value, String> {
    let ficam: Vec<Value> = guardadas().into_iter().filter(|c| t(c, "id") != id).collect();
    banco::por("", COLECOES, &json!(ficam))?;
    for (chave, jogo) in banco::todos(banco::JOGOS) {
        if jogo["collectionIds"].as_array().is_some_and(|l| l.iter().any(|c| c == id)) {
            mudar(&chave, |j| {
                if let Some(l) = j["collectionIds"].as_array_mut() {
                    l.retain(|c| c != id);
                }
            });
        }
    }
    Ok(Value::Null)
}

pub fn por_nas_colecoes(chave: &str, ids: &Value) -> Result<Value, String> {
    if !mudar(chave, |j| j["collectionIds"] = ids.clone()).is_object() {
        return Err("game/not-found-local".into());
    }
    Ok(Value::Null)
}

// ---- a pasta do jogo ----

const DENTRO_DO_JOGO: &[&str] = &["bin", "bin32", "bin64", "binaries", "win32", "win64", "x64", "x86", "game", "runtime", "engine"];
const PASTAS_DE_JOGO: &[&str] = &[
    "data", "assets", "content", "paks", "pak", "resources", "localization", "languages", "saves", "mods", "dlc", "music", "sound", "sounds", "audio", "videos", "movies", "cinematics",
    "textures", "shaders", "configs", "config", "settings", "plugins", "native", "managed", "mono", "dotnet", "engine", "launcher",
];
const DADOS_DE_JOGO: &[&str] = &["pak", "dat", "bundle", "assets", "forge", "arc", "pck", "vpk", "wad", "bsa", "ba2", "big", "cpk", "fsb", "bank"];
const NUNCA: &[&str] = &["program files", "program files (x86)", "users", "windows", "system32", "appdata", "programdata", "steamapps", "common", "desktop", "documents", "downloads"];

fn nome_de(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Uma pasta que não pode ser "a do jogo": a de downloads, a pessoal, a raiz de um disco.
fn nao_e_de_jogo(p: &Path) -> bool {
    let da_pessoa = motor_casa().is_some_and(|c| p == c || c.starts_with(p));
    da_pessoa || NUNCA.contains(&nome_de(p).as_str()) || p.parent().is_none_or(|acima| acima.parent().is_none())
}

fn motor_casa() -> Option<PathBuf> {
    if cfg!(test) { None } else { Some(motor().pastas.casa.clone()) }
}

fn pontos(pasta: &Path) -> (i32, bool) {
    let (mut soma, mut tem_programa) = (0, false);
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        let nome = e.file_name().to_string_lossy().to_lowercase();
        let Ok(tipo) = e.file_type() else { continue };
        if tipo.is_dir() {
            soma += 2 * PASTAS_DE_JOGO.contains(&nome.as_str()) as i32 + 3 * nome.ends_with("_data") as i32 + 2 * (nome == "binaries" || nome == "content") as i32;
        } else if tipo.is_file() {
            if nome.ends_with(".exe") {
                tem_programa = true;
                soma += 1;
            }
            soma += 2 * nome.rsplit_once('.').is_some_and(|(_, f)| DADOS_DE_JOGO.contains(&f)) as i32;
            soma += ["steam_api.dll", "steam_api64.dll", "version.txt", "readme.txt", "eula.txt", "unins000.exe", "uninstall.exe"].contains(&nome.as_str()) as i32;
        }
    }
    (soma, tem_programa)
}

/// A pasta inteira do jogo, a partir do programa dele (que pode estar em bin/, Binaries/Win64…).
pub fn pasta_do_jogo(programa: &Path) -> Option<PathBuf> {
    let do_programa = programa.parent()?;
    if nao_e_de_jogo(do_programa) {
        return None;
    }
    let mut candidatas: Vec<(PathBuf, i32, bool)> = Vec::new();
    for (nivel, pasta) in do_programa.ancestors().take(4).enumerate() {
        if nao_e_de_jogo(pasta) {
            break;
        }
        let (soma, tem) = pontos(pasta);
        candidatas.push((pasta.into(), soma, tem));
        if nivel == 0 && DENTRO_DO_JOGO.contains(&nome_de(pasta).as_str()) {
            continue;
        }
        if soma >= 3 && tem {
            break;
        }
    }
    let mut melhor = &candidatas[0];
    for c in &candidatas {
        if c.1 >= 3 && c.2 && (!melhor.2 || c.1 > melhor.1) || !melhor.2 && c.1 > melhor.1 {
            melhor = c;
        }
    }
    if melhor.1 >= 2 {
        return Some(melhor.0.clone());
    }
    let acima = do_programa.parent().filter(|a| DENTRO_DO_JOGO.contains(&nome_de(do_programa).as_str()) && !nao_e_de_jogo(a));
    Some(acima.unwrap_or(do_programa).to_path_buf())
}

// ---- mudar de pasta ----

static MUDANDO: Mutex<Option<HashMap<String, Arc<AtomicBool>>>> = Mutex::new(None);

struct Mudanca<'a> {
    chave: &'a str,
    parar: Arc<AtomicBool>,
    total: u64,
    feitos: u64,
    comeco: Instant,
    contou: Option<Instant>,
}

const CANCELADA: &str = "Transfer cancelled";

impl Mudanca<'_> {
    fn contar(&mut self) {
        if self.contou.is_some_and(|q| q.elapsed() < Duration::from_millis(100)) {
            return;
        }
        self.contou = Some(Instant::now());
        let velocidade = self.feitos as f64 / self.comeco.elapsed().as_secs_f64().max(0.001) / 1_048_576.0;
        let falta = if velocidade > 0.0 { self.total.saturating_sub(self.feitos) as f64 / (velocidade * 1_048_576.0) } else { 0.0 };
        let (loja, objeto) = self.chave.split_once(':').unwrap_or(("", ""));
        let parte = self.feitos as f64 / self.total.max(1) as f64;
        na_tela("on-game-transfer-progress", json!([loja, objeto, parte, { "speed": velocidade, "eta": falta.ceil(), "transferred": self.feitos, "total": self.total }]));
    }

    fn parou(&self) -> Result<(), String> {
        if self.parar.load(Ordering::SeqCst) { Err(CANCELADA.into()) } else { Ok(()) }
    }

    fn copiar(&mut self, de: &Path, para: &Path) -> Result<(), String> {
        let erro = |e: std::io::Error| if e.kind() == std::io::ErrorKind::StorageFull { "not_enough_space".to_string() } else { format!("{}: {e}", de.display()) };
        std::fs::create_dir_all(para).map_err(erro)?;
        for e in std::fs::read_dir(de).map_err(erro)? {
            self.parou()?;
            let e = e.map_err(erro)?;
            let (origem, destino, tipo) = (e.path(), para.join(e.file_name()), e.file_type().map_err(erro)?);
            if tipo.is_dir() {
                self.copiar(&origem, &destino)?;
            } else if tipo.is_symlink() {
                #[cfg(unix)]
                std::os::unix::fs::symlink(std::fs::read_link(&origem).map_err(erro)?, &destino).map_err(erro)?;
                // No Windows, refazer a ligação pede permissão de administrador: vai o que ela mostra.
                #[cfg(windows)]
                if std::fs::metadata(&origem).is_ok_and(|m| m.is_dir()) {
                    self.copiar(&origem, &destino)?;
                } else {
                    self.copiar_arquivo(&origem, &destino).map_err(|e| e.map_or_else(|| CANCELADA.into(), erro))?;
                }
            } else if tipo.is_file() {
                self.copiar_arquivo(&origem, &destino).map_err(|e| e.map_or_else(|| CANCELADA.into(), erro))?;
            }
        }
        if let Ok(m) = std::fs::metadata(de) {
            let _ = std::fs::set_permissions(para, m.permissions());
        }
        Ok(())
    }

    /// Err(None): cancelado.
    fn copiar_arquivo(&mut self, de: &Path, para: &Path) -> Result<(), Option<std::io::Error>> {
        let mut origem = std::fs::File::open(de)?;
        let info = origem.metadata()?;
        let mut destino = std::fs::File::create(para)?;
        let mut bloco = vec![0u8; 1024 * 1024];
        let mut copiados = 0u64;
        loop {
            if self.parar.load(Ordering::SeqCst) {
                return Err(None);
            }
            let n = origem.read(&mut bloco)?;
            if n == 0 {
                break;
            }
            destino.write_all(&bloco[..n])?;
            copiados += n as u64;
            self.feitos += n as u64;
            self.contar();
        }
        if copiados != info.len() {
            return Err(Some(std::io::Error::other("o arquivo mudou durante a cópia")));
        }
        destino.set_permissions(info.permissions())?;
        if let Ok(quando) = info.modified() {
            let _ = destino.set_modified(quando);
        }
        // O original só é apagado depois: a cópia precisa estar mesmo no disco.
        destino.sync_all()?;
        Ok(())
    }
}

pub fn cancelar_mudanca(chave: &str) {
    if let Some(parar) = MUDANDO.lock().unwrap().get_or_insert_default().get(chave) {
        parar.store(true, Ordering::SeqCst);
    }
}

pub fn mudando(chave: &str) -> bool {
    MUDANDO.lock().unwrap().get_or_insert_default().contains_key(chave)
}

/// Leva a pasta do jogo para outro disco ou pasta.
pub fn mudar_de_pasta(chave: &str, destino: &str) -> Value {
    let erro = |e: &str| json!({ "ok": false, "error": e });
    let parar = Arc::new(AtomicBool::new(false));
    if MUDANDO.lock().unwrap().get_or_insert_default().contains_key(chave) {
        return erro("Este jogo já está sendo transferido.");
    }
    MUDANDO.lock().unwrap().get_or_insert_default().insert(chave.into(), parar.clone());
    let r = fazer_mudanca(chave, destino, parar);
    MUDANDO.lock().unwrap().get_or_insert_default().remove(chave);
    match r {
        Ok(novo) => {
            let (loja, objeto) = chave.split_once(':').unwrap_or(("", ""));
            na_tela("on-game-transfer-complete", json!([loja, objeto, novo]));
            na_tela("on-library-batch-complete", json!([]));
            json!({ "ok": true, "newExePath": novo })
        }
        Err(e) => {
            registrar(&format!("transferência de {chave}: {e}"));
            erro(&e)
        }
    }
}

fn fazer_mudanca(chave: &str, destino: &str, parar: Arc<AtomicBool>) -> Result<String, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let programa = PathBuf::from(t(&jogo, "executablePath"));
    if !programa.is_absolute() || !programa.exists() {
        return Err("Game not found or has no executable path".into());
    }
    if partidas::aberto(chave) || partidas::rodando(&jogo) {
        return Err("Feche o jogo antes de transferir.".into());
    }
    let raiz = pasta_do_jogo(&programa).ok_or("Cannot determine game root folder")?;
    let destino = Path::new(destino.trim());
    if !destino.is_absolute() {
        return Err("Escolha a pasta de destino.".into());
    }
    std::fs::create_dir_all(destino).map_err(|e| format!("Não foi possível gravar nesta pasta: {e}"))?;
    let certo = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let alvo = destino.join(raiz.file_name().ok_or("Cannot determine game root folder")?);
    let alvo_certo = certo(destino).join(raiz.file_name().unwrap());
    if certo(&raiz) == alvo_certo {
        return Err("Game is already in this location".into());
    }
    if alvo_certo.starts_with(certo(&raiz)) {
        return Err("Destination is inside source folder".into());
    }
    if alvo.exists() {
        return Err("Destination folder already exists".into());
    }

    let mut m = Mudanca { chave, parar, total: 0, feitos: 0, comeco: Instant::now(), contou: None };
    m.contar();
    let total = downloads::http::tamanho_da_pasta(&raiz);
    // No mesmo disco não há o que copiar.
    if crate::so::renomear(&raiz, &alvo).is_err() {
        let livre = leituras::espaco_livre(&destino.to_string_lossy()).ok().and_then(|v| v["free"].as_u64()).unwrap_or(u64::MAX);
        if livre < total {
            return Err("not_enough_space".into());
        }
        (m.total, m.contou, m.comeco) = (total, None, Instant::now());
        if let Err(e) = m.copiar(&raiz, &alvo) {
            let _ = std::fs::remove_dir_all(&alvo);
            return Err(e);
        }
    }
    let novo_caminho = |antigo: &str| Path::new(antigo).strip_prefix(&raiz).ok().map(|resto| alvo.join(resto).to_string_lossy().into_owned());
    let novo = novo_caminho(&programa.to_string_lossy()).ok_or("Failed to update database")?;
    let gravado = mudar(chave, |j| {
        j["executablePath"] = json!(novo);
        if j["installedSizeInBytes"].is_null() {
            j["installedSizeInBytes"] = json!(total);
        }
    });
    if gravado["executablePath"] != novo.as_str() {
        return Err("Failed to update database".into());
    }
    // As outras versões do jogo que moravam na mesma pasta.
    let estado = format!("medusa.versions:{chave}");
    let mut versoes = banco::pegar("", &estado);
    if let Some(lista) = versoes["versions"].as_array_mut() {
        for v in lista {
            if let Some(n) = v["executablePath"].as_str().and_then(novo_caminho) {
                v["executablePath"] = json!(n);
            }
        }
        let _ = banco::por("", &estado, &versoes);
    }
    // O download só acompanha se era ele que estava ali: "remover instalador" nunca pode apontar para o jogo.
    let mut d = banco::pegar(DOWNLOADS, chave);
    if d.is_object() && !t(&d, "folderName").is_empty() && Path::new(t(&d, "downloadPath")).join(t(&d, "folderName")) == raiz {
        d["downloadPath"] = json!(destino.to_string_lossy());
        d["folderName"] = json!(raiz.file_name().unwrap().to_string_lossy());
        let _ = banco::por(DOWNLOADS, chave, &d);
    }
    if gravado["steamShortcutAppId"].as_u64().is_some_and(|n| n > 0) && leituras::tem_atalho_na_steam(chave) {
        // O atalho da Steam apontava para a pasta antiga.
        let _ = super::atalhos::por_na_steam(chave);
    }
    if raiz.exists() {
        if let Err(e) = apagar_pasta(&raiz) {
            registrar(&format!("a pasta antiga não foi apagada: {}: {e}", raiz.display()));
        }
    }
    Ok(novo)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn criar(p: PathBuf) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }

    #[test]
    fn acha_a_pasta_do_jogo() {
        let r = std::env::temp_dir().join(format!("medusa-raiz-{}/Jogos", std::process::id()));
        // Unreal
        criar(r.join("Meu Jogo/MeuJogo.exe"));
        criar(r.join("Meu Jogo/Engine/x"));
        criar(r.join("Meu Jogo/Projeto/Binaries/Win64/MeuJogo-Win64-Shipping.exe"));
        criar(r.join("Meu Jogo/Projeto/Content/Paks/a.pak"));
        assert_eq!(pasta_do_jogo(&r.join("Meu Jogo/Projeto/Binaries/Win64/MeuJogo-Win64-Shipping.exe")), Some(r.join("Meu Jogo")));
        assert_eq!(pasta_do_jogo(&r.join("Meu Jogo/MeuJogo.exe")), Some(r.join("Meu Jogo")));
        // Unity
        criar(r.join("Outro/Outro.exe"));
        criar(r.join("Outro/Outro_Data/x"));
        assert_eq!(pasta_do_jogo(&r.join("Outro/Outro.exe")), Some(r.join("Outro")));
        // Sem pista nenhuma: a de cima de bin/
        criar(r.join("Simples/bin/jogo"));
        assert_eq!(pasta_do_jogo(&r.join("Simples/bin/jogo")), Some(r.join("Simples")));
        // Solto na pasta de downloads: não se sabe
        criar(r.join("Downloads/jogo.exe"));
        assert_eq!(pasta_do_jogo(&r.join("Downloads/jogo.exe")), None);
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
    }

    #[test]
    fn colecoes() {
        let _vez = banco::testes::banco_de_teste("colecoes");
        banco::por(banco::JOGOS, "steam:1", &json!({ "shop": "steam", "objectId": "1", "isDeleted": false })).unwrap();
        let c = criar_colecao("  Terror ").unwrap();
        assert_eq!(c["name"], "Terror");
        assert!(criar_colecao("terror").is_err());
        let id = c["id"].as_str().unwrap();
        por_nas_colecoes("steam:1", &json!([id])).unwrap();
        renomear_colecao(id, "TERROR").unwrap();
        assert_eq!(leituras::colecoes()[0]["gamesCount"], 1);
        apagar_colecao(id).unwrap();
        assert_eq!(banco::pegar(banco::JOGOS, "steam:1")["collectionIds"], json!([]));
        assert_eq!(leituras::colecoes(), json!([]));
        assert!(por_nas_colecoes("steam:2", &json!([])).is_err());
    }
}
