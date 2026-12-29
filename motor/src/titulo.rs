//! Do título de um download ao nome do jogo. Tradução fiel de libre/title-match.cjs (parse, acronyms) e das chaves de
//! libre/catalogue.cjs. Os IDs dos jogos fora da Steam saem destes nomes: mudar uma regra aqui muda IDs já salvos.

use std::sync::LazyLock;

use icu_normalizer::DecomposingNormalizerBorrowed;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use icu_properties::CodePointMapData;
use regress::Regex;

use crate::titles::{is_js_space, tidy};

/// trim() do JavaScript.
pub fn aparar(t: &str) -> &str {
    t.trim_matches(is_js_space)
}

/// normalize("NFKD") sem marcas, em minúsculas, com um espaço no lugar do que não é letra nem número.
/// `e_comercial`: "&" vira "and" e o apóstrofo some (a variante das sugestões).
pub fn norma(t: &str, e_comercial: bool) -> String {
    let categorias = CodePointMapData::<GeneralCategory>::new();
    let decomposto = DecomposingNormalizerBorrowed::new_nfkd().normalize(t);
    let sem_marcas: String = decomposto.chars().filter(|c| !GeneralCategoryGroup::Mark.contains(categorias.get(*c))).collect();
    let mut saida = String::with_capacity(sem_marcas.len());
    let mut vao = false;
    let por = |saida: &mut String, vao: &mut bool, c: char| {
        if std::mem::take(vao) && !saida.is_empty() {
            saida.push(' ');
        }
        saida.push(c);
    };
    for c in sem_marcas.to_lowercase().chars() {
        if e_comercial && c == '&' {
            vao = true;
            "and".chars().for_each(|l| por(&mut saida, &mut vao, l));
            vao = true;
            continue;
        }
        if e_comercial && c == '\'' {
            continue;
        }
        let categoria = categorias.get(c);
        if GeneralCategoryGroup::Letter.contains(categoria) || GeneralCategoryGroup::Number.contains(categoria) {
            por(&mut saida, &mut vao, c);
        } else {
            vao = true;
        }
    }
    saida
}

fn regra(texto: &str) -> Regex {
    Regex::with_flags(texto, "i").expect("expressão regular")
}

const EDICOES: &str = "(?:digital|deluxe|ultimate|complete|definitive|gold|goty|game of the year|premium|special|collector'?s?|collectors'|enhanced|anniversary|director'?s cut|standard|legendary|royal|supporter'?s?|limited|remastered|remake|reloaded|extended|final|platinum|legacy|launch|day one|super deluxe|ultimate rumble|original soundtrack|soundtrack|supporter pack|bundle|deluxe bundle)";
static FIM_EDICAO: LazyLock<Regex> = LazyLock::new(|| regra(&format!(r"\s*[:,\-]?\s*(?:the\s+)?(?:{EDICOES}\s*)+(?:edition|bundle|pack|collection|version|cut)?!?$")));
static FIM_PACOTE: LazyLock<Regex> = LazyLock::new(|| regra(r"\s*[:,\-]?\s*(?:the\s+)?(?:collection|bundle|edition|pack|trilogy pack)$"));
static VERSAO_ANTIGA: LazyLock<Regex> = LazyLock::new(|| {
    regra(r"\s*(?:(?:\s-|,)\s+(?:(?:v|ver|version|build|update|patch|rev|revision|hotfix|dev build|season\s?\d+(?:\s(?:update|patch))?)\b[\s._#:]*[\w.\-]*\d|v[.\s]?[a-z]{0,4}[.\-]?\d|(?:ms store|gog|steam|epic|xbox|early access)\b|#?\d[\d.\-]{2,}(?:\s|$)|season\s\d)|\sv\s?\d+\.\d|\s(?:build|update|rev)[\s._#]*\d|\s\d+\.\d+\.\d+|\sxbox series\b|\srecompile)")
});
static VERSAO: LazyLock<Regex> = LazyLock::new(|| {
    regra(r"\s*(?:(?:\s-|,)\s+(?:(?:v|ver|version|build|update|patch|rev|revision|hotfix|dev build|season\s?\d+(?:\s(?:update|patch))?)\b[\s._#:]*[\w.\-]*\d|v[.\s]?[a-z]{0,4}[.\-]?\d|(?:ms store|gog|steam|epic|xbox|early access)\b|#?\d[\d.\-]{2,}(?:\s|$)|season\s\d)|\sv\s?\d+\.\d|\sv\.\s?\d|\s(?:build|update|rev)[\s._#]*\d|\s\d+\.\d+\.\d+|\sxbox series\b|\srecompile)")
});
static LOJA: LazyLock<Regex> = LazyLock::new(|| regra(r"\s+(?:free\s+down?lo?ad|direct\s+download|repack|pre-?installed|portable|multi\d+|multilanguage)(?=\s|$|[(\[,])"));
static QUALQUER_EDICAO: LazyLock<Regex> = LazyLock::new(|| regra(r"\s*(?::|,|\s-)\s+(?:(?!\s-\s|[:,]).)*?\b(?:edition|bundle|pack|collection|remaster(?:ed)?|remake)!?$"));
static QUALQUER_EDICAO_ANTIGA: LazyLock<Regex> = LazyLock::new(|| regra(r"\s*(?::|,|\s-)\s+[^:,]*?\b(?:edition|bundle|pack|collection|remaster(?:ed)?|remake)!?$"));
static LIMPEZA_ANTIGA: LazyLock<Regex> = LazyLock::new(|| regra(r"\s+(?:[-–—]\s+|\[|\(|v(?:ersion)?\.?\s*\d|build\s+\d).*$"));

