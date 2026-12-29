//! Quais jogos estão abertos e o tempo de cada partida.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::alvo::Alvo;
use super::{banco, conquistas, leituras, processos, util};
use crate::motor::{registrar, Aviso, Motor};
use crate::sistema;

const VEZ: Duration = Duration::from_secs(2);
/// Um instante sem o processo (troca de janela, um lançador que reabre o jogo) não termina a partida.
const FALTAS: u8 = 2;

struct Partida {
    comecou: Instant,
    ultima: Instant,
    faltas: u8,
}

static PARTIDAS: Mutex<Option<HashMap<String, Partida>>> = Mutex::new(None);
static COM_PROTON: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn aberto(chave: &str) -> bool {
    PARTIDAS.lock().unwrap().as_ref().is_some_and(|p| p.contains_key(chave))
}

/// Quando a partida em andamento começou, em segundos desde 1970.
#[cfg(windows)]
pub fn comecou(chave: &str) -> Option<i64> {
    let ha = PARTIDAS.lock().unwrap().as_ref()?.get(chave)?.comecou.elapsed();
    Some(util::agora_ms() / 1000 - ha.as_secs() as i64)
}

pub fn abertos() -> Vec<String> {
    PARTIDAS.lock().unwrap().as_ref().map_or(Vec::new(), |p| p.keys().cloned().collect())
}

pub fn algum_aberto() -> bool {
    PARTIDAS.lock().unwrap().as_ref().is_some_and(|p| !p.is_empty())
}

/// Aberto pelo Proton: enquanto ele roda, a tela não descansa.
#[cfg(not(windows))]
pub fn com_proton(chave: &str) {
    COM_PROTON.lock().unwrap().get_or_insert_default().insert(chave.into());
}

/// Lê o jogo de agora, muda e grava. Um jogo removido não volta.
pub fn mudar_jogo(chave: &str, mudar: impl FnOnce(&mut Value)) {
    /// Duas mudanças ao mesmo tempo: a segunda parte do que a primeira gravou.
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut jogo = banco::pegar(banco::JOGOS, chave);
    if jogo.is_object() {
        mudar(&mut jogo);
        if let Err(e) = banco::por(banco::JOGOS, chave, &jogo) {
            registrar(&format!("jogo {chave} não gravado: {e}"));
        }
    }
}

// ---- os programas de cada jogo ----

pub fn fechar_jogo(chave: &str) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let Some(alvo) = Alvo::novo(&jogo, &crate::motor::motor().pastas) else { return };
    let mut pids: Vec<u32> = processos::abertos().iter().filter(|p| alvo.e_este(p)).map(|p| p.pid).collect();
    pids.dedup();
    #[cfg(windows)]
    for pid in pids {
        // Um jogo aberto como administrador: o Windows pergunta antes.
        if !crate::so::matar(pid) {
            let _ = sistema::executar_e_seguir(&crate::pastas::do_sistema("taskkill.exe"), &format!("/F /PID {pid}"), None, true, true);
        }
    }
    #[cfg(not(windows))]
    for pid in pids {
        crate::so::pedir_para_fechar(pid);
    }
}

/// O programa do jogo está aberto agora, mesmo que a partida ainda não tenha sido notada.
pub fn rodando(jogo: &Value) -> bool {
    Alvo::novo(jogo, &crate::motor::motor().pastas).is_some_and(|a| processos::abertos().iter().any(|p| a.e_este(p)))
}

// ---- as partidas ----

pub fn vigiar(motor: Arc<Motor>) {
    let _ = std::thread::Builder::new().name("partidas".into()).spawn(move || {
        let mut lista_vazia_avisada = false;
        while !motor.saindo.load(std::sync::atomic::Ordering::SeqCst) {
            if motor.ligado.load(std::sync::atomic::Ordering::SeqCst) {
                uma_vez(&motor, &mut lista_vazia_avisada);
            }
            std::thread::sleep(VEZ);
        }
    });
}

