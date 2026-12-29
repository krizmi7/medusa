//! Tudo o que vem de fora da biblioteca: as fichas da loja, as fontes de download, o catálogo, as sugestões do início, o selo
//! do Linux e a página de cada jogo. O catálogo inteiro só fica na memória enquanto alguém olha para ele.

pub mod catalogo;
pub mod fichas;
pub mod fontes;
pub mod fora;
pub mod jogo;
pub mod linux;
pub mod platina;
pub mod sugestoes;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::motor::{motor, registrar, Aviso};

/// Sem ninguém usar por este tempo, tudo sai da memória.
const DESCANSO: Duration = Duration::from_secs(90);

pub fn pasta() -> PathBuf {
    motor().pastas.dados.join("libre")
}

// ---- quem está usando ----

static USO: Mutex<Option<Instant>> = Mutex::new(None);
static TAREFAS: AtomicU32 = AtomicU32::new(0);
static ZELADOR: AtomicBool = AtomicBool::new(false);

/// Uma tarefa em segundo plano segura o catálogo na memória enquanto existe.
pub struct Tarefa;
impl Tarefa {
    pub fn nova() -> Tarefa {
        TAREFAS.fetch_add(1, Ordering::SeqCst);
        usou();
        Tarefa
    }
}
impl Drop for Tarefa {
    fn drop(&mut self) {
        TAREFAS.fetch_sub(1, Ordering::SeqCst);
        usou();
    }
}

/// Alguém usou agora. O zelador grava o que chegou da loja e depois solta tudo.
pub fn usou() {
    *USO.lock().unwrap() = Some(Instant::now());
    if ZELADOR.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("vitrine".into()).spawn(|| loop {
        std::thread::sleep(Duration::from_secs(3));
        let parado = TAREFAS.load(Ordering::SeqCst) == 0 && USO.lock().unwrap().is_none_or(|u| u.elapsed() >= DESCANSO);
        fichas::gravar_se_preciso(parado);
        fora::gravar_se_preciso(parado);
        if !parado || motor().saindo.load(Ordering::SeqCst) {
            continue;
        }
        sugestoes::soltar();
        catalogo::soltar();
        fichas::soltar();
        fora::soltar();
        linux::soltar();
        platina::soltar();
        ZELADOR.store(false, Ordering::SeqCst);
        crate::sistema::soltar_memoria();
        // Alguém pediu algo bem na hora.
        if USO.lock().unwrap().is_some_and(|u| u.elapsed() < DESCANSO) {
            usou();
        }
        return;
    });
}

/// Ao fechar a Medusa: grava o que ainda esperava.
pub fn fechar() {
    fichas::gravar_se_preciso(true);
    fora::gravar_se_preciso(true);
}

// ---- avisar as telas ----

/// O catálogo ou as sugestões mudaram. Avisos seguidos viram um só.
pub fn mudou() {
    static ULTIMO: Mutex<Option<Instant>> = Mutex::new(None);
    if ULTIMO.lock().unwrap().replace(Instant::now()).is_some() {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut ultimo = ULTIMO.lock().unwrap();
        if ultimo.is_some_and(|u| u.elapsed() >= Duration::from_millis(1500)) {
            *ultimo = None;
            motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-catalogue-updated".into(), args: json!([]) });
            return;
        }
    });
}

static VOLTOU: AtomicBool = AtomicBool::new(false);

/// A internet voltou: o que ficou para trás é conferido.
pub fn voltou() {
    VOLTOU.store(true, Ordering::SeqCst);
}

/// Fontes, fichas da loja, compatibilidade com Linux e a lista de saves. Cada um só busca o que já venceu.
fn por_em_dia() {
    registrar("conferindo o que há de novo");
    fontes::conferir();
    catalogo::baixar_fichas();
    linux::conferir_catalogo();
    catalogo::casar_titulos();
    super::saves::locais::atualizar_lista();
    mudou();
}

/// As tarefas da abertura, aos poucos, para não atrapalhar a primeira tela.
pub fn iniciar() {
    let _ = std::thread::Builder::new().name("vitrine-inicio".into()).spawn(|| {
        let comeco = Instant::now();
        let ate = |segundos: u64| {
            while comeco.elapsed() < Duration::from_secs(segundos) {
                std::thread::sleep(Duration::from_millis(500));
                if motor().saindo.load(Ordering::SeqCst) {
                    return false;
                }
            }
            true
        };
        if !ate(8) {
            return;
        }
        if super::rede::conferir() {
            fontes::conferir();
            catalogo::baixar_fichas();
        }
        if !ate(25) {
            return;
        }
        super::capas::cuidar();
        if super::rede::conferir() {
            linux::conferir_catalogo();
        }
        if ate(90) && super::rede::conferir() {
            catalogo::casar_titulos();
        }
        // E de novo a cada 6 horas, contadas pelo relógio: com o PC suspenso elas também passam.
        let mut ultima = super::util::agora_ms();
        while !motor().saindo.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(5));
            let agora = super::util::agora_ms();
            if VOLTOU.swap(false, Ordering::SeqCst) || !(0..6 * 3_600_000).contains(&(agora - ultima)) {
                if !super::rede::conferir() {
                    // Fica para quando a internet voltar.
                    continue;
                }
                ultima = agora;
                por_em_dia();
            }
        }
    });
    registrar("vitrine pronta");
}
