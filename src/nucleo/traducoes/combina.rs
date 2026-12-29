//! Qual tradução serve para qual jogo. Sem lista de jogos: vale para qualquer um.

use std::collections::HashMap;

use regress::Regex;
use serde_json::{json, Value};

use super::regras::{decompor, do_achado, grupo, regra, tem, trocar, trocar_com, trocar_um};
use crate::nucleo::util;

/// O que se sabe do jogo antes de baixar qualquer coisa.
#[derive(Clone, Default)]
pub struct Fatos {
    pub titulo: String,
    /// Lançamento na loja, em milissegundos.
    pub lancado: Option<i64>,
    /// Requisitos mínimos na loja, em inglês.
    pub requisitos: String,
    pub loja: Option<&'static str>,
    /// Versões achadas na instalação (.exe, pasta, título do download).
    pub versoes: Vec<String>,
    /// Quando o estúdio gerou a versão instalada, em milissegundos.
    pub gerado: Option<i64>,
}

#[derive(Clone)]
pub struct Combinada<'a> {
    pub traducao: &'a Value,
    pub veredito: &'static str,
    pub razoes: Vec<&'static str>,
}

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn romano(p: &str) -> &str {
    match p {
        "i" => "1",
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
        "zero" => "0",
        _ => p,
    }
}

