//! Quais jogos estão abertos e o tempo de cada partida.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::processos::{listar, Processo};
use super::{banco, conquistas, leituras, proton, util};
use crate::motor::{registrar, Aviso, Motor};
use crate::pastas::Pastas;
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

pub fn abertos() -> Vec<String> {
    PARTIDAS.lock().unwrap().as_ref().map_or(Vec::new(), |p| p.keys().cloned().collect())
}

pub fn algum_aberto() -> bool {
    PARTIDAS.lock().unwrap().as_ref().is_some_and(|p| !p.is_empty())
}

/// Aberto pelo Proton: enquanto ele roda, a tela não descansa.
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

// ---- reconhecer o jogo ----

/// Programas do próprio Wine e do Proton: estão abertos em qualquer jogo, e alguns já antes dele.
const DO_WINE: &[&str] = &[
    "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe", "tabtip.exe", "conhost.exe", "wineboot.exe", "start.exe", "steam.exe", "cmd.exe",
    "rundll32.exe", "regsvr32.exe", "reg.exe", "regedit.exe", "msiexec.exe", "iexplore.exe", "xalia.exe", "winemenubuilder.exe", "wineserver", "wineserver64", "wine", "wine64",
    "wine-preloader", "wine64-preloader", "winecfg.exe", "spoolsv.exe", "umu.exe", "dllhost.exe", "wusa.exe", "ngen.exe", "mscorsvw.exe", "dxdiag.exe", "createfile.exe",
    "d3ddriverquery64.exe",
];

/// O Linux guarda só 15 bytes do nome do processo.
fn curto(nome: &str) -> String {
    let b = nome.as_bytes();
    String::from_utf8_lossy(&b[..b.len().min(15)]).to_lowercase()
}

/// O que se procura de cada jogo.
struct Alvo {
    programa: String,
    pasta: String,
    nomes: [String; 2],
    do_windows: bool,
    prefixo: String,
    /// O prefixo é só deste jogo.
    so_dele: bool,
}

impl Alvo {
    fn novo(jogo: &Value, pastas: &Pastas) -> Option<Alvo> {
        let programa = jogo["executablePath"].as_str().filter(|p| !p.is_empty())?;
        let objeto = jogo["objectId"].as_str().unwrap_or("");
        let caminho = Path::new(programa);
        let nome = caminho.file_name()?.to_string_lossy().into_owned();
        let do_windows = super::abrir::e_do_windows(programa);
        let sem_final = if do_windows { nome[..nome.len() - 4].to_string() } else { nome.clone() };
        let prefixo = proton::prefixo_do_jogo(pastas, jogo["winePrefixPath"].as_str().unwrap_or(""), objeto).to_lowercase();
        Some(Alvo {
            programa: programa.to_string(),
            pasta: caminho.parent()?.to_string_lossy().to_lowercase(),
            nomes: [curto(&nome), curto(&sem_final)],
            do_windows,
            so_dele: prefixo.trim_end_matches('/').rsplit('/').next() == Some(objeto.to_lowercase().as_str()),
            prefixo,
        })
    }

    fn e_este(&self, p: &Processo) -> bool {
        let pasta = p.pasta.as_deref().unwrap_or("");
        if util::juntar(pasta, &p.nome) == self.programa {
            return true;
        }
        let pasta = pasta.to_lowercase();
        let nome = curto(&p.nome);
        let programa = p.programa.as_deref().unwrap_or("").to_lowercase();
        if !self.do_windows {
            return programa == self.programa.to_lowercase() || pasta == self.pasta && self.nomes.contains(&nome);
        }
        let mesmo_prefixo = p.prefixo.as_deref().map(str::to_lowercase).as_deref() == Some(self.prefixo.as_str());
        if p.prefixo.as_deref().is_some_and(|x| !x.is_empty()) && !mesmo_prefixo {
            return false;
        }
        if self.nomes.contains(&nome) && (mesmo_prefixo || pasta == self.pasta) {
            return true;
        }
        // Lançadores que abrem o jogo em outro .exe: vale qualquer programa do prefixo que seja só deste jogo. Só pelo nome do
        // programa: as threads dos que vêm com o Wine têm nomes de todo tipo.
        let no_wine = p.principal && programa.rsplit('/').next().unwrap_or("").starts_with("wine") && !DO_WINE.iter().any(|w| curto(w) == nome);
        no_wine && (mesmo_prefixo && self.so_dele || pasta == self.pasta)
    }
}

