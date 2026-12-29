//! A página de um jogo: descrição, imagens, requisitos e a nota de quem jogou. O que já foi visto fica guardado, aparece na
//! hora e funciona sem internet.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use medusa_motor::loja::so_digitos;
use serde_json::{json, Value};

use super::{catalogo, fora};
use crate::motor::registrar;
use crate::nucleo::conquistas::{esquema::idioma, instalacao};
use crate::nucleo::{banco, capas, rede, util};

const GUARDADAS: &str = "gameShopCache";
const CAPAS: &str = "gameShopAssets";

/// Nada dentro: a loja respondeu que não tem este jogo. Erro: ela não respondeu, ou pediu para esperar.
fn da_loja(id: &str, idioma: &str) -> Result<Option<Value>, String> {
    if !so_digitos(id) {
        return Ok(None);
    }
    let url = format!("https://store.steampowered.com/api/appdetails?appids={id}&l={}&cc=us", rede::no_endereco(idioma));
    let mut r = rede::json(&url, 25)?;
    if r[id]["success"] != true {
        return if r[id].is_object() { Ok(None) } else { Err("resposta vazia".into()) };
    }
    let mut d = r[id]["data"].take();
    d["objectId"] = json!(id);
    Ok(Some(d))
}

fn sem_marcas(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// Pacotes da Steam e jogos que não estão nela: junta o texto do pacote (ou da Wikipédia) com as imagens dos jogos incluídos.
fn alternativa(id: &str, idioma: &str) -> Option<Value> {
    let do_catalogo = catalogo::pegar(false).titulo(id).unwrap_or_default();
    if do_catalogo.is_empty() && !so_digitos(id) {
        return None;
    }
    let info = fora::detalhes(id, &do_catalogo, idioma)?;
    let apps = info["apps"].as_array().cloned().unwrap_or_default();
    let incluidos: Vec<Option<Value>> = std::thread::scope(|s| {
        let pedidos: Vec<_> = apps.iter().take(3).map(|a| s.spawn(move || da_loja(a["id"].as_str().unwrap_or(""), idioma).ok().flatten())).collect();
        pedidos.into_iter().map(|p| p.join().ok().flatten()).collect()
    });
    let achados: Vec<&Value> = incluidos.iter().flatten().collect();
    let primeiro = achados.first().copied().unwrap_or(&Value::Null);
    let paragrafos: Vec<&str> = info["description"].as_str().unwrap_or("").lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let nomes: Vec<&str> = apps.iter().enumerate().filter_map(|(i, a)| a["name"].as_str().or_else(|| achados.get(i)?["name"].as_str())).filter(|n| !n.is_empty()).collect();
    let mut html: String = paragrafos.iter().map(|l| format!("<p>{}</p>", sem_marcas(l))).collect();
    if !nomes.is_empty() {
        html += &format!("<h2>Inclui</h2><ul>{}</ul>", nomes.iter().map(|n| format!("<li>{}</li>", sem_marcas(n))).collect::<String>());
    }
    if info["source"] == "wikipedia" {
        html += "<p><small>Texto: Wikipédia (CC BY-SA 4.0).</small></p>";
    }
    let lancamento = info["releaseDate"].as_str().map(String::from).or_else(|| info["release"].as_i64().filter(|r| *r != 0).map(crate::dados::dia)).unwrap_or_default();
    let ou_dele = |campo: &str| if info[campo].as_array().is_some_and(|l| !l.is_empty()) { info[campo].clone() } else { lista(&primeiro[campo]) };
    let vazios = json!({ "minimum": "", "recommended": "" });
    let varios = |campo: &'static str, quantos: usize| achados.iter().flat_map(move |d| d[campo].as_array().into_iter().flatten().take(quantos).cloned());
    let fotos: Vec<Value> = varios("screenshots", 4)
        .enumerate()
        .map(|(n, mut f)| {
            f["id"] = json!(n);
            f
        })
        .collect();
    let mut avisos: Vec<Value> = Vec::new();
    achados.iter().flat_map(|d| d["content_descriptors"]["ids"].as_array().into_iter().flatten()).for_each(|a| if !avisos.contains(a) { avisos.push(a.clone()) });
    Some(json!({
        "objectId": id,
        "name": if info["name"].is_null() { json!(do_catalogo) } else { info["name"].clone() },
        "steam_appid": id.parse::<u64>().unwrap_or(0),
        "detailed_description": html, "about_the_game": html,
        "short_description": paragrafos.first().map_or(String::new(), |p| p.chars().take(300).collect()),
        "developers": ou_dele("developers"), "publishers": ou_dele("publishers"), "genres": lista(&primeiro["genres"]),
        "movies": varios("movies", 1).collect::<Vec<_>>(),
        "supported_languages": primeiro["supported_languages"].as_str().unwrap_or(""),
        "screenshots": fotos,
        "pc_requirements": if primeiro["pc_requirements"].is_object() { primeiro["pc_requirements"].clone() } else { vazios.clone() },
        "mac_requirements": vazios, "linux_requirements": vazios,
        "release_date": { "coming_soon": false, "date": lancamento },
        "content_descriptors": { "ids": avisos },
    }))
}

fn lista(v: &Value) -> Value {
    if v.is_array() { v.clone() } else { json!([]) }
}

/// Só quando a loja diz que não tem o jogo é que se procura fora dela: uma falha não troca a página certa por outra.
pub fn buscar(id: &str, idioma: &str) -> Option<Value> {
    match da_loja(id, idioma) {
        Ok(ficha) => ficha.or_else(|| alternativa(id, idioma)),
        Err(e) => {
            registrar(&format!("página de {id}: {e}"));
            None
        }
    }
}

fn guardar(chave: &str, ficha: &Value) {
    if let Err(e) = banco::por(GUARDADAS, chave, ficha) {
        registrar(&format!("ficha não guardada: {e}"));
    }
}

/// As capas guardadas deste jogo.
fn capas_de(chave: &str, na_biblioteca: bool) -> Value {
    let mut capas = banco::pegar(CAPAS, chave);
    if let Some(c) = capas.as_object_mut() {
        if na_biblioteca { capas::com_copias(c) } else { capas::arrumar_lados(c) }
    }
    capas
}

pub fn detalhes(id: &str, loja: &str, idioma: &str) -> Result<Value, String> {
    let chave = format!("{loja}:{id}");
    let jogo = banco::pegar(banco::JOGOS, &chave);
    let na_biblioteca = jogo.is_object() && jogo["isDeleted"] != true;
    if loja == "custom" {
        if !na_biblioteca {
            return Ok(Value::Null);
        }
        let Some(appid) = crate::nucleo::identificar::deste(&chave) else { return Ok(Value::Null) };
        let guardada = format!("steam:{appid}:{idioma}");
        let mut ficha = banco::pegar(GUARDADAS, &guardada);
        if ficha.is_null() {
            let Some(nova) = buscar(&appid, idioma) else { return Ok(Value::Null) };
            guardar(&guardada, &nova);
            ficha = nova;
        }
        (ficha["objectId"], ficha["name"], ficha["assets"]) = (json!(id), jogo["title"].clone(), capas_de(&chave, true));
        return Ok(ficha);
    }
    if loja != "steam" {
        return Err("loja desconhecida".into());
    }
    let capas = capas_de(&chave, na_biblioteca);
    let guardada = format!("{chave}:{idioma}");
    let titulo = capas["title"].clone();
    let renovar = {
        let (id, idioma, guardada) = (id.to_string(), idioma.to_string(), guardada.clone());
        move || {
            let mut ficha = buscar(&id, &idioma)?;
            if !titulo.is_null() {
                ficha["name"] = titulo;
            }
            guardar(&guardada, &ficha);
            Some(ficha)
        }
    };
    let mut ficha = banco::pegar(GUARDADAS, &guardada);
    if ficha.is_object() {
        // A guardada aparece na hora; a de hoje fica para a próxima visita.
        if rede::conectado() && primeira_vez_hoje(&guardada) {
            std::thread::spawn(renovar);
        }
    } else {
        ficha = renovar().unwrap_or(Value::Null);
    }
    if ficha.is_object() {
        ficha["assets"] = capas;
    }
    Ok(ficha)
}

/// Abrir a mesma página várias vezes seguidas não precisa perguntar à loja toda vez.
fn primeira_vez_hoje(chave: &str) -> bool {
    static VISTAS: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
    let mut vistas = VISTAS.lock().unwrap();
    let nova = vistas.get(chave).is_none_or(|q| q.elapsed() > Duration::from_secs(3600));
    if nova {
        vistas.insert(chave.into(), Instant::now());
    }
    nova
}

/// As capas de um jogo que não está guardado, ou cuja ficha envelheceu.
pub fn buscar_capas(id: &str) -> Value {
    let chave = format!("steam:{id}");
    let antiga = banco::pegar(CAPAS, &chave);
    let nova = catalogo::capas_do_jogo(id);
    if nova.is_null() {
        return nova;
    }
    let mut guardar = nova.clone();
    // Um nome diferente do que veio é o que a pessoa pôs.
    if antiga["title"].as_str().is_some_and(|t| !t.is_empty()) {
        guardar["title"] = antiga["title"].clone();
    }
    guardar["updatedAt"] = json!(util::agora_ms());
    guardar["artV"] = json!(2);
    let _ = banco::por(CAPAS, &chave, &guardar);
    let jogo = banco::pegar(banco::JOGOS, &chave);
    let mut nova = nova;
    if let Some(c) = nova.as_object_mut() {
        if jogo.is_object() && jogo["isDeleted"] != true { capas::com_copias(c) } else { capas::arrumar_lados(c) }
    }
    nova
}

/// Os jogos da loja que estão na biblioteca sem capa nenhuma: entraram sem que a página deles fosse aberta.
pub fn sem_capas() -> Vec<String> {
    banco::todos(banco::JOGOS)
        .into_iter()
        .filter(|(chave, j)| j["shop"] == "steam" && j["isDeleted"] != true && banco::pegar(CAPAS, chave).is_null())
        .filter_map(|(_, j)| j["objectId"].as_str().filter(|id| so_digitos(id)).map(String::from))
        .collect()
}

/// Busca as capas que faltam. Verdadeiro: chegou alguma.
pub fn capas_que_faltam() -> bool {
    let ids = sem_capas();
    if ids.is_empty() || !rede::conectado() {
        return false;
    }
    // Todas num pedido só; cada uma sai do que chegou.
    super::fichas::abrir().resolver(&ids, true);
    ids.iter().filter(|id| !buscar_capas(id).is_null()).count() > 0
}

// ---- a nota de quem jogou ----

const VALE: i64 = 12 * 3600 * 1000;
const TENTAR_DE_NOVO: Duration = Duration::from_secs(15 * 60);

/// As palavras da Steam ("Muito positivas") saem da porcentagem e da quantidade.
fn classificar(positivas: f64, total: f64) -> i64 {
    match positivas {
        _ if total < 10.0 => 0,
        p if p >= 80.0 => if total >= 500.0 && p >= 95.0 { 9 } else if total >= 50.0 { 8 } else { 7 },
        p if p >= 70.0 => 6,
        p if p >= 40.0 => 5,
        p if p >= 20.0 => 4,
        _ => if total >= 500.0 { 1 } else if total >= 50.0 { 2 } else { 3 },
    }
}

fn nota(sim: f64, nao: f64, pontos: Option<f64>) -> Value {
    let total = sim + nao;
    if total == 0.0 {
        return Value::Null;
    }
    let p = (sim / total * 100.0 + 0.5).floor();
    json!({ "score": pontos.map_or_else(|| classificar(p, total), |n| n as i64), "positivePercent": p as i64, "totalReviews": total as i64 })
}

/// Em algumas regiões a loja responde com uma página em vez dos números.
fn numeros(url: &str) -> Result<Option<Value>, String> {
    let b = rede::bytes(url, 12, 8 * 1024 * 1024)?;
    if b.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Ok(None);
    }
    serde_json::from_slice(&b).map(Some).map_err(|e| e.to_string())
}