/// Fim de texto que pode casar com as três regras de edição. Sem um destes, nem vale chamar a expressão regular.
const FINAIS: &[&str] = &[
    "digital", "deluxe", "ultimate", "complete", "definitive", "gold", "goty", "year", "premium", "special", "collector", "collectors", "collector's", "collectors'", "collector'",
    "enhanced", "anniversary", "cut", "standard", "legendary", "royal", "supporter", "supporters", "supporter's", "supporter'", "limited", "remastered", "remake", "reloaded",
    "extended", "final", "platinum", "legacy", "launch", "day one", "rumble", "soundtrack", "pack", "bundle", "edition", "collection", "version", "remaster",
];

fn tem_final(t: &str) -> bool {
    let t = t.trim_end().strip_suffix('!').unwrap_or(t).trim_end();
    FINAIS.iter().any(|f| t.len() >= f.len() && t.is_char_boundary(t.len() - f.len()) && t[t.len() - f.len()..].eq_ignore_ascii_case(f))
}

/// replace() de uma expressão que vai até o fim do texto.
fn cortar(t: &str, regra: &Regex) -> String {
    match regra.find(t) {
        Some(achado) => {
            let r = achado.range();
            format!("{}{}", &t[..r.start], &t[r.end..])
        }
        None => t.to_string(),
    }
}

fn tirar_edicao(t: &str, regra: &Regex) -> String {
    if tem_final(t) { cortar(t, regra) } else { t.to_string() }
}

/// (19|20)dd entre parênteses, a partir daqui.
fn ano_aqui(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() >= 6 && b[0] == b'(' && (&b[1..3] == b"19" || &b[1..3] == b"20") && b[3].is_ascii_digit() && b[4].is_ascii_digit() && b[5] == b')'
}

fn juntar_espacos(t: &str) -> String {
    let mut saida = String::with_capacity(t.len());
    let mut espaco = false;
    for c in t.chars() {
        if is_js_space(c) {
            espaco = true;
        } else {
            if std::mem::take(&mut espaco) && !saida.is_empty() {
                saida.push(' ');
            }
            saida.push(c);
        }
    }
    saida
}

/// Tira o que está entre parênteses ou colchetes, menos o ano.
fn sem_parenteses(t: &str, ano: &str) -> String {
    let mut saida = String::with_capacity(t.len());
    let mut resto = t;
    while let Some(abre) = resto.find(['(', '[']) {
        saida.push_str(resto[..abre].trim_end_matches(is_js_space));
        let fecha = resto[abre + 1..].find([')', ']']).map_or(resto.len(), |i| abre + 1 + i + 1);
        if aparar(&resto[abre..fecha]) == ano {
            saida.push(' ');
            saida.push_str(ano);
        }
        resto = &resto[fecha..];
    }
    saida.push_str(resto);
    juntar_espacos(&saida)
}

