//! Conversa com o programa de torrents (libtorrent). Ele só abre quando um torrent precisa dele, e fecha sozinho.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::motor::{motor, registrar};
use crate::nucleo::util;
use crate::sistema;

const PORTA: &str = "5881";

type Volta = Sender<Result<Value, String>>;

struct Aberto {
    filho: Child,
    entrada: ChildStdin,
    senha: String,
    limite: Option<u64>,
}

static ABERTO: Mutex<Option<Aberto>> = Mutex::new(None);
static ESPERANDO: Mutex<Option<HashMap<u64, Volta>>> = Mutex::new(None);
static USADO: Mutex<Option<Instant>> = Mutex::new(None);
static NUMERO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn aberto() -> bool {
    ABERTO.lock().unwrap().is_some()
}

fn caiu(motivo: &str) {
    for (_, volta) in ESPERANDO.lock().unwrap().get_or_insert_default().drain() {
        let _ = volta.send(Err(motivo.into()));
    }
}

fn abrir() -> Result<Aberto, String> {
    let programa = motor().pastas.recursos.join("medusa-downloads/medusa-downloads");
    if !programa.exists() {
        return Err("O componente de torrents da Medusa não foi encontrado.".into());
    }
    let senha = util::codigo_novo();
    let mut comando = Command::new(&programa);
    comando.args([PORTA, &senha, "", ""]).env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    sistema::ambiente_original(&mut comando);
    let mut filho = sistema::abrir_junto(comando).map_err(|e| format!("programa de torrents: {e}"))?;
    let (Some(entrada), Some(saida)) = (filho.stdin.take(), filho.stdout.take()) else { return Err("programa de torrents sem conversa".into()) };
    let (pronto, espera) = channel();
    std::thread::spawn(move || {
        for linha in BufReader::new(saida).lines() {
            let Ok(v) = linha.map_err(|_| ()).and_then(|l| serde_json::from_str::<Value>(&l).map_err(|_| ())) else { continue };
            if v["event"] == "ready" {
                let _ = pronto.send(());
            } else if let Some(volta) = v["id"].as_u64().and_then(|id| ESPERANDO.lock().unwrap().get_or_insert_default().remove(&id)) {
                let _ = volta.send(match v["error"]["code"].as_str() {
                    Some(codigo) => Err(codigo.to_string()),
                    None => Ok(v["result"].clone()),
                });
            }
        }
        caiu("o programa de torrents fechou");
    });
    if espera.recv_timeout(Duration::from_secs(20)).is_err() {
        let _ = filho.kill();
        let _ = filho.wait();
        return Err("o programa de torrents não respondeu".into());
    }
    registrar("programa de torrents aberto");
    Ok(Aberto { filho, entrada, senha, limite: None })
}

fn mandar(a: &mut Aberto, metodo: &str, dados: &Value, volta: Volta) -> Result<u64, String> {
    let id = NUMERO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    ESPERANDO.lock().unwrap().get_or_insert_default().insert(id, volta);
    let linha = json!({ "id": id, "method": metodo, "params": dados, "rpc_password": a.senha });
    writeln!(a.entrada, "{linha}").and_then(|_| a.entrada.flush()).map(|_| id).map_err(|e| {
        ESPERANDO.lock().unwrap().get_or_insert_default().remove(&id);
        e.to_string()
    })
}

/// Pede e espera. Os erros do libtorrent vêm pelo código (`invalid_magnet`, `metadata_timeout`…).
pub fn pedir(metodo: &str, dados: Value, limite: Duration) -> Result<Value, String> {
    if metodo != "seed_status" {
        *USADO.lock().unwrap() = Some(Instant::now());
    }
    let (volta, espera) = channel();
    let id = {
        let mut aberto = ABERTO.lock().unwrap();
        if aberto.as_mut().is_some_and(|a| !matches!(a.filho.try_wait(), Ok(None))) {
            registrar("ERRO: o programa de torrents caiu; abrindo de novo");
            *aberto = None;
        }
        if aberto.is_none() {
            *aberto = Some(abrir()?);
        }
        let a = aberto.as_mut().unwrap();
        // O limite de velocidade vai antes do primeiro pedido, e de novo quando muda.
        let velocidade = super::limite_de_velocidade();
        if a.limite != velocidade {
            let (nada, _) = channel();
            mandar(a, "action", &json!({ "action": "set_download_limit", "max_download_speed_bytes_per_second": velocidade }), nada)?;
            a.limite = velocidade;
        }
        mandar(a, metodo, &dados, volta)?
    };
    espera.recv_timeout(limite).unwrap_or_else(|_| {
        ESPERANDO.lock().unwrap().get_or_insert_default().remove(&id);
        Err(format!("o programa de torrents não respondeu a tempo ({metodo})"))
    })
}

pub fn acao(nome: &str, chave: &str) -> Result<(), String> {
    // Fechado, ele não tem o que pausar nem cancelar.
    if !aberto() {
        return Ok(());
    }
    pedir("action", json!({ "action": nome, "game_id": chave }), Duration::from_secs(10)).map(|_| ())
}

/// Fecha se ninguém o usa há algum tempo.
pub fn fechar_se_parado(parado: Duration) {
    if USADO.lock().unwrap().is_none_or(|u| u.elapsed() > parado) {
        fechar();
    }
}

pub fn fechar() {
    if let Some(mut a) = ABERTO.lock().unwrap().take() {
        let _ = a.filho.kill();
        let _ = a.filho.wait();
        registrar("programa de torrents fechado");
    }
}
