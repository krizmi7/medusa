//! As conquistas que o próprio jogo grava no PC, sem uma lista por jogo: Ren'Py guarda no arquivo "persistent", a Unity no
//! Registro do Windows (PlayerPrefs), e muitos em JSON, INI ou XML no save. Aqui se procuram os nomes internos EXATOS das
//! conquistas da Steam daquele jogo, num lugar que seja mesmo um registro delas, e com um valor que diga "feita".

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::Regex;
use serde_json::Value;

use crate::nucleo::util;

const MAIOR: usize = 16 * 1024 * 1024;

#[derive(Default, Debug)]
pub struct Achadas {
    pub feitas: BTreeSet<String>,
    /// Citadas em registros válidos, feitas ou não.
    pub vistas: BTreeSet<String>,
}

fn chave(texto: &str) -> String {
    DecomposingNormalizerBorrowed::new_nfkd().normalize(texto).chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// Data entre 2000 e daqui a um ano, em segundos ou milissegundos.
fn e_data(n: f64) -> bool {
    let ms = if n < 1e11 { n * 1000.0 } else { n };
    ms >= 946_684_800_000.0 && ms <= util::agora_ms() as f64 + 365.0 * 24.0 * 3_600_000.0
}

fn texto_diz(v: &str) -> Option<bool> {
    let v = v.trim().to_lowercase();
    match v.as_str() {
        "1" | "true" | "yes" | "unlocked" | "achieved" | "done" => Some(true),
        "0" | "false" | "no" | "locked" | "" => Some(false),
        _ => ((9..=13).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()) && e_data(v.parse().unwrap_or(0.0))).then_some(true),
    }
}

/// O valor diz "feita"? Um contador ("KILLS_100": 57) não diz nada.
fn diz(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Null => Some(false),
        Value::Number(n) => match n.as_f64().unwrap_or(-1.0) {
            1.0 => Some(true),
            0.0 => Some(false),
            n => e_data(n).then_some(true),
        },
        Value::String(t) => texto_diz(t),
        Value::Object(o) => {
            const ESTADOS: [&str; 11] = ["unlocked", "achieved", "isunlocked", "isachieved", "earned", "granted", "completed", "done", "state", "value", "status"];
            o.iter().find(|(c, _)| ESTADOS.contains(&c.to_lowercase().as_str())).and_then(|(_, v)| diz(v))
        }
        Value::Array(_) => None,
    }
}

struct Coleta<'a> {
    nomes: &'a HashMap<String, &'a str>,
    achadas: &'a mut Achadas,
}

