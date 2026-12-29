//! Sugestões do início: "para você", populares e bons de platinar. Tradução de libre/recommend.cjs.
//! As contas usam as mesmas funções matemáticas do JavaScript (fdlibm), para a ordem sair igual.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use libm::{exp, log, log10, log1p};
use regress::Regex;

use crate::catalogo::Catalogo;
use crate::loja::{numero, so_digitos, Ficha};
use crate::titulo::norma;

const DIA: f64 = 24.0 * 3600.0 * 1000.0;
const ANO: f64 = 365.0 * DIA;
const ANTECIPADO: u32 = 493;
const GRATUITO: u32 = 113;
const MMO: u32 = 128;

static EDICAO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:the\s+)?(?:digital\s+)?(?:deluxe|ultimate|complete|definitive|gold|goty|game of the year|premium|special|collectors?|enhanced|anniversary|directors cut|standard|legendary|remastered|remaster|hd|remake|redux|reloaded)(?:\s+(?:edition|version|cut|collection))?\s*$").unwrap()
});
const FINAIS: &[&str] = &[
    "deluxe", "ultimate", "complete", "definitive", "gold", "goty", "year", "premium", "special", "collector", "collectors", "enhanced", "anniversary", "cut", "standard", "legendary",
    "remastered", "remaster", "hd", "remake", "redux", "reloaded", "edition", "version", "collection",
];

fn romano(p: &str) -> &str {
    match p {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "x" => "10",
        // Como em titles.rs: ROMAN["constructor"] do JavaScript é uma função, que vira este texto.
        "constructor" => "function Object() { [native code] }",
        outra => outra,
    }
}

/// O mesmo jogo em outra edição tem a mesma base.
fn base(nome: &str) -> String {
    let mut k = norma(nome, true).split(' ').map(romano).collect::<Vec<_>>().join(" ");
    for _ in 0..3 {
        if !FINAIS.iter().any(|f| k.ends_with(f)) {
            break;
        }
        let Some(a) = EDICAO.find(&k) else { break };
        let z = k[..a.start()].trim().to_string();
        if z.is_empty() || z == k {
            break;
        }
        k = z;
    }
    k
}

/// A franquia informada pela Steam, ou o começo do nome sem número.
fn serie(ficha: Option<&Ficha>, nome: &str) -> String {
    if let Some(f) = ficha.and_then(|f| f.franquia.as_deref()) {
        return format!("f:{}", norma(f, true));
    }
    let n = norma(&nome[..fim_do_titulo(nome)], true);
    let mut palavras: Vec<&str> = n.strip_prefix("the ").unwrap_or(&n).split(' ').filter(|p| !p.is_empty()).collect();
    let numero = |p: &str| p.bytes().all(|b| b.is_ascii_digit()) || matches!(p, "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix" | "x" | "zero");
    while palavras.len() > 1 && numero(palavras[palavras.len() - 1]) {
        palavras.pop();
    }
    palavras.truncate(2);
    format!("s:{}", palavras.join(" "))
}

/// Onde começa o subtítulo: /\s*[:–—]\s+|\s+-\s+/.
fn fim_do_titulo(nome: &str) -> usize {
    let espaco = crate::titles::is_js_space;
    for (i, c) in nome.char_indices() {
        let depois = &nome[i + c.len_utf8()..];
        if !depois.starts_with(espaco) {
            continue;
        }
        let antes = nome[..i].trim_end_matches(espaco);
        if matches!(c, ':' | '–' | '—') || (c == '-' && antes.len() < i) {
            return antes.len();
        }
    }
    nome.len()
}

type Vetor = Vec<(u32, f64)>;

