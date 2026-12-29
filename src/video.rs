//! Trailers: baixa o vídeo em pedaços (HLS com MP4 fragmentado), abre a imagem (H.264) e, com o som
//! ligado, o áudio (AAC). Poucos quadros ficam na memória de cada vez.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions, Vec2};
use openh264::decoder::{DecodeOptions, Decoder, Flush};
use openh264::formats::YUVSource;

/// Quadros prontos à espera da vez.
const FILA: usize = 5;
const MAIOR_PEDACO: u64 = 48 << 20;
/// Pedaços guardados em disco, para o trailer poder repetir sem baixar de novo.
const GUARDADOS: u64 = 300 << 20;

// ---- o que a tela usa ----------------------------------------------------------------------------

pub struct Tocador {
    comum: Arc<Comum>,
    textura: Option<TextureHandle>,
    com_som: bool,
    pub endereco: String,
    pub altura: u32,
}

struct Comum {
    estado: Mutex<Estado>,
    mudou: Condvar,
    parar: AtomicBool,
    endereco: String,
    pasta: PathBuf,
    rede: ureq::Agent,
    tela: egui::Context,
}

#[derive(Default)]
struct Estado {
    quadros: VecDeque<(f64, ColorImage)>,
    /// Posição do último quadro mostrado e quando ela começou a andar.
    base: f64,
    desde: Option<Instant>,
    pausado: bool,
    mudo: bool,
    duracao: f64,
    /// Muda a cada pulo; o que é de antes não vale mais.
    vez: u64,
    pulo: f64,
    /// Onde baixar o som (o endereço da lista dele).
    som: Option<String>,
    erro: bool,
}

impl Estado {
    fn agora(&self) -> f64 {
        self.base + self.desde.map_or(0.0, |d| d.elapsed().as_secs_f64())
    }
}

impl Comum {
    fn olhar(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn acabou(&self) -> bool {
        self.parar.load(Ordering::Relaxed)
    }
}

impl Tocador {
    /// `altura`: a do espaço na tela, em pixels; escolhe a qualidade.
    pub fn novo(tela: &egui::Context, pasta: &Path, endereco: &str, altura: u32, inicio: f64, pausado: bool, mudo: bool) -> Tocador {
        let rede = crate::nucleo::dns::agente(ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).build());
        let comum = Arc::new(Comum {
            estado: Mutex::new(Estado { pausado, mudo, base: inicio, pulo: inicio, ..Default::default() }),
            mudou: Condvar::new(),
            parar: AtomicBool::new(false),
            endereco: endereco.into(),
            pasta: pasta.join("trailers"),
            rede,
            tela: tela.clone(),
        });
        let c = comum.clone();
        std::thread::spawn(move || {
            if tocar_imagem(&c, altura).is_none() && !c.acabou() {
                c.olhar().erro = true;
                c.tela.request_repaint();
            }
        });
        let mut t = Tocador { comum, textura: None, com_som: false, endereco: endereco.into(), altura };
        if !mudo {
            t.ligar_som();
        }
        t
    }

    /// Uma vez por quadro da tela. Devolve a imagem de agora, se já houver.
    pub fn imagem(&mut self) -> Option<(egui::TextureId, Vec2)> {
        let mut e = self.comum.olhar();
        let agora = e.agora();
        let mut nova = None;
        // Depois de abrir ou pular, o relógio só anda quando o primeiro quadro chega.
        if e.desde.is_none() {
            if self.textura.is_none() || !e.pausado || e.quadros.front().is_some_and(|q| (q.0 - e.base).abs() > 0.5) {
                if let Some(q) = e.quadros.pop_front() {
                    e.base = q.0;
                    nova = Some(q.1);
                    if !e.pausado {
                        e.desde = Some(Instant::now());
                    }
                }
            }
        } else {
            while e.quadros.front().is_some_and(|q| q.0 <= agora + 0.004) {
                nova = e.quadros.pop_front().map(|q| q.1);
            }
            if e.quadros.is_empty() && nova.is_none() {
                // A internet não acompanhou: espera sem pular nada.
                e.base = agora;
                e.desde = None;
            }
        }
        let proximo = e.quadros.front().map(|q| (q.0 - e.agora()).max(0.0));
        let andando = !e.pausado;
        drop(e);
        if let Some(q) = nova {
            self.comum.mudou.notify_all();
            match &mut self.textura {
                Some(t) => t.set(q, TextureOptions::LINEAR),
                None => self.textura = Some(self.comum.tela.load_texture("trailer", q, TextureOptions::LINEAR)),
            }
        }
        if andando {
            let espera = proximo.map_or(0.03, |s| s.min(0.2));
            self.comum.tela.request_repaint_after(Duration::from_secs_f64(espera));
        }
        self.textura.as_ref().map(|t| (t.id(), t.resolution_vec2()))
    }

