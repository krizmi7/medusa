//! Capas dos jogos da biblioteca: guardadas uma vez no disco, para aparecerem na hora e sem internet.
//! O banco continua com o endereço original; a troca pela cópia acontece na leitura.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use regex::Regex;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{json, Map, Value};

use crate::motor::{motor, registrar};

const CAMPOS: [&str; 5] = ["coverImageUrl", "libraryImageUrl", "libraryHeroImageUrl", "logoImageUrl", "iconUrl"];
const MAIOR: u64 = 15 * 1024 * 1024;
const AO_MESMO_TEMPO: usize = 3;
const TENTAR_DE_NOVO: Duration = Duration::from_secs(30 * 60);

static VERTICAL: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)library_600x900|library_capsule").unwrap());
static LARGA: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)capsule_|header|library_hero|page_bg").unwrap());
static ICONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)/community_assets/images/apps/|\.ico(?:[?#]|$)").unwrap());
static PEQUENA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)library_600x900\.jpg").unwrap());

fn da_rede(url: &str) -> bool {
    url.get(..8).is_some_and(|c| c.eq_ignore_ascii_case("https://"))
}

fn codigo(url: &str) -> String {
    sha1_smol::Sha1::from(url).digest().to_string()[..20].to_string()
}

fn pasta() -> PathBuf {
    motor().pastas.dados.join("Assets/art-cache")
}

// ---- o que já está no disco ----

struct Indice {
    mudou: Option<SystemTime>,
    arquivos: HashMap<String, String>,
}

static INDICE: LazyLock<Mutex<Indice>> = LazyLock::new(|| Mutex::new(Indice { mudou: None, arquivos: HashMap::new() }));

/// A cópia desta imagem, se houver.
pub fn copia(url: &str) -> Option<String> {
    let mut indice = INDICE.lock().unwrap();
    let pasta = pasta();
    let mudou = std::fs::metadata(&pasta).and_then(|m| m.modified()).ok();
    if mudou.is_none() || mudou != indice.mudou {
        indice.mudou = mudou;
        indice.arquivos = std::fs::read_dir(&pasta)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let nome = e.file_name().into_string().ok()?;
                let sem = nome.rsplit_once('.').filter(|(_, fim)| *fim != "part")?.0;
                Some((sem.to_string(), format!("local:{}", e.path().to_string_lossy())))
            })
            .collect();
    }
    indice.arquivos.get(&codigo(url)).cloned()
}

// ---- baixar as que faltam ----

#[derive(Default)]
struct Fila {
    esperando: VecDeque<String>,
    pedidas: HashSet<String>,
    falhas: HashMap<String, Instant>,
    trabalhando: usize,
}

static FILA: LazyLock<Mutex<Fila>> = LazyLock::new(Default::default);

fn baixar(url: &str) -> Result<(), String> {
    let texto = |e: &dyn std::fmt::Display| e.to_string();
    let resposta = crate::nucleo::rede::agente().get(url).config().timeout_global(Some(Duration::from_secs(30))).build().call().map_err(|e| texto(&e))?;
    let tipo = resposta.headers().get("content-type").and_then(|t| t.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_lowercase();
    let fim = match tipo.as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/avif" => "avif",
        _ => return Err(format!("tipo de arquivo inesperado: {tipo}")),
    };
    let mut bytes = Vec::new();
    resposta.into_body().into_reader().take(MAIOR + 1).read_to_end(&mut bytes).map_err(|e| texto(&e))?;
    if bytes.is_empty() || bytes.len() as u64 > MAIOR {
        return Err("imagem vazia ou grande demais".into());
    }
    let pasta = pasta();
    std::fs::create_dir_all(&pasta).map_err(|e| texto(&e))?;
    let arquivo = pasta.join(format!("{}.{fim}", codigo(url)));
    let parcial = pasta.join(format!("{}.{fim}.r{}.part", codigo(url), std::process::id()));
    std::fs::write(&parcial, bytes).and_then(|_| crate::so::renomear(&parcial, &arquivo)).map_err(|e| texto(&e))
}

/// Põe a imagem na fila para ser guardada, sem esperar.
pub fn guardar(url: &str) {
    if !da_rede(url) {
        return;
    }
    let mut fila = FILA.lock().unwrap();
    if fila.pedidas.contains(url) || fila.falhas.get(url).is_some_and(|q| q.elapsed() < TENTAR_DE_NOVO) {
        return;
    }
    fila.pedidas.insert(url.to_string());
    fila.esperando.push_back(url.to_string());
    if fila.trabalhando >= AO_MESMO_TEMPO {
        return;
    }
    fila.trabalhando += 1;
    drop(fila);
    std::thread::spawn(|| loop {
        let url = {
            let mut fila = FILA.lock().unwrap();
            match fila.esperando.pop_front() {
                Some(url) => url,
                None => {
                    fila.trabalhando -= 1;
                    return;
                }
            }
        };
        let resultado = baixar(&url);
        let mut fila = FILA.lock().unwrap();
        fila.pedidas.remove(&url);
        match resultado {
            Ok(()) => {
                fila.falhas.remove(&url);
            }
            Err(erro) => {
                registrar(&format!("capa não baixada {url}: {erro}"));
                fila.falhas.insert(url, Instant::now());
            }
        }
    });
}