fn vetor(ficha: Option<&Ficha>, idf: &HashMap<u32, f64>) -> Vetor {
    let etiquetas = ficha.map_or(&[][..], |f| &f.etiquetas);
    let topo = etiquetas.iter().fold(1.0f64, |t, (_, p)| t.max(*p as f64));
    let mut v: Vetor = Vec::with_capacity(etiquetas.len());
    for (lugar, (e, peso)) in etiquetas.iter().enumerate() {
        let forca = if *peso != 0.0 { *peso as f64 / topo } else { 1.0 / (1.0 + 0.25 * lugar as f64) };
        let w = idf.get(e).copied().unwrap_or(0.0) * forca;
        if w > 0.0 {
            match v.iter_mut().find(|(x, _)| x == e) {
                Some(x) => x.1 = w,
                None => v.push((*e, w)),
            }
        }
    }
    v
}

fn tamanho(v: &Vetor) -> f64 {
    let t = v.iter().fold(0.0, |s, (_, x)| s + x * x).sqrt();
    if t == 0.0 { 1.0 } else { t }
}

fn semelhanca(a: &Vetor, b: &Vetor) -> f64 {
    let (pequeno, grande) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let mut soma = 0.0;
    for (e, x) in pequeno {
        if let Some((_, y)) = grande.iter().find(|(f, _)| f == e) {
            if *y != 0.0 {
                soma += x * y;
            }
        }
    }
    soma / (tamanho(a) * tamanho(b))
}

struct Candidato {
    id: Box<str>,
    num: u32,
    base: String,
    serie: String,
    fontes: usize,
    qualidade: f64,
    popularidade: f64,
    quantas: f64,
    positivas: f64,
    recente: f64,
    vetor: Vetor,
    parecido: f64,
    /// Serve para "bons de platinar", fora as estatísticas.
    platinavel: bool,
    apresentacao: f64,
}

pub struct NaBiblioteca {
    pub id: String,
    pub titulo: String,
    pub tempo_ms: f64,
    pub ultima: f64,
    pub favorito: bool,
}

#[derive(Clone, Copy)]
pub struct Estatistica {
    pub quantas: f64,
    pub rara: f64,
    pub mediana: f64,
}

pub struct Sugestoes {
    pub tem_perfil: bool,
    pub jogos_no_perfil: u32,
    pub candidatos: u32,
    pub para_voce: Vec<Box<str>>,
    pub populares: Vec<Box<str>>,
    /// Bons de platinar, sem as estatísticas de conquistas, do melhor para o pior.
    pub platinaveis: Vec<Box<str>>,
    frescos: Vec<Candidato>,
}

struct Regras {
    lambda: f64,
}

/// Equilibra pontuação e diferença do que já foi escolhido. Uma edição por jogo e um jogo por série.
fn variar<'a>(lista: Vec<(&'a Candidato, f64)>, r: Regras) -> Vec<&'a Candidato> {
    let mut resto: Vec<(&Candidato, f64)> = lista.into_iter().take(400).collect();
    let mut saida: Vec<&Candidato> = Vec::new();
    let (mut series, mut bases) = (HashSet::new(), HashSet::new());
    while !resto.is_empty() && saida.len() < 120 {
        let mut melhor: Option<(usize, f64)> = None;
        for (i, (c, pontos)) in resto.iter().enumerate() {
            if bases.contains(&c.base) || series.contains(&c.serie) {
                continue;
            }
            let ultimos = &saida[saida.len().saturating_sub(12)..];
            let repetido = ultimos.iter().fold(0.0f64, |m, e| m.max(semelhanca(&c.vetor, &e.vetor)));
            let valor = r.lambda * pontos - (1.0 - r.lambda) * repetido;
            if melhor.is_none_or(|(_, m)| valor > m) {
                melhor = Some((i, valor));
            }
        }
        let Some((i, _)) = melhor else { break };
        let (c, _) = resto.remove(i);
        saida.push(c);
        bases.insert(&c.base);
        series.insert(&c.serie);
    }
    saida
}

fn em_ordem<'a>(lista: impl Iterator<Item = (&'a Candidato, f64)>) -> Vec<(&'a Candidato, f64)> {
    let mut lista: Vec<_> = lista.collect();
    lista.sort_by(|a, b| b.1.total_cmp(&a.1));
    lista
}

