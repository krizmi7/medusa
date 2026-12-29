//! Quantas conquistas cada jogo tem e quanta gente tem cada uma: é o que escolhe os bons de platinar. Só um resumo por jogo,
//! guardado por 30 dias.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use medusa_motor::loja::so_digitos;
use serde_json::{json, Map, Value};

use super::{usou, Tarefa};
use crate::motor::motor;
use crate::nucleo::{rede, util};

const DIA: i64 = 24 * 3600 * 1000;
static RESUMOS: Mutex<Option<Map<String, Value>>> = Mutex::new(None);
static VERSAO: AtomicU64 = AtomicU64::new(0);

fn arquivo() -> std::path::PathBuf {
    super::pasta().join("steam-achievements.json")
}

fn com<T>(f: impl FnOnce(&mut Map<String, Value>) -> T) -> T {
    f(RESUMOS.lock().unwrap().get_or_insert_with(|| std::fs::read(arquivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}

pub fn soltar() {
    *RESUMOS.lock().unwrap() = None;
}

pub fn versao() -> u64 {
    VERSAO.load(Ordering::SeqCst)
}

pub fn resumo(id: &str) -> Option<Value> {
    com(|m| m.get(id).filter(|e| e["miss"] != true).cloned())
}

fn uma_casa(n: f64) -> f64 {
    (n * 10.0 + 0.5).floor() / 10.0
}

fn resumir(lista: &[Value]) -> Value {
    if lista.is_empty() {
        return json!({ "n": 0 });
    }
    let numero = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok());
    let mut p: Vec<f64> = lista.iter().filter_map(|a| numero(&a["player_percent_unlocked"])).filter(|n| n.is_finite()).collect();
    p.sort_by(f64::total_cmp);
    let meio = match p.len() {
        0 => None,
        n if n % 2 == 1 => Some(p[n / 2]),
        n => Some((p[n / 2 - 1] + p[n / 2]) / 2.0),
    };
    let ocultas = lista.iter().filter(|a| a["hidden"] == true || a["hidden"].as_i64().is_some_and(|h| h != 0)).count();
    json!({
        "n": lista.len(), "rarest": p.first().map(|x| uma_casa(*x)), "median": meio.map(uma_casa),
        "hidden": (ocultas as f64 / lista.len() as f64 * 100.0 + 0.5).floor() / 100.0,
    })
}

/// Busca os que faltam, devagar. Devolve quantos chegaram.
pub fn buscar(ids: &[String]) -> usize {
    let agora = util::agora_ms();
    let vale = |e: &Value| agora - e["t"].as_i64().unwrap_or(0) < if e["miss"] == true { 7 * DIA } else { 30 * DIA };
    let faltam: Vec<String> = com(|m| ids.iter().filter(|id| so_digitos(id) && !m.get(*id).is_some_and(vale)).cloned().collect());
    if faltam.is_empty() {
        return 0;
    }
    let _tarefa = Tarefa::nova();
    let fila = Mutex::new(faltam.into_iter());
    let chegaram = AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| loop {
                let Some(id) = fila.lock().unwrap().next().filter(|_| rede::conectado() && !motor().saindo.load(Ordering::SeqCst)) else { return };
                if let Ok(r) = rede::json(&format!("https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?language=english&appid={id}"), 15) {
                    let mut e = r["response"]["achievements"].as_array().map_or_else(|| json!({ "miss": true }), |l| resumir(l));
                    e["t"] = json!(util::agora_ms());
                    com(|m| m.insert(id, e));
                    VERSAO.fetch_add(1, Ordering::SeqCst);
                    chegaram.fetch_add(1, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(250));
            });
        }
    });
    let n = chegaram.into_inner() as usize;
    if n > 0 {
        let _ = com(|m| util::gravar_arquivo(&arquivo(), &serde_json::to_vec(m).unwrap_or_default()));
    }
    usou();
    n
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resumo_das_conquistas() {
        let l: Vec<Value> = [("50.04", false), ("3.26", true), ("80", false), ("10.5", false)].iter().map(|(p, h)| json!({ "player_percent_unlocked": p, "hidden": h })).collect();
        assert_eq!(resumir(&l), json!({ "n": 4, "rarest": 3.3, "median": 30.3, "hidden": 0.25 }));
        assert_eq!(resumir(&[]), json!({ "n": 0 }));
    }
}