fn resumo(id: &str, idioma: &str) -> Option<Value> {
    let url = format!("https://store.steampowered.com/appreviews/{id}?json=1&filter=all&purchase_type=all&num_per_page=0&language={}", rede::no_endereco(idioma));
    let r = numeros(&url).ok()??;
    let s = &r["query_summary"];
    if r["success"] != 1 || !s.is_object() {
        return None;
    }
    let n = |c: &str| s[c].as_f64().unwrap_or(0.0);
    Some(nota(n("total_positive"), n("total_negative"), Some(n("review_score"))))
}

fn notas(id: &str) -> Result<(Value, Value), String> {
    let idioma = idioma();
    let pedido = json!({ "ids": [{ "appid": id.parse::<u64>().map_err(|e| e.to_string())? }], "context": super::fichas::contexto(), "data_request": { "include_reviews": true } });
    let url = format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", rede::no_endereco(&pedido.to_string()));
    if let Ok(Some(r)) = numeros(&url) {
        if r["response"].is_object() {
            let r = &r["response"]["store_items"][0]["reviews"];
            let uma = |s: &Value| {
                let (total, p) = (s["review_count"].as_f64().unwrap_or(0.0), s["percent_positive"].as_f64().unwrap_or(0.0));
                if total == 0.0 { Value::Null } else { json!({ "score": s["review_score"].as_i64().unwrap_or_else(|| classificar(p, total)), "positivePercent": p as i64, "totalReviews": total as i64 }) }
            };
            return Ok((uma(&r["summary_filtered"]), if idioma == "english" { Value::Null } else { uma(&r["summary_language_specific"]) }));
        }
    }
    if let Some(geral) = resumo(id, "all") {
        let daqui = if geral.is_null() || idioma == "english" { Value::Null } else { resumo(id, idioma).unwrap_or(Value::Null) };
        return Ok((geral, daqui));
    }
    let r = numeros(&format!("https://store.steampowered.com/appreviewhistogram/{id}?l=english&review_score_preference=0"))?.unwrap_or(Value::Null);
    let soma = |c: &str| r["results"]["rollups"].as_array().into_iter().flatten().map(|m| m[c].as_f64().unwrap_or(0.0)).sum::<f64>();
    Ok((if r["success"] == 1 { nota(soma("recommendations_up"), soma("recommendations_down"), None) } else { Value::Null }, Value::Null))
}

