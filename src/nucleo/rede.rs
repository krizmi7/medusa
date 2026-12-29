//! Há internet? Confere de tempos em tempos com um pedido leve e avisa a interface quando muda.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::motor::{motor, registrar, Aviso, Motor};

const ENDERECOS: [&str; 3] = ["https://api.steampowered.com/ISteamWebAPIUtil/GetServerInfo/v1/", "https://www.google.com/generate_204", "https://cloudflare.com/cdn-cgi/trace"];

/// As ligações abertas são reaproveitadas: abrir uma por pedido, aos milhares, afoga alguns roteadores.
static AGENTE: LazyLock<ureq::Agent> = LazyLock::new(|| super::dns::agente(ureq::config::Config::default()));

/// Para qualquer pedido à internet.
pub fn agente() -> &'static ureq::Agent {
    &AGENTE
}

/// Quando chegou a última resposta de qualquer site.
static CHEGOU: Mutex<Option<Instant>> = Mutex::new(None);

static MOTIVO: Mutex<String> = Mutex::new(String::new());

static CONECTADO: AtomicBool = AtomicBool::new(true);
static ULTIMA: Mutex<Option<Instant>> = Mutex::new(None);

/// Só nos testes: os endereços que valem uma loja de mentira (MEDUSA_LOJA=http://…).
pub fn endereco(url: &str) -> std::borrow::Cow<'_, str> {
    let loja = cfg!(debug_assertions).then(|| std::env::var("MEDUSA_LOJA").ok()).flatten();
    match (loja, url.strip_prefix("https://")) {
        (Some(loja), Some(resto)) => format!("{loja}/{resto}").into(),
        _ => url.into(),
    }
}

/// Baixa até `maior` bytes.
pub fn bytes(url: &str, segundos: u64, maior: u64) -> Result<Vec<u8>, String> {
    let comecou = Instant::now();
    let r = baixar(url, segundos, maior);
    if crate::teste::ligado() && (comecou.elapsed().as_secs_f32() > 4.0 || r.is_err()) {
        crate::teste::imagem(&format!("(pedido) {url}"), comecou.elapsed(), r.is_ok());
    }
    r
}

fn baixar(url: &str, segundos: u64, maior: u64) -> Result<Vec<u8>, String> {
    let resposta = AGENTE.get(&*endereco(url)).config().timeout_global(Some(Duration::from_secs(segundos))).build().call().map_err(|e| e.to_string())?;
    let mut dados = Vec::new();
    resposta.into_body().into_reader().take(maior + 1).read_to_end(&mut dados).map_err(|e| e.to_string())?;
    chegou();
    if dados.len() as u64 > maior { Err("resposta grande demais".into()) } else { Ok(dados) }
}

pub fn json(url: &str, segundos: u64) -> Result<Value, String> {
    serde_json::from_slice(&bytes(url, segundos, 32 * 1024 * 1024)?).map_err(|e| e.to_string())
}

/// Como `json`, dizendo quem pergunta.
pub fn json_de(url: &str, segundos: u64, quem: (&str, &str)) -> Result<Value, String> {
    let resposta = AGENTE.get(&*endereco(url)).header(quem.0, quem.1).config().timeout_global(Some(Duration::from_secs(segundos))).build().call().map_err(|e| e.to_string())?;
    let mut dados = Vec::new();
    resposta.into_body().into_reader().take(32 * 1024 * 1024).read_to_end(&mut dados).map_err(|e| e.to_string())?;
    chegou();
    serde_json::from_slice(&dados).map_err(|e| e.to_string())
}

/// Um texto dentro de um endereço, como o encodeURIComponent().
pub fn no_endereco(texto: &str) -> String {
    const LIVRES: &percent_encoding::AsciiSet =
        &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    percent_encoding::utf8_percent_encode(texto, LIVRES).to_string()
}

/// Como estava da última vez, sem esperar.
pub fn conectado() -> bool {
    CONECTADO.load(Ordering::SeqCst)
}

/// Algum site acabou de responder.
pub fn chegou() {
    *CHEGOU.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

fn chegou_ha_pouco() -> bool {
    CHEGOU.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|c| c.elapsed() < Duration::from_secs(20))
}

/// Uma falha sozinha não quer dizer que a internet caiu: com muita coisa baixando, um pedido pode se perder.
fn ha_internet() -> bool {
    if simulando() {
        return false;
    }
    if responde() || chegou_ha_pouco() {
        return true;
    }
    if !conectado() {
        return false;
    }
    std::thread::sleep(Duration::from_secs(3));
    responde() || chegou_ha_pouco()
}

fn simulando() -> bool {
    motor().pastas.dados.join("libre/simular-offline").exists()
}

fn responde() -> bool {
    // Qualquer resposta serve: o que importa é a internet responder.
    ENDERECOS.iter().any(|e| {
        let r = AGENTE.get(&*endereco(e)).config().timeout_global(Some(Duration::from_secs(8))).http_status_as_error(false).build().call();
        // O motivo fica no registro, para dar para saber se foi a internet ou só um site.
        r.map_err(|erro| MOTIVO.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&erro.to_string())).is_ok()
    })
}

#[cfg(test)]
pub fn fingir_conectado() {
    *ULTIMA.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3600));
}

/// Confere, se a última vez não foi agora há pouco.
pub fn conferir() -> bool {
    let mut ultima = ULTIMA.lock().unwrap_or_else(|e| e.into_inner());
    if ultima.is_some_and(|u| u.elapsed() < Duration::from_secs(10)) {
        return conectado();
    }
    let agora = ha_internet();
    *ultima = Some(Instant::now());
    if CONECTADO.swap(agora, Ordering::SeqCst) != agora {
        registrar(&if agora { "conexão restabelecida".into() } else { format!("sem internet ({})", MOTIVO.lock().unwrap_or_else(|e| e.into_inner())) });
        motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-connectivity-change".into(), args: json!([agora]) });
        if agora {
            super::saves::enviar_pendentes();
            if super::identificar::falta_algum() {
                super::identificar::depois();
            }
            super::conta::voltou();
            super::vitrine::voltou();
        }
    }
    agora
}

/// Confere de novo, mesmo que tenha sido agora há pouco.
pub fn conferir_agora() -> bool {
    *ULTIMA.lock().unwrap_or_else(|e| e.into_inner()) = None;
    conferir()
}

pub fn vigiar(motor: Arc<Motor>) {
    let _ = std::thread::Builder::new().name("rede".into()).spawn(move || {
        while !motor.saindo.load(Ordering::SeqCst) {
            conferir();
            std::thread::sleep(Duration::from_secs(if conectado() { 60 } else { 15 }));
        }
    });
}