impl Coleta<'_> {
    fn qual(&self, texto: &str) -> Option<String> {
        self.nomes.get(&chave(texto)).map(|n| n.to_string())
    }
    /// Vale se cita dois nomes ou mais, se é claramente um lugar de conquistas, ou se o nome não aparece por acaso.
    fn anotar(&mut self, entradas: &[(String, Option<bool>)], e_lugar: bool) {
        let nomes: BTreeSet<&String> = entradas.iter().map(|(n, _)| n).collect();
        let raro = |n: &str| {
            let b = n.as_bytes();
            n.contains(['_', '-', '.']) || b.windows(2).any(|p| p[0].is_ascii_lowercase() && p[1].is_ascii_uppercase()) || chave(n).len() >= 10
        };
        if nomes.is_empty() || nomes.len() < 2 && !e_lugar && !raro(nomes.first().unwrap()) {
            return;
        }
        for (nome, feita) in entradas {
            self.achadas.vistas.insert(nome.clone());
            if *feita == Some(true) {
                self.achadas.feitas.insert(nome.clone());
            }
        }
    }

    fn json(&mut self, v: &Value, nome: &str, fundo: u32) {
        static LUGAR: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)unlock|achiev|earned|trophy|trophies|complete|obtained|got|granted|desbloq").unwrap());
        static FEITAS: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)unlock|earned|obtained|granted|achieved|completed|desbloq|^got").unwrap());
        static LISTA: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)achiev|trophy|trophies|conquist").unwrap());
        static NUMERO: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)^(name|id|apiname|api_name|key|achievement|achievementid|achievement_id)$").unwrap());
        if fundo > 40 {
            return;
        }
        let mut entradas: Vec<(String, Option<bool>)> = Vec::new();
        match v {
            Value::Array(l) => {
                let mut soltas = Vec::new();
                for i in l {
                    let (qual, estado) = match i {
                        Value::String(t) => (self.qual(t), None),
                        Value::Object(o) => (o.iter().find(|(c, _)| NUMERO.is_match(c)).and_then(|(_, v)| self.qual(v.as_str()?)), diz(i)),
                        _ => continue,
                    };
                    if let Some(qual) = qual {
                        if estado.is_none() {
                            soltas.push(entradas.len());
                        }
                        entradas.push((qual, estado));
                    }
                }
                // Uma lista só de nomes é a das FEITAS se o nome dela diz isso. "achievements" também vale, a menos que traga
                // quase todas do jogo: aí é a lista de definições.
                let citadas = entradas.iter().map(|(n, _)| n).collect::<BTreeSet<_>>().len();
                let total = self.nomes.values().collect::<BTreeSet<_>>().len();
                if FEITAS.is_match(nome) || LISTA.is_match(nome) && (citadas as f64) < total as f64 * 0.9 {
                    soltas.into_iter().for_each(|i| entradas[i].1 = Some(true));
                }
            }
            Value::Object(o) => entradas.extend(o.iter().filter_map(|(c, v)| Some((self.qual(c)?, diz(v))))),
            _ => return,
        }
        self.anotar(&entradas, LUGAR.is_match(nome));
        match v {
            Value::Array(l) => l.iter().enumerate().for_each(|(i, v)| self.json(v, &i.to_string(), fundo + 1)),
            Value::Object(o) => o.iter().for_each(|(c, v)| self.json(v, c, fundo + 1)),
            _ => {}
        }
    }

    /// INI, "nome = valor" e XML simples.
    fn texto(&mut self, texto: &str) {
        static LINHA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^[ \t]*"?([A-Za-z0-9_.\- ]{3,80})"?[ \t]*[=:][ \t]*"?([^\r\n",;]*)"#).unwrap());
        static SECAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\[([^\]\r\n]{3,80})\][ \t]*\r?\n((?:(?:[^\[\r\n][^\r\n]*)?\r?\n)*(?:[^\[\r\n][^\r\n]*)?)").unwrap());
        static ESTADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^[ \t]*(?:achieved|unlocked|earned|state)[ \t]*=[ \t]*([^\r\n;]*)").unwrap());
        static ELEMENTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([A-Za-z][\w.\-]{2,79})(?:\s[^>]*)?>([^<]{0,40})</([\w.\-]+)>").unwrap());
        static ATRIBUTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<\w+[^>]*?\b(?:name|id|key)="([^"]{3,80})"([^>]*)>"#).unwrap());
        static VALOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b(?:unlocked|achieved|value|state)="([^"]*)""#).unwrap());
        let mut entradas = Vec::new();
        for c in LINHA.captures_iter(texto) {
            entradas.extend(self.qual(&c[1]).map(|n| (n, texto_diz(&c[2]))));
        }
        for c in SECAO.captures_iter(texto) {
            entradas.extend(self.qual(&c[1]).map(|n| (n, ESTADO.captures(&c[2]).and_then(|e| texto_diz(&e[1])))));
        }
        for c in ELEMENTO.captures_iter(texto).filter(|c| c[1] == c[3]) {
            entradas.extend(self.qual(&c[1]).map(|n| (n, texto_diz(&c[2]))));
        }
        for c in ATRIBUTO.captures_iter(texto) {
            entradas.extend(self.qual(&c[1]).map(|n| (n, VALOR.captures(&c[2]).and_then(|e| texto_diz(&e[1])))));
        }
        self.anotar(&entradas, false);
    }
}