    pub fn posicao(&self) -> f64 {
        let e = self.comum.olhar();
        e.agora().clamp(0.0, e.duracao.max(0.0))
    }
    pub fn duracao(&self) -> f64 {
        self.comum.olhar().duracao
    }
    pub fn pausado(&self) -> bool {
        self.comum.olhar().pausado
    }
    pub fn mudo(&self) -> bool {
        self.comum.olhar().mudo
    }
    pub fn tem_som(&self) -> bool {
        self.comum.olhar().som.is_some()
    }
    pub fn esperando(&self) -> bool {
        let e = self.comum.olhar();
        e.desde.is_none() && !e.pausado && !e.erro
    }
    pub fn falhou(&self) -> bool {
        self.comum.olhar().erro
    }

    pub fn pausar(&mut self, sim: bool) {
        let mut e = self.comum.olhar();
        if e.pausado == sim {
            return;
        }
        e.base = e.agora();
        e.desde = None;
        e.pausado = sim;
        drop(e);
        self.comum.mudou.notify_all();
        self.comum.tela.request_repaint();
    }

    pub fn pular(&mut self, para: f64) {
        let mut e = self.comum.olhar();
        let para = para.clamp(0.0, (e.duracao - 0.1).max(0.0));
        e.quadros.clear();
        e.base = para;
        e.pulo = para;
        e.desde = None;
        e.vez += 1;
        drop(e);
        self.comum.mudou.notify_all();
        self.comum.tela.request_repaint();
    }

    pub fn emudecer(&mut self, sim: bool) {
        self.comum.olhar().mudo = sim;
        self.comum.mudou.notify_all();
        if !sim {
            self.ligar_som();
        }
    }

    fn ligar_som(&mut self) {
        if !std::mem::replace(&mut self.com_som, true) {
            let c = self.comum.clone();
            std::thread::spawn(move || tocar_som(&c));
        }
    }
}

impl Drop for Tocador {
    fn drop(&mut self) {
        self.comum.parar.store(true, Ordering::Relaxed);
        self.comum.mudou.notify_all();
    }
}

// ---- baixar --------------------------------------------------------------------------------------

/// Um endereço escrito dentro de uma lista, a partir do endereço dela.
fn juntar(base: &str, outro: &str) -> String {
    if outro.starts_with("http") {
        return outro.into();
    }
    let sem_busca = base.split('?').next().unwrap_or(base);
    if let Some(raiz) = outro.strip_prefix('/') {
        let fim = sem_busca.find("://").and_then(|i| sem_busca[i + 3..].find('/').map(|j| i + 3 + j)).unwrap_or(sem_busca.len());
        return format!("{}/{raiz}", &sem_busca[..fim]);
    }
    format!("{}/{outro}", sem_busca.rsplit_once('/').map_or(sem_busca, |p| p.0))
}

/// O valor de um atributo: URI="…" ou RESOLUTION=1280x720.
fn valor<'a>(linha: &'a str, nome: &str) -> Option<&'a str> {
    let i = linha.match_indices(nome).map(|(i, _)| i).find(|i| *i == 0 || matches!(linha.as_bytes()[i - 1], b',' | b':'))?;
    let resto = linha[i + nome.len()..].strip_prefix('=')?;
    match resto.strip_prefix('"') {
        Some(r) => r.split('"').next(),
        None => resto.split(',').next(),
    }
}

/// Da lista principal: o vídeo na qualidade certa e o som.
fn escolher(lista: &str, base: &str, altura: u32) -> Option<(String, Option<String>)> {
    let mut videos: Vec<(u32, &str)> = Vec::new();
    let mut linhas = lista.lines().map(str::trim);
    let mut som = None;
    while let Some(l) = linhas.next() {
        if let Some(l) = l.strip_prefix("#EXT-X-MEDIA:") {
            if valor(l, "TYPE") == Some("AUDIO") {
                som = som.or(valor(l, "URI").map(|u| juntar(base, u)));
            }
        } else if let Some(l) = l.strip_prefix("#EXT-X-STREAM-INF:") {
            let a = valor(l, "RESOLUTION").and_then(|r| r.split_once('x')).and_then(|r| r.1.parse().ok()).unwrap_or(0);
            let serve = valor(l, "CODECS").is_none_or(|c| c.contains("avc1"));
            let endereco = linhas.by_ref().find(|l| !l.is_empty() && !l.starts_with('#'))?;
            if serve && a <= 1080 {
                videos.push((a, endereco));
            }
        }
    }
    if videos.is_empty() {
        // Já é a lista de um vídeo só.
        return lista.contains("#EXTINF").then(|| (base.to_string(), None));
    }
    videos.sort();
    let certo = videos.iter().find(|v| v.0 + 40 >= altura).or(videos.last())?;
    Some((juntar(base, certo.1), som))
}

struct Pedacos {
    inicio: String,
    /// Quando começa e onde está cada pedaço.
    lista: Vec<(f64, String)>,
    duracao: f64,
}

