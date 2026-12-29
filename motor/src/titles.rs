//! Nomes de jogos em Rust: a chave de comparação (key) e o índice de nomes da loja Steam.
//!
//! Tradução fiel de libre/title-match.cjs (tidy, key, compact, noThe e emptyIndex/add/lookup).
//!
//! Regras que precisam bater com o JS (conferidas em todos os nomes das listas, ver tauri/README.md):
//!  • minúsculas: mapeamento Unicode completo, com sigma final (String.prototype.toLowerCase);
//!  • NFKD e categorias \p{L}, \p{N}, \p{M}: dados ICU (os mesmos do V8);
//!  • tamanhos ("k.length < 8") contados em unidades UTF-16, como no JS.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use icu_normalizer::DecomposingNormalizerBorrowed;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use icu_properties::CodePointMapData;
use serde::de::{Deserializer, SeqAccess, Visitor};
use serde_json::Value;

use crate::name_table::{hash, Lista, Span, Table, Texts};

/// \s do JavaScript (WhiteSpace + LineTerminator).
pub fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

/// tidy(): aspas, travessões e espaços uniformes.
pub fn tidy(raw: &str) -> String {
    let mut mapped = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '\u{A0}' | '\u{2000}'..='\u{200B}' | '\u{202F}' => mapped.push(' '),
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{B4}' | '`' => mapped.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' => mapped.push('"'),
            '\u{2010}'..='\u{2015}' | '\u{2212}' => mapped.push('-'),
            '\u{2122}' | '\u{AE}' | '\u{A9}' => {}
            _ => mapped.push(c),
        }
    }
    // .replace(/\s+/g, " ").trim()
    let mut out = String::with_capacity(mapped.len());
    let mut space = false;
    for c in mapped.chars() {
        if is_js_space(c) {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    out
}

fn ligature(c: char) -> Option<&'static str> {
    Some(match c {
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'ø' => "o",
        'đ' => "d",
        'ł' => "l",
        'þ' => "th",
        _ => return None,
    })
}

fn roman(word: &str) -> &str {
    match word {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "xi" => "11",
        "xii" => "12",
        "xiii" => "13",
        "xiv" => "14",
        "xv" => "15",
        "xvi" => "16",
        // Peculiaridade do JS mantida de propósito: ROMAN é um objeto comum, então ROMAN["constructor"]
        // devolve a função Object, que vira este texto. Mudar isso mudaria os IDs locais de jogos com
        // "Constructor" no nome (ex.: "Bridge Constructor") já salvos na biblioteca.
        "constructor" => "function Object() { [native code] }",
        other => other,
    }
}

/// key(): minúsculas, sem acentos nem símbolos, "&"→"and", sem apóstrofo, romanos → arábicos.
pub fn key(raw: &str) -> String {
    let lower = tidy(raw).to_lowercase();
    let mut plain = String::with_capacity(lower.len());
    for c in lower.chars() {
        match ligature(c) {
            Some(text) => plain.push_str(text),
            None => plain.push(c),
        }
    }
    let decomposed = DecomposingNormalizerBorrowed::new_nfkd().normalize(&plain);
    let categories = CodePointMapData::<GeneralCategory>::new();
    // Sem marcas (\p{M}); "&" → " and "; "'" some; o resto que não é letra/número vira um espaço.
    let mut out = String::with_capacity(decomposed.len());
    let mut gap = false;
    let push_word_char = |out: &mut String, c: char, gap: &mut bool| {
        if *gap && !out.is_empty() {
            out.push(' ');
        }
        *gap = false;
        out.push(c);
    };
    for c in decomposed.chars() {
        let category = categories.get(c);
        if GeneralCategoryGroup::Mark.contains(category) || c == '\'' {
            continue;
        }
        if c == '&' {
            // " and " cercado de separadores: vira a palavra "and" isolada.
            gap = true;
            for letter in "and".chars() {
                push_word_char(&mut out, letter, &mut gap);
            }
            gap = true;
            continue;
        }
        if GeneralCategoryGroup::Letter.contains(category) || GeneralCategoryGroup::Number.contains(category) {
            push_word_char(&mut out, c, &mut gap);
        } else {
            gap = true;
        }
    }
    if out.is_empty() {
        return out;
    }
    out.split(' ').map(roman).collect::<Vec<_>>().join(" ")
}

pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

fn no_the(k: &str) -> &str {
    k.strip_prefix("the ").unwrap_or(k)
}

pub fn compact(k: &str) -> String {
    k.replace(' ', "")
}

const PRONTO: &str = "nomes.bin";

/// Índice de nomes da loja (equivalente a emptyIndex() de title-match.cjs).
#[derive(Default)]
pub struct NameIndex {
    texts: Texts,
    /// Jogos na ordem das listas: (appid, primeiro nome visto).
    games: Lista<(Span, Span)>,
    /// appid → jogo.
    ids: Table,
    exact: Table,
    loose: Table,
    tight: Table,
    warnings: Vec<String>,
}

impl NameIndex {
    fn add(&mut self, id: &str, name: &str) {
        let game = match self.ids.get(&self.texts, id) {
            Some(game) => game,
            None => {
                let game = self.games.len() as u32;
                let entry = (self.texts.add(id), self.texts.add(name));
                self.games.push(entry);
                self.ids.insert(&self.texts, entry.0, game);
                game
            }
        };
        let k = key(name);
        if k.is_empty() {
            return;
        }
        let exact = self.texts.add(&k);
        let loose = self.texts.tail(exact, no_the(&k));
        let tight = compact(no_the(&k));
        if utf16_len(&tight) >= 6 && self.tight.get(&self.texts, &tight).is_none() {
            // Nome de uma palavra só: é o mesmo texto de `loose`.
            let span = if tight == no_the(&k) { loose } else { self.texts.add(&tight) };
            self.tight.insert(&self.texts, span, game);
        }
        self.loose.insert(&self.texts, loose, game);
        self.exact.insert(&self.texts, exact, game);
    }

    /// O índice pronto que acompanha a Medusa, ao lado das listas. Só vale para as mesmas listas.
    pub fn pronto(paths: &[String]) -> Option<NameIndex> {
        let arquivo = std::fs::File::open(Path::new(paths.first()?).with_file_name(PRONTO)).ok()?;
        // Arquivo do próprio programa, só de leitura.
        let mapa = Arc::new(unsafe { memmap2::Mmap::map(&arquivo) }.ok()?);
        let marca = Self::marca(paths)?;
        if mapa.get(..marca.len())? != marca {
            return None;
        }
        let mut em = marca.len();
        let mut tabela = || Some(Table { slots: Lista::abrir(&mapa, &mut em)?, entries: Lista::abrir(&mapa, &mut em)? });
        let (ids, exact, loose, tight) = (tabela()?, tabela()?, tabela()?, tabela()?);
        Some(NameIndex { ids, exact, loose, tight, games: Lista::abrir(&mapa, &mut em)?, texts: Texts { data: Lista::abrir(&mapa, &mut em)? }, warnings: Vec::new() })
    }

    /// Formato, conferência da função de espalhamento e tamanho das listas.
    fn marca(paths: &[String]) -> Option<Vec<u8>> {
        let mut marca = b"MEDNOME1".to_vec();
        marca.extend((hash("Medusa") as u64).to_le_bytes());
        for path in paths {
            marca.extend(std::fs::metadata(path).ok()?.len().to_le_bytes());
        }
        Some(marca)
    }

    pub fn gravar(&self, paths: &[String]) -> std::io::Result<()> {
        let falta = || std::io::Error::other("lista de nomes ausente");
        let mut saida = Self::marca(paths).ok_or_else(falta)?;
        for t in [&self.ids, &self.exact, &self.loose, &self.tight] {
            t.slots.gravar(&mut saida);
            t.entries.gravar(&mut saida);
        }
        self.games.gravar(&mut saida);
        self.texts.data.gravar(&mut saida);
        std::fs::write(Path::new(paths.first().ok_or_else(falta)?).with_file_name(PRONTO), saida)
    }

    pub fn preparar(&self) {
        self.texts.data.preparar();
    }

    /// Depois de um uso grande (montar o catálogo), o arquivo sai da memória.
    pub fn soltar(&self) {
        self.texts.data.soltar();
    }

    fn id_of(&self, game: u32) -> String {
        self.texts.get(self.games[game as usize].0).to_string()
    }

    pub fn lookup_key(&self, k: &str, is_weak: bool) -> Option<String> {
        if k.is_empty() {
            return None;
        }
        let words = k.split(' ').count();
        if is_weak && words < 2 && utf16_len(k) < 8 {
            return None;
        }
        if let Some(game) = self.exact.get(&self.texts, k) {
            return Some(self.id_of(game));
        }
        if words < 2 {
            return None;
        }
        let loose = no_the(k);
        if let Some(game) = self.loose.get(&self.texts, loose) {
            return Some(self.id_of(game));
        }
        let tight = compact(loose);
        if utf16_len(&tight) >= 8 {
            return self.tight.get(&self.texts, &tight).map(|game| self.id_of(game));
        }
        None
    }

    /// Lê listas [appid, nome] (JSON) na ordem dada: a primeira lista ganha em empates de nome.
    pub fn build(paths: &[String]) -> NameIndex {
        let mut index = NameIndex::default();
        for path in paths {
            let list = std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
                // Confere o arquivo inteiro antes: uma lista cortada no meio não entra pela metade.
                serde_json::from_slice::<serde::de::IgnoredAny>(&bytes).map_err(|e| e.to_string())?;
                let mut reader = serde_json::Deserializer::from_slice(&bytes);
                reader.deserialize_seq(Names(&mut index)).map_err(|e| e.to_string())
            });
            if let Err(error) = list {
                index.warnings.push(format!("{path}: {error}"));
            }
        }
        index.texts.shrink();
        index.games.shrink();
        for table in [&mut index.ids, &mut index.exact, &mut index.loose, &mut index.tight] {
            table.shrink();
        }
        index
    }
}

/// Coloca no índice cada par da lista assim que é lido, sem montar a lista inteira na memória.
struct Names<'a>(&'a mut NameIndex);

impl<'de> Visitor<'de> for Names<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("uma lista de [appid, nome]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
        while let Some(entry) = seq.next_element::<Value>()? {
            let Value::Array(pair) = entry else { continue };
            let (Some(id), Some(Value::String(name))) = (pair.first(), pair.get(1)) else { continue };
            // String(id) do JS: número inteiro ou texto.
            let id = match id {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                Value::Null => "null".to_string(),
                _ => continue,
            };
            self.0.add(&id, name);
        }
        Ok(())
    }
}

impl NameIndex {
    pub fn name(&self, id: String) -> Option<String> {
        let game = self.ids.get(&self.texts, &id)?;
        Some(self.texts.get(self.games[game as usize].1).to_string())
    }

    pub fn tamanho(&self) -> usize {
        self.ids.len()
    }

    /// Listas que não puderam ser lidas.
    pub fn avisos(&self) -> &[String] {
        &self.warnings
    }

    pub fn has(&self, id: String) -> bool {
        self.ids.get(&self.texts, &id).is_some()
    }
}
