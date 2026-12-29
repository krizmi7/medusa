//! Ícone perto do relógio: um clique mostra a Medusa, e o menu traz os jogos mais recentes.

use serde_json::Value;

use crate::motor::motor;
use crate::nucleo::abrir::Pedido;
use crate::nucleo::banco;

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

fn abrir(pedido: Pedido) {
    std::thread::spawn(move || {
        if let Err(e) = crate::nucleo::abrir::abrir_jogo(motor(), &pedido) {
            motor().mostrar_erro("O jogo não abriu", &e);
        }
    });
}

fn recentes() -> Vec<(String, Pedido)> {
    let mut jogos: Vec<Value> = banco::todos(banco::JOGOS).into_iter().map(|(_, j)| j).filter(|j| j["isDeleted"] != true && j["executablePath"].is_string() && j["lastTimePlayed"].is_string()).collect();
    jogos.sort_by(|a, b| b["lastTimePlayed"].as_str().cmp(&a["lastTimePlayed"].as_str()));
    jogos
        .iter()
        .take(6)
        .map(|j| {
            let nome = j["title"].as_str().unwrap_or("");
            let curto = if nome.chars().count() > 18 { format!("{}…", nome.chars().take(18).collect::<String>()) } else { nome.to_string() };
            (curto, Pedido::do_jogo(j))
        })
        .collect()
}