fn ler_lista(texto: &str, base: &str) -> Option<Pedacos> {
    let mut p = Pedacos { inicio: String::new(), lista: Vec::new(), duracao: 0.0 };
    let mut dura = 0.0;
    for l in texto.lines().map(str::trim) {
        if let Some(l) = l.strip_prefix("#EXT-X-MAP:") {
            p.inicio = juntar(base, valor(l, "URI")?);
        } else if let Some(l) = l.strip_prefix("#EXTINF:") {
            dura = l.split(',').next()?.trim().parse().ok()?;
        } else if !l.is_empty() && !l.starts_with('#') {
            p.lista.push((p.duracao, juntar(base, l)));
            p.duracao += dura;
        }
    }
    (!p.inicio.is_empty() && !p.lista.is_empty()).then_some(p)
}

fn baixar(c: &Comum, endereco: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let guardado = c.pasta.join(sha1_smol::Sha1::from(endereco).digest().to_string());
    if let Ok(b) = std::fs::read(&guardado) {
        return Some(b);
    }
    for tentativa in 0..3u64 {
        if c.acabou() {
            return None;
        }
        let mut b = Vec::new();
        let ok = c.rede.get(endereco).call().ok().and_then(|r| r.into_body().into_reader().take(MAIOR_PEDACO).read_to_end(&mut b).ok()).is_some();
        if ok && !b.is_empty() {
            let _ = std::fs::create_dir_all(&c.pasta);
            let parcial = guardado.with_extension("parte");
            if std::fs::write(&parcial, &b).is_ok() {
                let _ = std::fs::rename(&parcial, &guardado);
            }
            return Some(b);
        }
        std::thread::sleep(Duration::from_millis(400 * (tentativa + 1)));
    }
    None
}

/// Os pedaços mais velhos saem quando passam do limite.
fn faxina(pasta: &Path) {
    let mut arquivos: Vec<_> = std::fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|a| a.metadata().ok().map(|m| (m.modified().ok(), m.len(), a.path()))).collect();
    arquivos.sort();
    let mut total: u64 = arquivos.iter().map(|a| a.1).sum();
    for (_, tamanho, caminho) in arquivos {
        if total <= GUARDADOS {
            break;
        }
        total -= tamanho;
        let _ = std::fs::remove_file(caminho);
    }
}

/// Baixa os pedaços em ordem, um à frente. Largar o recebedor encerra.
fn em_ordem(c: &Arc<Comum>, p: &Pedacos, desde: usize) -> Receiver<Option<Vec<u8>>> {
    let (manda, recebe) = mpsc::sync_channel(1);
    let enderecos: Vec<String> = p.lista[desde..].iter().map(|p| p.1.clone()).collect();
    let c = c.clone();
    std::thread::spawn(move || {
        for e in enderecos {
            let b = baixar(&c, &e);
            let falhou = b.is_none();
            if manda.send(b).is_err() || falhou {
                return;
            }
        }
    });
    recebe
}

// ---- MP4 fragmentado -----------------------------------------------------------------------------

/// Como abrir o que vem nos pedaços.
#[derive(Default, Debug)]
struct Cabecalho {
    escala: u32,
    /// Vídeo: SPS e PPS já no formato que o decodificador lê.
    parametros: Vec<u8>,
    /// Bytes que dizem o tamanho de cada parte do vídeo.
    medida: usize,
    /// Áudio: a configuração do AAC.
    aac: Vec<u8>,
    dura: u32,
    tamanho: u32,
    adianta: i64,
}

#[derive(Debug)]
struct Amostra {
    quando: f64,
    de: usize,
    ate: usize,
}

