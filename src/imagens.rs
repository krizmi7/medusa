//! Capas e outras imagens. Cada uma é reduzida ao tamanho em que aparece antes de ir para a placa de vídeo, e sai da
//! memória pouco depois de sair da tela: é o que mais economiza memória aqui.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions, Vec2};

const TRABALHADORES: usize = 6;
/// Fora da tela por este tempo, a textura é solta.
const DESCANSO: Duration = Duration::from_secs(12);
/// Um endereço que falhou só é tentado de novo depois disto.
const CASTIGO: Duration = Duration::from_secs(60);
const MAIOR_ARQUIVO: u64 = 24 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Chave {
    origem: Arc<str>,
    largura: u32,
    altura: u32,
    /// Que parte fica quando sobra altura: 0 é o alto, 50 o meio.
    corte: u8,
}

struct Pronta {
    textura: TextureHandle,
    usada: Instant,
    chegou: Instant,
    /// Só nas imagens que se mexem: o arquivo, para ler quadro a quadro.
    animada: Option<Arc<Vec<u8>>>,
    tocando: Option<Tocando>,
}

/// Uma imagem animada na tela. Só um quadro fica pronto por vez, então uma animação comprida não enche a memória; e, fora
/// da tela, ninguém pega o quadro pronto e a leitura fica parada.
struct Tocando {
    quadros: Receiver<(ColorImage, Duration)>,
    proximo: Instant,
}

/// Quantas imagens se mexem ao mesmo tempo.
const MAIS_ANIMADAS: usize = 6;

/// A imagem e, se ela se mexe, o arquivo dela.
type Resultado = (Chave, Option<(ColorImage, Option<Arc<Vec<u8>>>)>);

struct Fila {
    pedidos: Mutex<Vec<Chave>>,
    chegou: Condvar,
}

pub struct Imagens {
    prontas: HashMap<Chave, Pronta>,
    pedidas: HashSet<Chave>,
    falhas: HashMap<Arc<str>, Instant>,
    /// A cor média de cada imagem que já apareceu.
    cores: HashMap<Arc<str>, egui::Color32>,
    fila: Arc<Fila>,
    saida: Receiver<Resultado>,
    faxina: Instant,
}

/// O que dá para desenhar agora.
pub enum Foto {
    /// A textura, o tamanho dela e o quanto já apareceu (0 a 1).
    Pronta(egui::TextureId, Vec2, f32),
    Carregando,
    Falhou,
}

/// Corte do fundo da tela cheia: 60% para o lado e 30% para baixo.
pub const DE_PERTO: u8 = 200;

impl Imagens {
    /// Quantas ainda não chegaram.
    pub fn faltam(&self) -> usize {
        self.pedidas.len()
    }

    pub fn nova(tela: &egui::Context, cache: PathBuf) -> Imagens {
        let (entrega, saida) = mpsc::channel();
        let fila = Arc::new(Fila { pedidos: Mutex::default(), chegou: Condvar::new() });
        let _ = std::fs::create_dir_all(&cache);
        let ajustes = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .max_idle_connections(2 * TRABALHADORES)
            .max_idle_connections_per_host(TRABALHADORES)
            .build();
        let rede = crate::nucleo::dns::agente(ajustes);
        for _ in 0..TRABALHADORES {
            let (fila, entrega, tela, cache, rede) = (Arc::downgrade(&fila), entrega.clone(), tela.clone(), cache.clone(), rede.clone());
            std::thread::spawn(move || trabalhar(fila, entrega, tela, cache, rede));
        }
        Imagens { prontas: HashMap::new(), pedidas: HashSet::new(), falhas: HashMap::new(), cores: HashMap::new(), fila, saida, faxina: Instant::now() }
    }