fn sem_ano(t: &str) -> String {
    let mut saida = String::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        if ano_aqui(&t[i..]) {
            let ate = saida.trim_end_matches(is_js_space).len();
            saida.truncate(ate);
            i += 6;
        } else {
            let c = t[i..].chars().next().unwrap();
            saida.push(c);
            i += c.len_utf8();
        }
    }
    juntar_espacos(&saida)
}

const PONTAS: fn(char) -> bool = |c| is_js_space(c) || matches!(c, ',' | ':' | '-');

/// split por " / " e, quando o começo é uma sigla, por "GTA/Grand".
pub fn apelidos(t: &str) -> Vec<&str> {
    let b = t.as_bytes();
    let mut partes = Vec::new();
    let mut inicio = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' {
            let antes = t[inicio..i].trim_end_matches(is_js_space);
            let depois = &t[i + 1..];
            let sem = depois.trim_start_matches(is_js_space);
            if antes.len() < i - inicio && sem.len() < depois.len() {
                partes.push(antes);
                inicio = t.len() - sem.len();
                i = inicio;
                continue;
            }
            let sigla = (2..=5).contains(&i) && b[..i].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            if sigla && b.len() > i + 2 && b[i + 1].is_ascii_uppercase() && b[i + 2].is_ascii_lowercase() {
                partes.push(&t[inicio..i]);
                inicio = i + 1;
            }
        }
        i += 1;
    }
    partes.push(&t[inicio..]);
    partes
}

pub struct Titulo {
    pub base: String,
    pub ano: Option<String>,
    /// Do mais completo ao mais curto. `true`: obtido cortando o título, vale menos.
    pub candidatos: Vec<(String, bool)>,
}

struct Lista(Vec<(String, bool)>);

impl Lista {
    fn por(&mut self, x: &str, fraco: bool) {
        let x = aparar(x.trim_end_matches(PONTAS).trim_start_matches(PONTAS));
        if x.is_empty() {
            return;
        }
        match self.0.iter_mut().find(|(t, _)| t == x) {
            None => self.0.push((x.to_string(), fraco)),
            Some(achado) if !fraco => achado.1 = false,
            _ => {}
        }
    }

    fn com_edicoes(&mut self, x: &str, fraco: bool, qualquer: &Regex) {
        self.por(x, fraco);
        let mut nivel = vec![x.to_string()];
        for _ in 0..3 {
            if nivel.is_empty() {
                break;
            }
            let mut proximo: Vec<String> = Vec::new();
            for y in nivel.iter().filter(|y| tem_final(y)) {
                for regra in [qualquer, &*FIM_EDICAO, &*FIM_PACOTE] {
                    let z = cortar(y, regra);
                    let z = aparar(&z);
                    if !z.is_empty() && z != y && !proximo.iter().any(|p| p == z) {
                        proximo.push(z.to_string());
                    }
                }
            }
            for z in &proximo {
                self.por(z, fraco);
            }
            nivel = proximo;
        }
    }
}

pub fn ler(cru: &str) -> Titulo {
    ler_com(cru, false)
}

/// Nome-base pela fórmula anterior: IDs locais já salvos continuam valendo.
pub fn base_antiga(cru: &str) -> String {
    ler_com(cru, true).base
}