fn u16_de(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_de(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn u64_de(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// As caixas entre `de` e `ate`: (tipo, começo do conteúdo, fim).
fn caixas(b: &[u8], de: usize, ate: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut lista = Vec::new();
    let mut i = de;
    while i + 8 <= ate {
        let Some(t) = u32_de(b, i) else { break };
        let tipo: [u8; 4] = b[i + 4..i + 8].try_into().unwrap();
        let (cabeca, tamanho) = match t {
            0 => (8, ate - i),
            1 => (16, u64_de(b, i + 8).unwrap_or(0) as usize),
            t => (8, t as usize),
        };
        if tamanho < cabeca || i.checked_add(tamanho).is_none_or(|f| f > ate) {
            break;
        }
        lista.push((tipo, i + cabeca, i + tamanho));
        i += tamanho;
    }
    lista
}

fn achar(b: &[u8], de: usize, ate: usize, caminho: &[&[u8; 4]]) -> Option<(usize, usize)> {
    let primeira = **caminho.first()?;
    let (_, i, f) = caixas(b, de, ate).into_iter().find(|c| c.0 == primeira)?;
    if caminho.len() == 1 { Some((i, f)) } else { achar(b, i, f, &caminho[1..]) }
}

fn ler_cabecalho(b: &[u8]) -> Option<Cabecalho> {
    let mut c = Cabecalho::default();
    let (t, tf) = achar(b, 0, b.len(), &[b"moov", b"trak"])?;
    let (m, _) = achar(b, t, tf, &[b"mdia", b"mdhd"])?;
    c.escala = u32_de(b, m + if *b.get(m)? == 1 { 20 } else { 12 })?.max(1);
    if let Some((x, xf)) = achar(b, 0, b.len(), &[b"moov", b"mvex", b"trex"]) {
        if xf - x >= 20 {
            (c.dura, c.tamanho) = (u32_de(b, x + 12)?, u32_de(b, x + 16)?);
        }
    }
    // Quanto o começo da imagem é adiantado (vídeos com quadros fora de ordem).
    if let Some((l, _)) = achar(b, t, tf, &[b"edts", b"elst"]) {
        if u32_de(b, l + 4)? == 1 {
            c.adianta = if b[l] == 1 { u64_de(b, l + 16)? as i64 } else { u32_de(b, l + 12)? as i32 as i64 }.max(0);
        }
    }
    let (s, sf) = achar(b, t, tf, &[b"mdia", b"minf", b"stbl", b"stsd"])?;
    for (tipo, i, f) in caixas(b, s + 8, sf) {
        match &tipo {
            b"avc1" | b"avc3" => {
                let (a, af) = achar(b, i + 78, f, &[b"avcC"])?;
                let v = b.get(a..af)?;
                c.medida = (v.get(4)? & 3) as usize + 1;
                let mut p = 6;
                let mut conta = v.get(5)? & 31;
                for volta in 0..2 {
                    for _ in 0..conta {
                        let n = u16_de(v, p)? as usize;
                        c.parametros.extend_from_slice(&[0, 0, 0, 1]);
                        c.parametros.extend_from_slice(v.get(p + 2..p + 2 + n)?);
                        p += 2 + n;
                    }
                    if volta == 0 {
                        conta = *v.get(p)?;
                        p += 1;
                    }
                }
            }
            b"mp4a" => {
                let (a, af) = achar(b, i + 28, f, &[b"esds"])?;
                c.aac = configuracao_do_aac(b.get(a + 4..af)?)?;
            }
            _ => {}
        }
    }
    Some(c)
}

/// Dentro da caixa "esds": o trecho de tipo 5.
fn configuracao_do_aac(mut b: &[u8]) -> Option<Vec<u8>> {
    loop {
        let tipo = *b.first()?;
        let (mut n, mut i) = (0usize, 1);
        loop {
            let v = *b.get(i)?;
            i += 1;
            n = n << 7 | (v & 127) as usize;
            if v & 128 == 0 {
                break;
            }
        }
        match tipo {
            5 => return Some(b.get(i..i + n)?.to_vec()),
            3 => b = b.get(i + 3..)?,
            4 => b = b.get(i + 13..)?,
            _ => b = b.get(i + n..)?,
        }
    }
}

/// As amostras de um pedaço, com o instante em que cada uma aparece.
fn amostras(b: &[u8], c: &Cabecalho) -> Vec<Amostra> {
    let mut lista = Vec::new();
    for (tipo, inicio, fim) in caixas(b, 0, b.len()) {
        if &tipo != b"moof" {
            continue;
        }
        for (tipo, t, tf) in caixas(b, inicio, fim) {
            if &tipo == b"traf" {
                let _ = ler_trecho(b, c, inicio - 8, t, tf, &mut lista);
            }
        }
    }
    lista
}

fn ler_trecho(b: &[u8], c: &Cabecalho, moof: usize, t: usize, tf: usize, lista: &mut Vec<Amostra>) -> Option<()> {
    let (h, _) = achar(b, t, tf, &[b"tfhd"])?;
    let marcas = u32_de(b, h)?;
    let mut i = h + 8;
    let mut base = moof;
    let (mut dura, mut tamanho) = (c.dura, c.tamanho);
    if marcas & 1 != 0 {
        base = u64_de(b, i)? as usize;
        i += 8;
    }
    if marcas & 2 != 0 {
        i += 4;
    }
    if marcas & 8 != 0 {
        dura = u32_de(b, i)?;
        i += 4;
    }
    if marcas & 16 != 0 {
        tamanho = u32_de(b, i)?;
    }
    let mut quando = match achar(b, t, tf, &[b"tfdt"]) {
        Some((d, _)) if *b.get(d)? == 1 => u64_de(b, d + 4)? as i64,
        Some((d, _)) => u32_de(b, d + 4)? as i64,
        None => 0,
    };
    let mut onde = base;
    for (tipo, r, _) in caixas(b, t, tf) {
        if &tipo != b"trun" {
            continue;
        }
        let marcas = u32_de(b, r)?;
        let quantas = u32_de(b, r + 4)?;
        let mut i = r + 8;
        if marcas & 1 != 0 {
            onde = (base as i64 + u32_de(b, i)? as i32 as i64) as usize;
            i += 4;
        }
        if marcas & 4 != 0 {
            i += 4;
        }
        for _ in 0..quantas {
            let (mut d, mut n, mut desvio) = (dura, tamanho, 0);
            if marcas & 0x100 != 0 {
                d = u32_de(b, i)?;
                i += 4;
            }
            if marcas & 0x200 != 0 {
                n = u32_de(b, i)?;
                i += 4;
            }
            if marcas & 0x400 != 0 {
                i += 4;
            }
            if marcas & 0x800 != 0 {
                desvio = u32_de(b, i)? as i32 as i64;
                i += 4;
            }
            let ate = onde.checked_add(n as usize)?;
            if ate > b.len() {
                return None;
            }
            lista.push(Amostra { quando: (quando + desvio - c.adianta) as f64 / c.escala as f64, de: onde, ate });
            onde = ate;
            quando += d as i64;
        }
    }
    Some(())
}

/// Troca os tamanhos na frente de cada parte pelos separadores que o decodificador espera.
fn separar(amostra: &[u8], medida: usize, saida: &mut Vec<u8>) {
    let mut i = 0;
    while i + medida <= amostra.len() {
        let n = amostra[i..i + medida].iter().fold(0usize, |a, v| a << 8 | *v as usize);
        i += medida;
        let Some(parte) = amostra.get(i..i.saturating_add(n)) else { break };
        saida.extend_from_slice(&[0, 0, 0, 1]);
        saida.extend_from_slice(parte);
        i += n;
    }
}

// ---- imagem --------------------------------------------------------------------------------------

fn para_a_tela(q: &openh264::decoder::DecodedYUV) -> ColorImage {
    let (l, a) = q.dimensions();
    let mut pixels = vec![Color32::BLACK; l * a];
    // Color32 são quatro bytes na ordem vermelho, verde, azul e opacidade.
    let bytes = unsafe { std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), pixels.len() * 4) };
    q.write_rgba8(bytes);
    ColorImage::new([l, a], pixels)
}

/// Entrega um quadro. false: a pessoa pulou ou fechou.
fn entregar(c: &Comum, vez: u64, quando: f64, quadro: ColorImage) -> bool {
    let mut e = c.olhar();
    while e.quadros.len() >= FILA && e.vez == vez && !c.acabou() {
        e = c.mudou.wait_timeout(e, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
    }
    if e.vez != vez || c.acabou() {
        return false;
    }
    let primeiro = e.quadros.is_empty();
    e.quadros.push_back((quando, quadro));
    drop(e);
    if primeiro {
        c.tela.request_repaint();
    }
    true
}

fn tocar_imagem(c: &Arc<Comum>, altura: u32) -> Option<()> {
    faxina(&c.pasta);
    let principal = String::from_utf8(baixar(c, &c.endereco)?).ok()?;
    let (video, som) = escolher(&principal, &c.endereco, altura)?;
    let pedacos = ler_lista(std::str::from_utf8(&baixar(c, &video)?).ok()?, &video)?;
    let cabecalho = ler_cabecalho(&baixar(c, &pedacos.inicio)?)?;
    if cabecalho.parametros.is_empty() {
        return None;
    }
    {
        let mut e = c.olhar();
        e.duracao = pedacos.duracao;
        e.som = som;
    }
    let sem_despejar = || DecodeOptions::new().flush_after_decode(Flush::NoFlush);
    let mut dados = Vec::new();
    'pulo: loop {
        let (vez, alvo) = {
            let e = c.olhar();
            (e.vez, e.pulo)
        };
        if c.acabou() {
            return Some(());
        }
        let desde = pedacos.lista.iter().rposition(|p| p.0 <= alvo).unwrap_or(0);
        let chegando = em_ordem(c, &pedacos, desde);
        let mut decodificador = Decoder::new().ok()?;
        let _ = decodificador.decode_with_options(&cabecalho.parametros, sem_despejar());
        // Os quadros saem em ordem de exibição, alguns com atraso: cada um leva o menor instante à espera.
        let mut horas: Vec<f64> = Vec::new();
        let mostrar = |q: &openh264::decoder::DecodedYUV, horas: &mut Vec<f64>| {
            let quando = horas.pop().unwrap_or(alvo);
            // O que vem antes do ponto escolhido é aberto, mas não aparece.
            quando < alvo - 0.02 || entregar(c, vez, quando, para_a_tela(q))
        };
        let mut quebrou = false;
        while let Ok(pedaco) = chegando.recv() {
            let pedaco = pedaco?;
            let lista = amostras(&pedaco, &cabecalho);
            if std::mem::take(&mut quebrou) {
                // Cada pedaço começa inteiro: dá para seguir daqui.
                decodificador = Decoder::new().ok()?;
                let _ = decodificador.decode_with_options(&cabecalho.parametros, sem_despejar());
                horas.clear();
            }
            horas.extend(lista.iter().map(|a| a.quando));
            horas.sort_by(|a, b| b.total_cmp(a));
            for a in &lista {
                dados.clear();
                separar(&pedaco[a.de..a.ate], cabecalho.medida, &mut dados);
                match decodificador.decode_with_options(&dados, sem_despejar()) {
                    Ok(Some(q)) => {
                        if !mostrar(&q, &mut horas) {
                            continue 'pulo;
                        }
                    }
                    Ok(None) => {}
                    Err(_) => {
                        quebrou = true;
                        break;
                    }
                }
            }
        }
        if !quebrou {
            for q in decodificador.flush_remaining().unwrap_or_default() {
                if !mostrar(&q, &mut horas) {
                    continue 'pulo;
                }
            }
        }
        // Chegou ao fim: espera o último quadro sair e recomeça.
        let mut e = c.olhar();
        while !(e.quadros.is_empty() && e.agora() >= e.duracao - 0.15 || e.quadros.is_empty() && e.desde.is_none() && !e.pausado) && e.vez == vez && !c.acabou() {
            e = c.mudou.wait_timeout(e, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        }
        if e.vez == vez {
            (e.base, e.pulo, e.desde) = (0.0, 0.0, None);
            e.vez += 1;
        }
    }
}

// ---- som -----------------------------------------------------------------------------------------

/// Saída de som do PulseAudio ou do PipeWire, carregada só quando precisa. Sem ela, o trailer segue mudo.
struct Saida {
    ponteiro: *mut libc::c_void,
    escrever: unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void, usize, *mut libc::c_int) -> libc::c_int,
    limpar: unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int,
    fechar: unsafe extern "C" fn(*mut libc::c_void),
}

#[repr(C)]
struct Formato {
    tipo: libc::c_int,
    taxa: u32,
    canais: u8,
}
#[repr(C)]
struct Folga {
    maximo: u32,
    alvo: u32,
    antes: u32,
    minimo: u32,
    pedaco: u32,
}
type Abrir = unsafe extern "C" fn(
    *const libc::c_char, *const libc::c_char, libc::c_int, *const libc::c_char, *const libc::c_char,
    *const Formato, *const libc::c_void, *const Folga, *mut libc::c_int,
) -> *mut libc::c_void;

/// Quanto som já fica com o sistema antes de sair na caixa.
const ADIANTADO: f64 = 0.12;

impl Saida {
    fn nova(taxa: u32, canais: u8) -> Option<Saida> {
        unsafe {
            let biblioteca = libc::dlopen(c"libpulse-simple.so.0".as_ptr(), libc::RTLD_NOW);
            if biblioteca.is_null() {
                return None;
            }
            let funcao = |nome: &std::ffi::CStr| Some(libc::dlsym(biblioteca, nome.as_ptr())).filter(|p| !p.is_null());
            let abrir: Abrir = std::mem::transmute(funcao(c"pa_simple_new")?);
            let escrever = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void, usize, *mut libc::c_int) -> libc::c_int>(funcao(c"pa_simple_write")?);
            let limpar = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int>(funcao(c"pa_simple_flush")?);
            let fechar = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void)>(funcao(c"pa_simple_free")?);
            // 5: números de 32 bits com vírgula. 1: tocar.
            let formato = Formato { tipo: 5, taxa, canais };
            let folga = Folga { maximo: u32::MAX, alvo: (taxa as f64 * ADIANTADO) as u32 * canais as u32 * 4, antes: u32::MAX, minimo: u32::MAX, pedaco: u32::MAX };
            let ponteiro = abrir(std::ptr::null(), c"Medusa".as_ptr(), 1, std::ptr::null(), c"Trailer".as_ptr(), &formato, std::ptr::null(), &folga, std::ptr::null_mut());
            (!ponteiro.is_null()).then(|| Saida { ponteiro, escrever, limpar, fechar })
        }
    }
    fn tocar(&self, som: &[f32]) -> bool {
        unsafe { (self.escrever)(self.ponteiro, som.as_ptr().cast(), std::mem::size_of_val(som), std::ptr::null_mut()) >= 0 }
    }
    fn calar(&self) {
        unsafe {
            (self.limpar)(self.ponteiro, std::ptr::null_mut());
        }
    }
}

