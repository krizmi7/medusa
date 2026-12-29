//! Os endereços dos sites, guardados por um tempo. O sistema espera 5 segundos quando uma consulta de nome se perde, e
//! alguns roteadores perdem muitas quando elas vêm juntas; perguntando uma vez só por site, isso quase não acontece.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use ureq::config::{Config, ConfigBuilder, IpFamily};
use ureq::http::Uri;
use ureq::typestate::AgentScope;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// Depois disto o endereço é renovado, sem fazer ninguém esperar.
const NOVO: Duration = Duration::from_secs(5 * 60);
/// Depois disto só serve se a consulta falhar.
const VELHO: Duration = Duration::from_secs(60 * 60);
/// Sem resposta por este tempo, pergunta de novo em vez de esperar os 5 segundos do sistema.
const DE_NOVO: Duration = Duration::from_millis(900);

/// Um agente com esta memória de endereços.
///
/// No Windows, quem confere os certificados é o próprio sistema: com antivírus ou rede de empresa que examina o tráfego, a
/// lista que vem junto com o programa recusaria todos os sites.
pub fn agente(ajustes: ConfigBuilder<AgentScope>) -> ureq::Agent {
    #[cfg(windows)]
    let ajustes = ajustes.tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build());
    ureq::Agent::with_parts(ajustes.build(), DefaultConnector::default(), Dns)
}

#[derive(Default)]
struct Guardado {
    enderecos: Vec<IpAddr>,
    quando: Option<Instant>,
    renovando: bool,
}

/// Quem pergunta por um site já em consulta espera a mesma resposta.
static GUARDADOS: LazyLock<Mutex<HashMap<String, Arc<Mutex<Guardado>>>>> = LazyLock::new(Default::default);

#[derive(Debug)]
struct Dns;

impl Resolver for Dns {
    fn resolve(&self, uri: &Uri, config: &Config, tempo: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let nome = uri.host().ok_or(ureq::Error::HostNotFound)?.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
        let porta = uri.port_u16().unwrap_or(match uri.scheme_str() {
            Some("https") => 443,
            Some(s) if s.starts_with("socks") => 1080,
            _ => 80,
        });
        let prazo = if tempo.after.is_not_happening() { Duration::from_secs(20) } else { (*tempo.after).min(Duration::from_secs(20)) };
        let mut saida = self.empty();
        for ip in procurar(&nome, prazo) {
            let serve = match config.ip_family() {
                IpFamily::Any => true,
                IpFamily::Ipv4Only => ip.is_ipv4(),
                IpFamily::Ipv6Only => ip.is_ipv6(),
            };
            if serve && saida.len() < 16 {
                saida.push(SocketAddr::new(ip, porta));
            }
        }
        if saida.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(saida) }
    }
}

fn procurar(nome: &str, prazo: Duration) -> Vec<IpAddr> {
    if let Ok(ip) = nome.parse() {
        return vec![ip];
    }
    let deste = GUARDADOS.lock().unwrap_or_else(|e| e.into_inner()).entry(nome.to_string()).or_default().clone();
    let mut g = deste.lock().unwrap_or_else(|e| e.into_inner());
    let idade = g.quando.map(|q| q.elapsed());
    match idade {
        Some(i) if i < NOVO => return g.enderecos.clone(),
        Some(i) if i < VELHO => {
            if !std::mem::replace(&mut g.renovando, true) {
                let (deste, nome) = (deste.clone(), nome.to_string());
                std::thread::spawn(move || {
                    let novos = consultar(&nome, Duration::from_secs(20));
                    let mut g = deste.lock().unwrap_or_else(|e| e.into_inner());
                    g.renovando = false;
                    // Sem resposta, o que se sabia continua valendo mais um pouco.
                    if !novos.is_empty() {
                        (g.enderecos, g.quando) = (novos, Some(Instant::now()));
                    }
                });
            }
            return g.enderecos.clone();
        }
        _ => {}
    }
    let novos = consultar(nome, prazo);
    if !novos.is_empty() {
        (g.enderecos, g.quando) = (novos, Some(Instant::now()));
    }
    g.enderecos.clone()
}

