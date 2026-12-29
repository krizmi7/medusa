//! O aviso de conquista da Medusa: o círculo com o troféu que se abre para o lado, por cima do jogo. É uma janela à parte,
//! que nunca pega o foco nem o mouse. Não passa pelas notificações do sistema: o KDE as esconde com um jogo em tela cheia.

mod desenho;
#[cfg(not(windows))]
mod wayland;
#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod x11;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::motor::{motor, registrar};
use crate::nucleo::leituras;

/// Tamanho da janela do aviso, com a folga da borda da tela.
pub const LARGURA: f32 = 420.0;
pub const ALTURA: f32 = 140.0;
const NA_TELA: Duration = Duration::from_millis(5000);
const SAINDO: Duration = Duration::from_millis(450);
/// Depois disto a entrada já terminou e nada se mexe.
const ENTRADA: Duration = Duration::from_millis(2100);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Conquista,
    Platina,
    Nivel,
    Reiniciar,
}

#[derive(Clone, Debug)]
pub struct Cartao {
    pub tipo: Tipo,
    pub titulo: String,
    pub texto: String,
    pub icone: Option<PathBuf>,
    pub rara: bool,
    pub oculta: bool,
    /// Código da faixa (dá a cor) e o que aparece escrito.
    pub raridade: Option<(String, String)>,
    pub xp: Option<i64>,
}

impl Cartao {
    pub fn novo(tipo: Tipo, titulo: impl Into<String>, texto: impl Into<String>) -> Cartao {
        Cartao { tipo, titulo: titulo.into(), texto: texto.into(), icone: None, rara: false, oculta: false, raridade: None, xp: None }
    }

