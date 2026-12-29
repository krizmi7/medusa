//! Lê o roteiro de um instalador NSIS (o que ele faria), sem executá-lo.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::fluxo;
use super::regras::{do_achado, regra};

#[derive(Clone, Copy, Debug)]
pub struct Passo {
    pub codigo: u32,
    pub a: [i32; 6],
}

#[derive(Clone, Copy)]
pub struct Secao {
    pub opcoes: i32,
    pub codigo: i32,
}

/// Pedaço de um texto: letras e referências.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedaco {
    Texto(String),
    Variavel(usize),
    Pasta(u8, u8),
    Idioma(usize),
}

pub struct Roteiro {
    pub passos: Vec<Passo>,
    pub secoes: Vec<Secao>,
    /// Endereço da função que roda ao abrir (-1 = não existe).
    pub ao_abrir: i32,
    pub largo: bool,
    /// Programas do jogo citados, com o caminho a partir da pasta escolhida: bin\jogo.exe.
    pub programas: Vec<String>,
    textos: Vec<u8>,
}

fn n32(d: &[u8], i: usize) -> Result<i32, String> {
    d.get(i..i + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| "roteiro cortado".into())
}

fn abrir_cabecalho(d: &[u8], tamanho: usize) -> Result<Vec<u8>, String> {
    let b = |i: usize| d.get(i).copied().unwrap_or(0);
    let e_lzma = |i: usize| b(i) == 0x5d && b(i + 1) == 0;
    let total = tamanho + 4;
    let sem4 = |v: Vec<u8>| v.get(4..).map(<[u8]>::to_vec).ok_or_else(|| String::from("roteiro cortado"));
    if e_lzma(0) {
        return sem4(fluxo::lzma(d, total)?);
    }
    if b(0) < 2 && e_lzma(1) {
        return sem4(fluxo::lzma(&d[1..], total)?);
    }
    if b(3) == 0x80 {
        let dele = &d[4..];
        if e_lzma(4) {
            return fluxo::lzma(dele, tamanho);
        }
        if b(4) < 2 && e_lzma(5) {
            return fluxo::lzma(&dele[1..], tamanho);
        }
        if b(4) == 0x31 && b(5) < 14 {
            return fluxo::bzip2(dele, tamanho);
        }
        let fim = (n32(d, 0)? as u32 & 0x7fff_ffff) as usize;
        return fluxo::deflate(&dele[..fim.min(dele.len())], usize::MAX);
    }
    if b(0) == 0x31 && b(1) < 14 {
        return sem4(fluxo::bzip2(d, total)?);
    }
    sem4(fluxo::deflate(d, total)?)
}

/// Nada: não é um NSIS que a Medusa entenda.
pub fn abrir(arquivo: &Path) -> Option<Roteiro> {
    let mut f = std::fs::File::open(arquivo).ok()?;
    let mut d = Vec::new();
    Read::by_ref(&mut f).take(8 * 1024 * 1024).read_to_end(&mut d).ok()?;
    let em = memchr::memmem::find(&d, b"\xEF\xBE\xAD\xDENullsoftInst").filter(|em| *em >= 4)?;
    let tamanho = n32(&d, em + 16).ok()? as u32 as usize;
    if tamanho > 64 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(em as u64 + 24)).ok()?;
    let mut d = Vec::new();
    f.take(tamanho as u64 + 1024 * 1024).read_to_end(&mut d).ok()?;
    ler(&abrir_cabecalho(&d, tamanho).ok()?).ok()
}

pub fn ler(c: &[u8]) -> Result<Roteiro, String> {
    let bloco = |i: usize| Ok::<_, String>((n32(c, 4 + i * 8)? as u32 as usize, n32(c, 8 + i * 8)? as u32 as usize));
    let (secoes, passos, textos, idiomas) = (bloco(1)?, bloco(2)?, bloco(3)?, bloco(4)?);
    let textos = c.get(textos.0..idiomas.0).ok_or("roteiro cortado")?.to_vec();
    let largo = textos.starts_with(&[0, 0]);
    let da_secao = passos.0.checked_sub(secoes.0).ok_or("roteiro cortado")?.checked_div(secoes.1).unwrap_or(0);
    Ok(Roteiro {
        largo,
        ao_abrir: n32(c, 4 + 64 + 32)?,
        passos: (0..passos.1)
            .map(|i| {
                let em = passos.0 + i * 28;
                let mut a = [0; 6];
                for (n, x) in a.iter_mut().enumerate() {
                    *x = n32(c, em + 4 + n * 4)?;
                }
                Ok(Passo { codigo: n32(c, em)? as u32, a })
            })
            .collect::<Result<_, String>>()?,
        secoes: (0..secoes.1).map(|i| Ok(Secao { opcoes: n32(c, secoes.0 + i * da_secao + 8)?, codigo: n32(c, secoes.0 + i * da_secao + 12)? })).collect::<Result<_, String>>()?,
        programas: programas(&textos, largo),
        textos,
    })
}

