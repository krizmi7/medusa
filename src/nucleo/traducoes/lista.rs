//! Cópia local da lista do Central de Traduções, sempre em dia. Só é lida quando alguém abre a página de um jogo. Depois da
//! primeira vez, pede ao site só as postagens que mudaram; se a conta não fechar (postagem apagada) ou a cada semana, lê a lista
//! inteira de novo.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::site;
use crate::motor::{motor, registrar};
use crate::nucleo::{rede, util};

const FORMATO: i64 = 2;
const POR_PAGINA: usize = 150;
const CONFERIR_A_CADA: i64 = 3 * 3_600_000;
const INTEIRA_A_CADA: i64 = 7 * 86_400_000;

struct Estado {
    atual: Option<Arc<Value>>,
    falhou: Option<Instant>,
    usado: Instant,
}

static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

fn arquivo() -> PathBuf {
    motor().pastas.dados.join("traducoes.json")
}

fn pagina(pergunta: &str) -> Result<(usize, Vec<Value>), String> {
    let r = rede::json(&format!("{}/feeds/posts/default?alt=json&{pergunta}", site::SITE), 60)?;
    let feed = r["feed"].as_object().ok_or("resposta inesperada do Central de Traduções")?;
    let total = feed.get("openSearch$totalResults").and_then(|v| v["$t"].as_str()).and_then(|n| n.parse().ok()).unwrap_or(0);
    Ok((total, feed.get("entry").and_then(Value::as_array).cloned().unwrap_or_default()))
}

/// O que interessa de cada postagem: (id, atualizada em, tradução). As postagens inteiras não ficam na memória.
type Lida = (String, String, Option<Value>);

fn todas(pergunta: &str) -> Result<Vec<Lida>, String> {
    let mut lidas = Vec::new();
    loop {
        let (total, entradas) = pagina(&format!("max-results={POR_PAGINA}&start-index={}{pergunta}", lidas.len() + 1))?;
        let vazia = entradas.is_empty();
        lidas.extend(entradas.iter().map(|e| (e["id"]["$t"].as_str().unwrap_or("").to_string(), e["updated"]["$t"].as_str().unwrap_or("").to_string(), site::ler(e))));
        if vazia || lidas.len() >= total {
            return Ok(lidas);
        }
    }
}

fn mais_recente(lidas: &[Lida], antes: &str) -> String {
    lidas.iter().map(|l| l.1.as_str()).fold(antes, |a, b| if a.is_empty() || util::instante(b) > util::instante(a) { b } else { a }).to_string()
}

fn inteira() -> Result<Value, String> {
    let lidas = todas("")?;
    let itens: Vec<&Value> = lidas.iter().filter_map(|l| l.2.as_ref()).collect();
    // O site mudou de formato ou respondeu pela metade: melhor continuar com a lista que já se tem.
    if itens.is_empty() {
        return Err("nenhuma tradução reconhecida no Central de Traduções".into());
    }
    registrar(&format!("traduções: lista completa, {} postagens, {} para PC", lidas.len(), itens.len()));
    let mut vistos = HashSet::new();
    let ids: Vec<&String> = lidas.iter().map(|l| &l.0).filter(|id| vistos.insert(id.as_str())).collect();
    let agora = util::agora_ms();
    Ok(json!({ "format": FORMATO, "checkedAt": agora, "fullAt": agora, "latest": mais_recente(&lidas, ""), "ids": ids, "items": itens }))
}

fn o_que_mudou(velha: &Value) -> Result<Value, String> {
    let desde = velha["latest"].as_str().unwrap_or("");
    let mudaram = todas(&format!("&orderby=updated&updated-min={}", rede::no_endereco(desde)))?;
    let (total, _) = pagina("max-results=1")?;
    let mut ids: Vec<String> = velha["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect();
    let ja: HashSet<String> = ids.iter().cloned().collect();
    let novos: HashSet<&String> = mudaram.iter().map(|l| &l.0).collect();
    ids.extend(novos.iter().filter(|i| !ja.contains(**i)).map(|i| i.to_string()));
    if total != ids.len() {
        return inteira();
    }
    let itens: Vec<&Value> = mudaram.iter().filter_map(|l| l.2.as_ref()).chain(velha["items"].as_array().into_iter().flatten().filter(|i| !novos.iter().any(|n| i["id"] == n.as_str()))).collect();
    registrar(&format!("traduções: conferido, {} postagens mudaram, {total} no total", mudaram.len()));
    Ok(json!({ "format": FORMATO, "checkedAt": util::agora_ms(), "fullAt": velha["fullAt"], "latest": mais_recente(&mudaram, desde), "ids": ids, "items": itens }))
}

/// A lista em dia. Sem internet, a última que foi lida; sem nenhuma, nada.
pub fn pegar() -> Option<Arc<Value>> {
    let mut trava = ESTADO.lock().unwrap();
    let e = trava.get_or_insert_with(|| {
        // Parada, a lista não ocupa memória.
        std::thread::spawn(soltar);
        let salva: Option<Value> = std::fs::read(arquivo()).ok().and_then(|d| serde_json::from_slice(&d).ok());
        Estado { atual: salva.filter(|s| s["format"] == FORMATO).map(Arc::new), falhou: None, usado: Instant::now() }
    });
    e.usado = Instant::now();
    let agora = util::agora_ms();
    let idade = |c: &str| e.atual.as_ref().map_or(i64::MAX, |a| agora - a[c].as_i64().unwrap_or(0));
    if idade("checkedAt") > CONFERIR_A_CADA && e.falhou.is_none_or(|f| f.elapsed() > Duration::from_secs(300)) {
        let nova = match &e.atual {
            Some(velha) if idade("fullAt") < INTEIRA_A_CADA => o_que_mudou(velha),
            _ => inteira(),
        };
        match nova.and_then(|n| util::gravar_arquivo(&arquivo(), n.to_string().as_bytes()).map(|_| n).map_err(|e| e.to_string())) {
            Ok(n) => e.atual = Some(Arc::new(n)),
            Err(x) => {
                registrar(&format!("traduções: não foi possível atualizar a lista: {x}"));
                e.falhou = Some(Instant::now());
            }
        }
    }
    e.atual.clone()
}

fn soltar() {
    loop {
        std::thread::sleep(Duration::from_secs(30));
        let mut trava = ESTADO.lock().unwrap();
        if trava.as_ref().is_some_and(|e| e.usado.elapsed() > Duration::from_secs(90) && e.falhou.is_none_or(|f| f.elapsed() > Duration::from_secs(300))) {
            *trava = None;
            drop(trava);
            return crate::sistema::soltar_memoria();
        }
    }
}
