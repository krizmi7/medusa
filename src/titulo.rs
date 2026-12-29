//! Lê os títulos das opções de download: versão, edição e o que sobra.

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Titulo {
    /// A versão quando o título traz uma; senão a edição, ou o que sobrar.
    pub nome: String,
    pub edicao: String,
    pub detalhe: String,
}

fn regra(texto: &str) -> Regex {
    RegexBuilder::new(texto).case_insensitive(true).build().unwrap()
}

static VERSAO: LazyLock<Regex> = LazyLock::new(|| {
    regra(r"\b(?:builds?\s*\d[\d.]*[a-z]?(?:\s*/\s*\d[\d.]*)*|v\s?\d+(?:[._]\d+)+[a-z]?|v\d{2,}|(?:version|versão|ver\.)\s*\d+(?:[._]\d+)*|update\s*\d+(?:[._]\d+)*)\b")
});
static EDICAO: LazyLock<Regex> = LazyLock::new(|| {
    regra(r"\b(?:(?:digital\s+)?(?:ultimate|deluxe|complete|definitive|gold|premium|anniversary|enhanced|collector'?s|special|standard|legendary|royal|game of the year|goty)(?:\s+edition)?|director'?s\s+cut|remastered)\b")
});
/// O que sai do resto do título, na ordem, e o que fica no lugar.
static LIMPEZA: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        // [FitGirl Repack], [DODI]: a fonte já aparece na janela.
        (r"\[[^\]]*\]", " "),
        (r"\bfree\s+download\b", " "),
        (r"\(\s*[+&,]\s*", "("),
        (r"\(\s*\)", " "),
        (r"\s*[–—:|,]\s*", " "),
        (r"\s+", " "),
        (r"^[^\p{L}\p{N}(]+|[^\p{L}\p{N})]+$", ""),
        (r"^\)+|\(+$", ""),
    ]
    .map(|(de, para)| (regra(de), para))
    .into()
});

fn com_v(texto: &str, corte: usize) -> String {
    texto[corte..].trim_start().to_string()
}

fn arrumar_versao(texto: &str) -> String {
    let limpo = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    let minusculo = limpo.to_lowercase();
    if minusculo.starts_with("build") {
        let corte = if minusculo.starts_with("builds") { 6 } else { 5 };
        return format!("Build {}", com_v(&limpo, corte).replace(" / ", "/").replace("/ ", "/").replace(" /", "/"));
    }
    if minusculo.starts_with("update") {
        return format!("Update {}", com_v(&limpo, 6));
    }
    for comeco in ["version", "versão", "ver."] {
        if minusculo.starts_with(comeco) {
            return format!("v{}", com_v(&limpo, comeco.len()));
        }
    }
    format!("v{}", com_v(&limpo, 1))
}

fn com_maiusculas(texto: &str) -> String {
    let palavra = |p: &str| {
        if p.eq_ignore_ascii_case("goty") {
            return "GOTY".to_string();
        }
        let p = p.to_lowercase();
        let mut letras = p.chars();
        letras.next().map_or(String::new(), |c| c.to_uppercase().chain(letras).collect())
    };
    texto.split_whitespace().map(palavra).collect::<Vec<_>>().join(" ")
}

