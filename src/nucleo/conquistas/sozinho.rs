//! Jogos que rodam sem a Steam, visto na prática, em qualquer loja: o jogo abriu a janela dele, carregou a DLL da Steam e seguiu
//! aberto por 15 segundos sem que a Steam estivesse atendendo a ele. Um jogo que depende dela fecha, abre a Steam ou fica parado
//! numa caixa de mensagem. Tudo por dentro: nada disso aparece para a pessoa.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const OLHAR: Duration = Duration::from_secs(15);
/// Ainda carregando (sem janela ou sem a DLL): olha de novo logo.
const DE_NOVO: Duration = Duration::from_secs(5);
const BASTAM: u8 = 3;
/// Até aqui, a Steam que aparece foi aberta pelo jogo.
const ABERTA_PELO_JOGO: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fim {
    Sozinho,
    PrecisaDaSteam,
    NaoSei,
}

/// O que se vê do jogo aberto.
#[derive(Clone, Copy)]
pub struct Olhada {
    pub com_janela: bool,
    pub com_a_dll: bool,
    /// A Steam está atendendo a este jogo. Nada: não dá para saber.
    pub com_a_steam: Option<bool>,
}

fn julgar(o: Olhada, steam_aberta: bool) -> Fim {
    match (steam_aberta, o.com_a_steam) {
        (true, Some(true)) => Fim::PrecisaDaSteam,
        (true, None) => Fim::NaoSei,
        _ if o.com_janela && o.com_a_dll => Fim::Sozinho,
        _ => Fim::NaoSei,
    }
}

struct Partida {
    desde: Instant,
    comecou_com_a_steam: bool,
    proxima: Instant,
    vezes: u8,
    acabou: bool,
    precisa: bool,
}

static PARTIDAS: Mutex<Option<HashMap<String, Partida>>> = Mutex::new(None);

/// A cada conferência dos programas abertos. `olhar`: nada = este jogo não precisa ser olhado. Devolve true quando acabou de ficar
/// provado que ele roda sozinho, uma vez por partida.
pub fn olhar(chave: &str, steam_aberta: bool, agora: Instant, olhar: impl FnOnce() -> Option<Olhada>) -> bool {
    let mut partidas = PARTIDAS.lock().unwrap();
    let p = partidas.get_or_insert_default().entry(chave.into()).or_insert(Partida { desde: agora, comecou_com_a_steam: steam_aberta, proxima: agora + OLHAR, vezes: 0, acabou: false, precisa: false });
    if p.acabou {
        return false;
    }
    if steam_aberta && !p.comecou_com_a_steam && agora - p.desde < ABERTA_PELO_JOGO {
        (p.precisa, p.acabou) = (true, true);
        return false;
    }
    if agora < p.proxima {
        return false;
    }
    let Some(visto) = olhar() else {
        p.acabou = true;
        return false;
    };
    let fim = julgar(visto, steam_aberta);
    p.vezes += (fim == Fim::Sozinho) as u8;
    p.precisa = fim == Fim::PrecisaDaSteam;
    p.acabou = p.precisa || p.vezes >= BASTAM;
    p.proxima = agora + if fim == Fim::Sozinho { OLHAR } else { DE_NOVO };
    fim == Fim::Sozinho && p.vezes == 1
}

/// O jogo fechou: só agora a prova vale, porque a partida inteira conta.
pub fn fechou(chave: &str) -> Fim {
    match PARTIDAS.lock().unwrap().get_or_insert_default().remove(chave) {
        Some(p) if p.precisa => Fim::PrecisaDaSteam,
        Some(p) if p.vezes > 0 => Fim::Sozinho,
        _ => Fim::NaoSei,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const CERTO: Olhada = Olhada { com_janela: true, com_a_dll: true, com_a_steam: None };

    #[test]
    fn roda_sozinho() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        assert!(!olhar("a", false, t, || Some(CERTO)));
        // Ainda numa caixa de mensagem.
        assert!(!olhar("a", false, s(15), || Some(Olhada { com_janela: false, ..CERTO })));
        assert!(!olhar("a", false, s(17), || panic!("cedo demais")));
        assert!(olhar("a", false, s(20), || Some(CERTO)));
        // Avisa uma vez só.
        assert!(!olhar("a", false, s(40), || Some(CERTO)));
        assert_eq!(fechou("a"), Fim::Sozinho);
        assert_eq!(fechou("a"), Fim::NaoSei);
    }

    #[test]
    fn precisa_da_steam() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        olhar("b", false, t, || None);
        // O jogo abriu a Steam.
        assert!(!olhar("b", true, s(10), || Some(CERTO)));
        assert_eq!(fechou("b"), Fim::PrecisaDaSteam);
        olhar("c", true, t, || None);
        assert!(!olhar("c", true, s(15), || Some(CERTO)));
        assert_eq!(fechou("c"), Fim::NaoSei);
        olhar("d", true, t, || None);
        // Aberta, mas atendendo a ninguém.
        assert!(olhar("d", true, s(15), || Some(Olhada { com_a_steam: Some(false), ..CERTO })));
        assert!(!olhar("d", true, s(30), || Some(Olhada { com_a_steam: Some(true), ..CERTO })));
        assert_eq!(fechou("d"), Fim::PrecisaDaSteam);
    }
}
