//! O quanto cada jogo funciona no Linux: a avaliação da Valve para o catálogo inteiro e os relatos do ProtonDB para os jogos
//! que aparecem na tela.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, RwLock};
use std::time::Duration;

use medusa_motor::linux::Linux;
use medusa_motor::loja::so_digitos;
use serde_json::{json, Value};

use super::{catalogo, mudou, usou, Tarefa};
use crate::motor::{motor, registrar};
use crate::nucleo::{rede, util};

const DIA: f64 = 24.0 * 3600.0 * 1000.0;
const PRAZO_DA_LOJA: f64 = 21.0 * DIA;
const PRAZO_DOS_RELATOS: f64 = 14.0 * DIA;
const LOTE: usize = 200;
const LOJA: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=";

pub type Dados = Arc<RwLock<Linux>>;
static ABERTOS: Mutex<Option<Dados>> = Mutex::new(None);

fn arquivo() -> String {
    super::pasta().join("linux-support.json").to_string_lossy().into_owned()
}

pub fn abrir() -> Dados {
    usou();
    ABERTOS.lock().unwrap().get_or_insert_with(|| Arc::new(RwLock::new(Linux::abrir(&arquivo())))).clone()
}

pub fn soltar() {
    *ABERTOS.lock().unwrap() = None;
}

fn gravar(dados: &Dados) {
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap();
    if let Err(e) = dados.read().unwrap().gravar(&arquivo()) {
        registrar(&format!("compatibilidade com Linux não gravada: {e}"));
    }
}

fn agora() -> f64 {
    util::agora_ms() as f64
}

fn numericos(ids: &[String]) -> Vec<String> {
    let mut vistos = HashSet::new();
    ids.iter().filter(|id| so_digitos(id) && vistos.insert(id.as_str())).cloned().collect()
}

static FEITOS: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);

/// Quanto do catálogo já foi conferido na loja.
pub fn andamento() -> Value {
    json!({ "done": FEITOS.load(Ordering::SeqCst), "total": TOTAL.load(Ordering::SeqCst) })
}

fn lote(dados: &Dados, ids: &[String]) -> Result<(), String> {
    let pedido = json!({
        "ids": ids.iter().filter_map(|id| id.parse::<u64>().ok()).map(|n| json!({ "appid": n })).collect::<Vec<_>>(),
        "context": { "language": "english", "country_code": "US" }, "data_request": { "include_platforms": true },
    });
    let r = rede::json(&format!("{LOJA}{}", rede::no_endereco(&pedido.to_string())), 20)?;
    let itens = r["response"]["store_items"].as_array().ok_or("resposta sem lista")?;
    let texto = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let achados: HashMap<String, &Value> = itens.iter().map(|i| (texto(if i["appid"].is_null() { &i["id"] } else { &i["appid"] }), &i["platforms"])).collect();
    let mut dados = dados.write().unwrap();
    // Jogo que saiu da loja também é anotado, para não ser pedido de novo.
    for id in ids {
        let p = achados.get(id).copied().unwrap_or(&Value::Null);
        let n = |c: &str| p[c].as_f64().unwrap_or(0.0);
        let nativo = p["steamos_linux"] == true || n("steamos_linux") != 0.0;
        dados.por_loja(id, &[nativo as u8 as f64, n("steam_os_compat_category"), n("steam_deck_compat_category")], agora());
    }
    Ok(())
}

