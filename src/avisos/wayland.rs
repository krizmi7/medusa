//! O aviso no Wayland: uma superfície da camada mais alta (layer-shell), que fica acima até de jogo em tela cheia. Quem
//! escolhe o monitor é o sistema: o que está em uso.

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use wayland_client::protocol::{wl_buffer, wl_callback, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1 as gerente_de_escala, wp_fractional_scale_v1 as escala};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1 as camadas, zwlr_layer_surface_v1 as camada};

use super::{Janela, Lugar, ALTURA, LARGURA};

#[derive(Default)]
struct Estado {
    compositor: Option<wl_compositor::WlCompositor>,
    memoria: Option<wl_shm::WlShm>,
    camadas: Option<camadas::ZwlrLayerShellV1>,
    recortes: Option<wp_viewporter::WpViewporter>,
    escalas: Option<gerente_de_escala::WpFractionalScaleManagerV1>,
    /// Em 120 avos.
    escala: Option<u32>,
    inteira: i32,
    pronta: bool,
    fechada: bool,
    /// O quadro anterior ainda não foi para a tela.
    esperando: bool,
}

/// Um pedaço de memória que o sistema também enxerga.
struct Folha {
    pixels: *mut u32,
    quantos: usize,
    folha: wl_buffer::WlBuffer,
    ocupada: Arc<AtomicBool>,
}
impl Drop for Folha {
    fn drop(&mut self) {
        self.folha.destroy();
        unsafe { libc::munmap(self.pixels.cast(), self.quantos * 4) };
    }
}

pub struct Tela {
    ligacao: Connection,
    fila: EventQueue<Estado>,
    estado: Estado,
    superficie: wl_surface::WlSurface,
    camada: camada::ZwlrLayerSurfaceV1,
    recorte: Option<wp_viewport::WpViewport>,
    fracao: Option<escala::WpFractionalScaleV1>,
    medida: (u32, u32),
    folhas: Vec<Folha>,
}

impl Tela {
    pub fn abrir(lugar: Lugar) -> Result<Tela, String> {
        let ligacao = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let mut fila = ligacao.new_event_queue::<Estado>();
        let q = fila.handle();
        ligacao.display().get_registry(&q, ());
        let mut estado = Estado { inteira: 1, ..Default::default() };
        fila.roundtrip(&mut estado).map_err(|e| e.to_string())?;
        let (Some(compositor), Some(_), Some(camadas)) = (&estado.compositor, &estado.memoria, &estado.camadas) else {
            return Err("o sistema não oferece janelas por cima das outras".into());
        };
        let superficie = compositor.create_surface(&q, ());
        // Sem lugar para o mouse: os cliques passam para o jogo.
        let nada = compositor.create_region(&q, ());
        superficie.set_input_region(Some(&nada));
        nada.destroy();
        let camada = camadas.get_layer_surface(&superficie, None, camadas::Layer::Overlay, "medusa-conquista".into(), &q, ());
        let mut borda = if lugar.embaixo { camada::Anchor::Bottom } else { camada::Anchor::Top };
        match lugar.coluna {
            0 => borda |= camada::Anchor::Left,
            2 => borda |= camada::Anchor::Right,
            _ => {}
        }
        camada.set_anchor(borda);
        camada.set_size(LARGURA as u32, ALTURA as u32);
        camada.set_exclusive_zone(-1);
        camada.set_keyboard_interactivity(camada::KeyboardInteractivity::None);
        let recorte = estado.recortes.as_ref().map(|r| r.get_viewport(&superficie, &q, ()));
        let fracao = estado.escalas.as_ref().filter(|_| recorte.is_some()).map(|e| e.get_fractional_scale(&superficie, &q, ()));
        superficie.commit();
        let mut tela = Tela { ligacao, fila, estado, superficie, camada, recorte, fracao, medida: (0, 0), folhas: Vec::new() };
        let prazo = Instant::now() + Duration::from_secs(2);
        while !tela.estado.pronta {
            tela.ouvir(prazo.saturating_duration_since(Instant::now()))?;
            if Instant::now() >= prazo {
                return Err("o sistema não respondeu".into());
            }
        }
        Ok(tela)
    }

    /// Recebe o que o sistema mandou, esperando no máximo `prazo`.
    fn ouvir(&mut self, prazo: Duration) -> Result<(), String> {
        let erro = |e: &dyn std::fmt::Display| e.to_string();
        if self.fila.dispatch_pending(&mut self.estado).map_err(|e| erro(&e))? == 0 {
            self.fila.flush().map_err(|e| erro(&e))?;
            if let Some(leitura) = self.fila.prepare_read() {
                let mut p = libc::pollfd { fd: self.ligacao.as_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                let tem = unsafe { libc::poll(&mut p, 1, prazo.as_millis().min(10_000) as i32) } > 0;
                if tem {
                    leitura.read().map_err(|e| erro(&e))?;
                }
            }
            self.fila.dispatch_pending(&mut self.estado).map_err(|e| erro(&e))?;
        }
        if self.estado.fechada { Err("o sistema fechou a janela".into()) } else { Ok(()) }
    }

    fn folha(&mut self, largura: u32, altura: u32) -> Result<Option<usize>, String> {
        if self.medida != (largura, altura) {
            self.folhas.clear();
            self.medida = (largura, altura);
        }
        if let Some(i) = self.folhas.iter().position(|f| !f.ocupada.load(Ordering::Acquire)) {
            return Ok(Some(i));
        }
        if self.folhas.len() >= 3 {
            return Ok(None);
        }
        let quantos = (largura * altura) as usize;
        let (arquivo, pixels) = unsafe {
            let numero = libc::memfd_create(c"medusa-aviso".as_ptr(), libc::MFD_CLOEXEC);
            if numero < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let arquivo = OwnedFd::from_raw_fd(numero);
            if libc::ftruncate(numero, (quantos * 4) as i64) != 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let pixels = libc::mmap(std::ptr::null_mut(), quantos * 4, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, numero, 0);
            if pixels == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error().to_string());
            }
            (arquivo, pixels.cast::<u32>())
        };
        let q = self.fila.handle();
        let ocupada = Arc::new(AtomicBool::new(false));
        let monte = self.estado.memoria.as_ref().unwrap().create_pool(arquivo.as_fd(), (quantos * 4) as i32, &q, ());
        let folha = monte.create_buffer(0, largura as i32, altura as i32, largura as i32 * 4, wl_shm::Format::Argb8888, &q, ocupada.clone());
        monte.destroy();
        self.folhas.push(Folha { pixels, quantos, folha, ocupada });
        Ok(Some(self.folhas.len() - 1))
    }
}