// ---- regras ----

fn vertical(v: &Value) -> bool {
    v.as_str().is_some_and(|u| VERTICAL.is_match(u))
}

/// Baixa as capas que faltam na biblioteca e apaga as de jogos que saíram dela. As de hoje ficam: podem ter acabado de chegar.
pub fn cuidar() {
    let mut usadas = HashSet::new();
    for (chave, jogo) in super::banco::todos(super::banco::JOGOS).iter().filter(|(_, j)| j["isDeleted"] != true) {
        let ficha = super::banco::pegar("gameShopAssets", chave);
        for url in CAMPOS.iter().flat_map(|c| [&jogo[*c], &ficha[*c]]).filter_map(Value::as_str).filter(|u| da_rede(u)) {
            usadas.insert(codigo(url));
            if copia(url).is_none() {
                guardar(url);
            }
        }
    }
    for e in std::fs::read_dir(pasta()).into_iter().flatten().flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let velho = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(24 * 3600));
        if velho && !usadas.contains(nome.split('.').next().unwrap_or("")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Versões antigas gravavam a capa em pé no lugar da deitada.
pub fn arrumar_lados(jogo: &mut Map<String, Value>) {
    let (Some(deitada), em_pe) = (jogo.get("libraryImageUrl"), jogo.get("coverImageUrl").cloned().unwrap_or(Value::Null)) else { return };
    if vertical(deitada) && !vertical(&em_pe) {
        let deitada = deitada.clone();
        jogo.insert("libraryImageUrl".into(), em_pe);
        jogo.insert("coverImageUrl".into(), deitada);
    }
}

/// Troca os endereços pelas cópias do disco e manda guardar as que faltam.
pub fn com_copias(jogo: &mut Map<String, Value>) {
    arrumar_lados(jogo);
    for campo in CAMPOS {
        let Some(Value::String(url)) = jogo.get(campo) else { continue };
        if !da_rede(url) {
            continue;
        }
        match copia(url) {
            Some(local) => {
                jogo.insert(campo.into(), Value::String(local));
            }
            None => guardar(url),
        }
    }
}

/// Ícone não é capa: ampliado, fica borrado no lugar da capa de verdade.
pub fn sem_icone_na_capa(ficha: &mut Map<String, Value>, icone_do_jogo: &Value) {
    let icones = [ficha.get("iconUrl").cloned().unwrap_or(Value::Null), icone_do_jogo.clone()];
    let e_icone = |v: Option<&Value>| {
        let url = v.and_then(Value::as_str).unwrap_or("");
        !url.is_empty() && (url.starts_with("data:") || ICONE.is_match(url) || icones.iter().any(|i| i.as_str() == Some(url)))
    };
    let (capa, deitada) = (e_icone(ficha.get("coverImageUrl")), e_icone(ficha.get("libraryImageUrl")));
    if capa {
        ficha.insert("coverImageUrl".into(), Value::Null);
    }
    if deitada {
        ficha.insert("libraryImageUrl".into(), json!(""));
    }
}

/// A capa da Steam de 300x450 dá lugar à de 600x900 quando ela já está no disco.
pub fn mais_nitida(url: &Value) -> Value {
    let Some(texto) = url.as_str().filter(|u| PEQUENA.is_match(u)) else { return url.clone() };
    let nitida = PEQUENA.replace(texto, "library_600x900_2x.jpg").into_owned();
    if !da_rede(&nitida) || copia(&nitida).is_some() {
        return Value::String(nitida);
    }
    guardar(&nitida);
    url.clone()
}

// ---- ícones da loja ----

struct Icones {
    mudou: Option<SystemTime>,
    pedidos: HashSet<String>,
    icones: HashMap<String, String>,
}

static ICONES: LazyLock<Mutex<Icones>> = LazyLock::new(|| Mutex::new(Icones { mudou: None, pedidos: HashSet::new(), icones: HashMap::new() }));

struct SoEstes<'a>(&'a HashSet<String>);

