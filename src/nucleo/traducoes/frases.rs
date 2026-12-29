//! Onde está cada frase dentro de um arquivo de textos do jogo, e qual é o nome dela.
//!
//! Lê JSON, XML, "nome = valor", tabelas e linhas soltas. Só aponta posições: o arquivo nunca é remontado, então tudo o que não
//! for frase fica idêntico.

use std::collections::HashSet;

use super::esqueleto;
use super::regras::{do_achado, grupo, regra, tem, trocar};

// ---- o que é frase, e o que pode ser trocado dentro dela sem quebrar o jogo ----

fn sem_aspas(v: &str) -> &str {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') { &v[1..v.len() - 1] } else { v }
}

/// Caminhos, nomes internos e números não são frases.
pub fn e_frase(v: &str) -> bool {
    let t = sem_aspas(v);
    tem(regra!(r"\p{L}{2}", "u"), t) && !tem(regra!(r"^(?:true|false|null|none)$|^#?[\da-f]{6,}$", "i"), t) && !tem(regra!(r"^\S*\w[._/\\:]+\w\S*$"), t)
}

/// Os códigos que o jogo troca ou lê dentro da frase: se mudarem, ele pode dar erro.
fn codigos(v: &str) -> (Vec<&str>, Vec<String>) {
    let valores = regra!(r"%(?:\d+\$)?[-+0#]*\d*(?:\.\d+)?(?:hs|ls|l{0,2}[dufxsci])");
    let outros = regra!(r"%\w+%|%\d+|\{[^{}\s]*\}|<\/?\w[^<>]*>|&lt;.*?&gt;|\$\w+|\[[A-Z_\d]{2,}\]|~\w+~|\\\[\w+\]|\\[a-mo-qsu-z]\[?\d*\]?");
    // A ordem destes é a ordem em que o jogo entrega os valores.
    let a = valores.find_iter(v).map(|m| &v[m.range()]).collect();
    let resto = trocar(valores, v, " ");
    let mut b: Vec<String> = outros.find_iter(&resto).map(|m| resto[m.range()].to_string()).collect();
    b.sort();
    (a, b)
}