fn palavras(titulo: &str) -> Vec<String> {
    let s: String = decompor(titulo).chars().filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '™' | '®' | '©')).collect();
    // F.E.A.R. → FEAR
    let s = trocar_com(regra!(r"(?:\b\p{L}\.){2,}", "u"), &s, |m| s[m.range()].replace('.', ""));
    let s: String = s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’' | '´' | '`')).collect();
    let s = s.replace('&', " and ");
    let s = trocar(regra!(r"[^\p{L}\p{N}+]+", "u"), &s, " ");
    s.trim().split(' ').map(|p| romano(p).to_string()).collect()
}

const ANO: &str = r"\s*\((\d{4})\)\s*$";
const PARENTESES: &str = r"\s*\(([^()]*)\)\s*$";

/// Nome comparável: sem acentos, símbolos, marcas, observações entre parênteses e numerais romanos.
pub fn chave(titulo: &str) -> String {
    // "Evil Genome 光明重影": o nome repetido em outro alfabeto não conta.
    let latino = if titulo.chars().any(|c| c.is_ascii_alphabetic()) { trocar(regra!(r"[^\p{Script=Latin}\p{N}\p{P}\p{S}\s]", "u"), titulo, " ") } else { titulo.to_string() };
    let s = trocar_um(regra!(PARENTESES), &latino, "");
    let s = trocar_um(regra!(r"^(?:disney(?:[\s•·./-]*pixar)?|marvel)(?:'s|’s)?[\s•·:-]+", "i"), &s, "");
    // "Serious Sam Classic: The First Encounter" é o jogo original, com o nome que a loja deu ao relançar.
    palavras(&s).into_iter().enumerate().filter(|(i, p)| *i == 0 || p != "classic").map(|(_, p)| p).collect::<Vec<_>>().join(" ")
}

/// "Bio Shock" e "BioShock" são o mesmo nome.
fn mesmo_nome(a: &str, b: &str) -> bool {
    a.replace(' ', "") == b.replace(' ', "")
}

/// Edições que são o mesmo jogo com extras. "Remastered", "Remake", "Redux", "HD" e "Enhanced" NÃO entram: são outros arquivos,
/// e a tradução de um não serve no outro.
const EDICAO: &str = r"(?:(?:game of the year|goty|gold|complete|ultimate|deluxe|premium|platinum|special|legendary|extended|definitive|collectors|directors|anniversary|\d+th anniversary)(?: (?:edition|collection|season|cut|bundle|pack))?|collection|compilation|season (?:one|1)|episode 1)";
const OUTROS_ARQUIVOS: &str = r"\b(?:enhanced|remaster\p{L}*|remake|redux|hd|vr)\b";

/// O nome sem a edição. São vários porque as lojas escrevem de jeitos diferentes.
pub fn sem_edicao(titulo: &str) -> Vec<String> {
    let simples = trocar_um(regra!(r"\s*\(\d{4}\)\s+edition$", "i"), &trocar_um(regra!(PARENTESES), titulo, ""), "");
    let sem_dlc = trocar_um(regra!(r" (?:(?:and|\+) .*dlc.*|\+ .*)$"), &chave(&simples), "");
    let mut nomes = vec![chave(titulo), sem_dlc.clone(), trocar_um(regra!(format!(" (?:the |steam )?{EDICAO}$")), &sem_dlc, "")];
    // "Bulletstorm: Full Clip Edition", "Killer is Dead - Nightmare Edition".
    if let Some(m) = regra!(r"^(.*\S)\s*(?::|\s[-–—])\s+(.+)$").find(&simples) {
        let sub = chave(do_achado(&m, &simples, 2).unwrap_or(""));
        if !tem(regra!(OUTROS_ARQUIVOS, "iu"), &sub) {
            // "Dead Island: Riptide Definitive Edition": antes da edição há um nome, e a pontuação faz parte dele.
            let com_nome = regra!(format!("^(?!(?:the|steam) {EDICAO}$).+ {EDICAO}$"));
            let e_edicao = tem(regra!(r" (?:edition|cut)$"), &sub) && !tem(com_nome, &sub);
            if e_edicao || tem(regra!(format!("^(?:the |steam )?{EDICAO}$")), &sub) {
                nomes.push(chave(do_achado(&m, &simples, 1).unwrap_or("")));
            }
        }
    }
    let mut unicos: Vec<String> = Vec::new();
    for n in nomes {
        if n.chars().count() > 1 && !unicos.contains(&n) {
            unicos.push(n);
        }
    }
    unicos
}

/// "Mass Effect 3 N7 Digital Deluxe Edition": o nome inteiro, seguido do nome da edição.
fn edicao_com_nome(titulo: &str, nome: &str) -> bool {
    // Com ":" depois do nome, o que vem é outro jogo da série ("Deus Ex: Human Revolution…").
    let k = chave(&trocar(regra!(r":|\s[-–—]\s"), &trocar_um(regra!(PARENTESES), titulo, ""), " 0 "));
    let quantas = nome.split(' ').count();
    let partes: Vec<&str> = k.split(' ').collect();
    let do_nome: Vec<&str> = partes.iter().copied().filter(|p| *p != "0").collect();
    if do_nome.len() <= quantas || do_nome[..quantas].join(" ") != nome {
        return false;
    }
    let resto = &do_nome[quantas..];
    resto.len() <= 5
        && resto.last() == Some(&"edition")
        && !resto[0].starts_with(|c: char| c.is_ascii_digit())
        && !tem(regra!(OUTROS_ARQUIVOS, "iu"), &resto.join(" "))
        && !partes[partes.len().saturating_sub(resto.len() + 1)..].contains(&"0")
}

/// "eXperience 112 (The Experiment)": o jogo saiu com dois nomes.
fn outro_nome(titulo: &str) -> Option<String> {
    let dentro = grupo(regra!(PARENTESES), titulo, 1).unwrap_or("");
    (tem(regra!(r"\p{L}{4}", "u"), dentro) && !tem(regra!(r"steam|gog|epic|edition|classic|original|release|dlc", "i"), dentro)).then(|| chave(dentro))
}

type Versao = Vec<u64>;

fn versao(texto: &str) -> Option<Versao> {
    let m = regra!(r"\d+(?:\.\d+)*").find(texto)?;
    Some(texto[m.range()].split('.').map(|n| n.parse().unwrap_or(u64::MAX)).collect())
}

/// "1.10" e "1.1.0": os números finais zerados não contam.
fn comparar(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let n = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..a.len().max(b.len())).map(|i| n(a, i).cmp(&n(b, i))).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal)
}

pub struct Aceitas {
    pub todas: bool,
    pub lojas: Vec<&'static str>,
    faixas: Vec<(Versao, Option<Versao>)>,
}

/// "1.00 até 1.10 e Steam", "Steam (v1.3) e GOG (v1.4g)", "Todas", "1.10 ou Superior"…
pub fn aceitas(texto: &str) -> Aceitas {
    const N: &str = r"v?\.?\s*(\d+(?:\.\d+)*)[a-z]*";
    let mut faixas = Vec::new();
    let resto = trocar_com(regra!(format!(r"{N}\s*(?:até|ate|a|-|~)\s*{N}"), "i"), texto, |m| {
        faixas.push((versao(do_achado(m, texto, 1).unwrap_or("")).unwrap_or_default(), versao(do_achado(m, texto, 2).unwrap_or(""))));
        " ".into()
    });
    let resto2 = trocar_com(regra!(format!(r"{N}\s*(?:ou superior(?:es)?|ou mais|\+)"), "i"), &resto, |m| {
        faixas.push((versao(do_achado(m, &resto, 1).unwrap_or("")).unwrap_or_default(), None));
        " ".into()
    });
    for m in regra!(N, "i").find_iter(&resto2) {
        let v = versao(do_achado(&m, &resto2, 1).unwrap_or("")).unwrap_or_default();
        faixas.push((v.clone(), Some(v)));
    }
    let lojas: [(&str, &Regex); 6] = [
        ("Steam", regra!(r"\bsteam\b", "i")),
        ("GOG", regra!(r"\bgog\b", "i")),
        ("Epic Games", regra!(r"\bepic\b", "i")),
        ("Microsoft", regra!(r"\b(?:game ?pass|microsoft|ms store|windows store)\b", "i")),
        ("Ubisoft", regra!(r"\b(?:ubisoft|uplay)\b", "i")),
        ("EA", regra!(r"\b(?:origin|ea app|ea play)\b", "i")),
    ];
    Aceitas { todas: tem(regra!(r"\btodas?\b", "i"), texto), lojas: lojas.iter().filter(|(_, r)| tem(r, texto)).map(|(l, _)| *l).collect(), faixas }
}

/// Versões que o .exe declara e que não dizem nada (padrão dos motores e compiladores).
fn diz_algo(v: &[u64]) -> bool {
    v.len() > 1 && v[1..].iter().any(|p| *p > 0) && v[0] < 1000
}

fn na_faixa(v: &[u64], (de, ate): &(Versao, Option<Versao>)) -> bool {
    comparar(v, de).is_ge() && ate.as_ref().is_none_or(|ate| comparar(v, ate).is_le())
}

/// Muitos jogos gravam no .exe a versão do motor (Unity 5.6, Unreal 4.27). Só dá para dizer que a versão é outra quando ela
/// começa pelo mesmo número das que a tradução aceita.
fn comparavel(v: &[u64], a: &Aceitas) -> bool {
    a.faixas.iter().any(|(de, ate)| v.first() == de.first() || ate.as_ref().is_some_and(|x| v.first() == x.first()))
}

const DIA: i64 = 86_400_000;
/// O site escreve "Resident Evil 2 Remake"; nas lojas, os dois jogos se chamam só "Resident Evil 2".
const REMAKE: &str = r" remake$";
/// 1/1/2015.
const EPOCA_DOS_REMAKES: i64 = 1_420_070_400_000;

/// Mesmo jogo, vendido com outro nome: edição com extras, relançamento da mesma época ou coletânea.
fn outra_edicao(titulo: &str, traduzido: &str, distancia: Option<f64>) -> bool {
    let nomes = sem_edicao(traduzido);
    if sem_edicao(titulo).iter().any(|k| nomes.iter().any(|n| mesmo_nome(k, n))) {
        return true;
    }
    let (k, nome) = (chave(titulo), chave(traduzido));
    if edicao_com_nome(titulo, &nome) {
        return true;
    }
    if distancia.is_some_and(|d| d.abs() < 550.0) {
        // Relançamento da mesma época que tomou o lugar do original na loja. "Remastered" é sempre outro jogo.
        let relancado = regra!(r" (?:enhanced(?: edition)?|(?:ultimate )?hd(?: edition| remaster)?)$");
        if mesmo_nome(&trocar_um(relancado, &k, ""), &nome) || !nome.contains("enhanced") && mesmo_nome(&trocar_um(relancado, &nome, ""), &k) {
            return true;
        }
    }
    // "Shenmue I & II" traz o "Shenmue" e o "Shenmue II".
    grupo(regra!(r"^(.+) 1 and 2$"), &k, 1).is_some_and(|p| [p.to_string(), format!("{p} 1"), format!("{p} 2")].contains(&nome))
}

/// O jogo não pode ser mais antigo que os requisitos dele: da memória mínima, a partir de que ano se passou a pedir tanto.
fn ano_dos_requisitos(requisitos: &str) -> Option<i64> {
    let texto = trocar(regra!(r"<[^>]+>"), requisitos, " ");
    let m = regra!(r"(?:memory|\bram)\b[^\d,;]{0,24}(\d+(?:[.,]\d+)?)\s*(mb|gb)", "i")
        .find(&texto)
        .or_else(|| regra!(r"(\d+(?:[.,]\d+)?)\s*(mb|gb)[^\d.;]{0,16}(?:ram|memory)", "i").find(&texto))?;
    let n: f64 = do_achado(&m, &texto, 1)?.replace(',', ".").parse().ok()?;
    let memoria = if do_achado(&m, &texto, 2)?.eq_ignore_ascii_case("gb") { n * 1024.0 } else { n };
    Some(match memoria {
        x if x <= 512.0 => 2003,
        // Clássicos relançados hoje costumam declarar 1 ou 2 GB, mesmo rodando com menos.
        x if x <= 2048.0 => 2006,
        x if x <= 4096.0 => 2011,
        x if x <= 8192.0 => 2014,
        _ => 2019,
    })
}

pub fn ano_de(ms: i64) -> i64 {
    util::iso(ms)[..4].parse().unwrap_or(0)
}

fn data_de(v: &Value) -> Option<i64> {
    v.as_str().filter(|d| d.len() >= 10).map(util::instante)
}

pub fn julgar<'a>(jogo: &Fatos, traducao: &'a Value) -> Option<Combinada<'a>> {
    if traducao["addon"] == true {
        return None;
    }
    let do_site = t(&traducao["game"]);
    let (k, titulo) = (chave(do_site), chave(&jogo.titulo));
    let mesmo = mesmo_nome(&titulo, &k)
        || outro_nome(do_site).is_some_and(|o| !o.is_empty() && mesmo_nome(&titulo, &o))
        || tem(regra!(REMAKE), &k) && mesmo_nome(&titulo, &trocar_um(regra!(REMAKE), &k, "")) && jogo.lancado.unwrap_or(0) >= EPOCA_DOS_REMAKES;

    let lancada = data_de(&traducao["released"]).filter(|d| *d != 0);
    let do_jogo = jogo.lancado.filter(|d| *d != 0);
    let distancia = lancada.zip(do_jogo).map(|(l, j)| (j - l) as f64 / DIA as f64);
    if !mesmo && !outra_edicao(&jogo.titulo, do_site, distancia) {
        return None;
    }
    let mut razoes = vec![if mesmo { "nome-igual" } else { "outra-edicao" }];

    // Um jogo mais novo que a tradução pode ser um remake com o mesmo nome (Dead Space, Resident Evil 4) ou só um clássico que
    // chegou à loja anos depois (GTA: San Andreas): os requisitos dizem qual dos dois é.
    let ano: Option<i64> = grupo(regra!(ANO), do_site, 1).and_then(|a| a.parse().ok());
    let ano_da_loja = do_jogo.map(ano_de);
    let ano_diferente = ano.zip(ano_da_loja).is_some_and(|(a, l)| (l - a).abs() > 1);
    if distancia.is_some_and(|d| d > 120.0) || ano_diferente {
        let feita = ano.or(lancada.map(ano_de)).unwrap_or(0);
        let remake = match ano_dos_requisitos(&jogo.requisitos) {
            Some(a) => a - feita >= 4,
            None => ano_da_loja.unwrap_or(0) - feita > 5,
        };
        if remake {
            if !mesmo {
                return None;
            }
            razoes.push("mais-antiga");
            return Some(Combinada { traducao, veredito: "improvavel", razoes });
        }
    }

    let a = aceitas(t(&traducao["supported"]));
    let mut contra = !mesmo;
    let proprias: Vec<Versao> = jogo.versoes.iter().filter_map(|v| versao(v)).collect();
    if !a.todas {
        if let Some(loja) = jogo.loja.filter(|_| !a.lojas.is_empty()) {
            let serve = a.lojas.contains(&loja);
            razoes.push(if serve { "loja-certa" } else { "loja-diferente" });
            contra |= !serve;
        }
        if !a.faixas.is_empty() {
            let conhecidas: Vec<&Versao> = proprias.iter().filter(|v| diz_algo(v)).collect();
            if conhecidas.iter().any(|v| a.faixas.iter().any(|f| na_faixa(v, f))) {
                razoes.push("versao-certa");
            } else if !conhecidas.iter().any(|v| comparavel(v, &a)) {
                razoes.push("versao-desconhecida");
            } else {
                razoes.push("versao-diferente");
                contra = true;
            }
        }
    }
    // O jogo foi gerado depois da última atualização da tradução: quem traduziu usou uma versão anterior.
    let revista = data_de(&traducao["revised"]);
    if !a.todas && jogo.gerado.zip(revista).is_some_and(|(g, r)| g - r > 30 * DIA) && !razoes.contains(&"versao-certa") {
        razoes.push("jogo-mais-novo");
        contra = true;
    }
    // Outra edição, mas feita exatamente para a versão instalada: são os arquivos deste jogo mesmo.
    let exata = a.faixas.iter().any(|(de, ate)| ate.as_ref().is_some_and(|ate| diz_algo(de) && comparar(de, ate).is_eq()) && proprias.iter().any(|v| comparar(v, de).is_eq()));
    if !mesmo && exata && !razoes.contains(&"loja-diferente") {
        contra = false;
    }
    Some(Combinada { traducao, veredito: if contra { "talvez" } else { "boa" }, razoes })
}

/// Um download das fontes serve para esta tradução? Só diz que sim quando a versão do título prova.
pub fn serve_no_download(traducao: &Value, versoes: &[String], loja: Option<&str>, mesmo_jogo: bool) -> bool {
    let a = aceitas(t(&traducao["supported"]));
    // "Todas" vale para todas as versões do jogo da postagem, não para outra edição dele.
    if a.todas {
        return mesmo_jogo;
    }
    if loja.is_some_and(|l| !a.lojas.is_empty() && !a.lojas.contains(&l)) {
        return false;
    }
    versoes.iter().filter_map(|v| versao(v)).any(|v| a.faixas.iter().any(|f| na_faixa(&v, f)))
}

fn pontos(c: &Combinada) -> i32 {
    let r = |q: &str| c.razoes.contains(&q) as i32;
    (match c.veredito { "boa" => 0, "talvez" => 100, _ => 200 }) + 60 * (r("versao-diferente") + r("jogo-mais-novo") + r("loja-diferente")) - 40 * r("nome-igual") - 10 * (r("loja-certa") + r("versao-certa"))
        + 20 * (c.traducao["kind"] == "dublagem") as i32
        + 30 * (c.traducao["language"] == "pt-PT") as i32
}

/// As traduções para este jogo, a mais adequada primeiro.
pub fn achar<'a>(jogo: &Fatos, lista: &'a [Value]) -> Vec<Combinada<'a>> {
    let k = chave(&jogo.titulo);
    let ano_do_jogo = jogo.lancado.filter(|d| *d != 0).map(ano_de);
    let remake = |c: &str| tem(regra!(REMAKE), c);
    // Dois jogos com este nome no site, e um deles diz de qual se trata (ano ou "Remake").
    let com_nome = |x: &Value, c: &str| {
        if remake(c) {
            return jogo.lancado.unwrap_or(0) >= EPOCA_DOS_REMAKES;
        }
        grupo(regra!(ANO), t(&x["game"]), 1).and_then(|a| a.parse::<i64>().ok()).zip(ano_do_jogo).is_some_and(|(a, j)| (j - a).abs() <= 1)
    };
    // As chaves dos nomes do site não mudam: calculadas uma vez.
    let chaves = chaves_de(lista);
    let ha_com_nome = lista.iter().zip(&chaves).any(|(x, c)| trocar_um(regra!(REMAKE), c, "") == k && com_nome(x, c));
    let mut achadas: Vec<(Combinada, String)> = Vec::new();
    for (x, c) in lista.iter().zip(&chaves) {
        let Some(mut a) = julgar(jogo, x) else { continue };
        if ha_com_nome && a.veredito != "improvavel" && !com_nome(x, c) {
            a.veredito = "improvavel";
            a.razoes.push("mesmo-nome");
        }
        achadas.push((a, t(&x["updated"]).to_string()));
    }
    // Com a mesma nota e a mesma data, a última da lista vem primeiro.
    achadas.reverse();
    achadas.sort_by(|a, b| pontos(&a.0).cmp(&pontos(&b.0)).then(b.1.cmp(&a.1)));
    achadas.into_iter().map(|(a, _)| a).collect()
}

fn chaves_de(lista: &[Value]) -> Vec<String> {
    let mut ja: HashMap<&str, String> = HashMap::new();
    lista.iter().map(|x| ja.entry(t(&x["game"])).or_insert_with(|| chave(t(&x["game"]))).clone()).collect()
}

/// O jogo já vem em português? Lê o campo de idiomas da Steam (em qualquer idioma da interface).
pub fn portugues_oficial(idiomas: &str) -> &'static str {
    if idiomas.trim().is_empty() {
        return "desconhecido";
    }
    let corte = regra!(r"<br\s*\/?>", "i").find(idiomas).map_or(idiomas.len(), |m| m.start());
    let texto = trocar(regra!(r"<[^>]+>"), &idiomas[..corte], "");
    if tem(regra!(r"portugu[eê]se?s?\s*(?:-|\()?\s*(?:do\s+)?bra[sz]il", "i"), &texto) {
        "br"
    } else if tem(regra!("portugu", "i"), &texto) {
        "pt"
    } else {
        "nao"
    }
}

/// Como a tela recebe cada uma.
pub fn para_a_tela(c: &Combinada) -> Value {
    let x = c.traducao;
    let arquivos: Vec<Value> = x["files"].as_array().into_iter().flatten().cloned().collect();
    json!({
        "id": x["id"], "title": x["title"], "game": x["game"], "kind": x["kind"], "language": x["language"], "version": x["version"],
        "supported": x["supported"], "size": x["size"], "credits": x["credits"], "notes": x["notes"], "link": x["link"],
        "verdict": c.veredito, "reasons": c.razoes, "files": arquivos,
    })
}