impl Drop for Saida {
    fn drop(&mut self) {
        unsafe { (self.fechar)(self.ponteiro) }
    }
}

/// Toca um arquivo .wav curto (16 bits), no volume pedido.
pub fn tocar_wav(arquivo: &std::path::Path, volume: f32) -> Option<()> {
    let b = std::fs::read(arquivo).ok()?;
    let (taxa, canais, som) = abrir_wav(&b)?;
    let saida = Saida::nova(taxa, canais)?;
    let som: Vec<f32> = som.iter().map(|v| v * volume.clamp(0.0, 1.0)).collect();
    saida.tocar(&som);
    std::thread::sleep(Duration::from_millis(300));
    Some(())
}

fn abrir_wav(b: &[u8]) -> Option<(u32, u8, Vec<f32>)> {
    let n = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut i, mut formato) = (12, None);
    loop {
        let (nome, tamanho) = (b.get(i..i + 4)?, n(i + 4)? as usize);
        match nome {
            b"fmt " => {
                if b.get(i + 8..i + 10)? != [1, 0] || b.get(i + 22..i + 24)? != [16, 0] {
                    return None;
                }
                formato = Some((n(i + 12)?, *b.get(i + 10)?));
            }
            b"data" => {
                let (taxa, canais) = formato?;
                let som = b[i + 8..b.len().min(i + 8 + tamanho)].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
                return Some((taxa, canais, som));
            }
            _ => {}
        }
        i += 8 + tamanho + tamanho % 2;
    }
}