/// (Texto="Sim",Valor=3): o que não está entre aspas precisa ser igual.
fn forma(v: &str) -> String {
    if tem(regra!(r#"[(=][^"]*""#), v) { trocar(regra!(r#""(?:[^"\\]|\\.)*""#), v, "\"\"") } else { v.trim_start().starts_with('"').to_string() }
}

/// Os mesmos códigos dentro da frase, e ela não veio vazia.
pub fn mesmos_codigos(original: &str, traduzida: &str) -> bool {
    !sem_aspas(traduzida).trim().is_empty() && codigos(original) == codigos(traduzida)
}

pub fn serve(original: &str, traduzida: &str) -> bool {
    mesmos_codigos(original, traduzida) && forma(original) == forma(traduzida)
}

// ---- codificação ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Codificacao {
    Utf16le,
    Utf16be,
    Utf8,
    Latin1,
}

#[derive(Clone, Debug)]
pub struct Texto {
    pub texto: String,
    pub codificacao: Codificacao,
    pub marca: bool,
    /// Só letras sem acento: a codificação de 8 bits não faz diferença.
    pub simples: bool,
}

impl Texto {
    pub fn largo(&self) -> bool {
        matches!(self.codificacao, Codificacao::Utf16le | Codificacao::Utf16be)
    }
}

/// Tabulação e quebra de linha são texto; o resto, não.
fn controle(c: u32) -> bool {
    c < 0x20 && !matches!(c, 9 | 10 | 13)
}

/// Bytes de 8 bits que não são UTF-8 ficam em latin1, que vai e volta sem perder nenhum. Nada: não é texto.
pub fn decodificar(d: &[u8]) -> Option<Texto> {
    let largo = |codificacao, marca: bool| {
        let corpo = &d[if marca { 2 } else { 0 }..];
        if corpo.len() % 2 == 1 {
            return None;
        }
        let u: Vec<u16> = corpo.chunks_exact(2).map(|b| if codificacao == Codificacao::Utf16be { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect();
        // Muitos formatos binários também têm zeros intercalados.
        if u.iter().any(|c| controle(*c as u32)) {
            return None;
        }
        Some(Texto { texto: String::from_utf16(&u).ok()?, codificacao, marca, simples: false })
    };
    if d.starts_with(&[0xff, 0xfe]) {
        return largo(Codificacao::Utf16le, true);
    }
    if d.starts_with(&[0xfe, 0xff]) {
        return largo(Codificacao::Utf16be, true);
    }
    let comeco = &d[..d.len().min(4096)];
    let zeros = comeco.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if comeco.len() > 8 && zeros as f64 > comeco.len() as f64 * 0.4 {
        return largo(Codificacao::Utf16le, false);
    }
    if d.iter().any(|b| controle(*b as u32)) {
        return None;
    }
    let marca = d.starts_with(&[0xef, 0xbb, 0xbf]);
    let corpo = &d[if marca { 3 } else { 0 }..];
    let (texto, codificacao) = match std::str::from_utf8(corpo) {
        Ok(t) => (t.to_string(), Codificacao::Utf8),
        Err(_) => (corpo.iter().map(|b| *b as char).collect(), Codificacao::Latin1),
    };
    Some(Texto { texto, codificacao, marca, simples: !marca && corpo.is_ascii() })
}

pub fn codificar(texto: &str, como: &Texto) -> Vec<u8> {
    let mut d: Vec<u8> = match (como.marca, como.codificacao) {
        (false, _) | (_, Codificacao::Latin1) => Vec::new(),
        (_, Codificacao::Utf16le) => vec![0xff, 0xfe],
        (_, Codificacao::Utf16be) => vec![0xfe, 0xff],
        (_, Codificacao::Utf8) => vec![0xef, 0xbb, 0xbf],
    };
    match como.codificacao {
        Codificacao::Utf16le => d.extend(texto.encode_utf16().flat_map(u16::to_le_bytes)),
        Codificacao::Utf16be => d.extend(texto.encode_utf16().flat_map(u16::to_be_bytes)),
        Codificacao::Utf8 => d.extend(texto.as_bytes()),
        Codificacao::Latin1 => d.extend(texto.chars().map(|c| c as u32 as u8)),
    }
    d
}

// ---- frases ----

#[derive(Clone, Debug, PartialEq)]
pub struct Frase {
    /// Nome da frase no arquivo, com o caminho até ela. Repetido = só a ordem diferencia.
    pub chave: String,
    /// Onde o valor está no texto.
    pub de: usize,
    pub ate: usize,
}

#[derive(Clone, Debug)]
pub struct Frases {
    pub formato: String,
    /// Os dois arquivos têm as mesmas linhas: nenhuma frase entrou nem saiu.
    pub inteiro: bool,
    pub lista: Vec<Frase>,
}

fn frases(formato: impl Into<String>, lista: Vec<Frase>) -> Frases {
    Frases { formato: formato.into(), inteiro: false, lista }
}

/// Um nível do JSON ou do XML, com o que o identifica entre os irmãos.
struct Nivel {
    nome: String,
    id: Option<String>,
    lista: bool,
    folha: bool,
}

struct Achada {
    niveis: Vec<usize>,
    nome: String,
    de: usize,
    ate: usize,
}

/// Montado no fim: o identificador de um nível pode vir depois das frases dele.
fn com_chaves(formato: &str, niveis: &[Nivel], achadas: Vec<Achada>) -> Frases {
    let chave = |a: &Achada| {
        let mut c = String::new();
        for n in &a.niveis {
            c.push_str(&niveis[*n].nome);
            c.push('#');
            c.push_str(niveis[*n].id.as_deref().unwrap_or(""));
            c.push('/');
        }
        c + &a.nome
    };
    frases(formato, achadas.iter().map(|a| Frase { chave: chave(a), de: a.de, ate: a.ate }).collect())
}

/// "id", "text_id" e "textID", mas não "grid" nem "valid".
fn e_id(nome: &str) -> bool {
    tem(regra!(r"^(?:(?:.*_)?(?:id|ID|Id)|.*[a-z]I[dD]|[Kk]ey|KEY|hash|code)$"), nome)
}

fn ler_json(t: &str) -> Option<Frases> {
    serde_json::from_str::<serde::de::IgnoredAny>(t).ok()?;
    let (mut niveis, mut pilha, mut achadas): (Vec<Nivel>, Vec<usize>, Vec<Achada>) = Default::default();
    let mut campo = String::new();
    for m in regra!(r#"("(?:[^"\\]|\\.)*")(\s*:)?|[{}[\]]|[^\s{}[\],:"]+"#).find_iter(t) {
        let valor = &t[m.range()];
        let entre_aspas = m.group(1);
        let topo = pilha.last().copied();
        let nome = topo.filter(|n| !niveis[*n].lista).map(|_| campo.clone()).unwrap_or_default();
        if m.group(2).is_some() {
            let a = entre_aspas.unwrap();
            campo = t[a.start + 1..a.end - 1].to_string();
        } else if valor == "{" || valor == "[" {
            pilha.push(niveis.len());
            niveis.push(Nivel { nome, id: None, lista: valor == "[", folha: false });
        } else if valor == "}" || valor == "]" {
            pilha.pop();
        } else if let Some(n) = topo {
            if e_id(&nome) {
                niveis[n].id.get_or_insert_with(|| valor.into());
            }
            if let Some(a) = entre_aspas {
                achadas.push(Achada { niveis: pilha.clone(), nome, de: a.start + 1, ate: a.end - 1 });
            }
        }
    }
    Some(com_chaves("json", &niveis, achadas))
}

fn ler_xml(t: &str) -> Option<Frases> {
    if !t.trim_start().starts_with('<') {
        return None;
    }
    let (mut niveis, mut pilha, mut achadas): (Vec<Nivel>, Vec<usize>, Vec<Achada>) = Default::default();
    for m in regra!(r#"<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<[?!][^>]*>|<\/?[^\s<>/]+(?:\s+[^\s=<>/]+\s*=\s*(?:"[^"]*"|'[^']*'))*\s*\/?>|[^<]+|<"#).find_iter(t) {
        let (valor, em) = (&t[m.range()], m.start());
        if valor == "<" {
            return None;
        }
        let dados = valor.starts_with("<![CDATA[");
        if !dados && (valor.starts_with("<?") || valor.starts_with("<!")) {
            continue;
        }
        if valor.starts_with("</") {
            let n = pilha.pop()?;
            if niveis[n].nome != valor[2..valor.len() - 1].trim() {
                return None;
            }
            // <Entry><ID>5</ID><Text>…</Text></Entry>
            if let Some(pai) = pilha.last().filter(|_| niveis[n].folha && e_id(&niveis[n].nome)) {
                if let Some(u) = achadas.last().filter(|a| a.niveis.last() == Some(&n)) {
                    niveis[*pai].id.get_or_insert_with(|| t[u.de..u.ate].into());
                }
            }
            continue;
        }
        if valor.starts_with('<') && !dados {
            let nome = grupo(regra!(r"^<([^\s/>]+)"), valor, 1)?.to_string();
            let atributos: Vec<_> = regra!(r#"\s([^\s=<>/]+)\s*=\s*("[^"]*"|'[^']*')"#).find_iter(valor).map(|a| (a.group(1).unwrap(), a.group(2).unwrap())).collect();
            let id_de = |n: &str| e_id(n) || ["name", "label", "tag", "ref"].iter().any(|x| n.eq_ignore_ascii_case(x));
            let ids: Vec<&str> = atributos.iter().filter(|a| id_de(&valor[a.0.clone()])).map(|a| &valor[a.1.start + 1..a.1.end - 1]).collect();
            if let Some(pai) = pilha.last() {
                niveis[*pai].folha = false;
            }
            let n = niveis.len();
            niveis.push(Nivel { nome, id: Some(ids.join("|")).filter(|i| !i.is_empty()), lista: false, folha: true });
            for (proprio, aspas) in atributos.iter().filter(|a| !id_de(&valor[a.0.clone()])) {
                achadas.push(Achada { niveis: pilha.iter().copied().chain([n]).collect(), nome: format!("@{}", &valor[proprio.clone()]), de: em + aspas.start + 1, ate: em + aspas.end - 1 });
            }
            if !valor.ends_with("/>") {
                pilha.push(n);
            }
            continue;
        }
        if valor.trim().is_empty() || pilha.is_empty() {
            continue;
        }
        let (antes, depois) = if dados { (9, 3) } else { (valor.len() - valor.trim_start().len(), valor.len() - valor.trim_end().len()) };
        achadas.push(Achada { niveis: pilha.clone(), nome: String::new(), de: em + antes, ate: em + valor.len() - depois });
    }
    (pilha.is_empty() && !achadas.is_empty()).then(|| com_chaves("xml", &niveis, achadas))
}

/// (linha sem a quebra, onde ela começa)
fn linhas(t: &str) -> Vec<(&str, usize)> {
    let mut em = 0;
    t.split('\n')
        .map(|l| {
            let r = (l.strip_suffix('\r').unwrap_or(l), em);
            em += l.len() + 1;
            r
        })
        .collect()
}

fn ler_nomes(t: &str) -> Option<Frases> {
    let (mut lista, mut secao, mut outras) = (Vec::new(), String::new(), 0);
    // nome = valor, nome: valor ou "nome" "valor".
    let nomeada = regra!(r#"^(\s*(?:"([^"]{1,200})"|([>*!%]?[\w.$&@()[\]-][\w.$&@()[\] :/\\-]{0,199}?))(?:\s*=\s*|\s*:\s+|(?<=")\s+(?=")))(\S.*?)?\s*$"#);
    for (l, comeco) in linhas(t) {
        if l.trim().is_empty() || tem(regra!(r"^\s*(?:;|\/\/|#(?!\w+\s*=))|^\s*[{}],?\s*$"), l) {
            continue;
        }
        if let Some(titulo) = grupo(regra!(r"^\s*\[([^\]]+)\]\s*$"), l, 1) {
            secao = titulo.trim().to_lowercase();
            continue;
        }
        let Some(m) = nomeada.find(l) else {
            outras += 1;
            continue;
        };
        let valor = do_achado(&m, l, 4).unwrap_or("");
        let de = comeco + m.group(1).unwrap().end;
        let nome = do_achado(&m, l, 2).or(do_achado(&m, l, 3)).unwrap_or("").trim();
        // FIELD_ID="Frase 1", seguido de TEXT="…".
        if e_id(nome) {
            secao = valor.to_lowercase();
            continue;
        }
        lista.push(Frase { chave: format!("{secao}/{}", nome.to_lowercase()), de, ate: de + valor.len() });
    }
    (lista.len() >= 3 && outras as f64 <= lista.len() as f64 * 0.15).then(|| frases("nomes", lista))
}

fn dividir_tabela(t: &str, separador: u8) -> Vec<Vec<(usize, usize)>> {
    let b = t.as_bytes();
    let (mut filas, mut de, mut entre_aspas) = (vec![Vec::new()], 0, false);
    for em in 0..=b.len() {
        let c = b.get(em).copied();
        if c == Some(b'"') && (entre_aspas || em == de) {
            entre_aspas = !entre_aspas;
        }
        if c.is_some() && (entre_aspas || c != Some(separador) && c != Some(b'\n')) {
            continue;
        }
        let ate = if c != Some(separador) && em > 0 && b[em - 1] == b'\r' { em - 1 } else { em };
        filas.last_mut().unwrap().push((de, ate.max(de)));
        if c == Some(b'\n') {
            filas.push(Vec::new());
        }
        de = em + 1;
    }
    filas.retain(|f| f.iter().any(|c| !t[c.0..c.1].trim().is_empty()));
    filas
}

/// Tabela com o nome da frase na primeira coluna.
fn ler_tabela(t: &str, separador: u8) -> Option<Frases> {
    let filas = dividir_tabela(t, separador);
    let mut tamanhos: Vec<usize> = filas.iter().map(Vec::len).collect();
    tamanhos.sort();
    let colunas = tamanhos.get(tamanhos.len() / 2).copied().unwrap_or(0);
    let tabela: Vec<_> = filas.iter().filter(|f| f.len() == colunas).collect();
    if colunas < 2 || tabela.len() < 3 || (tabela.len() as f64) < filas.len() as f64 * 0.85 {
        return None;
    }
    let nomes: Vec<&str> = tabela.iter().map(|f| t[f[0].0..f[0].1].trim()).collect();
    let validos = nomes.iter().filter(|n| !n.is_empty() && n.chars().count() <= 200 && !n.contains(char::is_whitespace)).count();
    let n = nomes.len() as f64;
    if (nomes.iter().collect::<HashSet<_>>().len() as f64) < n * 0.95 || (validos as f64) < n * 0.9 {
        return None;
    }
    let lista = tabela
        .iter()
        .zip(&nomes)
        .flat_map(|(f, nome)| f[1..].iter().enumerate().map(move |(i, c)| Frase { chave: format!("{}:{nome}", char::from_u32(97 + i as u32).unwrap_or('?')), de: c.0, ate: c.1 }))
        .collect();
    Some(frases(format!("tabela {}{colunas}", separador as char), lista))
}

/// Uma linha só com o nome (IDS_MENU_1) e, abaixo dela, a frase.
fn ler_titulos(t: &str) -> Option<Frases> {
    let linhas = linhas(t);
    let titulos: Vec<_> = linhas.iter().filter(|l| tem(regra!(r"^\s*[#@&$[]?[A-Za-z][\w.-]*[_\d][\w.-]*\]?\s*$"), l.0)).collect();
    let nomes: HashSet<&str> = titulos.iter().map(|l| l.0.trim()).collect();
    let usadas = linhas.iter().filter(|l| !l.0.trim().is_empty()).count();
    if titulos.len() < 5 || (nomes.len() as f64) < titulos.len() as f64 * 0.95 || (titulos.len() as f64) < usadas as f64 * 0.1 {
        return None;
    }
    let lista = titulos
        .iter()
        .enumerate()
        .map(|(i, (l, em))| {
            let comeco = em + l.len();
            let corpo = &t[comeco..titulos.get(i + 1).map_or(t.len(), |x| x.1)];
            let antes = corpo.len() - corpo.trim_start().len();
            Frase { chave: l.trim().into(), de: comeco + antes, ate: comeco + antes.max(corpo.trim_end().len()) }
        })
        .collect();
    Some(frases("titulos", lista))
}

/// XML com erros, que muitos jogos aceitam: só os elementos simples que têm nome.
fn ler_xml_solto(t: &str) -> Option<Frases> {
    let lista: Vec<Frase> = regra!(r#"<(\w+)\b[^<>]*?\s(?:id|name|key)\s*=\s*"([^"]*)"[^<>]*>([^<]*)<\/\1>"#, "i")
        .find_iter(t)
        .map(|m| {
            let v = m.group(3).unwrap();
            Frase { chave: format!("{}#{}", do_achado(&m, t, 1).unwrap_or(""), do_achado(&m, t, 2).unwrap_or("")), de: v.start, ate: v.end }
        })
        .collect();
    (lista.len() >= 5).then(|| frases("xml solto", lista))
}

/// Uma frase por linha, sem nome: só servem quando os dois arquivos têm as mesmas linhas.
fn ler_linhas(t: &str) -> Frases {
    frases("linhas", linhas(t).into_iter().filter(|l| !l.0.trim().is_empty()).map(|(l, em)| Frase { chave: String::new(), de: em, ate: em + l.len() }).collect())
}

type Leitor = fn(&str) -> Option<Frases>;
const LEITORES: [Leitor; 9] = [ler_json, ler_xml, ler_xml_solto, ler_nomes, |t| ler_tabela(t, b'\t'), |t| ler_tabela(t, b';'), |t| ler_tabela(t, b','), |t| ler_tabela(t, b'|'), ler_titulos];

pub fn ler(t: &str) -> Frases {
    LEITORES.iter().find_map(|l| l(t)).unwrap_or_else(|| ler_linhas(t))
}

/// Lê os dois arquivos do mesmo jeito.
pub fn ler_os_dois(jogo: &str, outro: &str) -> (Frases, Frases) {
    for l in LEITORES {
        if let Some((a, b)) = l(jogo).and_then(|a| Some((a, l(outro)?))).filter(|(a, b)| a.formato == b.formato) {
            return (a, b);
        }
    }
    esqueleto::alinhar(jogo, outro).unwrap_or_else(|| (ler_linhas(jogo), ler_linhas(outro)))
}

/// Dois roteiros: fora das aspas é código.
pub fn ler_roteiros(jogo: &str, outro: &str) -> (Frases, Frases) {
    esqueleto::alinhar(jogo, outro).unwrap_or_else(|| {
        let so_aspas = esqueleto::entre_aspas(jogo).into_iter().enumerate().map(|(i, (de, ate))| Frase { chave: i.to_string(), de, ate }).collect();
        (frases("roteiro", so_aspas), frases("roteiro", Vec::new()))
    })
}