    /// Para quem prefere as notificações do sistema.
    fn no_sistema(&self) {
        let titulo = if self.tipo == Tipo::Conquista { format!("🏆 {}", self.titulo) } else { self.titulo.clone() };
        let premio = match (&self.raridade, self.xp) {
            (Some((_, r)), Some(xp)) => format!("{r} · +{xp} XP"),
            (None, Some(xp)) => format!("+{xp} XP"),
            _ => String::new(),
        };
        let texto: Vec<&str> = [self.texto.as_str(), &premio].into_iter().filter(|l| !l.is_empty()).collect();
        let icone = self.icone.as_ref().map(|i| i.to_string_lossy().into_owned()).unwrap_or_default();
        let aviso = serde_json::json!({ "title": titulo, "body": texto.join("\n"), "icon": icone });
        std::thread::spawn(move || crate::sistema::notificar(motor().clone(), &aviso));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lugar {
    /// 0 esquerda, 1 centro, 2 direita.
    pub coluna: u8,
    pub embaixo: bool,
}

/// Os lugares que a pessoa pode escolher, na ordem da lista dos Ajustes.
pub const LUGARES: [(&str, &str); 6] = [
    ("top-left", "Superior esquerdo"),
    ("top-center", "Superior central"),
    ("top-right", "Superior direito"),
    ("bottom-left", "Inferior esquerdo"),
    ("bottom-center", "Inferior central"),
    ("bottom-right", "Inferior direito"),
];

pub fn qual_lugar(nome: &str) -> usize {
    LUGARES.iter().position(|l| l.0 == nome).unwrap_or(0)
}

fn lugar_escolhido() -> Lugar {
    let i = qual_lugar(leituras::preferencias()["achievementCustomNotificationPosition"].as_str().unwrap_or(""));
    Lugar { coluna: (i % 3) as u8, embaixo: i >= 3 }
}

enum Pedido {
    Mostrar(Vec<Cartao>),
    Testar(Vec<Cartao>),
}

/// Mostra em ordem, um de cada vez.
pub fn mostrar(cartoes: Vec<Cartao>) {
    if !cartoes.is_empty() {
        pedir(Pedido::Mostrar(cartoes));
    }
}

/// Um de cada tipo. Pedido de novo, recomeça: serve para experimentar os lugares.
pub fn testar() {
    let mut comum = Cartao::novo(Tipo::Conquista, "Notificação de teste", "Bem legal, né?");
    comum.raridade = Some(("incomum".into(), "Incomum · 34% dos jogadores".into()));
    comum.xp = Some(18);
    let mut rara = Cartao { rara: true, oculta: true, ..comum.clone() };
    rara.raridade = Some(("mitica".into(), "Mítica · 0,5% dos jogadores".into()));
    rara.xp = Some(245);
    let mut platina = Cartao::novo(Tipo::Platina, "Jogo platinado", "Todas as 42 conquistas");
    platina.xp = Some(980);
    pedir(Pedido::Testar(vec![comum, rara, platina, Cartao::novo(Tipo::Nivel, "Nível 5", "Você subiu de nível na Medusa")]));
}

fn pedir(pedido: Pedido) {
    static FILA: OnceLock<std::sync::Mutex<Sender<Pedido>>> = OnceLock::new();
    let fila = FILA.get_or_init(|| {
        let (fila, pedidos) = mpsc::channel();
        let _ = std::thread::Builder::new().name("avisos".into()).spawn(move || atender(pedidos));
        std::sync::Mutex::new(fila)
    });
    let _ = fila.lock().unwrap().send(pedido);
}

/// Onde o aviso é desenhado.
trait Janela {
    /// Pontos da tela para cada ponto do desenho.
    fn escala(&self) -> f32;
    /// Entrega um quadro. Pixels já multiplicados pela transparência, em ARGB.
    fn quadro(&mut self, pixels: &[u32], largura: u32, altura: u32) -> Result<(), String>;
    /// Espera até `prazo`, ou menos se já puder receber outro quadro. Erro: a janela deixou de existir.
    fn esperar(&mut self, prazo: Duration) -> Result<(), String>;
}

#[cfg(windows)]
fn abrir(lugar: Lugar) -> Result<Box<dyn Janela>, String> {
    windows::Tela::abrir(lugar).map(|t| Box::new(t) as Box<dyn Janela>)
}

#[cfg(not(windows))]
fn abrir(lugar: Lugar) -> Result<Box<dyn Janela>, String> {
    let no_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let mut erro = String::new();
    if no_wayland {
        match wayland::Tela::abrir(lugar) {
            Ok(tela) => return Ok(Box::new(tela)),
            Err(e) => erro = format!("Wayland: {e}; "),
        }
    }
    x11::Tela::abrir(lugar, no_wayland).map(|t| Box::new(t) as Box<dyn Janela>).map_err(|e| format!("{erro}X11: {e}"))
}

/// Tira da caixa o que chegou. Um teste novo descarta o que ainda faltava do anterior.
fn receber(pedido: Pedido, fila: &mut std::collections::VecDeque<(Cartao, bool)>) -> bool {
    match pedido {
        Pedido::Mostrar(c) => fila.extend(c.into_iter().map(|c| (c, false))),
        Pedido::Testar(c) => {
            fila.retain(|(_, teste)| !teste);
            fila.extend(c.into_iter().map(|c| (c, true)));
            return true;
        }
    }
    false
}

fn atender(pedidos: Receiver<Pedido>) {
    let mut fila = std::collections::VecDeque::new();
    while let Ok(pedido) = pedidos.recv() {
        receber(pedido, &mut fila);
        let mut janela: Option<(Lugar, Box<dyn Janela>)> = None;
        while let Some((cartao, teste)) = fila.pop_front() {
            let preferencias = leituras::preferencias();
            let volume = cartao.tipo != Tipo::Reiniciar;
            if preferencias["achievementCustomNotificationsEnabled"] == false {
                if volume {
                    crate::motor::som_da_conquista(motor());
                }
                cartao.no_sistema();
                continue;
            }
            let lugar = lugar_escolhido();
            if janela.as_ref().is_none_or(|(l, _)| *l != lugar) {
                janela = None;
                match abrir(lugar) {
                    Ok(j) => janela = Some((lugar, j)),
                    Err(erro) => registrar(&format!("aviso de conquista: {erro}. Fica com a notificação do sistema.")),
                }
            }
            if volume {
                crate::motor::som_da_conquista(motor());
            }
            let Some((_, j)) = janela.as_mut() else {
                cartao.no_sistema();
                continue;
            };
            let feito = passar(j.as_mut(), &cartao, lugar, || {
                let mut trocar = false;
                while let Ok(p) = pedidos.try_recv() {
                    trocar |= receber(p, &mut fila) && teste;
                }
                trocar
            });
            if let Err(erro) = feito {
                registrar(&format!("aviso de conquista: {erro}"));
                cartao.no_sistema();
                janela = None;
            }
        }
        drop(janela);
        crate::sistema::soltar_memoria();
    }
}

/// Um aviso, da entrada à saída. `trocar` diz se ele deve sair já.
fn passar(janela: &mut dyn Janela, cartao: &Cartao, lugar: Lugar, mut trocar: impl FnMut() -> bool) -> Result<(), String> {
    let mut pincel = desenho::Pincel::novo(cartao);
    let mut comecou: Option<Instant> = None;
    let mut saida: Option<Instant> = None;
    let mut parado_na_escala = 0.0;
    loop {
        let inicio = *comecou.get_or_insert_with(Instant::now);
        let passou = inicio.elapsed();
        if saida.is_none() && (passou >= NA_TELA || trocar()) {
            saida = Some(Instant::now());
        }
        let saindo = saida.map(|s| s.elapsed());
        if saindo.is_some_and(|s| s >= SAINDO) {
            break;
        }
        let escala = janela.escala();
        let mexendo = saindo.is_some() || passou < ENTRADA;
        // Parado, não gasta nada: o jogo está aberto.
        if mexendo || parado_na_escala != escala {
            let (pixels, l, a) = pincel.quadro(cartao, lugar, escala, passou.as_secs_f32() * 1000.0, saindo.map(|s| s.as_secs_f32() * 1000.0));
            janela.quadro(pixels, l, a)?;
            parado_na_escala = if mexendo { 0.0 } else { escala };
        }
        janela.esperar(if mexendo { Duration::from_millis(16) } else { Duration::from_millis(100) })?;
    }
    // A janela fica vazia até o próximo.
    let (l, a) = desenho::medida(janela.escala());
    janela.quadro(&vec![0; (l * a) as usize], l, a)?;
    janela.esperar(Duration::from_millis(80))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_teste_novo_descarta_o_anterior_mas_nao_as_conquistas() {
        let c = |t: &str| Cartao::novo(Tipo::Conquista, t, "");
        let mut fila = std::collections::VecDeque::new();
        assert!(receber(Pedido::Testar(vec![c("a"), c("b")]), &mut fila));
        assert!(!receber(Pedido::Mostrar(vec![c("real")]), &mut fila));
        assert!(receber(Pedido::Testar(vec![c("c")]), &mut fila));
        assert_eq!(fila.iter().map(|(c, _)| c.titulo.as_str()).collect::<Vec<_>>(), ["real", "c"]);
    }

    #[test]
    fn lugar_desconhecido_vira_o_primeiro() {
        assert_eq!(qual_lugar("bottom-right"), 5);
        assert_eq!(qual_lugar(""), 0);
    }
}
