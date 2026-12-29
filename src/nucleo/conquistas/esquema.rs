//! A lista de conquistas de cada jogo (nome, descrição, ícones, oculta e % dos jogadores). Vem da Steam, sem chave nem conta;
//! sem ela, do arquivo do emulador ao lado do jogo; sem internet, vale a guardada.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use super::instalacao::{self, ler_texto};
use crate::motor::{motor, registrar};
use crate::nucleo::{banco, leituras::CONQUISTAS, rede, util};

/// Formato do que é guardado: aumentar faz as listas antigas serem buscadas de novo.
const VERSAO: i64 = 2;
const VALIDADE: i64 = 7 * 24 * 3600 * 1000;
const IMAGENS: &str = "https://shared.fastly.steamstatic.com/community_assets/images/apps/";

pub fn idioma() -> &'static str {
    let guardado = banco::ler("language").ok().flatten().unwrap_or_else(|| "en".into());
    let lingua = |l: &str| {
        Some(match l {
            "pt-BR" => "brazilian",
            "pt" | "pt-PT" => "portuguese",
            "en" => "english",
            "es" => "spanish",
            "es-419" => "latam",
            "fr" => "french",
            "de" => "german",
            "it" => "italian",
            "ru" => "russian",
            "pl" => "polish",
            "tr" => "turkish",
            "uk" => "ukrainian",
            "ja" => "japanese",
            "ko" => "koreana",
            "zh" | "zh-CN" => "schinese",
            "zh-TW" => "tchinese",
            "nl" => "dutch",
            "cs" => "czech",
            "hu" => "hungarian",
            "ro" => "romanian",
            "sv" => "swedish",
            "da" => "danish",
            "fi" => "finnish",
            "nb" => "norwegian",
            "ar" => "arabic",
            "th" => "thai",
            "vi" => "vietnamese",
            "id" => "indonesian",
            "el" => "greek",
            "bg" => "bulgarian",
            _ => return None,
        })
    };
    lingua(&guardado).or_else(|| lingua(guardado.split('-').next().unwrap_or(""))).unwrap_or("english")
}

/// "ACH_CHAPTER62_CLEAR" vira "Chapter 62 Clear", enquanto não há a lista.
pub fn nome_bonito(nome: &str) -> String {
    static COMECO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:ach(?:ievement)?|trophy|new_achievement)[_\-\s]*").unwrap());
    static TROCAS: LazyLock<[(Regex, &str); 3]> =
        LazyLock::new(|| [(r"[_\-.]+", " "), ("([a-z])([A-Z])", "$1 $2"), (r"([A-Za-z])(\d)", "$1 $2")].map(|(de, para)| (Regex::new(de).unwrap(), para)));
    let mut t = COMECO.replace(nome, "").into_owned();
    for (de, para) in TROCAS.iter() {
        t = de.replace_all(&t, *para).into_owned();
    }
    let t: Vec<String> = t.trim().to_lowercase().split(' ').map(|p| p.chars().next().map_or(String::new(), |c| c.to_uppercase().chain(p.chars().skip(1)).collect())).collect();
    Some(t.join(" ")).filter(|t| !t.is_empty()).unwrap_or_else(|| nome.into())
}

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