fn uma_vez(motor: &Arc<Motor>, lista_vazia_avisada: &mut bool) {
    let jogos: Vec<(String, Value)> = banco::todos(banco::JOGOS).into_iter().filter(|(_, j)| j["isDeleted"] == false).collect();
    let alvos: Vec<(String, Alvo)> = jogos.iter().filter_map(|(c, j)| Some((c.clone(), Alvo::novo(j, &motor.pastas)?))).collect();
    if alvos.is_empty() && PARTIDAS.lock().unwrap().as_ref().is_none_or(HashMap::is_empty) {
        return;
    }
    let processos = processos::abertos();
    // Sem conseguir ver os programas abertos, não dá para dizer que um jogo fechou.
    if processos.is_empty() {
        return;
    }
    let steam = processos.iter().any(|p| ["steam", "steam.exe"].iter().any(|n| p.nome.eq_ignore_ascii_case(n)));
    for (chave, alvo) in &alvos {
        // O instalador roda no mesmo prefixo, mas instalar não é jogar.
        let instalando = !aberto(chave) && super::instalar::em_andamento(chave);
        match andar(chave, !instalando && processos.iter().any(|p| alvo.e_este(p))) {
            Passo::Nada => {}
            Passo::Abriu => {
                if leituras::preferencias()["hideToTrayOnGameStart"] == true {
                    motor.esconder();
                }
            }
            Passo::Andou(mais) => {
                somar_tempo(chave, mais);
                let pids: Vec<u32> = processos.iter().filter(|p| p.principal && alvo.e_este(p)).map(|p| p.pid).collect();
                let jogo = banco::pegar(banco::JOGOS, chave);
                conquistas::dll::olhar_aberto(chave, &jogo, steam, &pids);
                #[cfg(windows)]
                conquistas::galaxy::esperar(chave, &jogo, true);
            }
            Passo::Fechou(mais, durou) => {
                somar_tempo(chave, mais);
                COM_PROTON.lock().unwrap().get_or_insert_default().remove(chave);
                super::saves::ao_fechar(chave, durou);
                super::conta::depois(Duration::from_secs(60));
                conquistas::dll::fechou(chave);
                #[cfg(windows)]
                conquistas::galaxy::fechou(chave, &banco::pegar(banco::JOGOS, chave));
                let chave = chave.clone();
                std::thread::spawn(move || {
                    // Se ele roda sem a Steam, a DLL já entra agora e a próxima partida conta.
                    std::thread::sleep(Duration::from_millis(1500));
                    let jogo = banco::pegar(banco::JOGOS, &chave);
                    if !aberto(&chave) && jogo["isDeleted"] == false {
                        conquistas::dll::preparar(&chave, &jogo);
                        conquistas::registro::mudou_na_tela(&chave);
                    }
                });
                crate::bandeja::atualizar();
            }
        }
    }

    let abertos: Vec<Value> = {
        let partidas = PARTIDAS.lock().unwrap();
        partidas.iter().flatten().map(|(c, p)| json!({ "id": c, "sessionDurationInMillis": p.comecou.elapsed().as_millis() as u64 })).collect()
    };
    let com_proton = COM_PROTON.lock().unwrap().as_ref().is_some_and(|l| abertos.iter().any(|a| l.contains(a["id"].as_str().unwrap_or(""))));
    sistema::manter_acordado("jogo", com_proton);
    if !abertos.is_empty() || !*lista_vazia_avisada {
        *lista_vazia_avisada = abertos.is_empty();
        motor.avisar(Aviso::Canal { pagina: String::new(), canal: "on-games-running".into(), args: json!([abertos]) });
    }
}

#[derive(Debug, PartialEq)]
enum Passo {
    Nada,
    Abriu,
    Andou(Duration),
    /// (o que falta somar, quanto a partida durou)
    Fechou(Duration, Duration),
}

fn andar(chave: &str, rodando: bool) -> Passo {
    let mut partidas = PARTIDAS.lock().unwrap();
    let partidas = partidas.get_or_insert_default();
    let agora = Instant::now();
    match (partidas.get_mut(chave), rodando) {
        (None, false) => Passo::Nada,
        (None, true) => {
            partidas.insert(chave.to_string(), Partida { comecou: agora, ultima: agora, faltas: 0 });
            Passo::Abriu
        }
        (Some(p), true) => {
            p.faltas = 0;
            Passo::Andou(agora - std::mem::replace(&mut p.ultima, agora))
        }
        (Some(p), false) => {
            p.faltas += 1;
            if p.faltas < FALTAS {
                return Passo::Nada;
            }
            let (mais, durou) = (agora - p.ultima, agora - p.comecou);
            partidas.remove(chave);
            Passo::Fechou(mais, durou)
        }
    }
}

fn somar_tempo(chave: &str, mais: Duration) {
    mudar_jogo(chave, |j| {
        j["playTimeInMilliseconds"] = json!(j["playTimeInMilliseconds"].as_f64().unwrap_or(0.0) + mais.as_secs_f64() * 1000.0);
        j["lastTimePlayed"] = json!(util::agora_iso());
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn partida_soma_o_tempo() {
        let _vez = banco::testes::banco_de_teste("partidas");
        banco::por(banco::JOGOS, "steam:1", &json!({ "title": "X", "playTimeInMilliseconds": 1000, "isDeleted": false })).unwrap();
        assert_eq!(andar("steam:1", false), Passo::Nada);
        assert_eq!(andar("steam:1", true), Passo::Abriu);
        assert!(aberto("steam:1"));
        assert!(matches!(andar("steam:1", true), Passo::Andou(_)));
        somar_tempo("steam:1", Duration::from_millis(500));
        let j = banco::pegar(banco::JOGOS, "steam:1");
        assert_eq!((j["playTimeInMilliseconds"].as_f64(), j["title"].as_str()), (Some(1500.0), Some("X")));
        // Uma falta só não termina a partida.
        assert_eq!(andar("steam:1", false), Passo::Nada);
        assert!(matches!(andar("steam:1", true), Passo::Andou(_)));
        assert_eq!(andar("steam:1", false), Passo::Nada);
        assert!(matches!(andar("steam:1", false), Passo::Fechou(..)));
        assert!(!aberto("steam:1"));
        // Jogo removido durante a partida não volta.
        somar_tempo("steam:9", Duration::from_secs(1));
        assert_eq!(banco::pegar(banco::JOGOS, "steam:9"), Value::Null);
    }
}
