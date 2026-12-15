//! Índice de nomes compacto: todos os textos num bloco só e tabelas de números que apontam para ele.
//!
//! Com HashMap<String, String> eram ~1 milhão de textos soltos na memória (4 tabelas × 127 mil nomes ×
//! chave e valor). Aqui cada nome da loja é guardado uma vez. As regras de busca ficam em titles.rs.

use std::hash::{DefaultHasher, Hasher};

/// Trecho do bloco de textos.
#[derive(Clone, Copy)]
pub struct Span {
    start: u32,
    end: u32,
}

/// Textos de todas as tabelas.
#[derive(Default)]
pub struct Texts {
    data: String,
}

impl Texts {
    pub fn add(&mut self, text: &str) -> Span {
        let start = self.data.len() as u32;
        self.data.push_str(text);
        Span { start, end: self.data.len() as u32 }
    }

    pub fn get(&self, span: Span) -> &str {
        &self.data[span.start as usize..span.end as usize]
    }

    /// Parte final de um trecho (a chave sem o "the " do começo), sem copiar o texto.
    pub fn tail(&self, span: Span, text: &str) -> Span {
        Span { start: span.end - text.len() as u32, end: span.end }
    }

    pub fn shrink(&mut self) {
        self.data.shrink_to_fit();
    }
}

/// Tabela de espalhamento texto → número. O primeiro a entrar com uma chave fica.
#[derive(Default)]
pub struct Table {
    /// Posição em `entries` + 1 (0 = livre). Tamanho sempre potência de 2, no máximo 3/4 ocupado.
    slots: Vec<u32>,
    entries: Vec<(Span, u32)>,
}

fn hash(text: &str) -> usize {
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
                    let (span, value) = self.entries[slot as usize - 1];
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
        Self::place(&mut self.slots, texts.get(key), position);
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
        self.slots = slots;
    }

    pub fn shrink(&mut self) {
        self.entries.shrink_to_fit();
    }
}
