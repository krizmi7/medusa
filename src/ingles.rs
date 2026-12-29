//! A Medusa em inglês. No código, todo texto é escrito em português, e ele mesmo é a chave em `recursos/ingles.json`. As
//! funções que desenham texto passam por `tr`, que troca pelo inglês na hora de mostrar. Em português, `tr` não faz nada.
//!
//! Para achar o que ficou sem tradução, na versão de desenvolvimento: MEDUSA_SEM_INGLES=arquivo.txt.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::nucleo::{banco, leituras};

static INGLES: AtomicBool = AtomicBool::new(false);

/// A Medusa está em inglês?
pub fn ligado() -> bool {
    INGLES.load(Ordering::Relaxed)
}

/// Só português e inglês: qualquer português vira pt-BR; os demais idiomas, inglês.
fn idioma_da_medusa(idioma: &str) -> &'static str {
    if idioma.get(..2).is_some_and(|i| i.eq_ignore_ascii_case("pt")) { "pt-BR" } else { "en" }
}

/// O idioma do sistema, como em "pt_BR.UTF-8".
fn do_sistema() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|n| std::env::var(n).ok()).find(|v| !v.is_empty()).unwrap_or_default()
}

/// Ao abrir: o idioma escolhido ou, na primeira vez, o do sistema.
pub fn escolher() {
    #[cfg(debug_assertions)]
    if let Ok(i) = std::env::var("MEDUSA_IDIOMA") {
        INGLES.store(i == "en", Ordering::Relaxed);
        return;
    }
    let guardado = leituras::preferencias()["language"].as_str().unwrap_or("").to_string();
    let idioma = idioma_da_medusa(&if guardado.is_empty() { do_sistema() } else { guardado.clone() });
    if guardado != idioma {
        let _ = leituras::mudar_preferencias(&json!({ "language": idioma }));
    }
    if banco::ler("language").ok().flatten().as_deref() != Some(idioma) {
        let _ = banco::gravar("language".into(), idioma.into());
    }
    // Por último: quem perceber a troca já encontra o idioma novo guardado.
    INGLES.store(idioma == "en", Ordering::Relaxed);
}

/// Um número escrito à brasileira ("1.234,5"), no jeito do idioma.
pub fn numero(texto: String) -> String {
    if !ligado() {
        return texto;
    }
    texto.chars().map(|c| match c { '.' => ',', ',' => '.', c => c }).collect()
}

/// O texto no idioma da Medusa.
pub fn tr(texto: &str) -> Cow<'_, str> {
    if !ligado() || !texto.contains(char::is_alphabetic) {
        return Cow::Borrowed(texto);
    }
    thread_local!(static JA: RefCell<HashMap<String, Option<Rc<str>>>> = RefCell::default());
    JA.with_borrow_mut(|ja| {
        if let Some(pronto) = ja.get(texto) {
            return pronto.as_ref().map_or(Cow::Borrowed(texto), |i| Cow::Owned(i.to_string()));
        }
        // Porcentagens e velocidades mudam sem parar: não deixa crescer para sempre.
        if ja.len() > 8000 {
            ja.clear();
        }
        let novo = traduzir(texto);
        #[cfg(debug_assertions)]
        if novo.is_none() {
            anotar(texto);
        }
        ja.insert(texto.to_string(), novo.as_deref().map(Rc::from));
        novo.map_or(Cow::Borrowed(texto), Cow::Owned)
    })
}

struct Molde {
    regra: Regex,
    /// O maior pedaço fixo: confere antes da regra, que é mais lenta.
    fixo: String,
    nomes: Vec<String>,
    ingles: String,
}

struct Dicionario {
    exatos: HashMap<String, String>,
    maiusculas: HashMap<String, String>,
    moldes: Vec<Molde>,
}

static VARIAVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{(\w+)\}\}").unwrap());

static DICIONARIO: LazyLock<Dicionario> = LazyLock::new(|| {
    let tudo: Value = serde_json::from_str(include_str!("../recursos/ingles.json")).unwrap_or_default();
    let (mut exatos, mut maiusculas, mut moldes) = (HashMap::new(), HashMap::new(), Vec::new());
    for (chave, ingles) in tudo.as_object().into_iter().flatten() {
        let ingles = ingles.as_str().unwrap_or("").to_string();
        if !chave.contains("{{") {
            maiusculas.insert(chave.to_uppercase(), ingles.to_uppercase());
            exatos.insert(chave.clone(), ingles);
            continue;
        }
        let nomes: Vec<String> = VARIAVEL.captures_iter(chave).map(|c| c[1].to_string()).collect();
        let fixos: Vec<&str> = VARIAVEL.split(chave).collect();
        let Some(fixo) = fixos.iter().max_by_key(|f| f.trim().len()).filter(|f| f.chars().any(char::is_alphabetic)) else { continue };
        // Com pouco texto fixo ("{{a}} de {{b}}"), só números servem no meio: "Jogo de Teste" é o nome de um jogo.
        let bastante = fixos.iter().flat_map(|f| f.chars()).filter(|c| c.is_alphabetic()).count() >= 8 || chave.contains([':', '(']);
        let valor = if bastante { "((?s:.*?))" } else { r"([\d<][\d.,:/]*(?: ?(?:%|[KMGT]?B|h|min|m|s))?(?: \d+ ?(?:min|m))?)" };
        let regra = format!("^{}$", fixos.iter().map(|f| regex::escape(f)).collect::<Vec<_>>().join(valor));
        moldes.push((chave.len(), Molde { regra: Regex::new(&regra).unwrap(), fixo: fixo.to_string(), nomes, ingles }));
    }
    // Os mais específicos primeiro.
    moldes.sort_by_key(|m| std::cmp::Reverse(m.0));
    Dicionario { exatos, maiusculas, moldes: moldes.into_iter().map(|m| m.1).collect() }
});