/// Um pedaço de som aberto, já intercalado: (números, taxa, canais).
struct Aac(symphonia_codec_aac::AacDecoder);

impl Aac {
    fn novo(configuracao: &[u8]) -> Option<Aac> {
        use symphonia_core::codecs::audio::{well_known::CODEC_ID_AAC, AudioCodecParameters, AudioDecoderOptions};
        let mut p = AudioCodecParameters::new();
        p.for_codec(CODEC_ID_AAC).with_extra_data(configuracao.into());
        symphonia_codec_aac::AacDecoder::try_new(&p, &AudioDecoderOptions::default()).ok().map(Aac)
    }
    fn abrir(&mut self, dados: &[u8], saida: &mut Vec<f32>) -> Option<(u32, u8)> {
        use symphonia_core::codecs::audio::AudioDecoder;
        use symphonia_core::packet::Packet;
        let pacote = Packet::new(0, Default::default(), Default::default(), dados);
        let som = self.0.decode(&pacote).ok()?;
        let (taxa, canais) = (som.spec().rate(), som.spec().channels().count() as u8);
        som.copy_to_vec_interleaved(saida);
        Some((taxa, canais))
    }
}

fn tocar_som(c: &Arc<Comum>) -> Option<()> {
    // Espera a lista principal dizer onde está o som.
    let endereco = loop {
        if c.acabou() || c.olhar().erro {
            return None;
        }
        if let Some(e) = c.olhar().som.clone() {
            break e;
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let pedacos = ler_lista(std::str::from_utf8(&baixar(c, &endereco)?).ok()?, &endereco)?;
    let cabecalho = ler_cabecalho(&baixar(c, &pedacos.inicio)?)?;
    let mut saida: Option<Saida> = None;
    let mut som = Vec::new();
    'pulo: loop {
        // Parado, mudo ou esperando a internet: nada toca.
        let (vez, agora) = {
            let mut e = c.olhar();
            while (e.desde.is_none() || e.mudo) && !c.acabou() {
                e = c.mudou.wait_timeout(e, Duration::from_millis(80)).unwrap_or_else(|e| e.into_inner()).0;
            }
            (e.vez, e.agora())
        };
        if c.acabou() {
            return Some(());
        }
        let desde = pedacos.lista.iter().rposition(|p| p.0 <= agora).unwrap_or(0);
        let chegando = em_ordem(c, &pedacos, desde);
        let mut aac = Aac::novo(&cabecalho.aac)?;
        while let Ok(pedaco) = chegando.recv() {
            let pedaco = pedaco?;
            for a in amostras(&pedaco, &cabecalho) {
                let Some((taxa, canais)) = aac.abrir(&pedaco[a.de..a.ate], &mut som) else { continue };
                loop {
                    let e = c.olhar();
                    if c.acabou() || e.vez != vez || e.mudo || e.desde.is_none() {
                        drop(e);
                        if let Some(s) = &saida {
                            s.calar();
                        }
                        if c.acabou() {
                            return Some(());
                        }
                        continue 'pulo;
                    }
                    let agora = e.agora();
                    drop(e);
                    // Atrasado demais: pula este trecho. Adiantado demais: espera.
                    if a.quando < agora - 0.05 {
                        break;
                    }
                    if a.quando > agora + ADIANTADO + 0.06 {
                        std::thread::sleep(Duration::from_millis(12));
                        continue;
                    }
                    if saida.is_none() {
                        saida = Some(Saida::nova(taxa, canais)?);
                    }
                    if !saida.as_ref()?.tocar(&som) {
                        return None;
                    }
                    break;
                }
            }
        }
        // Fim do som: o começo de novo vem com a próxima volta da imagem.
        while c.olhar().vez == vez && !c.acabou() {
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn escolhe_a_qualidade() {
        let m = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",URI=\"som.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=5800000,CODECS=\"avc1.640029,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"audio\"\nalta.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2600000,RESOLUTION=1280x720\nmedia.m3u8\n";
        let base = "https://v/a/master.m3u8?t=1";
        assert_eq!(escolher(m, base, 490), Some(("https://v/a/media.m3u8".into(), Some("https://v/a/som.m3u8".into()))));
        assert_eq!(escolher(m, base, 1440).unwrap().0, "https://v/a/alta.m3u8");
        assert_eq!(juntar(base, "/raiz.ts"), "https://v/raiz.ts");
    }

    #[test]
    fn le_a_lista() {
        let p = ler_lista("#EXTM3U\n#EXT-X-MAP:URI=\"i.mp4\"\n#EXTINF:3\na/1.m4s\n#EXTINF:2.5,\na/2.m4s\n#EXT-X-ENDLIST", "https://v/x/l.m3u8").unwrap();
        assert_eq!((p.inicio.as_str(), p.duracao), ("https://v/x/i.mp4", 5.5));
        assert_eq!(p.lista[1], (3.0, "https://v/x/a/2.m4s".into()));
    }

    #[test]
    fn arquivo_estragado_nao_derruba() {
        assert!(ler_cabecalho(&[0, 0, 0, 9, b'm', b'o', b'o', b'v', 1]).is_none());
        assert!(amostras(&[0xff; 64], &Cabecalho::default()).is_empty());
        let mut saida = Vec::new();
        separar(&[0, 0, 0, 200, 1, 2], 4, &mut saida);
        assert!(saida.is_empty());
    }

    /// Com um trailer de verdade em MEDUSA_TRAILER (pasta com init e pedaços), confere tudo.
    #[test]
    fn trailer_de_verdade() {
        let Ok(pasta) = std::env::var("MEDUSA_TRAILER") else { return };
        let ler = |n: &str| std::fs::read(format!("{pasta}/{n}")).unwrap();
        let c = ler_cabecalho(&ler("init-stream1.m4s")).unwrap();
        let mut d = Decoder::new().unwrap();
        d.decode_with_options(&c.parametros, DecodeOptions::new().flush_after_decode(Flush::NoFlush)).unwrap();
        for n in 1..=3 {
            let b = ler(&format!("chunk-stream1-0000{n}.m4s"));
            let l = amostras(&b, &c);
            let (mut quadros, mut dados) = (0, Vec::new());
            let comeco = Instant::now();
            for a in &l {
                dados.clear();
                separar(&b[a.de..a.ate], c.medida, &mut dados);
                if let Some(q) = d.decode_with_options(&dados, DecodeOptions::new().flush_after_decode(Flush::NoFlush)).unwrap() {
                    assert_eq!(para_a_tela(&q).resolution(), [1280, 720]);
                    quadros += 1;
                }
            }
            let sobraram = if n == 3 { d.flush_remaining().unwrap().len() } else { 0 };
            println!("{n}: {} amostras, {quadros} + {sobraram} quadros, {:?}, de {:.3} a {:.3}", l.len(), comeco.elapsed(), l[0].quando, l.last().unwrap().quando);
        }
        let c = ler_cabecalho(&ler("init-stream4.m4s")).unwrap();
        let b = ler("chunk-stream4-00001.m4s");
        let mut aac = Aac::novo(&c.aac).unwrap();
        let mut som = Vec::new();
        let l = amostras(&b, &c);
        let mut total = 0;
        for a in &l {
            let (taxa, canais) = aac.abrir(&b[a.de..a.ate], &mut som).unwrap();
            total += som.len();
            assert!(taxa >= 44100 && canais == 2);
        }
        println!("som: {} trechos, {total} números", l.len());
        assert!(total > 200_000);
    }

    /// Com um servidor em MEDUSA_HLS, toca um trecho e confere o andamento.
    #[test]
    fn toca_de_verdade() {
        let Ok(endereco) = std::env::var("MEDUSA_HLS") else { return };
        let tela = egui::Context::default();
        let pasta = std::env::temp_dir().join("medusa-teste-video");
        let _ = std::fs::remove_dir_all(&pasta);
        let mut t = Tocador::novo(&tela, &pasta, &endereco, 490, 0.0, false, true);
        let comeco = Instant::now();
        let (mut ate, mut ultima) = (0.0, 0.0);
        while comeco.elapsed().as_secs_f64() < 6.0 {
            t.imagem();
            ultima = t.posicao();
            assert!(ultima + 0.05 >= ate, "voltou de {ate} para {ultima}");
            ate = ultima;
            assert!(!t.falhou());
            std::thread::sleep(Duration::from_millis(8));
        }
        println!("em 6 s tocou {ultima:.2} s de {}", t.duracao());
        assert!(ultima > 4.5 && t.duracao() > 30.0);
        t.pular(30.0);
        let comeco = Instant::now();
        while t.posicao() < 30.5 {
            t.imagem();
            assert!(comeco.elapsed().as_secs() < 8, "não pulou: {}", t.posicao());
            std::thread::sleep(Duration::from_millis(8));
        }
        // Chega ao fim e recomeça.
        let comeco = Instant::now();
        while t.posicao() > 20.0 {
            t.imagem();
            assert!(comeco.elapsed().as_secs() < 12, "não recomeçou: {}", t.posicao());
            std::thread::sleep(Duration::from_millis(8));
        }
        t.pausar(true);
        let parado = t.posicao();
        std::thread::sleep(Duration::from_millis(300));
        assert!((t.posicao() - parado).abs() < 0.01);
        println!("pulou, repetiu e pausou");
    }
}
