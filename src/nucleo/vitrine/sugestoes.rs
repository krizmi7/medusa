//! As listas do início: "para você", populares e bons de platinar.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use medusa_motor::sugestoes::{Estatistica, NaBiblioteca, Sugestoes};
use serde_json::{json, Value};

use super::catalogo::{self, Pronto};
use super::{mudou, platina};
use crate::nucleo::{rede, util};

/// Com o catálogo e a biblioteca iguais, as fichas que vão chegando não refazem as listas a toda hora.
const PELAS_FICHAS: Duration = Duration::from_secs(90);

struct Listas {
    catalogo: Arc<Pronto>,
    biblioteca: String,
    fichas: (u64, u64),
    feitas: Instant,
    para_voce: Vec<String>,
    populares: Vec<String>,
    platinar: Vec<String>,
}
static ATUAIS: Mutex<Option<Arc<Listas>>> = Mutex::new(None);

pub fn soltar() {
    *ATUAIS.lock().unwrap() = None;
}

fn listas() -> Arc<Listas> {
    let catalogo = catalogo::pegar(false);
    let agora = util::agora_ms() as f64;
    let biblioteca: Vec<NaBiblioteca> = catalogo::na_biblioteca()
        .into_iter()
        .map(|(id, j)| NaBiblioteca {
            id,
            titulo: j["title"].as_str().unwrap_or("").into(),
            tempo_ms: j["playTimeInMilliseconds"].as_f64().unwrap_or(0.0),
            ultima: j["lastTimePlayed"].as_str().and_then(catalogo::data_solta).map_or(0.0, |d| d as f64),
            favorito: j["favorite"] == true,
        })
        .collect();
    catalogo.fichas.pedir(&biblioteca.iter().map(|b| b.id.clone()).collect::<Vec<_>>());
    let marca = biblioteca.iter().map(|b| format!("{}:{}:{}", b.id, (b.tempo_ms / 600_000.0).round(), b.favorito)).collect::<Vec<_>>().join(",");
    let fichas = (catalogo.fichas.lotes.load(Ordering::SeqCst), platina::versao());
    let mut atuais = ATUAIS.lock().unwrap();
    if let Some(l) = atuais.as_ref().filter(|l| Arc::ptr_eq(&l.catalogo, &catalogo) && l.biblioteca == marca) {
        if l.fichas == fichas || l.feitas.elapsed() < PELAS_FICHAS {
            return l.clone();
        }
    }
    let mut s = Sugestoes::montar(&catalogo, &biblioteca, agora);
    let platinaveis: Vec<String> = s.platinaveis.iter().map(|i| i.to_string()).collect();
    let conhecidas: HashMap<String, Estatistica> = platinaveis
        .iter()
        .filter_map(|id| {
            let r = platina::resumo(id)?;
            let quantas = r["n"].as_f64().filter(|n| *n != 0.0)?;
            Some((id.clone(), Estatistica { quantas, rara: r["rarest"].as_f64()?, mediana: r["median"].as_f64().unwrap_or(0.0) }))
        })
        .collect();
    let textos = |l: Vec<Box<str>>| l.into_iter().map(String::from).collect::<Vec<_>>();
    let platinar = textos(s.platinar(&conhecidas));
    let novas = Arc::new(Listas { catalogo, biblioteca: marca, fichas, feitas: Instant::now(), para_voce: textos(s.para_voce), populares: textos(s.populares), platinar });
    *atuais = Some(novas.clone());
    drop(atuais);
    buscar_conquistas(platinaveis);
    novas
}

fn buscar_conquistas(mut ids: Vec<String>) {
    static ANDANDO: AtomicBool = AtomicBool::new(false);
    ids.truncate(150);
    if !rede::conectado() || ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if platina::buscar(&ids) > 0 {
            mudou();
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

fn descrever(l: &Listas, id: &str, com_conquistas: bool) -> Option<Value> {
    let mut item = l.catalogo.item(id);
    if item.is_null() {
        return None;
    }
    let (etiquetas, lancamento) = {
        let loja = l.catalogo.loja.read().unwrap();
        let ficha = id.parse().ok().and_then(|n| loja.ficha(n));
        let mut ordem = ficha.map_or(Vec::new(), |f| f.etiquetas.to_vec());
        ordem.sort_by(|a, b| b.1.total_cmp(&a.1));
        let nomes = l.catalogo.etiquetas.read().unwrap();
        (ordem.iter().take(3).filter_map(|(e, _)| nomes.get(e).map(|n| n.to_string())).collect::<Vec<_>>(), ficha.map_or(0, |f| f.lancamento))
    };
    let meta = l.catalogo.fichas.pegar(id).map_or(Value::Null, |mut f| if f["v"] == 2 { f["meta"].take() } else { Value::Null });
    let notas = if meta["reviews"]["count"].as_f64().unwrap_or(0.0) != 0.0 { &meta["reviews"]["percent"] } else { &Value::Null };
    let r = if com_conquistas { platina::resumo(id).unwrap_or(Value::Null) } else { Value::Null };
    let campos = [
        ("id", json!(id)),
        ("tags", json!(etiquetas)),
        ("reviewPercent", notas.clone()),
        ("reviewScore", meta["reviews"]["score"].clone()),
        ("reviewLabel", meta["reviews"]["label"].clone()),
        ("releaseYear", json!((lancamento != 0).then(|| util::iso(lancamento * 1000)[..4].parse::<i64>().ok()))),
        ("platinumAchievementCount", r["n"].clone()),
        ("platinumRarestPercent", r["rarest"].clone()),
    ];
    for (campo, valor) in campos {
        item[campo] = valor;
    }
    Some(item)
}

pub fn lista(qual: &str, p: &Value) -> Value {
    let numero = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|n| *n != 0.0);
    let pular = numero(&p["skip"]).unwrap_or(0.0).max(0.0) as usize;
    let quantos = numero(&p["take"]).or(numero(&p["limit"])).unwrap_or(12.0).clamp(1.0, 150.0) as usize;
    let l = listas();
    let destaque = qual == "featured";
    let ids = match qual {
        "achievements" => &l.platinar,
        "foryou" | "featured" => &l.para_voce,
        _ => &l.populares,
    };
    let itens = ids.iter().skip(pular).take(if destaque { 20 } else { quantos }).filter_map(|id| descrever(&l, id, qual == "achievements")).collect();
    let mut itens = catalogo::com_imagens(itens, true);
    if destaque {
        // O destaque do alto precisa de imagem grande e de descrição.
        itens.retain_mut(|i| {
            let id = super::fichas::id_de(i);
            let Some(ficha) = l.catalogo.fichas.pegar(&id).filter(|f| f["v"] == 2 && i["libraryHeroImageUrl"].as_str().is_some_and(|h| !h.is_empty())) else { return false };
            if !ficha["meta"]["desc"].is_null() {
                i["description"] = ficha["meta"]["desc"].clone();
            }
            i["uri"] = json!(format!("/game/steam/{id}?title={}", rede::no_endereco(i["title"].as_str().unwrap_or(""))));
            true
        });
        itens.truncate(5);
    }
    Value::Array(itens)
}
