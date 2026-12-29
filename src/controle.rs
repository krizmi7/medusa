//! Controles na tela cheia. Uma thread lê os controles só enquanto ela está aberta e transforma cada aperto na tecla
//! que faz a mesma coisa, então as telas só precisam entender o teclado.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use eframe::egui::{Context, Key};
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};

static ABERTO: AtomicBool = AtomicBool::new(false);
static LENDO: AtomicBool = AtomicBool::new(false);
static QUANTOS: AtomicU32 = AtomicU32::new(0);
static MARCA: AtomicU32 = AtomicU32::new(0);
static TECLAS: Mutex<Vec<Key>> = Mutex::new(Vec::new());

/// Começa a ler os controles.
pub fn ligar(tela: &Context) {
    ABERTO.store(true, Ordering::SeqCst);
    if !LENDO.swap(true, Ordering::SeqCst) {
        let tela = tela.clone();
        let _ = std::thread::Builder::new().name("controles".into()).spawn(move || {
            ler(&tela);
            QUANTOS.store(0, Ordering::SeqCst);
            LENDO.store(false, Ordering::SeqCst);
        });
    }
}

pub fn desligar() {
    ABERTO.store(false, Ordering::SeqCst);
    TECLAS.lock().unwrap().clear();
}

/// O que foi apertado desde a última vez.
pub fn teclas() -> Vec<Key> {
    std::mem::take(&mut *TECLAS.lock().unwrap())
}

/// Tem algum controle ligado.
pub fn tem() -> bool {
    QUANTOS.load(Ordering::SeqCst) > 0
}

/// Os nomes dos botões mudam conforme quem fez o controle.
#[derive(Clone, Copy, PartialEq)]
pub enum Marca {
    Xbox,
    PlayStation,
    Nintendo,
}

/// A marca do último controle usado.
pub fn marca() -> Marca {
    match MARCA.load(Ordering::SeqCst) {
        1 => Marca::PlayStation,
        2 => Marca::Nintendo,
        _ => Marca::Xbox,
    }
}

fn anotar_marca(gilrs: &Gilrs, id: GamepadId) {
    let marca = match gilrs.gamepad(id).vendor_id() {
        Some(0x054c) => 1,
        Some(0x057e) => 2,
        _ => 0,
    };
    MARCA.store(marca, Ordering::SeqCst);
}

fn tecla(botao: Button) -> Option<Key> {
    Some(match botao {
        Button::South => Key::Enter,
        Button::East => Key::Escape,
        Button::West => Key::X,
        Button::North => Key::Y,
        Button::LeftTrigger => Key::PageUp,
        Button::RightTrigger => Key::PageDown,
        // Sem tecla parecida: a tela cheia sabe que estes são o LT, o RT e o menu.
        Button::LeftTrigger2 => Key::Home,
        Button::RightTrigger2 => Key::End,
        Button::Start => Key::F13,
        Button::DPadUp => Key::ArrowUp,
        Button::DPadDown => Key::ArrowDown,
        Button::DPadLeft => Key::ArrowLeft,
        Button::DPadRight => Key::ArrowRight,
        _ => return None,
    })
}

/// Quem fala com os controles no estilo do Xbox troca X e Y de lugar em relação ao padrão do Linux. Num controle com mapa
/// pronto isso já vem certo; nos outros, só os da Sony e da Nintendo seguem o padrão.
fn conferir_xy(gilrs: &Gilrs, id: GamepadId, tecla: Key) -> Key {
    let controle = gilrs.gamepad(id);
    let no_padrao = controle.mapping_source() == gilrs::MappingSource::SdlMappings || matches!(controle.vendor_id(), Some(0x054c | 0x057e));
    match tecla {
        Key::X if !no_padrao => Key::Y,
        Key::Y if !no_padrao => Key::X,
        outra => outra,
    }
}

fn e_seta(tecla: Key) -> bool {
    matches!(tecla, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight)
}

/// Para onde os direcionais apontam agora: a seta tem preferência, depois o analógico esquerdo.
fn direcao(gilrs: &Gilrs, setas: &HashSet<(GamepadId, Key)>) -> Option<Key> {
    if let Some((_, tecla)) = setas.iter().next() {
        return Some(*tecla);
    }
    gilrs.gamepads().find_map(|(_, controle)| {
        let eixo = |qual: Axis| controle.axis_data(qual).map_or(0.0, |d| d.value());
        // Direcional que o sistema entrega como eixo, e o analógico, que precisa ir além da metade.
        [(eixo(Axis::DPadX), eixo(Axis::DPadY), 0.5), (eixo(Axis::LeftStickX), eixo(Axis::LeftStickY), 0.6)].into_iter().find_map(|(x, y, limite)| {
            if x.abs().max(y.abs()) < limite {
                None
            } else if x.abs() >= y.abs() {
                Some(if x > 0.0 { Key::ArrowRight } else { Key::ArrowLeft })
            } else {
                Some(if y > 0.0 { Key::ArrowUp } else { Key::ArrowDown })
            }
        })
    })
}