impl Sugestoes {
    pub fn montar(catalogo: &Catalogo, biblioteca: &[NaBiblioteca], agora: f64) -> Sugestoes {
        let loja = catalogo.loja.read().unwrap();
        let tenho: HashSet<&str> = biblioteca.iter().map(|b| b.id.as_str()).collect();
        let mut fichas: Vec<(&Ficha, &crate::catalogo::Jogo, String)> = Vec::new();
        for jogo in &catalogo.jogos {
            let Some(ficha) = jogo.num.and_then(|n| loja.ficha(n)) else { continue };
            if ficha.tipo.is_some_and(|t| t != 0) || ficha.adulto {
                continue;
            }
            let nome = if ficha.nome.is_empty() { catalogo.titulo_com(&loja, catalogo.id(jogo)).unwrap_or_default() } else { ficha.nome.to_string() };
            fichas.push((ficha, jogo, nome));
        }
        // Etiquetas muito comuns ("Um jogador") pesam pouco.
        let mut vezes: HashMap<u32, f64> = HashMap::new();
        for (ficha, ..) in &fichas {
            let mut vistas: Vec<u32> = Vec::new();
            for (e, _) in &ficha.etiquetas {
                if !vistas.contains(e) {
                    vistas.push(*e);
                    *vezes.entry(*e).or_default() += 1.0;
                }
            }
        }
        let total = (fichas.len() as f64).max(1.0);
        let idf: HashMap<u32, f64> = vezes.iter().map(|(e, n)| (*e, log(1.0 + total / (1.0 + n)))).collect();

        let mut perfil: Vetor = Vec::new();
        let mut minhas_bases = HashSet::new();
        let mut jogos_no_perfil = 0;
        for jogo in biblioteca {
            let ficha = numero(&jogo.id).and_then(|n| loja.ficha(n));
            let nome = ficha.map(|f| &*f.nome).filter(|n| !n.is_empty()).unwrap_or(&jogo.titulo);
            if !nome.is_empty() {
                minhas_bases.insert(base(nome));
            }
            let Some(ficha) = ficha.filter(|f| !f.etiquetas.is_empty()) else { continue };
            let horas = jogo.tempo_ms / 3_600_000.0;
            let recente = jogo.ultima != 0.0 && agora - jogo.ultima < 30.0 * DIA;
            let mut peso = if horas < 0.25 && !jogo.favorito && !recente { 0.3 } else { 1.0 + log1p(horas) };
            if jogo.favorito {
                peso *= 1.6;
            }
            if recente {
                peso *= 1.3;
            }
            for (e, x) in vetor(Some(ficha), &idf) {
                match perfil.iter_mut().find(|(f, _)| *f == e) {
                    Some(p) => p.1 += x * peso,
                    None => perfil.push((e, 0.0 + x * peso)),
                }
            }
            jogos_no_perfil += 1;
        }
        let tem_perfil = !perfil.is_empty();

        let candidatos = fichas.len() as u32;
        let frescos: Vec<Candidato> = fichas
            .iter()
            .filter(|(_, jogo, _)| !tenho.contains(catalogo.id(jogo)))
            .filter_map(|(ficha, jogo, nome)| {
                let base = base(nome);
                if minhas_bases.contains(&base) {
                    return None;
                }
                let (qualidade, popularidade, quantas, positivas) = match ficha.analises.filter(|a| a.quantas != 0.0) {
                    None => (0.5, 0.0, 0.0, 0.0),
                    Some(a) => (((a.positivas / 100.0) * a.quantas + 0.7 * 200.0) / (a.quantas + 200.0), (log10(a.quantas + 1.0) / 6.0).min(1.0), a.quantas, a.positivas),
                };
                let anos = if ficha.lancamento != 0 { (agora - ficha.lancamento as f64 * 1000.0) / ANO } else { 10.0 };
                let vetor = vetor(Some(ficha), &idf);
                let parecido = if tem_perfil && !vetor.is_empty() { semelhanca(&perfil, &vetor) } else { 0.0 };
                let tem = |e: u32| ficha.etiquetas.iter().any(|(x, _)| *x == e);
                Some(Candidato {
                    id: catalogo.id(jogo).into(),
                    num: jogo.num.unwrap_or(0),
                    base,
                    serie: serie(Some(ficha), nome),
                    fontes: jogo.nomes.len(),
                    qualidade,
                    popularidade,
                    quantas,
                    positivas,
                    recente: exp(-anos.max(0.0) / 4.0),
                    vetor,
                    parecido,
                    platinavel: ficha.conquistas && quantas >= 200.0 && positivas >= 75.0 && ficha.sozinho && !tem(ANTECIPADO) && !tem(MMO) && !tem(GRATUITO),
                    apresentacao: (if ficha.com_heroi { 0.6 } else { 0.0 }) + (if ficha.com_descricao { 0.4 } else { 0.0 }),
                })
            })
            .collect();
        drop(fichas);
        debug_assert!(frescos.iter().all(|c| c.num != 0 && so_digitos(&c.id)));

        let para_voce = if tem_perfil {
            let melhor = frescos.iter().fold(0.0f64, |m, c| m.max(c.parecido));
            let piso = 0.12f64.max(melhor * 0.45);
            let lista = em_ordem(
                frescos
                    .iter()
                    .filter(|c| c.parecido >= piso && c.quantas >= 50.0 && c.positivas >= 65.0)
                    .map(|c| (c, c.parecido * (0.6 + 0.4 * c.qualidade) + 0.08 * c.popularidade)),
            );
            variar(lista, Regras { lambda: 0.72 })
        } else {
            variar(em_ordem(frescos.iter().filter(|c| c.quantas >= 1000.0 && c.positivas >= 85.0).map(|c| (c, c.qualidade))), Regras { lambda: 0.55 })
        };
        let populares = variar(
            em_ordem(frescos.iter().filter(|c| c.quantas >= 500.0 && c.positivas >= 70.0).map(|c| {
                (c, 0.5 * c.popularidade + 0.3 * c.qualidade + 0.12 * c.recente + 0.08 * (c.fontes as f64 / 2.0).min(1.0))
            })),
            Regras { lambda: 0.92 },
        );
        let platinaveis = em_ordem(frescos.iter().filter(|c| c.platinavel).map(|c| (c, c.qualidade + c.popularidade))).iter().map(|(c, _)| c.id.clone()).collect();
        let ids = |l: Vec<&Candidato>| l.iter().map(|c| c.id.clone()).collect();
        Sugestoes { tem_perfil, jogos_no_perfil, candidatos, para_voce: ids(para_voce), populares: ids(populares), platinaveis, frescos }
    }

    /// Junta as estatísticas públicas de conquistas. Depois disto, as fichas dos candidatos não são mais necessárias.
    pub fn platinar(&mut self, estatisticas: &HashMap<String, Estatistica>) -> Vec<Box<str>> {
        let frescos = std::mem::take(&mut self.frescos);
        let lista = em_ordem(frescos.iter().filter(|c| c.platinavel).filter_map(|c| {
            let e = estatisticas.get(&*c.id)?;
            if e.quantas < 5.0 || e.quantas > 250.0 || e.rara < 0.5 {
                return None;
            }
            let facil = 0.6 * (e.rara / 15.0).min(1.0) + 0.4 * (e.mediana / 50.0).min(1.0);
            let bom = if e.quantas < 10.0 { 0.6 + 0.04 * (e.quantas - 5.0) } else if e.quantas <= 60.0 { 1.0 } else { 0.2f64.max(1.0 - (e.quantas - 60.0) / 190.0) };
            Some((c, 0.38 * facil + 0.24 * c.qualidade + 0.14 * c.popularidade + 0.14 * bom + 0.10 * c.apresentacao))
        }));
        variar(lista, Regras { lambda: 0.9 }).iter().map(|c| c.id.clone()).collect()
    }
}