/// Pergunta ao sistema. Os endereços antigos (IPv4) e os novos (IPv6) vão em consultas separadas: juntas, uma derruba a
/// outra em alguns roteadores.
fn consultar(nome: &str, prazo: Duration) -> Vec<IpAddr> {
    let fim = Instant::now() + prazo;
    let (manda, chega) = mpsc::channel::<(bool, Vec<IpAddr>)>();
    let perguntar = |v6: bool| {
        let (nome, manda) = (nome.to_string(), manda.clone());
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || drop(manda.send((v6, do_sistema(&nome, v6)))));
    };
    perguntar(false);
    perguntar(true);
    let (mut v4, mut v6): (Option<Vec<IpAddr>>, Option<Vec<IpAddr>>) = (None, None);
    let mut tentativas = 1;
    loop {
        // Com o IPv4 na mão, o IPv6 tem só mais um instante. Os dois vazios: o site não existe, ou não há internet.
        let espera = match (&v4, &v6) {
            (Some(a), Some(b)) if !a.is_empty() || !b.is_empty() || tentativas > 1 => break,
            (Some(a), None) if !a.is_empty() => Duration::from_millis(60),
            _ => DE_NOVO,
        };
        let falta = fim.saturating_duration_since(Instant::now());
        match chega.recv_timeout(espera.min(falta)) {
            Ok((true, lista)) => v6 = Some(lista),
            // Uma segunda resposta vazia não apaga a primeira.
            Ok((false, lista)) if !lista.is_empty() || v4.is_none() => v4 = Some(lista),
            Ok(_) => {}
            Err(_) => {
                if falta.is_zero() || v4.as_ref().is_some_and(|a| !a.is_empty()) {
                    break;
                }
                if tentativas < 4 {
                    tentativas += 1;
                    perguntar(false);
                } else if v4.is_some() && v6.is_some() {
                    break;
                }
            }
        }
        if v4.as_ref().is_some_and(Vec::is_empty) && v6.as_ref().is_some_and(Vec::is_empty) {
            break;
        }
    }
    v4.into_iter().chain(v6).flatten().collect()
}

#[cfg(windows)]
fn do_sistema(nome: &str, v6: bool) -> Vec<IpAddr> {
    use windows_sys::Win32::Networking::WinSock::*;
    static LIGADO: std::sync::Once = std::sync::Once::new();
    LIGADO.call_once(|| unsafe {
        let mut dados: WSADATA = std::mem::zeroed();
        WSAStartup(0x0202, &mut dados);
    });
    let nome = crate::so::largo(nome.as_ref());
    let mut saida = Vec::new();
    unsafe {
        let mut pedido: ADDRINFOW = std::mem::zeroed();
        pedido.ai_family = if v6 { AF_INET6 } else { AF_INET } as i32;
        pedido.ai_socktype = SOCK_STREAM;
        // Sem IPv6 no computador, nem pergunta por ele.
        pedido.ai_flags = if v6 { AI_ADDRCONFIG as i32 } else { 0 };
        let mut lista: *mut ADDRINFOW = std::ptr::null_mut();
        if GetAddrInfoW(nome.as_ptr(), std::ptr::null(), &pedido, &mut lista) != 0 {
            return saida;
        }
        let mut item = lista;
        while let Some(i) = item.as_ref() {
            let ip = match i.ai_family {
                2 => IpAddr::V4(Ipv4Addr::from(u32::from_be((*(i.ai_addr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr))),
                _ => IpAddr::V6(Ipv6Addr::from((*(i.ai_addr as *const SOCKADDR_IN6)).sin6_addr.u.Byte)),
            };
            if !saida.contains(&ip) {
                saida.push(ip);
            }
            item = i.ai_next;
        }
        FreeAddrInfoW(lista);
    }
    saida
}

#[cfg(not(windows))]
fn do_sistema(nome: &str, v6: bool) -> Vec<IpAddr> {
    let Ok(nome) = std::ffi::CString::new(nome) else { return Vec::new() };
    let mut saida = Vec::new();
    unsafe {
        let mut pedido: libc::addrinfo = std::mem::zeroed();
        pedido.ai_family = if v6 { libc::AF_INET6 } else { libc::AF_INET };
        pedido.ai_socktype = libc::SOCK_STREAM;
        // Sem IPv6 no computador, nem pergunta por ele.
        pedido.ai_flags = if v6 { libc::AI_ADDRCONFIG } else { 0 };
        let mut lista: *mut libc::addrinfo = std::ptr::null_mut();
        if libc::getaddrinfo(nome.as_ptr(), std::ptr::null(), &pedido, &mut lista) != 0 {
            return saida;
        }
        let mut item = lista;
        while let Some(i) = item.as_ref() {
            let ip = match i.ai_family {
                libc::AF_INET => IpAddr::V4(Ipv4Addr::from(u32::from_be((*(i.ai_addr as *const libc::sockaddr_in)).sin_addr.s_addr))),
                _ => IpAddr::V6(Ipv6Addr::from((*(i.ai_addr as *const libc::sockaddr_in6)).sin6_addr.s6_addr)),
            };
            if !saida.contains(&ip) {
                saida.push(ip);
            }
            item = i.ai_next;
        }
        libc::freeaddrinfo(lista);
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_e_guarda() {
        assert_eq!(procurar("127.0.0.1", Duration::from_secs(1)), ["127.0.0.1".parse::<IpAddr>().unwrap()]);
        assert!(procurar("localhost", Duration::from_secs(2)).iter().all(IpAddr::is_loopback));
        assert!(GUARDADOS.lock().unwrap()["localhost"].lock().unwrap().quando.is_some());
        // O que não existe volta logo e não fica guardado.
        let antes = Instant::now();
        assert!(procurar("nao-existe.invalid", Duration::from_secs(8)).is_empty());
        assert!(antes.elapsed() < Duration::from_secs(8));
        assert!(GUARDADOS.lock().unwrap()["nao-existe.invalid"].lock().unwrap().quando.is_none());
    }
}