fn em_texto(d: &[u8]) -> Option<String> {
    let utf16 = |d: &[u8]| String::from_utf16_lossy(&d.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>());
    if d.starts_with(&[0xff, 0xfe]) {
        return Some(utf16(&d[2..]));
    }
    let amostra = &d[..d.len().min(4096)];
    let ruins = amostra.iter().filter(|b| **b < 9 || (14..32).contains(*b)).count();
    if ruins as f64 > amostra.len() as f64 * 0.02 {
        let zeros = amostra.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
        return (zeros as f64 > amostra.len() as f64 * 0.4).then(|| utf16(d));
    }
    Some(String::from_utf8_lossy(d).trim_start_matches('\u{feff}').to_string())
}

// ---- Ren'Py: um pickle do Python, comprimido ----

enum Py {
    Outro,
    Texto(String),
    Lista(Vec<usize>),
    Mapa(Vec<(usize, usize)>),
    Objeto { classe: String, partes: Vec<usize>, estado: Vec<(usize, usize)> },
}

/// Só monta os dados: nada do arquivo é executado.
fn ler_pickle(d: &[u8]) -> Option<(Vec<Py>, usize)> {
    let mut nos: Vec<Py> = Vec::new();
    let (mut pilha, mut marcas): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut lembrados: HashMap<usize, usize> = HashMap::new();
    let mut em = 0usize;
    fn pegar<'a>(d: &'a [u8], em: &mut usize, n: usize) -> Option<&'a [u8]> {
        let p = d.get(*em..em.checked_add(n)?)?;
        *em += n;
        Some(p)
    }
    let numero = |b: &[u8]| b.iter().rev().fold(0usize, |n, b| n << 8 | *b as usize);
    let linha = |em: &mut usize| -> Option<String> {
        let fim = d[*em..].iter().position(|b| *b == b'\n')?;
        let t = d[*em..*em + fim].iter().map(|b| *b as char).collect();
        *em += fim + 1;
        Some(t)
    };
    for _ in 0..5_000_000 {
        let op = *d.get(em)?;
        em += 1;
        let mut novo = None;
        macro_rules! ate_a_marca {
            () => {{
                let m = marcas.pop()?;
                if m > pilha.len() {
                    return None;
                }
                pilha.split_off(m)
            }};
        }
        fn por(nos: &mut [Py], alvo: usize, itens: Vec<(usize, usize)>) {
            match &mut nos[alvo] {
                Py::Mapa(m) => m.extend(itens),
                Py::Objeto { estado, .. } => estado.extend(itens),
                _ => {}
            }
        }
        fn somar(nos: &mut [Py], alvo: usize, itens: Vec<usize>) {
            match &mut nos[alvo] {
                Py::Lista(l) => l.extend(itens),
                Py::Objeto { partes, .. } => partes.extend(itens),
                _ => {}
            }
        }
        fn chamar(nos: &[Py], classe: usize, args: Option<usize>, soltos: Vec<usize>) -> Py {
            let nome = if let Py::Objeto { classe, .. } = &nos[classe] { classe.clone() } else { String::new() };
            let partes = args.map_or(soltos, |a| if let Py::Lista(l) = &nos[a] { l.clone() } else { Vec::new() });
            if nome.rsplit('.').next().is_some_and(|n| n == "set" || n == "frozenset") {
                let dentro = partes.first().and_then(|p| if let Py::Lista(l) = &nos[*p] { Some(l.clone()) } else { None });
                return Py::Lista(dentro.unwrap_or_default());
            }
            Py::Objeto { classe: nome, partes, estado: Vec::new() }
        }
        let classe = |t: String| Py::Objeto { classe: t, partes: Vec::new(), estado: Vec::new() };
        match op {
            0x80 => em += 1,
            0x95 => em += 8,
            b'.' => return Some((nos, pilha.pop()?)),
            b'(' => marcas.push(pilha.len()),
            b'0' => drop(pilha.pop()),
            b'1' => drop(ate_a_marca!()),
            b'2' => pilha.push(*pilha.last()?),
            b'N' | 0x88 | 0x89 => novo = Some(Py::Outro),
            b'J' => (em, novo) = (em + 4, Some(Py::Outro)),
            b'K' => (em, novo) = (em + 1, Some(Py::Outro)),
            b'M' => (em, novo) = (em + 2, Some(Py::Outro)),
            0x8a => {
                let n = pegar(d, &mut em, 1)?[0] as usize;
                (em, novo) = (em + n, Some(Py::Outro));
            }
            0x8b => {
                let n = numero(pegar(d, &mut em, 4)?);
                (em, novo) = (em.checked_add(n)?, Some(Py::Outro));
            }
            b'G' => (em, novo) = (em + 8, Some(Py::Outro)),
            b'I' | b'L' | b'F' => {
                linha(&mut em)?;
                novo = Some(Py::Outro);
            }
            b'S' => novo = Some(Py::Texto(linha(&mut em)?.trim_matches(['"', '\'']).into())),
            b'V' => novo = Some(Py::Texto(linha(&mut em)?)),
            b'U' | b'T' | 0x8c | b'X' | 0x8d | b'C' | b'B' | 0x8e | 0x96 => {
                let n = match op {
                    b'U' | 0x8c | b'C' => 1,
                    b'T' | b'X' | b'B' => 4,
                    _ => 8,
                };
                let tamanho = numero(pegar(d, &mut em, n)?);
                let b = pegar(d, &mut em, tamanho)?;
                novo = Some(match op {
                    b'C' | b'B' | 0x8e | 0x96 => Py::Outro,
                    _ => Py::Texto(String::from_utf8_lossy(b).into_owned()),
                });
            }
            b'}' => novo = Some(Py::Mapa(Vec::new())),
            b']' | b')' | 0x8f => novo = Some(Py::Lista(Vec::new())),
            b'd' => novo = Some(Py::Mapa(ate_a_marca!().chunks_exact(2).map(|p| (p[0], p[1])).collect())),
            b'l' | b't' | 0x91 => novo = Some(Py::Lista(ate_a_marca!())),
            0x85..=0x87 => {
                let quantos = (op - 0x84) as usize;
                novo = Some(Py::Lista(pilha.split_off(pilha.len().checked_sub(quantos)?)));
            }
            0x90 | b'e' => {
                let itens = ate_a_marca!();
                somar(&mut nos, *pilha.last()?, itens);
            }
            b'a' => {
                let v = pilha.pop()?;
                somar(&mut nos, *pilha.last()?, vec![v]);
            }
            b's' => {
                let (v, c) = (pilha.pop()?, pilha.pop()?);
                por(&mut nos, *pilha.last()?, vec![(c, v)]);
            }
            b'u' => {
                let itens = ate_a_marca!().chunks_exact(2).map(|p| (p[0], p[1])).collect();
                por(&mut nos, *pilha.last()?, itens);
            }
            b'c' => novo = Some(classe(format!("{}.{}", linha(&mut em)?, linha(&mut em)?))),
            0x93 => {
                let (nome, modulo) = (pilha.pop()?, pilha.pop()?);
                let t = |i: usize| if let Py::Texto(t) = &nos[i] { t.clone() } else { String::new() };
                novo = Some(classe(format!("{}.{}", t(modulo), t(nome))));
            }
            b'R' | 0x81 | 0x92 => {
                if op == 0x92 {
                    pilha.pop()?;
                }
                let (args, c) = (pilha.pop()?, pilha.pop()?);
                novo = Some(chamar(&nos, c, Some(args), Vec::new()));
            }
            b'o' => {
                let mut itens = ate_a_marca!();
                if itens.is_empty() {
                    return None;
                }
                let c = itens.remove(0);
                novo = Some(chamar(&nos, c, None, itens));
            }
            b'i' => {
                let c = classe(format!("{}.{}", linha(&mut em)?, linha(&mut em)?));
                nos.push(c);
                novo = Some(chamar(&nos, nos.len() - 1, None, ate_a_marca!()));
            }
            b'b' => {
                let estado = pilha.pop()?;
                let alvo = *pilha.last()?;
                let partes = if let Py::Lista(l) = &nos[estado] { l.clone() } else { vec![estado] };
                if matches!(nos[alvo], Py::Lista(_)) {
                    somar(&mut nos, alvo, partes);
                } else {
                    let itens: Vec<(usize, usize)> = partes.iter().filter_map(|p| if let Py::Mapa(m) = &nos[*p] { Some(m.clone()) } else { None }).flatten().collect();
                    por(&mut nos, alvo, itens);
                }
            }
            b'q' => drop(lembrados.insert(pegar(d, &mut em, 1)?[0] as usize, *pilha.last()?)),
            b'r' => drop(lembrados.insert(numero(pegar(d, &mut em, 4)?), *pilha.last()?)),
            0x94 => drop(lembrados.insert(lembrados.len(), *pilha.last()?)),
            b'p' => drop(lembrados.insert(linha(&mut em)?.parse().ok()?, *pilha.last()?)),
            b'h' => pilha.push(*lembrados.get(&(pegar(d, &mut em, 1)?[0] as usize))?),
            b'j' => pilha.push(*lembrados.get(&numero(pegar(d, &mut em, 4)?))?),
            b'g' => pilha.push(*lembrados.get(&linha(&mut em)?.parse::<usize>().ok()?)?),
            _ => return None,
        }
        if let Some(n) = novo {
            nos.push(n);
            pilha.push(nos.len() - 1);
        }
    }
    None
}