/// A avaliação da loja para estes jogos (só os que faltam ou envelheceram). Devolve quantos mudaram.
fn conferir(ids: &[String]) -> Result<usize, String> {
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap();
    let dados = abrir();
    let faltam = dados.read().unwrap().faltam_na_loja(&numericos(ids), agora(), PRAZO_DA_LOJA);
    if faltam.is_empty() {
        return Ok(0);
    }
    FEITOS.store(0, Ordering::SeqCst);
    TOTAL.store(faltam.len(), Ordering::SeqCst);
    let mut r = Ok(faltam.len());
    let mut falhas = 0;
    let lotes: Vec<&[String]> = faltam.chunks(LOTE).collect();
    let mut i = 0;
    while i < lotes.len() && !motor().saindo.load(Ordering::SeqCst) {
        match lote(&dados, lotes[i]) {
            Ok(()) => {
                falhas = 0;
                i += 1;
                FEITOS.store((i * LOTE).min(faltam.len()), Ordering::SeqCst);
                if i % 10 == 0 {
                    gravar(&dados);
                }
                if i < lotes.len() {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            Err(e) => {
                falhas += 1;
                // Sem internet ou limite da loja: continua na próxima vez.
                if falhas >= 3 {
                    r = Err(e);
                    break;
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    }
    FEITOS.store(0, Ordering::SeqCst);
    TOTAL.store(0, Ordering::SeqCst);
    gravar(&dados);
    r
}

/// O catálogo inteiro, em segundo plano: é o que faz o filtro da busca valer para todos.
pub fn conferir_catalogo() {
    // No Windows, ninguém precisa saber disto.
    if cfg!(windows) {
        return;
    }
    static ANDANDO: AtomicBool = AtomicBool::new(false);
    if !rede::conectado() || ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let _tarefa = Tarefa::nova();
        match conferir(&catalogo::pegar(false).ids()) {
            Ok(0) => {}
            Ok(n) => {
                registrar(&format!("compatibilidade com Linux: {n} jogos conferidos na loja"));
                mudou();
            }
            Err(e) => registrar(&format!("compatibilidade com Linux: {e}")),
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

fn relato(dados: &Dados, id: &str) -> bool {
    let r = rede::json(&format!("https://www.protondb.com/api/v1/reports/summaries/{id}.json"), 15);
    let v = match r {
        Ok(r) => json!([r["tier"], r["trendingTier"], r["total"].as_f64().unwrap_or(0.0) as u64]),
        // Ninguém relatou nada ainda.
        Err(e) if e.contains("404") => Value::Null,
        Err(_) => return false,
    };
    dados.write().unwrap().por_relatos(id, &v, agora());
    true
}

/// Os relatos destes jogos, quatro por vez. Devolve quantos chegaram agora.
fn relatos(ids: &[String]) -> usize {
    static PEDINDO: LazyLock<(Mutex<HashSet<String>>, Condvar)> = LazyLock::new(Default::default);
    let dados = abrir();
    let faltam = dados.read().unwrap().faltam_relatos(&numericos(ids), agora(), PRAZO_DOS_RELATOS);
    if faltam.is_empty() {
        return 0;
    }
    let _tarefa = Tarefa::nova();
    let (fila, chegaram) = (Mutex::new(faltam.into_iter()), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some(id) = fila.lock().unwrap().next() else { return };
                {
                    let mut pedindo = PEDINDO.0.lock().unwrap();
                    if !pedindo.insert(id.clone()) {
                        // Outra tela já pediu este: espera por ele.
                        while pedindo.contains(&id) {
                            pedindo = PEDINDO.1.wait(pedindo).unwrap();
                        }
                        continue;
                    }
                }
                if relato(&dados, &id) {
                    chegaram.fetch_add(1, Ordering::SeqCst);
                }
                PEDINDO.0.lock().unwrap().remove(&id);
                PEDINDO.1.notify_all();
            });
        }
    });
    let n = chegaram.into_inner();
    if n > 0 {
        gravar(&dados);
    }
    n
}

/// Põe o selo nos itens de uma lista. Os relatos que faltam chegam em seguida, e a tela se atualiza.
pub fn com_selo(mut itens: Vec<Value>) -> Vec<Value> {
    let ids: Vec<String> = itens.iter().map(super::fichas::id_de).collect();
    let dados = abrir();
    for (item, id) in itens.iter_mut().zip(&ids) {
        item["linuxSupport"] = json!(dados.read().unwrap().nivel(id));
    }
    // No Windows o selo não aparece: nada a perguntar.
    if !cfg!(windows) && rede::conectado() {
        std::thread::spawn(move || {
            if relatos(&ids) > 0 {
                mudou();
            }
        });
    }
    itens
}

/// O selo na página do jogo: espera as duas respostas.
pub fn do_jogo(id: &str) -> Value {
    if !so_digitos(id) {
        return Value::Null;
    }
    let dados = abrir();
    if rede::conectado() {
        let um = [id.to_string()];
        std::thread::scope(|s| {
            s.spawn(|| conferir_um(&dados, &um));
            s.spawn(|| relatos(&um));
        });
    }
    let nivel = dados.read().unwrap().nivel(id);
    json!(nivel)
}

/// Sem entrar na fila do catálogo inteiro, que pode demorar.
fn conferir_um(dados: &Dados, id: &[String]) {
    if !dados.read().unwrap().faltam_na_loja(id, agora(), PRAZO_DA_LOJA).is_empty() && lote(dados, id).is_ok() {
        gravar(dados);
    }
}

/// O que a Valve testou neste jogo.
pub fn testes(id: &str) -> Value {
    if !so_digitos(id) {
        return Value::Null;
    }
    let dados = abrir();
    let guardado = dados.read().unwrap().testes(id);
    if guardado.as_ref().is_none_or(|(t, _)| agora() - t > PRAZO_DOS_RELATOS) && rede::conectado() {
        let url = format!("https://store.steampowered.com/saleaction/ajaxgetdeckappcompatibilityreport?nAppID={id}&l=english");
        if let Ok(r) = rede::json(&url, 15) {
            let r = &r["results"];
            let parte = |categoria: &Value, itens: &Value| {
                let itens: Vec<Value> = itens
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|i| {
                        let nome = i["loc_token"].as_str().unwrap_or("undefined");
                        json!([i["display_type"].as_i64().unwrap_or(0), nome.rsplit("TestResult_").next()])
                    })
                    .collect();
                json!({ "category": categoria.as_i64().unwrap_or(0), "items": itens })
            };
            let v = json!({ "deck": parte(&r["resolved_category"], &r["resolved_items"]), "steamos": parte(&r["steamos_resolved_category"], &r["steamos_resolved_items"]) });
            dados.write().unwrap().por_testes(id, v.to_string(), agora());
            gravar(&dados);
            return v;
        }
    }
    guardado.and_then(|(_, v)| serde_json::from_str(&v).ok()).unwrap_or(Value::Null)
}
