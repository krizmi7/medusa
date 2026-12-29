//! Índice de nomes compacto: todos os textos num bloco só e tabelas de números que apontam para ele.
//!
//! Com HashMap<String, String> eram ~1 milhão de textos soltos na memória (4 tabelas × 127 mil nomes ×
//! chave e valor). Aqui cada nome da loja é guardado uma vez. As regras de busca ficam em titles.rs.

use std::hash::{DefaultHasher, Hasher};
use std::ops::Deref;
use std::sync::Arc;

use memmap2::Mmap;
#[cfg(unix)]
use memmap2::{Advice, UncheckedAdvice};

/// Uma lista de números: montada na memória, ou um pedaço do arquivo pronto (que o sistema carrega e solta sozinho).
pub enum Lista<T: Copy + 'static> {
    Memoria(Vec<T>),
    Arquivo { mapa: Arc<Mmap>, inicio: usize, quantos: usize, _tipo: std::marker::PhantomData<T> },
}

impl<T: Copy> Default for Lista<T> {
    fn default() -> Self {
        Lista::Memoria(Vec::new())
    }
}

/// Tipos que podem ser lidos direto do arquivo: só inteiros sem sinal, qualquer valor serve.
pub unsafe trait Simples: Copy + 'static {}
unsafe impl Simples for u8 {}
unsafe impl Simples for u32 {}
unsafe impl Simples for Span {}
unsafe impl Simples for (Span, Span) {}
unsafe impl Simples for (Span, u32) {}

impl<T: Simples> Deref for Lista<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        match self {
            Lista::Memoria(v) => v,
            // Limites e alinhamento conferidos ao abrir, em `Lista::abrir`.
            Lista::Arquivo { mapa, inicio, quantos, .. } => unsafe { std::slice::from_raw_parts(mapa.as_ptr().add(*inicio) as *const T, *quantos) },
        }
    }
}

impl<T: Simples> Lista<T> {
    fn vetor(&mut self) -> &mut Vec<T> {
        match self {
            Lista::Memoria(v) => v,
            Lista::Arquivo { .. } => unreachable!("o índice pronto não muda"),
        }
    }

    pub fn push(&mut self, x: T) {
        self.vetor().push(x);
    }

    pub fn shrink(&mut self) {
        self.vetor().shrink_to_fit();
    }

    fn bytes(&self) -> &[u8] {
        let v: &[T] = self;
        unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
    }

    /// Quantidade (8 bytes) e os números, alinhado em 8.
    pub fn gravar(&self, saida: &mut Vec<u8>) {
        saida.extend((self.len() as u64).to_le_bytes());
        saida.extend(self.bytes());
        saida.resize(saida.len().next_multiple_of(8), 0);
    }

    pub fn abrir(mapa: &Arc<Mmap>, em: &mut usize) -> Option<Lista<T>> {
        let quantos = u64::from_le_bytes(mapa.get(*em..*em + 8)?.try_into().ok()?) as usize;
        let inicio = *em + 8;
        let fim = inicio.checked_add(quantos.checked_mul(size_of::<T>())?)?;
        if fim > mapa.len() || !(mapa.as_ptr() as usize + inicio).is_multiple_of(align_of::<T>()) {
            return None;
        }
        *em = fim.next_multiple_of(8);
        Some(Lista::Arquivo { mapa: mapa.clone(), inicio, quantos, _tipo: std::marker::PhantomData })
    }

    /// Vai ser muito usado (montar o catálogo): pode carregar em pedaços grandes.
    pub fn preparar(&self) {
        #[cfg(unix)]
        if let Lista::Arquivo { mapa, .. } = self {
            let _ = mapa.advise(Advice::Normal);
        }
    }

    /// Devolve ao sistema o que foi lido do arquivo. As consultas soltas trazem só a página de que precisam.
    pub fn soltar(&self) {
        #[cfg(unix)]
        if let Lista::Arquivo { mapa, .. } = self {
            // Mapa só de leitura: nada se perde.
            let _ = unsafe { mapa.unchecked_advise(UncheckedAdvice::DontNeed) };
            let _ = mapa.advise(Advice::Random);
        }
    }
}

/// Trecho do bloco de textos.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Span {
    start: u32,
    end: u32,
}

/// Textos de todas as tabelas.
#[derive(Default)]
pub struct Texts {
    pub data: Lista<u8>,
}

impl Texts {
    pub fn add(&mut self, text: &str) -> Span {
        let start = self.data.len() as u32;
        self.data.vetor().extend_from_slice(text.as_bytes());
        Span { start, end: self.data.len() as u32 }
    }

    pub fn get(&self, span: Span) -> &str {
        std::str::from_utf8(self.data.get(span.start as usize..span.end as usize).unwrap_or_default()).unwrap_or_default()
    }

    /// Parte final de um trecho (a chave sem o "the " do começo), sem copiar o texto.
    pub fn tail(&self, span: Span, text: &str) -> Span {
        Span { start: span.end - text.len() as u32, end: span.end }
    }

    pub fn shrink(&mut self) {
        self.data.shrink();
    }
}

/// Tabela de espalhamento texto → número. O primeiro a entrar com uma chave fica.
#[derive(Default)]
pub struct Table {
    /// Posição em `entries` + 1 (0 = livre). Tamanho sempre potência de 2, no máximo 3/4 ocupado.
    pub slots: Lista<u32>,
    pub entries: Lista<(Span, u32)>,
}

pub fn hash(text: &str) -> usize {
    let mut hasher = DefaultHasher::new();
    hasher.write(text.as_bytes());
    hasher.finish() as usize
}

impl Table {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, texts: &Texts, key: &str) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut at = hash(key) & mask;
        loop {
            match self.slots[at] {
                0 => return None,
                slot => {
                    let (span, value) = *self.entries.get(slot as usize - 1)?;
                    if texts.get(span) == key {
                        return Some(value);
                    }
                }
            }
            at = (at + 1) & mask;
        }
    }

    /// Guarda a chave (que já está em `texts`) se ela ainda não existe.
    pub fn insert(&mut self, texts: &Texts, key: Span, value: u32) {
        if self.get(texts, texts.get(key)).is_some() {
            return;
        }
        if (self.entries.len() + 1) * 4 > self.slots.len() * 3 {
            self.grow(texts);
        }
        self.entries.push((key, value));
        let position = self.entries.len() as u32;
        Self::place(self.slots.vetor(), texts.get(key), position);
    }

    fn place(slots: &mut [u32], key: &str, position: u32) {
        let mask = slots.len() - 1;
        let mut at = hash(key) & mask;
        while slots[at] != 0 {
            at = (at + 1) & mask;
        }
        slots[at] = position;
    }

    fn grow(&mut self, texts: &Texts) {
        let mut slots = vec![0u32; (self.slots.len() * 2).max(16)];
        for (i, (span, _)) in self.entries.iter().enumerate() {
            Self::place(&mut slots, texts.get(*span), i as u32 + 1);
        }
        self.slots = Lista::Memoria(slots);
    }

    pub fn shrink(&mut self) {
        self.entries.shrink();
    }
}