fn procurar_campo(nos: &[Py], i: usize, nome: &str, fundo: u32) -> Option<usize> {
    if fundo > 8 {
        return None;
    }
    let no_mapa = |m: &[(usize, usize)]| {
        let aqui = m.iter().rev().find(|(c, _)| matches!(&nos[*c], Py::Texto(t) if t == nome)).map(|(_, v)| *v);
        aqui.or_else(|| m.iter().find_map(|(_, v)| procurar_campo(nos, *v, nome, fundo + 1)))
    };
    match &nos[i] {
        Py::Mapa(m) => no_mapa(m),
        Py::Lista(l) => l.iter().find_map(|v| procurar_campo(nos, *v, nome, fundo + 1)),
        Py::Objeto { partes, estado, .. } => no_mapa(estado).or_else(|| partes.iter().find_map(|v| procurar_campo(nos, *v, nome, fundo + 1))),
        _ => None,
    }
}

fn textos(nos: &[Py], i: usize, saida: &mut Vec<String>, fundo: u32) {
    if fundo > 20 {
        return;
    }
    let no_mapa = |m: &[(usize, usize)], saida: &mut Vec<String>| {
        for (c, v) in m {
            textos(nos, *c, saida, fundo + 1);
            if !matches!(nos[*v], Py::Texto(_)) {
                textos(nos, *v, saida, fundo + 1);
            }
        }
    };
    match &nos[i] {
        Py::Texto(t) => saida.push(t.clone()),
        Py::Lista(l) => l.iter().for_each(|v| textos(nos, *v, saida, fundo + 1)),
        Py::Mapa(m) => no_mapa(m, saida),
        Py::Objeto { partes, estado, .. } => {
            partes.iter().for_each(|v| textos(nos, *v, saida, fundo + 1));
            no_mapa(estado, saida);
        }
        Py::Outro => {}
    }
}