    /// Chamado uma vez por quadro.
    pub fn receber(&mut self, tela: &egui::Context) {
        while let Ok((chave, foto)) = self.saida.try_recv() {
            self.pedidas.remove(&chave);
            match foto {
                Some((foto, animada)) => {
                    if foto.width() >= 400 {
                        self.cores.insert(chave.origem.clone(), media(&foto));
                    }
                    let textura = tela.load_texture("foto", foto, TextureOptions::LINEAR);
                    let agora = Instant::now();
                    self.prontas.insert(chave, Pronta { textura, usada: agora, chegou: agora, animada, tocando: None });
                }
                None => {
                    self.falhas.insert(chave.origem, Instant::now());
                }
            }
        }
        if self.faxina.elapsed() > Duration::from_secs(3) {
            self.faxina = Instant::now();
            self.prontas.retain(|_, p| p.usada.elapsed() < DESCANSO);
            self.falhas.retain(|_, quando| quando.elapsed() < CASTIGO);
            if !self.prontas.is_empty() {
                tela.request_repaint_after(DESCANSO);
            }
        }
    }

    /// A cor média de uma imagem grande que já foi mostrada.
    pub fn cor_de(&self, origem: &str) -> Option<egui::Color32> {
        self.cores.get(origem).copied()
    }

    /// A imagem para um espaço de `tamanho` (em pontos). Ela preenche o espaço; o que sobra é cortado.
    pub fn pegar(&mut self, tela: &egui::Context, origem: &str, tamanho: Vec2) -> Foto {
        self.buscar(tela, origem, tamanho, true, 50)
    }

    /// Como `pegar`, escolhendo a parte que fica quando a imagem é alta demais (0 é o alto, 50 o meio).
    pub fn pegar_com_corte(&mut self, tela: &egui::Context, origem: &str, tamanho: Vec2, corte: u8) -> Foto {
        self.buscar(tela, origem, tamanho, true, corte)
    }

    /// Como `pegar`, mas a imagem inteira cabe no espaço (logotipos).
    pub fn inteira(&mut self, tela: &egui::Context, origem: &str, tamanho: Vec2) -> Foto {
        self.buscar(tela, origem, tamanho, false, 50)
    }

    fn buscar(&mut self, tela: &egui::Context, origem: &str, tamanho: Vec2, preencher: bool, corte: u8) -> Foto {
        let escala = tela.pixels_per_point();
        // De 8 em 8 pixels: mexer no tamanho da janela não refaz todas as capas a cada quadro.
        let arredondar = |v: f32| ((v * escala / 8.0).ceil() as u32).max(1) * 8;
        let (largura, altura) = (arredondar(tamanho.x), arredondar(tamanho.y));
        let chave = Chave { origem: origem.into(), largura, altura: if preencher { altura } else { altura | 1 }, corte };
        let tocando = self.prontas.values().filter(|p| p.tocando.is_some()).count();
        if let Some(pronta) = self.prontas.get_mut(&chave) {
            pronta.usada = Instant::now();
            pronta.andar(tela, &chave, tocando < MAIS_ANIMADAS);
            let quanto = (pronta.chegou.elapsed().as_secs_f32() / 0.18).min(1.0);
            if quanto < 1.0 {
                tela.request_repaint();
            }
            return Foto::Pronta(pronta.textura.id(), pronta.textura.resolution_vec2(), quanto);
        }
        if self.falhas.contains_key(&chave.origem) {
            return Foto::Falhou;
        }
        // Enquanto a nova não chega, serve a mesma imagem em outro tamanho.
        let provisoria = self.prontas.iter().find(|(c, _)| c.origem == chave.origem).map(|(_, p)| (p.textura.id(), p.textura.resolution_vec2()));
        if self.pedidas.insert(chave.clone()) {
            let mut pedidos = self.fila.pedidos.lock().unwrap();
            pedidos.push(chave);
            // Rolando rápido, o que ficou para trás não precisa mais ser aberto.
            if pedidos.len() > 160 {
                for velho in pedidos.drain(..40) {
                    self.pedidas.remove(&velho);
                }
            }
            drop(pedidos);
            self.fila.chegou.notify_one();
        }
        provisoria.map_or(Foto::Carregando, |(id, medida)| Foto::Pronta(id, medida, 1.0))
    }
}