fn numero(baixo: u32, alto: u32) -> usize {
    (baixo & 0x7f | (alto & 0x7f) << 7) as usize
}

/// Todo texto que começa na pasta escolhida ($INSTDIR) e termina num .exe.
fn programas(textos: &[u8], largo: bool) -> Vec<String> {
    let texto: String = if largo {
        textos.chunks_exact(2).map(|b| char::from_u32(u16::from_le_bytes([b[0], b[1]]) as u32).unwrap_or('\u{fffd}')).collect()
    } else {
        textos.iter().map(|b| *b as char).collect()
    };
    let r = if largo { regra!(r#"\x03([^])\\([^\0-\x1f"<>|:*?\xfc-\xff]+\.exe)"#, "i") } else { regra!(r#"[\xfd\x03]([^][^])\\([^\0-\x1f"<>|:*?\xfc-\xff]+\.exe)"#, "i") };
    let mut lista: Vec<String> = Vec::new();
    for m in r.find_iter(&texto) {
        let codigo: Vec<u32> = do_achado(&m, &texto, 1).unwrap_or("").chars().map(|c| c as u32).collect();
        let nome = do_achado(&m, &texto, 2).unwrap_or("").to_string();
        let qual = if largo { numero(codigo[0] & 0xff, codigo[0] >> 8) } else { numero(codigo[0], codigo[1]) };
        if qual == 21 && !lista.contains(&nome) {
            lista.push(nome);
        }
    }
    lista
}

impl Roteiro {
    pub fn texto(&self, onde: i32) -> Vec<Pedaco> {
        let largura = if self.largo { 2 } else { 1 };
        let t = &self.textos;
        let ler = |em: usize| if self.largo { t.get(em..em + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) } else { t.get(em).copied().unwrap_or(0) as u16 };
        let mut partes = Vec::new();
        let mut letras: Vec<u16> = Vec::new();
        let juntar = |letras: &mut Vec<u16>, partes: &mut Vec<Pedaco>| {
            if !letras.is_empty() {
                partes.push(Pedaco::Texto(if self.largo { String::from_utf16_lossy(letras) } else { ansi(&letras.iter().map(|l| *l as u8).collect::<Vec<_>>()) }));
                letras.clear();
            }
        };
        let mut em = onde.max(0) as usize * largura;
        while em + largura <= t.len() {
            let c = ler(em);
            if c == 0 {
                break;
            }
            // O NSIS 2 usa 252 a 255; o NSIS 3, 4 a 1.
            let tipo = if !self.largo && c >= 252 { 256 - c } else if c <= 4 { c } else { 0 };
            if tipo == 0 {
                letras.push(c);
                em += largura;
                continue;
            }
            em += largura;
            if tipo == 4 {
                letras.push(ler(em));
                em += largura;
                continue;
            }
            juntar(&mut letras, &mut partes);
            let byte = |i: usize| t.get(i).copied().unwrap_or(0);
            let (baixo, alto) = (byte(em), byte(em + 1));
            em += 2;
            partes.push(match tipo {
                2 => Pedaco::Pasta(baixo, alto),
                3 => Pedaco::Variavel(numero(baixo as u32, alto as u32)),
                _ => Pedaco::Idioma(numero(baixo as u32, alto as u32)),
            });
        }
        juntar(&mut letras, &mut partes);
        partes
    }
}

/// windows-1252, como o instalador escreve.
pub fn ansi(d: &[u8]) -> String {
    encoding_rs::WINDOWS_1252.decode_without_bom_handling(d).0.into_owned()
}

pub fn para_ansi(t: &str) -> Vec<u8> {
    t.chars()
        .map(|c| {
            let mut b = [0; 4];
            let (d, _, falhou) = encoding_rs::WINDOWS_1252.encode(c.encode_utf8(&mut b));
            if falhou { b'?' } else { d.first().copied().unwrap_or(b'?') }
        })
        .collect()
}