/// O próprio Ren'Py guarda as concedidas em persistent._achievements.
fn do_renpy(d: &[u8]) -> Option<Vec<String>> {
    use std::io::Read;
    let mut cru = Vec::new();
    flate2::read::ZlibDecoder::new(d).take(256 * 1024 * 1024).read_to_end(&mut cru).ok()?;
    let (nos, raiz) = ler_pickle(&cru)?;
    let mut saida = Vec::new();
    if let Some(i) = procurar_campo(&nos, raiz, "_achievements", 0) {
        textos(&nos, i, &mut saida, 0);
    }
    Some(saida)
}

// ---- um arquivo ----

fn por_chave<'a>(nomes: &'a [String]) -> HashMap<String, &'a str> {
    nomes.iter().filter(|n| chave(n).len() >= 3).map(|n| (chave(n), n.as_str())).collect()
}

/// Procura o registro de conquistas do jogo num arquivo dele.
pub fn no_arquivo(nome: &str, dados: &[u8], nomes: &[String], achadas: &mut Achadas) {
    if dados.len() > MAIOR {
        return;
    }
    let nomes = por_chave(nomes);
    let mut c = Coleta { nomes: &nomes, achadas };
    if nome.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case("persistent")) {
        let quais: Vec<String> = do_renpy(dados).unwrap_or_default().iter().filter_map(|t| c.qual(t)).collect();
        for n in quais {
            c.achadas.vistas.insert(n.clone());
            c.achadas.feitas.insert(n);
        }
        return;
    }
    let Some(texto) = em_texto(dados) else { return };
    match serde_json::from_str::<Value>(texto.trim()).ok().filter(|_| texto.trim_start().starts_with(['{', '['])) {
        Some(v) => c.json(&v, "", 0),
        None => c.texto(&texto),
    }
}