impl Pronta {
    /// Troca o quadro de uma imagem animada quando chega a hora.
    fn andar(&mut self, tela: &egui::Context, chave: &Chave, tem_lugar: bool) {
        let Some(arquivo) = &self.animada else { return };
        if self.tocando.is_none() && tem_lugar {
            let (entrega, quadros) = mpsc::sync_channel(1);
            let (arquivo, chave) = (arquivo.clone(), chave.clone());
            std::thread::spawn(move || tocar(&arquivo, &chave, entrega));
            self.tocando = Some(Tocando { quadros, proximo: Instant::now() });
        }
        let Some(t) = &mut self.tocando else { return };
        let agora = Instant::now();
        if t.proximo <= agora {
            match t.quadros.try_recv() {
                Ok((foto, tempo)) => {
                    self.textura.set(foto, TextureOptions::LINEAR);
                    t.proximo = (t.proximo + tempo).max(agora);
                }
                Err(mpsc::TryRecvError::Empty) => t.proximo = agora + Duration::from_millis(15),
                // Arquivo com defeito no meio: fica parada no último quadro.
                Err(mpsc::TryRecvError::Disconnected) => {
                    (self.animada, self.tocando) = (None, None);
                    return;
                }
            }
        }
        tela.request_repaint_after(t.proximo.saturating_duration_since(agora));
    }
}

/// Os quadros de uma imagem animada; nada, se ela tem um quadro só.
fn quadros(bytes: &[u8]) -> Option<image::Frames<'_>> {
    use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
    use image::AnimationDecoder;
    let leitor = std::io::Cursor::new(bytes);
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => {
            let quadros = || GifDecoder::new(leitor.clone()).map(|d| d.into_frames()).ok();
            (quadros()?.take(2).filter(|q| q.is_ok()).count() == 2).then(quadros)?
        }
        image::ImageFormat::WebP => WebPDecoder::new(leitor).ok().filter(|d| d.has_animation()).map(|d| d.into_frames()),
        _ => None,
    }
}

fn tocar(bytes: &[u8], chave: &Chave, entrega: mpsc::SyncSender<(ColorImage, Duration)>) {
    loop {
        let Some(todos) = quadros(bytes) else { return };
        let mut algum = false;
        for quadro in todos {
            let Ok(quadro) = quadro else { break };
            // Sem tempo marcado (ou marcado com quase nada), os navegadores usam um décimo de segundo.
            let tempo = Duration::from(quadro.delay());
            let tempo = if tempo < Duration::from_millis(20) { Duration::from_millis(100) } else { tempo };
            let foto = ajustar(quadro.into_buffer().into(), chave, image::imageops::FilterType::Triangle).into_rgba8();
            let foto = ColorImage::from_rgba_unmultiplied([foto.width() as usize, foto.height() as usize], &foto);
            if entrega.send((foto, tempo)).is_err() {
                return;
            }
            algum = true;
        }
        if !algum {
            return;
        }
    }
}

fn media(foto: &ColorImage) -> egui::Color32 {
    let (mut soma, mut n) = ([0u64; 3], 0u64);
    for p in foto.pixels().iter().step_by(97) {
        soma = [soma[0] + p.r() as u64, soma[1] + p.g() as u64, soma[2] + p.b() as u64];
        n += 1;
    }
    let v = |i: usize| (soma[i] / n.max(1)) as u8;
    egui::Color32::from_rgb(v(0), v(1), v(2))
}

fn trabalhar(fila: std::sync::Weak<Fila>, entrega: Sender<Resultado>, tela: egui::Context, cache: PathBuf, rede: ureq::Agent) {
    loop {
        let Some(fila) = fila.upgrade() else { return };
        let chave = {
            let mut pedidos = fila.pedidos.lock().unwrap();
            if pedidos.is_empty() {
                pedidos = fila.chegou.wait_timeout(pedidos, Duration::from_secs(2)).unwrap().0;
            }
            // O último pedido é o que está na tela agora.
            pedidos.pop()
        };
        drop(fila);
        let Some(chave) = chave else { continue };
        let comecou = Instant::now();
        let foto = abrir(&chave, &cache, &rede);
        crate::teste::imagem(&chave.origem, comecou.elapsed(), foto.is_some());
        if entrega.send((chave, foto)).is_err() {
            return;
        }
        tela.request_repaint();
    }
}

