//! Os arquivos da tradução são da mesma versão do jogo instalado?
//!
//! Uma tradução costuma trocar arquivos inteiros por outros tirados de uma versão do jogo. Se essa versão for outra, o jogo dá
//! erro. Cada par (arquivo do jogo × da tradução) é comparado pelo que o próprio formato guarda: motor, compilação e quantidade
//! de partes. Nada disso muda quando só o texto é traduzido.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use super::fatos;
use super::regras::{grupo, regra};
use crate::nucleo::util;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Comparacao {
    Mesma,
    Outra,
}

#[derive(Clone, Debug)]
pub struct Par {
    pub nome: String,
    pub original: PathBuf,
    pub traduzido: PathBuf,
}

struct Leitor {
    f: File,
    tamanho: u64,
}

impl Leitor {
    fn abrir(a: &Path) -> Option<Leitor> {
        let f = File::open(a).ok()?;
        let tamanho = f.metadata().ok()?.len();
        Some(Leitor { f, tamanho })
    }
    fn ler(&self, em: u64, quanto: usize) -> Vec<u8> {
        let mut d = vec![0u8; quanto.min(self.tamanho.saturating_sub(em) as usize)];
        if self.f.read_exact_at(&mut d, em).is_err() {
            d.clear();
        }
        d
    }
}

fn n16(d: &[u8], i: usize) -> Option<u64> {
    Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?) as u64)
}
fn n32(d: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as u64)
}
fn n64(d: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(i..i + 8)?.try_into().ok()?))
}

// ---- GameMaker (data.win) ----

struct GameMaker {
    formato: u8,
    jogo: u64,
    gerado: i64,
    /// Quantos roteiros, objetos e salas o jogo tem.
    partes: Vec<([u8; 4], u64)>,
}

fn game_maker(a: &Path) -> Option<GameMaker> {
    let l = Leitor::abrir(a)?;
    if l.ler(0, 4) != b"FORM" {
        return None;
    }
    let (mut cabeca, mut partes, mut em) = (None, Vec::new(), 8u64);
    while em + 12 <= l.tamanho {
        let b = l.ler(em, 12);
        let nome: [u8; 4] = b.get(..4)?.try_into().ok()?;
        match &nome {
            b"GEN8" => cabeca = Some(l.ler(em + 8, 100)),
            b"SCPT" | b"OBJT" | b"ROOM" => partes.push((nome, n32(&b, 8)?)),
            _ => {}
        }
        em += 8 + n32(&b, 4)?;
    }
    let c = cabeca.filter(|c| c.len() >= 100)?;
    Some(GameMaker { formato: c[1], jogo: n32(&c, 20)?, gerado: (n64(&c, 92)? as i64).saturating_mul(1000), partes })
}

/// "2019.4.12f1": todo arquivo de dados do Unity começa com a versão do motor que o gerou.
fn unity(a: &Path) -> Option<String> {
    let texto: String = Leitor::abrir(a)?.ler(0, 256).iter().map(|b| *b as char).collect();
    grupo(regra!(r"(?:^|\0)(\d{1,4}\.\d+\.\d+[abfp]\d+)"), &texto, 1).map(String::from)
}

// ---- programas (.exe e .dll) ----

struct Programa {
    maquina: u64,
    gerado: Option<i64>,
    /// Quantidade de classes e de métodos, nos programas .NET (Unity guarda o jogo num deles).
    classes: Option<(u64, u64)>,
}

/// 1/1/1996.
const MAIS_ANTIGO: i64 = 820_454_400_000;

fn programa(a: &Path) -> Option<Programa> {
    let l = Leitor::abrir(a)?;
    if l.ler(0, 2) != b"MZ" {
        return None;
    }
    let comeco = n32(&l.ler(0x3c, 4), 0)?;
    let cabeca = l.ler(comeco, 24);
    if cabeca.get(..2)? != b"PE" {
        return None;
    }
    let extra = n16(&cabeca, 20)?;
    let opcional = l.ler(comeco + 24, extra as usize);
    let pastas = if n16(&opcional, 0)? == 0x20b { 112 } else { 96 };
    let quantas = n16(&cabeca, 6)?;
    let secoes = l.ler(comeco + 24 + extra, quantas as usize * 40);
    let no_arquivo = |endereco: u64| {
        (0..quantas as usize).find_map(|i| {
            let (virtual_, tamanho) = (n32(&secoes, i * 40 + 12)?, n32(&secoes, i * 40 + 16)?);
            (endereco >= virtual_ && endereco < virtual_ + tamanho).then(|| Some(endereco - virtual_ + n32(&secoes, i * 40 + 20)?))?
        })
    };
    let pasta = |i: usize| Some((no_arquivo(n32(&opcional, pastas + i * 8)?)?, n32(&opcional, pastas + i * 8 + 4)?));
    // Em compilações "reproduzíveis", o campo da data guarda um número qualquer.
    let depurar = pasta(6).map(|(em, t)| l.ler(em, t.min(28 * 16) as usize)).unwrap_or_default();
    let reproduzivel = depurar.chunks_exact(28).any(|e| n32(e, 12) == Some(16));
    let data = n32(&cabeca, 8)? as i64 * 1000;
    let dotnet = pasta(14);
    Some(Programa {
        maquina: n16(&cabeca, 4)?,
        gerado: (!reproduzivel && dotnet.is_none() && data > MAIS_ANTIGO && data < util::agora_ms()).then_some(data),
        classes: dotnet.and_then(|(em, _)| classes(&l, em, no_arquivo)),
    })
}