fn apertar(tela: &Context, tecla: Key) {
    let mut teclas = TECLAS.lock().unwrap();
    // Com a janela parada, os apertos não se acumulam.
    if teclas.len() < 8 {
        teclas.push(tecla);
    }
    drop(teclas);
    tela.request_repaint();
}

/// Segurando a direção, o segundo passo espera um pouco e os outros vêm rápido.
const PRIMEIRA: Duration = Duration::from_millis(380);
const OUTRAS: Duration = Duration::from_millis(110);

/// Só nas compilações de teste: cada linha escrita no arquivo de MEDUSA_CONTROLE vale um botão.
#[cfg(debug_assertions)]
fn de_mentira(tela: &Context) {
    let Ok(caminho) = std::env::var("MEDUSA_CONTROLE") else { return };
    let botoes = [("a", Button::South), ("b", Button::East), ("x", Button::West), ("y", Button::North), ("lb", Button::LeftTrigger), ("rb", Button::RightTrigger), ("lt", Button::LeftTrigger2), ("rt", Button::RightTrigger2), ("start", Button::Start), ("cima", Button::DPadUp), ("baixo", Button::DPadDown), ("esquerda", Button::DPadLeft), ("direita", Button::DPadRight)];
    while ABERTO.load(Ordering::SeqCst) {
        QUANTOS.store(1, Ordering::SeqCst);
        if let Ok(texto) = std::fs::read_to_string(&caminho).inspect(|t| if !t.is_empty() { let _ = std::fs::write(&caminho, ""); }) {
            for t in texto.split_whitespace().filter_map(|p| tecla(botoes.iter().find(|b| b.0 == p)?.1)) {
                apertar(tela, t);
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn ler(tela: &Context) {
    #[cfg(debug_assertions)]
    if std::env::var_os("MEDUSA_CONTROLE").is_some() {
        return de_mentira(tela);
    }
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(erro) => return crate::motor::registrar(&format!("controles: leitura indisponível ({erro})")),
    };
    let contar = |gilrs: &Gilrs| {
        QUANTOS.store(gilrs.gamepads().count() as u32, Ordering::SeqCst);
        if let Some((id, _)) = gilrs.gamepads().next() {
            anotar_marca(gilrs, id);
        }
        tela.request_repaint();
    };
    contar(&gilrs);
    let mut setas = HashSet::new();
    let mut segura: Option<(Key, Instant)> = None;
    while ABERTO.load(Ordering::SeqCst) {
        let espera = segura.map_or(Duration::from_millis(250), |(_, quando)| quando.saturating_duration_since(Instant::now()).min(Duration::from_millis(250)));
        let mut evento = gilrs.next_event_blocking(Some(espera.max(Duration::from_millis(1))));
        while let Some(atual) = evento {
            match atual.event {
                EventType::Connected => contar(&gilrs),
                EventType::Disconnected => {
                    setas.retain(|(id, _)| *id != atual.id);
                    contar(&gilrs);
                }
                EventType::ButtonPressed(botao, _) => match tecla(botao) {
                    Some(t) if e_seta(t) => {
                        setas.insert((atual.id, t));
                    }
                    Some(t) => {
                        anotar_marca(&gilrs, atual.id);
                        apertar(tela, conferir_xy(&gilrs, atual.id, t));
                    }
                    None => {}
                },
                EventType::ButtonReleased(botao, _) => {
                    if let Some(t) = tecla(botao) {
                        setas.remove(&(atual.id, t));
                    }
                }
                _ => {}
            }
            evento = gilrs.next_event();
        }
        let agora = Instant::now();
        segura = match (direcao(&gilrs, &setas), segura) {
            (None, _) => None,
            (Some(nova), Some((antiga, quando))) if nova == antiga => {
                if agora >= quando {
                    apertar(tela, nova);
                    Some((nova, agora + OUTRAS))
                } else {
                    Some((antiga, quando))
                }
            }
            (Some(nova), _) => {
                apertar(tela, nova);
                Some((nova, agora + PRIMEIRA))
            }
        };
    }
}

#[cfg(test)]
mod testes {
    /// Só roda onde há um controle de verdade ou de mentira: `cargo test controle_ligado -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn controle_ligado() {
        let tela = eframe::egui::Context::default();
        super::ligar(&tela);
        let comecou = std::time::Instant::now();
        let mut tinha = false;
        while comecou.elapsed().as_secs() < 28 {
            for tecla in super::teclas() {
                println!("{:.1} {tecla:?}", comecou.elapsed().as_secs_f32());
            }
            if super::tem() != tinha {
                tinha = super::tem();
                println!("{:.1} controle: {tinha}", comecou.elapsed().as_secs_f32());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        super::desligar();
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert!(!super::LENDO.load(std::sync::atomic::Ordering::SeqCst));
        println!("thread terminou");
    }
}