/// Tira os parênteses que sobram ou que embrulham o texto todo.
fn equilibrar(texto: &str) -> String {
    let mut t = texto.to_string();
    if t.starts_with('(') && t.ends_with(')') && t.matches(['(', ')']).count() == 2 {
        t = t[1..t.len() - 1].to_string();
    }
    let mut abertos = 0;
    let mut saida = String::new();
    for c in t.chars() {
        match c {
            '(' => abertos += 1,
            ')' if abertos == 0 => continue,
            ')' => abertos -= 1,
            _ => {}
        }
        saida.push(c);
    }
    for _ in 0..abertos {
        if let Some(i) = saida.rfind('(') {
            saida.remove(i);
        }
    }
    saida.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn ler(titulo: &str, jogo: &str) -> Titulo {
    let mut resto = format!(" {titulo} ");
    let palavras: Vec<String> = jogo.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(regex::escape).collect();
    // O nome do jogo sai com a pontuação colada nele ("Plus!", "2:").
    if !palavras.is_empty() {
        let nome = regra(&(palavras.join(r"[^\p{L}\p{N}]*") + r"[^\p{L}\p{N}\s(]*"));
        resto = nome.replace(&resto, " ").into_owned();
    }
    let mut tirar = |regra: &Regex| {
        let achou = regra.find(&resto)?.as_str().to_string();
        resto = resto.replacen(&achou, " ", 1);
        Some(achou)
    };
    let versao = tirar(&VERSAO).map(|v| arrumar_versao(&v));
    let edicao = tirar(&EDICAO).map(|e| com_maiusculas(&e));
    for (de, para) in LIMPEZA.iter() {
        resto = de.replace_all(&resto, *para).into_owned();
    }
    let detalhe = equilibrar(resto.trim());
    match (versao, edicao) {
        (Some(nome), edicao) => Titulo { nome, edicao: edicao.unwrap_or_default(), detalhe },
        (None, Some(nome)) => Titulo { nome, edicao: String::new(), detalhe },
        // Só o nome do jogo: não há o que destacar.
        _ => Titulo { nome: if detalhe.is_empty() { "Versão padrão".into() } else { detalhe }, ..Default::default() },
    }
}

/// "from 12.4 GB" vira ("12,4", "GB") e o total em bytes.
pub fn tamanho(texto: &str) -> Option<(String, &'static str, f64)> {
    static REGRA: LazyLock<Regex> = LazyLock::new(|| regra(r"(\d+(?:\.\d+)?)\s*(TB|GB|MB|KB)"));
    let texto = texto.replacen(',', ".", 1);
    let achou = REGRA.captures(&texto)?;
    let numero: f64 = achou[1].parse().ok()?;
    let (nome, vezes) = match achou[2].to_uppercase().as_str() {
        "KB" => ("KB", 1e3),
        "MB" => ("MB", 1e6),
        "GB" => ("GB", 1e9),
        _ => ("TB", 1e12),
    };
    let escrito = if numero >= 100.0 { format!("{numero:.0}") } else { crate::ingles::numero(format!("{numero:.1}").trim_end_matches(".0").replace('.', ",")) };
    Some((escrito, nome, numero * vezes))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn partes(titulo: &str, jogo: &str) -> [String; 3] {
        let t = ler(titulo, jogo);
        [t.nome, t.edicao, t.detalhe]
    }

    #[test]
    fn titulos() {
        assert_eq!(partes("The Elder Scrolls V: Skyrim (v1.9.32.0.8 + 3 DLCs, MULTi9) [FitGirl Repack]", "The Elder Scrolls V: Skyrim"), ["v1.9.32.0.8", "", "3 DLCs MULTi9"]);
        assert_eq!(partes("The Elder Scrolls V Skyrim Legendary Edition Build 1234567", "The Elder Scrolls V: Skyrim"), ["Build 1234567", "Legendary Edition", ""]);
        assert_eq!(partes("The Elder Scrolls V: Skyrim", "The Elder Scrolls V: Skyrim"), ["Versão padrão", "", ""]);
        assert_eq!(partes("Hades Free Download (v1.38290)", "Hades"), ["v1.38290", "", ""]);
        assert_eq!(partes("ELDEN RING: Deluxe Edition (Builds 123 / 456 + Bonus)", "ELDEN RING"), ["Build 123/456", "Deluxe Edition", "Bonus"]);
        assert_eq!(partes("Jogo GOTY", "Jogo")[0], "GOTY");
        assert_eq!(partes("Jogo Versão 2.1", "Jogo")[0], "v2.1");
    }

    #[test]
    fn tamanhos() {
        assert_eq!(tamanho("from 12.4 GB"), Some(("12,4".into(), "GB", 12.4e9)));
        assert_eq!(tamanho("700MB").unwrap().0, "700");
        assert_eq!(tamanho("25,0 gb").unwrap().0, "25");
        assert!(tamanho("N/A").is_none());
    }
}
