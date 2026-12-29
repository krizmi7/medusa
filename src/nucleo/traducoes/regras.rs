//! Expressões com as regras do JavaScript, como nas da Medusa original.

use regress::{Match, Regex};


/// Com opções: "i", "u", "m"…
pub fn com(texto: &str, opcoes: &str) -> Regex {
    Regex::with_flags(texto, opcoes).unwrap()
}

/// A expressão guardada na primeira vez que é usada.
macro_rules! regra {
    ($texto:expr) => {
        regra!($texto, "")
    };
    ($texto:expr, $opcoes:expr) => {{
        static R: std::sync::LazyLock<regress::Regex> = std::sync::LazyLock::new(|| $crate::nucleo::traducoes::regras::com(&$texto, $opcoes));
        &*R
    }};
}
pub(crate) use regra;

pub fn tem(r: &Regex, texto: &str) -> bool {
    r.find(texto).is_some()
}

/// O grupo `n` do primeiro achado.
pub fn grupo<'a>(r: &Regex, texto: &'a str, n: usize) -> Option<&'a str> {
    r.find(texto)?.group(n).map(|g| &texto[g])
}

pub fn do_achado<'a>(m: &Match, texto: &'a str, n: usize) -> Option<&'a str> {
    m.group(n).map(|g| &texto[g])
}

pub fn trocar_com(r: &Regex, texto: &str, mut por: impl FnMut(&Match) -> String) -> String {
    let (mut saida, mut em) = (String::with_capacity(texto.len()), 0);
    for m in r.find_iter(texto) {
        saida.push_str(&texto[em..m.start()]);
        saida.push_str(&por(&m));
        em = m.end();
    }
    saida.push_str(&texto[em..]);
    saida
}

pub fn trocar(r: &Regex, texto: &str, por: &str) -> String {
    trocar_com(r, texto, |_| por.to_string())
}

/// Só o primeiro.
pub fn trocar_um(r: &Regex, texto: &str, por: &str) -> String {
    match r.find(texto) {
        Some(m) => format!("{}{por}{}", &texto[..m.start()], &texto[m.end()..]),
        None => texto.to_string(),
    }
}

pub fn decompor(t: &str) -> String {
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd().normalize(t).into_owned()
}