fn ler(origem: &str, cache: &std::path::Path, rede: &ureq::Agent) -> Option<Vec<u8>> {
    if let Some(caminho) = origem.strip_prefix("local:") {
        let caminho = percent_encoding::percent_decode_str(caminho).decode_utf8_lossy().into_owned();
        // Só arquivos de imagem são abertos como imagem; endereço de rede (//servidor) não.
        if caminho.starts_with("//") || std::fs::metadata(&caminho).ok()?.len() > MAIOR_ARQUIVO {
            return None;
        }
        return std::fs::read(caminho).ok();
    }
    if !origem.starts_with("http") {
        return None;
    }
    let guardada = cache.join(sha1_smol::Sha1::from(origem).digest().to_string());
    if let Ok(bytes) = std::fs::read(&guardada) {
        return Some(bytes);
    }
    let resposta = rede.get(origem).call().inspect_err(|e| crate::teste::imagem_falhou(origem, &e.to_string())).ok()?;
    let mut bytes = Vec::new();
    resposta.into_body().into_reader().take(MAIOR_ARQUIVO).read_to_end(&mut bytes).ok()?;
    crate::nucleo::rede::chegou();
    if image::guess_format(&bytes).is_ok() {
        let parcial = guardada.with_extension(format!("{:?}", std::thread::current().id()).replace(|c: char| !c.is_alphanumeric(), ""));
        if std::fs::write(&parcial, &bytes).is_ok() {
            let _ = crate::so::renomear(&parcial, &guardada);
        }
    }
    Some(bytes)
}

/// Abre qualquer formato que as lojas usam.
pub fn decifrar(bytes: &[u8]) -> Option<image::DynamicImage> {
    if image::guess_format(bytes).ok()? != image::ImageFormat::Avif {
        return image::load_from_memory(bytes).ok();
    }
    use avif_decode::Image::*;
    let (l, a, cores): (usize, usize, Vec<u8>) = match avif_decode::Decoder::from_avif(bytes).ok()?.to_image().ok()? {
        Rgb8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, 255]).collect()),
        Rgba8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()),
        Rgb16(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, u16::MAX].map(|c| (c >> 8) as u8)).collect()),
        Rgba16(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b, p.a].map(|c| (c >> 8) as u8)).collect()),
        Gray8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.value(), p.value(), p.value(), 255]).collect()),
        Gray16(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [(p.value() >> 8) as u8; 3].into_iter().chain([255])).collect()),
    };
    image::RgbaImage::from_raw(l as u32, a as u32, cores).map(image::DynamicImage::ImageRgba8)
}

