//! O aviso no X11: uma janela que o gerenciador de janelas não controla, sempre em cima. Também vale para os sistemas
//! Wayland que não deixam pôr janelas por cima das outras.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{Janela, Lugar};

pub struct Tela {
    ligacao: RustConnection,
    janela: xproto::Window,
    pincel: xproto::Gcontext,
    escala: f32,
    /// Sem quem misture as janelas, não há transparência: a janela é recortada no formato do aviso.
    recortar: bool,
    erguida: Instant,
    /// O que está na tela, para repor se outra janela passar por cima.
    ultimo: (Vec<u8>, u16, u16),
}

fn e(erro: impl std::fmt::Display) -> String {
    erro.to_string()
}

/// O monitor onde está a janela em uso, ou o principal: canto e tamanho.
fn monitor(x: &RustConnection, raiz: xproto::Window) -> Option<(i32, i32, i32, i32)> {
    let monitores = x.randr_get_monitors(raiz, true).ok()?.reply().ok()?.monitors;
    let em_uso = || {
        let nome = x.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
        let janela = x.get_property(false, raiz, nome, xproto::AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?.value32()?.next().filter(|j| *j != 0)?;
        let medida = x.get_geometry(janela).ok()?.reply().ok()?;
        let canto = x.translate_coordinates(janela, raiz, 0, 0).ok()?.reply().ok()?;
        let meio = (canto.dst_x as i32 + medida.width as i32 / 2, canto.dst_y as i32 + medida.height as i32 / 2);
        monitores.iter().find(|m| (m.x as i32..m.x as i32 + m.width as i32).contains(&meio.0) && (m.y as i32..m.y as i32 + m.height as i32).contains(&meio.1))
    };
    let m = em_uso().or_else(|| monitores.iter().find(|m| m.primary)).or(monitores.first())?;
    Some((m.x as i32, m.y as i32, m.width as i32, m.height as i32))
}

impl Tela {
    pub fn abrir(lugar: Lugar, no_wayland: bool) -> Result<Tela, String> {
        let (x, numero) = RustConnection::connect(None).map_err(e)?;
        let raiz = &x.setup().roots[numero];
        let visual = raiz
            .allowed_depths
            .iter()
            .filter(|p| p.depth == 32)
            .flat_map(|p| &p.visuals)
            .find(|v| v.class == xproto::VisualClass::TRUE_COLOR && v.red_mask == 0xff_0000)
            .ok_or("sem janelas transparentes")?
            .visual_id;
        let raiz = (raiz.root, raiz.width_in_pixels as i32, raiz.height_in_pixels as i32);
        let letras = x11rb::resource_manager::new_from_default(&x).ok().and_then(|r| r.get_value::<f32>("Xft.dpi", "").ok().flatten());
        let escala = letras.map_or(1.0, |l| l / 96.0).clamp(1.0, 4.0);
        let (mx, my, ml, ma) = monitor(&x, raiz.0).unwrap_or((0, 0, raiz.1, raiz.2));
        let (l, a) = super::desenho::medida(escala);
        let px = mx + (ml - l as i32) * lugar.coluna as i32 / 2;
        let py = if lugar.embaixo { my + ma - a as i32 } else { my };

        let (janela, cores, pincel) = (x.generate_id().map_err(e)?, x.generate_id().map_err(e)?, x.generate_id().map_err(e)?);
        x.create_colormap(xproto::ColormapAlloc::NONE, cores, raiz.0, visual).map_err(e)?;
        let jeito = xproto::CreateWindowAux::new().override_redirect(1).background_pixel(0).border_pixel(0).colormap(cores).event_mask(xproto::EventMask::EXPOSURE);
        x.create_window(32, janela, raiz.0, px as i16, py as i16, l as u16, a as u16, 0, xproto::WindowClass::INPUT_OUTPUT, visual, &jeito).map_err(e)?.check().map_err(e)?;
        x.create_gc(pincel, janela, &Default::default()).map_err(e)?;
        let nome = |n: &str| x.intern_atom(false, n.as_bytes()).map_err(e)?.reply().map(|r| r.atom).map_err(e);
        x.change_property32(xproto::PropMode::REPLACE, janela, nome("_NET_WM_WINDOW_TYPE")?, xproto::AtomEnum::ATOM, &[nome("_NET_WM_WINDOW_TYPE_NOTIFICATION")?]).map_err(e)?;
        x.change_property8(xproto::PropMode::REPLACE, janela, xproto::AtomEnum::WM_CLASS, xproto::AtomEnum::STRING, b"medusa-conquista\0medusa-conquista\0").map_err(e)?;
        // Sem lugar para o mouse: os cliques passam para o jogo.
        x.shape_rectangles(shape::SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, janela, 0, 0, &[]).map_err(e)?.check().map_err(e)?;
        let dono = x.get_selection_owner(nome(&format!("_NET_WM_CM_S{numero}"))?).map_err(e)?.reply().map_err(e)?.owner;
        let mut tela = Tela { ligacao: x, janela, pincel, escala, recortar: dono == 0 && !no_wayland, erguida: Instant::now(), ultimo: (Vec::new(), 0, 0) };
        if tela.recortar {
            tela.recorte(&[], 0)?;
        }
        tela.ligacao.map_window(janela).map_err(e)?;
        tela.erguer()?;
        Ok(tela)
    }

    fn erguer(&mut self) -> Result<(), String> {
        self.erguida = Instant::now();
        self.ligacao.configure_window(self.janela, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE)).map_err(e)?;
        self.ligacao.flush().map_err(e)
    }

    fn repor(&self) -> Result<(), String> {
        let (bytes, largura, altura) = &self.ultimo;
        if !bytes.is_empty() {
            self.ligacao.put_image(xproto::ImageFormat::Z_PIXMAP, self.janela, self.pincel, *largura, *altura, 0, 0, 0, 32, bytes).map_err(e)?;
        }
        self.ligacao.flush().map_err(e)
    }

    fn recorte(&self, pixels: &[u32], largura: usize) -> Result<(), String> {
        let mut faixas = Vec::new();
        for (y, linha) in pixels.chunks_exact(largura.max(1)).enumerate() {
            let mut x = 0;
            while x < largura {
                let forte = linha[x] >> 24 >= 128;
                let fim = linha[x..].iter().position(|p| (p >> 24 >= 128) != forte).map_or(largura, |n| x + n);
                if forte {
                    faixas.push(xproto::Rectangle { x: x as i16, y: y as i16, width: (fim - x) as u16, height: 1 });
                }
                x = fim;
            }
        }
        self.ligacao.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, xproto::ClipOrdering::YX_BANDED, self.janela, 0, 0, &faixas).map_err(e)?;
        Ok(())
    }
}

impl Janela for Tela {
    fn escala(&self) -> f32 {
        self.escala
    }

    fn quadro(&mut self, pixels: &[u32], largura: u32, altura: u32) -> Result<(), String> {
        if self.recortar {
            self.recorte(pixels, largura as usize)?;
        }
        self.ultimo = (pixels.iter().flat_map(|p| p.to_le_bytes()).collect(), largura as u16, altura as u16);
        self.repor()?;
        // Um jogo em tela cheia pode ter passado por cima.
        if self.erguida.elapsed() > Duration::from_millis(500) {
            self.erguer()?;
        }
        self.ligacao.sync().map_err(e)
    }

    fn esperar(&mut self, prazo: Duration) -> Result<(), String> {
        std::thread::sleep(prazo);
        if self.erguida.elapsed() > Duration::from_millis(500) {
            self.erguer()?;
        }
        let mut descoberta = false;
        while let Some(evento) = self.ligacao.poll_for_event().map_err(e)? {
            descoberta |= matches!(evento, x11rb::protocol::Event::Expose(_));
        }
        if descoberta { self.repor() } else { Ok(()) }
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        let _ = self.ligacao.destroy_window(self.janela);
        let _ = self.ligacao.flush();
    }
}