impl<'de> Visitor<'de> for SoEstes<'_> {
    type Value = HashMap<String, String>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("as fichas da loja")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut mapa: A) -> Result<Self::Value, A::Error> {
        let mut achados = HashMap::new();
        while let Some(chave) = mapa.next_key::<String>()? {
            if !self.0.contains(&chave) {
                mapa.next_value::<IgnoredAny>()?;
                continue;
            }
            let ficha = mapa.next_value::<Value>()?;
            if let (Some(2), Some(icone)) = (ficha["v"].as_i64(), ficha["icon"].as_str()) {
                achados.insert(chave, icone.to_string());
            }
        }
        Ok(achados)
    }
}

/// Os ícones quadrados da Steam destes jogos. O arquivo da loja tem dezenas de MB: só é lido de novo se
/// mudou ou se entrou outro jogo, e nada além destes ícones fica na memória.
pub fn icones(appids: HashSet<String>) -> HashMap<String, String> {
    let caminho = motor().pastas.dados.join("libre/steam-assets.json");
    let mudou = std::fs::metadata(&caminho).and_then(|m| m.modified()).ok();
    let mut guardados = ICONES.lock().unwrap();
    if mudou.is_some() && (mudou != guardados.mudou || !appids.is_subset(&guardados.pedidos)) {
        if let Some(lidos) = ler_icones(&caminho, &appids) {
            *guardados = Icones { mudou, pedidos: appids, icones: lidos };
        }
    }
    guardados.icones.clone()
}

fn ler_icones(caminho: &Path, appids: &HashSet<String>) -> Option<HashMap<String, String>> {
    let arquivo = std::fs::File::open(caminho).ok()?;
    serde_json::Deserializer::from_reader(std::io::BufReader::with_capacity(256 * 1024, arquivo)).deserialize_map(SoEstes(appids)).ok()
}

/// Miniatura do jogo: a que a pessoa escolheu, a da Steam ou a guardada, desde que seja quadrada.
pub fn icone_do_jogo(jogo: &Value, da_ficha: &Value, da_steam: &HashMap<String, String>) -> Value {
    if jogo["shop"] == "custom" && jogo["iconUrl"].as_str().is_some_and(|i| i.starts_with("local:")) {
        return jogo["iconUrl"].clone();
    }
    if let Some(icone) = appid(jogo).and_then(|id| da_steam.get(id)) {
        return Value::String(icone.clone());
    }
    [da_ficha, &jogo["iconUrl"]].into_iter().find(|i| i.as_str().is_some_and(|u| !u.is_empty() && !LARGA.is_match(u))).cloned().unwrap_or(Value::Null)
}

/// O número do jogo na Steam.
pub fn appid(jogo: &Value) -> Option<&str> {
    let id = if jogo["shop"] == "steam" { &jogo["objectId"] } else { &jogo["libreSteamAppId"] };
    id.as_str().filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn regras_das_capas() {
        let mut j = json!({ "libraryImageUrl": "https://a/library_600x900.jpg", "coverImageUrl": "https://a/header.jpg" });
        arrumar_lados(j.as_object_mut().unwrap());
        assert_eq!(j, json!({ "libraryImageUrl": "https://a/header.jpg", "coverImageUrl": "https://a/library_600x900.jpg" }));
        let mut j = json!({ "iconUrl": "x.png", "coverImageUrl": "x.png", "libraryImageUrl": "https://a/header.jpg" });
        sem_icone_na_capa(j.as_object_mut().unwrap(), &Value::Null);
        assert_eq!(j["coverImageUrl"], Value::Null);
        assert_eq!(j["libraryImageUrl"], "https://a/header.jpg");
        let jogo = json!({ "shop": "steam", "objectId": "10", "iconUrl": "https://a/header.jpg" });
        assert_eq!(icone_do_jogo(&jogo, &json!("https://a/icone.jpg"), &HashMap::new()), "https://a/icone.jpg");
        assert_eq!(icone_do_jogo(&jogo, &Value::Null, &HashMap::new()), Value::Null);
        assert_eq!(icone_do_jogo(&jogo, &Value::Null, &HashMap::from([("10".into(), "s".into())])), "s");
    }

    #[test]
    fn icones_da_loja() {
        let arquivo = std::env::temp_dir().join(format!("medusa-loja-{}.json", std::process::id()));
        std::fs::write(&arquivo, r#"{"10":{"icon":"a","v":2},"20":{"icon":"b","v":1},"30":{"icon":"c","v":2},"n5:x":{"appid":1}}"#).unwrap();
        let achados = ler_icones(&arquivo, &["10", "20"].map(String::from).into()).unwrap();
        assert_eq!(achados, HashMap::from([("10".into(), "a".into())]));
        let _ = std::fs::remove_file(arquivo);
    }
}