/// Ok(nada): a Steam respondeu que o jogo não tem conquistas.
pub fn buscar(appid: &str, idioma: &str) -> Result<Option<Vec<Value>>, String> {
    let pedir = |lingua: &str| -> Result<Vec<Value>, String> {
        let r = rede::json(&format!("https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid={appid}&language={lingua}"), 15)?;
        Ok(r["response"]["achievements"].as_array().cloned().unwrap_or_default())
    };
    let lista = pedir(idioma)?;
    if lista.is_empty() {
        return Ok(None);
    }
    // Textos que faltam no idioma escolhido ficam em inglês.
    let falta = idioma != "english" && lista.iter().any(|i| t(i, "localized_name").is_empty());
    let ingles: HashMap<String, Value> = if falta { pedir("english").unwrap_or_default().into_iter().map(|i| (t(&i, "internal_name").to_string(), i)).collect() } else { HashMap::new() };
    let achadas = lista.iter().map(|i| {
        let nome = t(i, "internal_name");
        let outra = ingles.get(nome).unwrap_or(&Value::Null);
        let texto = |c: &str| [t(i, c), t(outra, c)].into_iter().find(|x| !x.is_empty()).map(String::from);
        let imagem = |c: &str| Some(t(i, c)).filter(|x| !x.is_empty()).map(|x| format!("{IMAGENS}{appid}/{x}"));
        let icone = imagem("icon").unwrap_or_default();
        let mut a = json!({
            "name": nome,
            "displayName": texto("localized_name").unwrap_or_else(|| nome_bonito(nome)),
            "icon": icone,
            "icongray": imagem("icon_gray").unwrap_or(icone),
            "hidden": i["hidden"] == true,
        });
        if let Some(d) = texto("localized_desc") {
            a["description"] = json!(d);
        }
        if let Some(p) = t(i, "player_percent_unlocked").parse::<f64>().ok().or_else(|| i["player_percent_unlocked"].as_f64()) {
            a["percent"] = json!(p);
        }
        a
    });
    Ok(Some(achadas.collect()))
}