pub fn avaliacoes(id: &str, loja: &str) -> Value {
    static FALHAS: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
    static PEDINDO: LazyLock<(Mutex<HashSet<String>>, std::sync::Condvar)> = LazyLock::new(Default::default);
    let appid = if loja == "steam" { so_digitos(id).then(|| id.to_string()) } else { instalacao::ver(&banco::pegar(banco::JOGOS, &format!("{loja}:{id}"))).appids.first().map(|a| a.0.clone()) };
    let Some(id) = appid.filter(|_| rede::conferir()) else { return Value::Null };
    {
        let mut pedindo = PEDINDO.0.lock().unwrap();
        while pedindo.contains(&id) {
            pedindo = PEDINDO.1.wait(pedindo).unwrap();
        }
        pedindo.insert(id.clone());
    }
    let chave = format!("libre.steamReviews2:{id}");
    let guardada = banco::pegar("", &chave);
    let nova = guardada.is_object() && util::agora_ms() - guardada["fetchedAt"].as_i64().unwrap_or(0) < VALE;
    let r = if nova || FALHAS.lock().unwrap().get(&id).is_some_and(|q| q.elapsed() < TENTAR_DE_NOVO) {
        guardada
    } else {
        match notas(&id) {
            Ok((geral, daqui)) if !geral.is_null() => {
                let mut daqui = daqui;
                if daqui.is_object() {
                    daqui["code"] = json!(idioma());
                }
                let r = json!({ "appId": id, "overall": geral, "language": daqui, "fetchedAt": util::agora_ms() });
                let _ = banco::por("", &chave, &r);
                FALHAS.lock().unwrap().remove(&id);
                r
            }
            // Jogo sem análises: nada a mostrar.
            Ok(_) => {
                FALHAS.lock().unwrap().insert(id.clone(), Instant::now());
                Value::Null
            }
            Err(e) => {
                registrar(&format!("avaliações de {id}: {e}"));
                FALHAS.lock().unwrap().insert(id.clone(), Instant::now());
                guardada
            }
        }
    };
    PEDINDO.0.lock().unwrap().remove(&id);
    PEDINDO.1.notify_all();
    r
}