impl Janela for Tela {
    fn escala(&self) -> f32 {
        match (&self.fracao, self.estado.escala) {
            (Some(_), Some(e)) => (e as f32 / 120.0).clamp(1.0, 4.0),
            _ => self.estado.inteira.clamp(1, 4) as f32,
        }
    }

    fn quadro(&mut self, pixels: &[u32], largura: u32, altura: u32) -> Result<(), String> {
        let Some(i) = self.folha(largura, altura)? else { return Ok(()) };
        let folha = &self.folhas[i];
        unsafe { std::slice::from_raw_parts_mut(folha.pixels, folha.quantos) }.copy_from_slice(pixels);
        folha.ocupada.store(true, Ordering::Release);
        let q = self.fila.handle();
        match &self.recorte {
            Some(r) => r.set_destination(LARGURA as i32, ALTURA as i32),
            None => self.superficie.set_buffer_scale(self.estado.inteira.clamp(1, 4)),
        }
        self.superficie.attach(Some(&folha.folha), 0, 0);
        self.superficie.damage_buffer(0, 0, largura as i32, altura as i32);
        self.superficie.frame(&q, ());
        self.estado.esperando = true;
        self.superficie.commit();
        self.fila.flush().map_err(|e| e.to_string())
    }

    fn esperar(&mut self, prazo: Duration) -> Result<(), String> {
        let (comeco, mexendo) = (Instant::now(), self.estado.esperando);
        loop {
            self.ouvir(prazo.saturating_sub(comeco.elapsed()))?;
            let passou = comeco.elapsed();
            // O sistema pediu outro quadro. Mais de 120 por segundo não se nota aqui.
            if passou >= prazo || (mexendo && !self.estado.esperando && passou >= Duration::from_millis(8)) {
                return Ok(());
            }
            if mexendo && !self.estado.esperando {
                std::thread::sleep(Duration::from_millis(8).saturating_sub(passou));
            }
        }
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        if let Some(f) = &self.fracao {
            f.destroy();
        }
        if let Some(r) = &self.recorte {
            r.destroy();
        }
        self.camada.destroy();
        self.superficie.destroy();
        self.folhas.clear();
        let _ = self.fila.flush();
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Estado {
    fn event(estado: &mut Self, registro: &wl_registry::WlRegistry, evento: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = evento else { return };
        match interface.as_str() {
            "wl_compositor" if version >= 4 => estado.compositor = Some(registro.bind(name, version.min(6), q, ())),
            "wl_shm" => estado.memoria = Some(registro.bind(name, 1, q, ())),
            "zwlr_layer_shell_v1" => estado.camadas = Some(registro.bind(name, version.min(4), q, ())),
            "wp_viewporter" => estado.recortes = Some(registro.bind(name, 1, q, ())),
            "wp_fractional_scale_manager_v1" => estado.escalas = Some(registro.bind(name, 1, q, ())),
            _ => {}
        }
    }
}

impl Dispatch<camada::ZwlrLayerSurfaceV1, ()> for Estado {
    fn event(estado: &mut Self, camada: &camada::ZwlrLayerSurfaceV1, evento: camada::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match evento {
            camada::Event::Configure { serial, .. } => {
                camada.ack_configure(serial);
                estado.pronta = true;
            }
            camada::Event::Closed => estado.fechada = true,
            _ => {}
        }
    }
}

impl Dispatch<escala::WpFractionalScaleV1, ()> for Estado {
    fn event(estado: &mut Self, _: &escala::WpFractionalScaleV1, evento: escala::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let escala::Event::PreferredScale { scale } = evento {
            estado.escala = Some(scale);
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Estado {
    fn event(estado: &mut Self, _: &wl_surface::WlSurface, evento: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_surface::Event::PreferredBufferScale { factor } = evento {
            estado.inteira = factor;
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for Estado {
    fn event(_: &mut Self, _: &wl_buffer::WlBuffer, evento: wl_buffer::Event, ocupada: &Arc<AtomicBool>, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_buffer::Event::Release = evento {
            ocupada.store(false, Ordering::Release);
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Estado {
    fn event(estado: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        estado.esperando = false;
    }
}

delegate_noop!(Estado: wl_compositor::WlCompositor);
delegate_noop!(Estado: wl_region::WlRegion);
delegate_noop!(Estado: wl_shm_pool::WlShmPool);
delegate_noop!(Estado: ignore wl_shm::WlShm);
delegate_noop!(Estado: camadas::ZwlrLayerShellV1);
delegate_noop!(Estado: wp_viewporter::WpViewporter);
delegate_noop!(Estado: wp_viewport::WpViewport);
delegate_noop!(Estado: gerente_de_escala::WpFractionalScaleManagerV1);