pub fn fechar_jogo(chave: &str) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let Some(alvo) = Alvo::novo(&jogo, &crate::motor::motor().pastas) else { return };
    let mut pids: Vec<u32> = listar(Path::new("/proc")).iter().filter(|p| alvo.e_este(p)).map(|p| p.pid).collect();
    pids.dedup();
    for pid in pids {
        unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    }
}

/// O programa do jogo está aberto agora, mesmo que a partida ainda não tenha sido notada.
pub fn rodando(jogo: &Value) -> bool {
    Alvo::novo(jogo, &crate::motor::motor().pastas).is_some_and(|a| listar(Path::new("/proc")).iter().any(|p| a.e_este(p)))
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
    let processos = listar(Path::new("/proc"));
    let steam = processos.iter().any(|p| matches!(p.nome.as_str(), "steam" | "steam.exe"));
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
                conquistas::dll::olhar_aberto(chave, &banco::pegar(banco::JOGOS, chave), steam, &pids);
            }
            Passo::Fechou(mais, durou) => {
                somar_tempo(chave, mais);
                COM_PROTON.lock().unwrap().get_or_insert_default().remove(chave);
                super::saves::ao_fechar(chave, durou);
                super::conta::depois(Duration::from_secs(60));
                conquistas::dll::fechou(chave);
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

    fn pastas() -> Pastas {
        Pastas { programa: "/x".into(), recursos: "/r".into(), dados: "/d".into(), casa: "/home/eu".into(), cache: "/c".into() }
    }
    fn processo(nome: &str, pasta: &str, programa: &str, prefixo: Option<&str>) -> Processo {
        Processo { pid: 1, nome: nome.into(), principal: true, pasta: Some(pasta.into()), programa: Some(programa.into()), prefixo: prefixo.map(String::from) }
    }

    #[test]
    fn reconhece_o_jogo() {
        let jogo = json!({ "objectId": "72850", "executablePath": "/jogos/Skyrim/SkyrimLauncher.exe" });
        let alvo = Alvo::novo(&jogo, &pastas()).unwrap();
        let wine = "/usr/bin/wine64-preloader";
        let dele = Some("/d/wine-prefixes/72850");
        // Nome cortado em 15 letras, no prefixo dele.
        assert!(alvo.e_este(&processo("SkyrimLauncher.", "/", wine, dele)));
        // O lançador abriu outro .exe.
        assert!(alvo.e_este(&processo("TESV.exe", "/", wine, dele)));
        assert!(!alvo.e_este(&processo("services.exe", "/jogos/Skyrim", wine, dele)));
        // Mesmo nome, em outro prefixo.
        assert!(!alvo.e_este(&processo("SkyrimLauncher.", "/jogos/Skyrim", wine, Some("/d/wine-prefixes/10"))));
        assert!(!alvo.e_este(&Processo { principal: false, ..processo("Finalizer", "/", wine, dele) }));
        // Aberto por fora da Medusa, na mesma pasta.
        assert!(alvo.e_este(&processo("SkyrimLauncher.", "/jogos/Skyrim", wine, None)));
        assert!(!alvo.e_este(&processo("firefox", "/home/eu", "/usr/bin/firefox", None)));

        let nativo = Alvo::novo(&json!({ "objectId": "1", "executablePath": "/jogos/Aço/jogo.x86_64" }), &pastas()).unwrap();
        assert!(nativo.e_este(&processo("qualquer", "/", "/jogos/Aço/jogo.x86_64", None)));
        assert!(nativo.e_este(&processo("jogo.x86_64", "/jogos/Aço", "/bin/bash", None)));
        assert!(!nativo.e_este(&processo("jogo.x86_64", "/outro", "/bin/bash", None)));
        assert!(Alvo::novo(&json!({ "objectId": "1" }), &pastas()).is_none());
    }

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