// ---- Unity: o Registro do Windows, que no Proton é o arquivo user.reg do prefixo ----

fn marca_da_unity(nome: &str) -> u32 {
    nome.encode_utf16().fold(5381u32, |h, c| h.wrapping_mul(33) ^ c as u32)
}

/// A seção Software\Empresa\Produto do user.reg: nome → (é número, valor).
fn secao<'a>(reg: &'a str, empresa: &str, produto: &str) -> BTreeMap<String, &'a str> {
    let alvo = format!("[software\\\\{}\\\\{}]", empresa.to_lowercase(), produto.to_lowercase());
    let mut dentro = false;
    let mut saida = BTreeMap::new();
    let mut linhas = reg.lines().peekable();
    while let Some(l) = linhas.next() {
        if l.starts_with('[') {
            dentro = l.to_lowercase().starts_with(&alvo);
        } else if let (true, Some((nome, valor))) = (dentro, l.strip_prefix('"').and_then(|l| l.split_once("\"="))) {
            saida.insert(nome.replace("\\\\", "\\"), valor);
        }
    }
    saida
}

pub fn no_registro(reg: &str, empresa: &str, produto: &str, nomes: &[String], achadas: &mut Achadas) {
    let nomes = por_chave(nomes);
    let mut c = Coleta { nomes: &nomes, achadas };
    let mut entradas = Vec::new();
    // Os valores compridos continuam na linha seguinte.
    let inteiro = reg.replace("\\\r\n", "").replace("\\\n", "");
    for (nome, valor) in secao(&inteiro, empresa, produto) {
        let Some((nome, marca)) = nome.rsplit_once("_h") else { continue };
        if marca.parse() != Ok(marca_da_unity(nome)) {
            continue;
        }
        let texto = valor.split_once(':').filter(|(t, _)| t.starts_with("hex")).map(|(_, h)| {
            let b: Vec<u8> = h.split(',').filter_map(|x| u8::from_str_radix(x.trim(), 16).ok()).collect();
            String::from_utf8_lossy(&b).trim_end_matches('\0').to_string()
        });
        if let Some(qual) = c.qual(nome) {
            let diz = match (valor.strip_prefix("dword:"), &texto) {
                (Some(n), _) => u32::from_str_radix(n, 16).ok().and_then(|n| diz(&n.into())),
                (_, Some(t)) => texto_diz(t),
                _ => None,
            };
            entradas.push((qual, diz));
        } else if let Some(v) = texto.and_then(|t| serde_json::from_str::<Value>(t.trim()).ok()).filter(|v| v.is_object() || v.is_array()) {
            c.json(&v, nome, 0);
        }
    }
    c.anotar(&entradas, false);
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn nomes() -> Vec<String> {
        ["ENDING_GOOD", "MET_SAYORI", "ALL_ENDINGS", "BOSS_1", "BOSS_2", "WIN"].map(String::from).into()
    }
    fn ver(nome: &str, dados: impl AsRef<[u8]>) -> Achadas {
        let mut a = Achadas::default();
        no_arquivo(nome, dados.as_ref(), &nomes(), &mut a);
        a
    }
    fn feitas(nome: &str, dados: impl AsRef<[u8]>) -> Vec<String> {
        ver(nome, dados).feitas.into_iter().collect()
    }

    #[test]
    fn json_do_jogo() {
        let f = |v: Value| feitas("a.json", v.to_string());
        assert_eq!(f(json!({ "player": { "gold": 3 }, "achievements": { "BOSS_1": true, "BOSS_2": false, "ENDING_GOOD": { "unlocked": 1 } } })), ["BOSS_1", "ENDING_GOOD"]);
        assert_eq!(f(json!({ "unlockedAchievements": ["boss_1", "ending-good"] })), ["BOSS_1", "ENDING_GOOD"]);
        assert_eq!(f(json!({ "list": [{ "id": "BOSS_1", "achieved": true }, { "id": "BOSS_2", "achieved": false }] })), ["BOSS_1"]);
        assert!(f(json!({ "win": true, "gold": 10 })).is_empty());
        let so_citadas = ver("d.json", json!({ "names": ["BOSS_1", "BOSS_2"] }).to_string());
        assert_eq!((so_citadas.feitas.len(), so_citadas.vistas.len()), (0, 2));
        assert!(f(json!({ "stats": { "BOSS_1": 57, "BOSS_2": 0 } })).is_empty());
        assert_eq!(f(json!({ "achievements": { "BOSS_1": 1_700_000_000, "BOSS_2": 0 } })), ["BOSS_1"]);
        assert_eq!(f(json!({ "unlocked": ["BOSS_1"] })), ["BOSS_1"]);
        assert_eq!(f(json!({ "flags": { "ENDING_GOOD": true }, "gold": 3 })), ["ENDING_GOOD"]);
        // Com quase todas, é a lista de definições.
        let todas = ver("defs.json", json!({ "achievements": nomes() }).to_string());
        assert_eq!((todas.feitas.len(), todas.vistas.len()), (0, 6));
        assert_eq!(f(json!({ "achievements": ["BOSS_1", "BOSS_2"] })), ["BOSS_1", "BOSS_2"]);
    }

    #[test]
    fn textos_do_jogo() {
        assert_eq!(feitas("x.ini", "[Stats]\nBOSS_1=1\nBOSS_2=0\nENDING_GOOD = true\n"), ["BOSS_1", "ENDING_GOOD"]);
        assert_eq!(feitas("y.ini", "[BOSS_1]\nAchieved=1\nUnlockTime=1700000000\n[BOSS_2]\nAchieved=0\n"), ["BOSS_1"]);
        assert_eq!(feitas("z.xml", "<save><BOSS_1>true</BOSS_1><BOSS_2>false</BOSS_2></save>"), ["BOSS_1"]);
        assert_eq!(feitas("w.xml", r#"<a><ach name="BOSS_2" unlocked="true"/><ach name="BOSS_1" unlocked="false"/></a>"#), ["BOSS_2"]);
        assert!(feitas("u.ini", "BOSS_1=57\nBOSS_2=0\n").is_empty());
        assert!(feitas("save.dat", (0..2000u32).map(|i| (i * 37 % 256) as u8).collect::<Vec<_>>()).is_empty());
    }

    #[test]
    fn renpy_e_unity() {
        for n in ["persistent-p2", "persistent-p5"] {
            let d = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/renpy").join(n)).unwrap();
            assert_eq!(feitas("persistent", d), ["ENDING_GOOD", "MET_SAYORI"], "{n}");
        }
        assert_eq!(marca_da_unity("DeckBase"), 3232628825);
        let nome = |n: &str| format!("\"{n}_h{}\"", marca_da_unity(n));
        let hex: Vec<String> = format!("{}\0", json!({ "unlocked": ["ENDING_GOOD", "MET_SAYORI"] })).bytes().map(|b| format!("{b:02x}")).collect();
        let reg = format!(
            "WINE REGISTRY Version 2\n\n[Software\\\\Team\\\\Outro] 1\n{}=dword:00000001\n\n[Software\\\\Team\\\\Game] 17\n#time=1\n{}=dword:00000001\n{}=dword:00000000\n\"BOSS_1_h123\"=dword:00000001\n{}=hex:{},\\\n  {}\n",
            nome("WIN"), nome("BOSS_1"), nome("BOSS_2"), nome("Achievements"), hex[..20].join(","), hex[20..].join(",")
        );
        let mut a = Achadas::default();
        no_registro(&reg, "Team", "Game", &nomes(), &mut a);
        assert_eq!(a.feitas.into_iter().collect::<Vec<_>>(), ["BOSS_1", "ENDING_GOOD", "MET_SAYORI"]);
    }
}