/// Quantas classes e métodos a tabela de metadados declara.
fn classes(l: &Leitor, em: u64, no_arquivo: impl Fn(u64) -> Option<u64>) -> Option<(u64, u64)> {
    let metadados = no_arquivo(n32(&l.ler(em + 8, 4), 0)?)?;
    let cabeca = l.ler(metadados, 1024);
    let mut p = 16 + n32(&cabeca, 12)? as usize;
    let quantos = n16(&cabeca, p + 2)?;
    p += 4;
    for _ in 0..quantos {
        let onde = n32(&cabeca, p)?;
        let nome = cabeca.get(p + 8..)?;
        let fim = memchr::memchr(0, nome)?;
        let achou = &nome[..fim] == b"#~";
        p = p + 8 + (fim + 1).div_ceil(4) * 4;
        if !achou {
            continue;
        }
        let tabelas = l.ler(metadados + onde, 24 + 64 * 4);
        let presentes = n64(&tabelas, 8)?;
        let (mut linhas, mut em) = ((0, 0), 24);
        for tabela in 0..64 {
            if presentes >> tabela & 1 == 0 {
                continue;
            }
            match tabela {
                2 => linhas.0 = n32(&tabelas, em)?,
                6 => linhas.1 = n32(&tabelas, em)?,
                _ => {}
            }
            em += 4;
        }
        return Some(linhas);
    }
    None
}

/// Quem traduz às vezes acrescenta uma função ou outra; mais que isso é outra versão.
fn perto(a: u64, b: u64) -> bool {
    a.abs_diff(b) as f64 <= f64::max(6.0, a.max(b) as f64 * 0.01)
}

fn programas(original: &Path, traduzido: &Path) -> Option<Comparacao> {
    let (a, b) = (programa(original)?, programa(traduzido)?);
    if a.maquina != b.maquina {
        return Some(Comparacao::Outra);
    }
    if let (Some(a), Some(b)) = (a.classes, b.classes) {
        return Some(if perto(a.0, b.0) && perto(a.1, b.1) { Comparacao::Mesma } else { Comparacao::Outra });
    }
    let primeira = |p: &Path| fatos::versoes_do_programa(p).into_iter().next();
    if let (Some(x), Some(y)) = (primeira(original), primeira(traduzido)) {
        if x != y {
            return Some(Comparacao::Outra);
        }
        if original.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            return Some(Comparacao::Mesma);
        }
    }
    (a.gerado.is_some() && a.gerado == b.gerado).then_some(Comparacao::Mesma)
}

/// Compara um arquivo do jogo com o que a tradução põe no lugar dele. Nada: o formato não diz a versão.
pub fn comparar(original: &Path, traduzido: &Path) -> Option<Comparacao> {
    if original.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll")) {
        return programas(original, traduzido);
    }
    if let (Some(a), Some(b)) = (game_maker(original), game_maker(traduzido)) {
        if a.formato != b.formato || a.jogo != b.jogo {
            return Some(Comparacao::Outra);
        }
        if a.partes == b.partes {
            return Some(Comparacao::Mesma);
        }
        return (a.gerado != b.gerado).then_some(Comparacao::Outra);
    }
    // O mesmo motor não prova que é a mesma versão do jogo; motor diferente prova que não é.
    unity(original).zip(unity(traduzido)).filter(|(a, b)| a != b).map(|_| Comparacao::Outra)
}

/// O primeiro arquivo que prova que a tradução é de outra versão do jogo, se houver.
pub fn diferente(pares: &[Par]) -> Option<&Par> {
    pares.iter().find(|p| comparar(&p.original, &p.traduzido) == Some(Comparacao::Outra))
}

/// Quando a versão instalada foi gerada pelo estúdio, pelo que o próprio jogo declara.
pub fn gerado_em(programa_: &Path) -> Option<i64> {
    let dados = game_maker(&programa_.parent()?.join("data.win")).map(|g| g.gerado);
    dados.filter(|d| *d > MAIS_ANTIGO && *d < util::agora_ms()).or_else(|| programa(programa_)?.gerado)
}