fn abrir(chave: &Chave, cache: &std::path::Path, rede: &ureq::Agent) -> Option<(ColorImage, Option<Arc<Vec<u8>>>)> {
    // "cinza:" na frente do endereço: a imagem sem cores (conquistas que faltam).
    let cinza = chave.origem.strip_prefix("cinza:");
    // "pedra:": sem cores e escura, como uma pedra (o que falta baixar).
    let pedra = chave.origem.strip_prefix("pedra:");
    let bytes = ler(cinza.or(pedra).unwrap_or(&chave.origem), cache, rede)?;
    let foto = decifrar(&bytes)?;
    // Miniaturas e imagens sem cor ficam paradas.
    let animada = (chave.largura >= 48 && chave.altura >= 48 && cinza.or(pedra).is_none() && quadros(&bytes).is_some()).then(|| Arc::new(bytes));
    let foto = ajustar(foto, chave, image::imageops::FilterType::CatmullRom);
    let mut foto = foto.into_rgba8();
    if cinza.or(pedra).is_some() {
        for p in foto.pixels_mut() {
            let mut v = (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8;
            if pedra.is_some() {
                v = (v * 126 + 13 * 256) >> 8;
            }
            (p[0], p[1], p[2]) = (v as u8, v as u8, v as u8);
        }
    }
    Some((ColorImage::from_rgba_unmultiplied([foto.width() as usize, foto.height() as usize], &foto), animada))
}

/// Recorta e reduz a imagem para o espaço em que ela aparece.
fn ajustar(foto: image::DynamicImage, chave: &Chave, filtro: image::imageops::FilterType) -> image::DynamicImage {
    let (largura, altura) = (chave.largura, chave.altura & !1);
    if chave.altura & 1 == 0 {
        // Preenche o espaço, mas nunca aumenta: a placa de vídeo faz isso sem gastar memória.
        let escala = (largura as f32 / foto.width() as f32).max(altura as f32 / foto.height() as f32);
        let (corte_l, corte_a) = ((largura as f32 / escala).round() as u32, (altura as f32 / escala).round() as u32);
        let (corte_l, corte_a) = (corte_l.clamp(1, foto.width()), corte_a.clamp(1, foto.height()));
        let (de_lado, de_pe) = if chave.corte == DE_PERTO { (60, 30) } else { (50, chave.corte as u32) };
        let recorte = foto.crop_imm((foto.width() - corte_l) * de_lado / 100, (foto.height() - corte_a) * de_pe / 100, corte_l, corte_a);
        drop(foto);
        if escala < 1.0 { recorte.resize_exact(largura, altura, filtro) } else { recorte }
    } else if foto.width() > largura || foto.height() > altura {
        foto.resize(largura, altura, filtro)
    } else {
        foto
    }
}

/// Desenho em SVG numa textura branca, que recebe a cor na hora de desenhar.
pub fn desenhar_svg(svg: &str, largura: u32, altura: u32) -> ColorImage {
    use resvg::{tiny_skia, usvg};
    let vazio = || ColorImage::filled([1, 1], egui::Color32::TRANSPARENT);
    let Ok(arvore) = usvg::Tree::from_str(svg, &usvg::Options::default()) else { return vazio() };
    let Some(mut tela) = tiny_skia::Pixmap::new(largura.max(1), altura.max(1)) else { return vazio() };
    let medida = arvore.size();
    let escala = tiny_skia::Transform::from_scale(largura as f32 / medida.width(), altura as f32 / medida.height());
    resvg::render(&arvore, escala, &mut tela.as_mut());
    ColorImage::from_rgba_premultiplied([largura as usize, altura as usize], tela.data())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn gif(n: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut g = image::codecs::gif::GifEncoder::new(&mut bytes);
        for i in 0..n {
            let quadro = image::RgbaImage::from_pixel(64, 48, image::Rgba([i * 100, 0, 0, 255]));
            g.encode_frame(image::Frame::from_parts(quadro, 0, 0, image::Delay::from_numer_denom_ms(50, 1))).unwrap();
        }
        drop(g);
        bytes
    }

    #[test]
    fn abre_avif() {
        // Uma imagem nossa, de 64 por 32: metade vermelha, metade azul.
        let foto = decifrar(include_bytes!("../testes/dados/imagens/duas-cores.avif")).unwrap().into_rgba8();
        assert_eq!(foto.dimensions(), (64, 32));
        let (e, d) = (foto.get_pixel(10, 16), foto.get_pixel(54, 16));
        assert!(e[0] > 200 && e[2] < 60 && d[2] > 200 && d[0] < 60, "{e:?} {d:?}");
    }

    #[test]
    fn imagem_animada_vem_quadro_a_quadro() {
        assert!(quadros(&gif(1)).is_none());
        assert!(quadros(b"isto nao e uma imagem").is_none());
        let chave = Chave { origem: "x".into(), largura: 32, altura: 24, corte: 50 };
        let (entrega, chegada) = mpsc::sync_channel(1);
        let bytes = gif(3);
        let t = std::thread::spawn(move || tocar(&bytes, &chave, entrega));
        // Três quadros e volta ao começo.
        let tons: Vec<u8> = (0..4).map(|_| chegada.recv().unwrap()).map(|(foto, tempo)| {
            assert_eq!((foto.resolution(), tempo), ([32, 24], Duration::from_millis(50)));
            foto.pixels()[0].r()
        }).collect();
        assert!(tons[0] < tons[1] && tons[1] < tons[2] && tons[3] == tons[0]);
        drop(chegada);
        t.join().unwrap();
    }
}