/// steam_settings/achievements.json, do Goldberg/GSE, ao lado do jogo.
fn do_emulador(pastas: &[PathBuf], idioma: &str) -> Option<Vec<Value>> {
    for ajustes in pastas.iter().map(|p| p.join("steam_settings")) {
        let lista: Vec<Value> = ler_texto(&ajustes.join("achievements.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let texto = |v: &Value| v.as_str().or_else(|| [&v[idioma], &v["english"]].into_iter().find_map(Value::as_str)).or_else(|| v.as_object()?.values().next()?.as_str()).unwrap_or("").to_string();
        let imagem = |v: &Value| match v.as_str().unwrap_or("") {
            "" => String::new(),
            v if v.starts_with("http") => v.into(),
            v => Some(ajustes.join(v.replace('\\', "/"))).filter(|a| a.is_file()).map_or(String::new(), |a| format!("local:{}", a.display())),
        };
        let achadas: Vec<Value> = lista
            .iter()
            .filter(|i| !t(i, "name").is_empty())
            .map(|i| {
                let (icone, cinza) = (imagem(&i["icon"]), imagem(if i["icon_gray"].is_null() { &i["icongray"] } else { &i["icon_gray"] }));
                let nome = Some(texto(&i["displayName"])).filter(|n| !n.is_empty()).unwrap_or_else(|| nome_bonito(t(i, "name")));
                let mut a = json!({ "name": i["name"], "displayName": nome, "icon": icone, "icongray": if cinza.is_empty() { icone } else { cinza }, "hidden": i["hidden"] == 1 || i["hidden"] == "1" || i["hidden"] == true });
                if let Some(d) = Some(texto(&i["description"])).filter(|d| !d.is_empty()) {
                    a["description"] = json!(d);
                }
                a
            })
            .collect();
        if !achadas.is_empty() {
            return Some(achadas);
        }
    }
    None
}

// ---- guardar ----

type Trava = Arc<Mutex<()>>;
static TRAVAS: Mutex<Option<HashMap<String, Trava>>> = Mutex::new(None);

fn trava(chave: &str) -> Trava {
    TRAVAS.lock().unwrap().get_or_insert_default().entry(chave.into()).or_default().clone()
}

/// Muda o registro de conquistas de um jogo, um por vez. `mudar` devolve se é para gravar.
pub fn com_o_registro<T>(chave: &str, mudar: impl FnOnce(&mut Value) -> (bool, T)) -> Result<T, String> {
    let trava = trava(&format!("gravar {chave}"));
    let _vez = trava.lock().unwrap_or_else(|e| e.into_inner());
    let mut registro = banco::pegar(CONQUISTAS, chave);
    let (gravar, saida) = mudar(&mut registro);
    if gravar {
        banco::por(CONQUISTAS, chave, &registro)?;
    }
    Ok(saida)
}

struct Falha {
    ate: Instant,
    /// O que se sabia do jogo: com outro número ou programa, tenta na hora.
    fatos: String,
}
static FALHAS: Mutex<Option<HashMap<String, Falha>>> = Mutex::new(None);

fn numero_na_steam(jogo: &Value, chave: &str) -> Option<String> {
    if jogo.is_object() {
        return instalacao::ver(jogo).appids.first().map(|(id, _)| id.clone());
    }
    chave.strip_prefix("steam:").map(String::from)
}

/// A lista do jogo. Só vai à internet se a guardada tiver mais de uma semana, ou se `agora`.
pub fn pegar(chave: &str, agora: bool) -> Vec<Value> {
    let buscando = trava(&format!("buscar {chave}"));
    let _vez = buscando.lock().unwrap_or_else(|e| e.into_inner());
    let guardado = banco::pegar(CONQUISTAS, chave);
    let lista = |v: &Value| v["achievements"].as_array().cloned().unwrap_or_default();
    let (jogo, idioma) = (banco::pegar(banco::JOGOS, chave), idioma());
    let appid = numero_na_steam(&jogo, chave);
    // Lista de outro número (o jogo foi identificado de novo): não vale.
    let mesmo = appid.is_none() || guardado["schemaAppId"].is_null() || guardado["schemaAppId"].as_str() == appid.as_deref();
    let vale = guardado["schemaVersion"] == VERSAO && guardado["language"] == idioma && !lista(&guardado).is_empty() && mesmo;
    if vale && !agora && util::agora_ms() - guardado["updatedAt"].as_i64().unwrap_or(0) < VALIDADE {
        return lista(&guardado);
    }
    let fatos = format!("{}|{}", appid.as_deref().unwrap_or(""), t(&jogo, "executablePath"));
    if !agora && FALHAS.lock().unwrap().get_or_insert_default().get(chave).is_some_and(|f| f.fatos == fatos && Instant::now() < f.ate) {
        return if mesmo { lista(&guardado) } else { Vec::new() };
    }
    let mut espera = 30 * 60;
    let mut nova = None;
    if let Some(id) = &appid {
        match buscar(id, idioma) {
            Ok(achadas) => {
                nenhuma(chave, achadas.is_none());
                nova = achadas.map(|l| ("steam", l));
            }
            Err(e) => {
                // A Steam não respondeu: logo pode responder.
                espera = 60;
                registrar(&format!("lista de conquistas {id}: {e}"));
            }
        }
    }
    if nova.is_none() && jogo.is_object() {
        nova = do_emulador(&instalacao::ver(&jogo).pastas, idioma).map(|l| ("emulator", l));
    }
    let Some((origem, mut nova)) = nova else {
        FALHAS.lock().unwrap().get_or_insert_default().insert(chave.into(), Falha { ate: Instant::now() + Duration::from_secs(espera), fatos });
        // Uma lista antiga, em outro idioma, ainda é melhor que nada.
        return lista(&guardado);
    };
    FALHAS.lock().unwrap().get_or_insert_default().remove(chave);
    // Ícones já baixados continuam valendo se a imagem é a mesma.
    let antes: HashMap<String, Value> = lista(&guardado).into_iter().map(|i| (t(&i, "name").to_string(), i)).collect();
    let nome_do_arquivo = |u: &str| u.rsplit('/').next().unwrap_or("").to_string();
    for item in &mut nova {
        let Some(velho) = antes.get(t(item, "name")) else { continue };
        if t(velho, "icon").starts_with("local:") && nome_do_arquivo(t(velho, "icon")) == nome_do_arquivo(t(item, "icon")) {
            (item["icon"], item["icongray"]) = (velho["icon"].clone(), velho["icongray"].clone());
        }
    }
    let gravado = com_o_registro(chave, |r| {
        let mut novo = json!({
            "achievements": nova,
            "unlockedAchievements": r["unlockedAchievements"].as_array().cloned().unwrap_or_default(),
            "updatedAt": util::agora_ms(),
            "language": idioma,
            "schemaSource": origem,
            "schemaVersion": VERSAO,
            "schemaAppId": appid,
        });
        for campo in ["resetAt", "progress"] {
            if !r[campo].is_null() {
                novo[campo] = r[campo].clone();
            }
        }
        *r = novo;
        (true, ())
    });
    if let Err(e) = gravado {
        registrar(&format!("lista de conquistas não gravada: {e}"));
    }
    if let ("steam", Some(id)) = (origem, appid) {
        let (chave, lista) = (chave.to_string(), nova.clone());
        std::thread::spawn(move || guardar_icones(&chave, &id, &lista));
    }
    nova
}

static SEM_NENHUMA: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn nenhuma(chave: &str, sim: bool) {
    let mut lista = SEM_NENHUMA.lock().unwrap();
    lista.retain(|c| c != chave);
    if sim {
        lista.push(chave.into());
    }
}

/// A Steam respondeu que o jogo não tem nenhuma.
pub fn nao_tem(chave: &str) -> bool {
    SEM_NENHUMA.lock().unwrap().iter().any(|c| c == chave)
}

/// Baixa os ícones para a lista e os avisos funcionarem sem internet.
fn guardar_icones(chave: &str, appid: &str, lista: &[Value]) {
    let pasta = motor().pastas.dados.join("Assets/achievement-icons").join(appid);
    if std::fs::create_dir_all(&pasta).is_err() {
        return;
    }
    let fila = Mutex::new(lista.iter());
    let prontos = Mutex::new(HashMap::new());
    let local = |url: &str| -> Option<String> {
        if !url.starts_with("https://") {
            return Some(url.into());
        }
        let nome = Path::new(url.split(['?', '#']).next()?).file_name()?.to_string_lossy().into_owned();
        let arquivo = pasta.join(nome);
        if !arquivo.exists() {
            util::gravar_arquivo(&arquivo, &rede::bytes(url, 20, 4 * 1024 * 1024).ok()?).ok()?;
        }
        Some(format!("local:{}", arquivo.display()))
    };
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some(item) = fila.lock().unwrap().next() else { return };
                if let (Some(a), Some(b)) = (local(t(item, "icon")), local(t(item, "icongray"))) {
                    prontos.lock().unwrap().insert(t(item, "name").to_string(), (a, b));
                }
            });
        }
    });
    let prontos = prontos.into_inner().unwrap();
    let _ = com_o_registro(chave, |r| {
        if r["schemaAppId"] != *appid || prontos.is_empty() {
            return (false, ());
        }
        for item in r["achievements"].as_array_mut().into_iter().flatten() {
            if let Some((a, b)) = prontos.get(t(item, "name")) {
                (item["icon"], item["icongray"]) = (json!(a), json!(b));
            }
        }
        (true, ())
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_bonitos() {
        assert_eq!(nome_bonito("ACH_CHAPTER62_CLEAR"), "Chapter 62 Clear");
        assert_eq!(nome_bonito("DefeatBoss"), "Defeat Boss");
        assert_eq!(nome_bonito("ACH_"), "ACH_");
    }

    #[test]
    fn lista_do_emulador() {
        let raiz = std::env::temp_dir().join(format!("medusa-esquema-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("steam_settings")).unwrap();
        std::fs::write(raiz.join("steam_settings/achievements.json"), r#"[{"name":"A","displayName":{"english":"One","brazilian":"Um"},"hidden":"1","description":""},{"x":1}]"#).unwrap();
        let l = do_emulador(&[raiz.clone()], "brazilian").unwrap();
        assert_eq!(l, [json!({ "name": "A", "displayName": "Um", "icon": "", "icongray": "", "hidden": true })]);
        let _ = std::fs::remove_dir_all(raiz);
    }
}