fn ler_com(cru: &str, antigo: bool) -> Titulo {
    let versao = if antigo { &*VERSAO_ANTIGA } else { &*VERSAO };
    let qualquer = if antigo { &*QUALQUER_EDICAO_ANTIGA } else { &*QUALQUER_EDICAO };
    let limpo = tidy(cru);
    let mut s = limpo.as_str();
    if s.starts_with('[') {
        if let Some(fecha) = s.find(']') {
            s = s[fecha + 1..].trim_start_matches(is_js_space);
        }
    }
    let mut dono = String::with_capacity(s.len());
    let mut resto = s;
    while !resto.is_empty() {
        if resto.len() >= 4 && resto.is_char_boundary(4) && resto[..4].eq_ignore_ascii_case("[DL]") {
            resto = &resto[4..];
        } else {
            let c = resto.chars().next().unwrap();
            dono.push(c);
            resto = &resto[c.len_utf8()..];
        }
    }
    let mut s = aparar(&dono);
    if !antigo {
        // "Jogo (2025) PC | RePack от xatab": tudo depois da barra vertical é da fonte.
        if let Some(barra) = s.match_indices('|').map(|(i, _)| i).find(|i| s[..*i].ends_with(is_js_space)) {
            s = s[..barra].trim_end_matches(is_js_space);
        }
        if s.len() > 3 && s.is_char_boundary(s.len() - 2) && s[s.len() - 2..].eq_ignore_ascii_case("pc") && s[..s.len() - 2].ends_with(is_js_space) {
            s = &s[..s.len() - 2];
        }
        s = aparar(s);
    }
    if let Some(achado) = LOJA.find(s) {
        if achado.start() > 0 {
            s = &s[..achado.start()];
        }
    }
    let ano = s.match_indices('(').find(|(i, _)| ano_aqui(&s[*i..])).map_or("", |(i, _)| &s[i..i + 6]);
    let s0 = sem_parenteses(s, ano);
    let s1 = aparar(s0.find(" + ").map_or(s0.as_str(), |i| &s0[..i])).to_string();
    let corte = versao.find(&s1).map_or(0, |a| a.start());
    let s2 = aparar(if corte > 0 { &s1[..corte] } else { &s1 }.trim_end_matches(PONTAS)).to_string();

    let mut lista = Lista(Vec::new());
    for x in [&s0, &s1, &s2] {
        lista.com_edicoes(x, false, qualquer);
    }
    let partes: Vec<&str> = apelidos(&s2).into_iter().map(aparar).filter(|x| !x.is_empty()).collect();
    let partes: &[&str] = if partes.len() > 1 { &partes } else { &[] };
    for a in partes {
        lista.com_edicoes(a, true, qualquer);
    }
    for b in std::iter::once(s2.as_str()).chain(partes.iter().copied()) {
        let pedacos: Vec<&str> = b.split(" - ").collect();
        for n in (1..pedacos.len()).rev() {
            lista.com_edicoes(&pedacos[..n].join(" - "), true, qualquer);
        }
    }
    if !antigo && !ano.is_empty() {
        for x in [&s0, &s1, &s2] {
            let y = sem_ano(x);
            if y != **x {
                lista.com_edicoes(&y, false, qualquer);
            }
        }
    }
    let mut base = if antigo || ano.is_empty() {
        s2.clone()
    } else {
        let y = sem_ano(&s2);
        if y.is_empty() { s2.clone() } else { y }
    };
    for _ in 0..3 {
        let z = tirar_edicao(&tirar_edicao(&base, &FIM_EDICAO), qualquer);
        let z = aparar(&z);
        if z.is_empty() || z == base {
            break;
        }
        base = z.to_string();
    }
    if base.is_empty() {
        base = if s2.is_empty() { limpo.clone() } else { s2 };
    }
    Titulo { base, ano: (!ano.is_empty()).then(|| ano[1..5].to_string()), candidatos: lista.0 }
}

/// Fórmula do ID local até a 3.9.11.
pub fn limpeza_antiga(titulo: &str) -> String {
    let z = cortar(titulo, &LIMPEZA_ANTIGA);
    let z = aparar(&z);
    if z.is_empty() { titulo.to_string() } else { z.to_string() }
}

/// "grand theft auto 4" → "gt auto 4", "gta 4". Só na busca.
pub fn siglas(k: &str) -> Vec<String> {
    let palavras: Vec<&str> = k.split(' ').filter(|p| !p.is_empty()).collect();
    let mut saida = Vec::new();
    for n in 2..=palavras.len().min(4) {
        let comeco = &palavras[..n];
        if comeco.iter().any(|p| p.as_bytes()[0].is_ascii_digit()) {
            break;
        }
        // w[0] do JavaScript é a primeira unidade UTF-16: fora do plano básico, metade de um caractere (não casa com nada).
        let mut sigla: String = comeco.iter().map(|p| p.chars().next().unwrap()).map(|c| if c.len_utf16() == 1 { c } else { '\u{FFFD}' }).collect();
        for p in &palavras[n..] {
            sigla.push(' ');
            sigla.push_str(p);
        }
        saida.push(sigla);
    }
    saida
}