/// None quando não há o que trocar.
fn traduzir(texto: &str) -> Option<String> {
    let d = &*DICIONARIO;
    if let Some(i) = d.exatos.get(texto) {
        return Some(i.clone());
    }
    let limpo = texto.trim();
    if limpo.is_empty() {
        return None;
    }
    if limpo.len() < texto.len() {
        let i = texto.find(limpo)?;
        return Some(format!("{}{}{}", &texto[..i], traduzir(limpo)?, &texto[i + limpo.len()..]));
    }
    if !texto.contains(char::is_lowercase) {
        if let Some(i) = d.maiusculas.get(texto) {
            return Some(i.clone());
        }
    }
    // Descrições e novidades vêm de fora, já no idioma certo.
    if texto.len() > 900 {
        return None;
    }
    for m in &d.moldes {
        if !texto.contains(&m.fixo) {
            continue;
        }
        if let Some(c) = m.regra.captures(texto) {
            let valor = |nome: &str| m.nomes.iter().position(|n| n == nome).map_or(String::new(), |i| no_meio(&c[i + 1]));
            return Some(VARIAVEL.replace_all(&m.ingles, |c: &regex::Captures| valor(&c[1])).into_owned());
        }
    }
    // Pedaços lado a lado, e mensagens feitas de mais de uma frase.
    if texto.contains(" · ") {
        return juntar(texto, " · ");
    }
    if texto.contains('\n') {
        return juntar(texto, "\n");
    }
    static FRASES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?”)] [\p{Lu}“]").unwrap());
    let cortes: Vec<usize> = FRASES.find_iter(texto).map(|f| f.end() - texto[..f.end()].chars().next_back().map_or(1, char::len_utf8)).collect();
    cortes.into_iter().rev().find_map(|i| Some(format!("{} {}", traduzir(texto[..i].trim_end())?, t_ou(&texto[i..]))))
}

fn t_ou(texto: &str) -> String {
    traduzir(texto).unwrap_or_else(|| texto.to_string())
}

fn juntar(texto: &str, vao: &str) -> Option<String> {
    let mut mudou = false;
    let partes: Vec<String> = texto.split(vao).map(|p| traduzir(p).inspect(|_| mudou = true).unwrap_or_else(|| p.to_string())).collect();
    mudou.then(|| partes.join(vao))
}

/// Um valor no meio da frase: nomes de uma palavra ficam como estão, porque podem ser o nome de um jogo.
fn no_meio(texto: &str) -> String {
    if texto.contains(' ') { t_ou(texto) } else { texto.to_string() }
}

#[cfg(debug_assertions)]
fn anotar(texto: &str) {
    static ARQUIVO: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(|| std::env::var_os("MEDUSA_SEM_INGLES").map(Into::into));
    static VISTOS: LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);
    let Some(arquivo) = &*ARQUIVO else { return };
    if VISTOS.lock().unwrap().insert(texto.to_string()) {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(arquivo) {
            let _ = std::io::Write::write_all(&mut f, format!("{}\n", json!(texto)).as_bytes());
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn idiomas() {
        assert_eq!(["pt_BR.UTF-8", "pt-PT", "en_US.UTF-8", "C", "", "es", "é"].map(idioma_da_medusa), ["pt-BR", "pt-BR", "en", "en", "en", "en", "en"]);
    }

    #[test]
    fn troca() {
        let i = |t: &str| traduzir(t).unwrap_or_else(|| "—".into());
        assert_eq!(i("Biblioteca"), "Library");
        assert_eq!(i("BIBLIOTECA"), "LIBRARY");
        assert_eq!(i(" Biblioteca "), " Library ");
        for nome in ["Hollow Knight", "Jogo de Teste", "Terminar em 2027", "Caçador de segredos", "Dia dos jogos", "Versão final"] {
            assert_eq!(i(nome), "—");
        }
        assert_eq!(i("3 de 10"), "3 of 10");
        assert_eq!(i("de 4,5 GB"), "of 4,5 GB");
        assert_eq!(i("3 versões em 1 fonte"), "3 versions in 1 source");
        assert_eq!(i("há 3 dias"), "3 days ago");
        assert_eq!(i("Biblioteca · Hollow Knight"), "Library · Hollow Knight");
        assert_eq!(i("Conexão cancelada. Nada mudou. Biblioteca"), "Connection cancelled. Nothing changed. Library");
        // O nome do jogo fica como está, mesmo parecendo uma palavra da Medusa.
        assert!(i("O que já foi baixado de Perfil será apagado.").contains("Perfil"));
    }

    /// As variáveis do inglês existem no português, e nenhum texto ficou vazio.
    #[test]
    fn dicionario_inteiro() {
        let tudo: Value = serde_json::from_str(include_str!("../recursos/ingles.json")).unwrap();
        for (chave, ingles) in tudo.as_object().unwrap() {
            let ingles = ingles.as_str().unwrap();
            assert!(!ingles.trim().is_empty(), "{chave}");
            for c in VARIAVEL.captures_iter(ingles) {
                assert!(chave.contains(&c[0]), "{chave} -> {ingles}");
            }
        }
        assert!(DICIONARIO.moldes.len() > 200);
    }
}
