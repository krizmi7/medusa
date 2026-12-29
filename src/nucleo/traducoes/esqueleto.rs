//! Casa as frases de dois arquivos de texto de formato desconhecido pelo que não é traduzido.
//!
//! Num roteiro ou script, cada frase fica entre aspas (ou entre marcas) no meio de comandos e identificadores. Tirando as frases,
//! sobra um esqueleto igual nas duas línguas: alinhando os esqueletos, uma frase nova ou apagada no meio não desloca as outras.
//! Trechos em que há mais de um jeito de casar ficam de fora.

use std::collections::{HashMap, HashSet};

use super::frases::{Frase, Frases};
use super::regras::{regra, tem, trocar};

#[derive(Clone, Debug)]
struct Linha {
    /// A linha sem as frases.
    moldura: String,
    frases: Vec<(usize, usize)>,
}

/// "frase" ou >frase</marca, sempre na mesma linha: (de, até) dentro dela.
fn textos(l: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    regra!(r#""((?:[^"\\]|\\.)*)"|(?<=>)([^<>]+)(?=<\/)"#).find_iter(l).map(|m| {
        let g = m.group(1).or(m.group(2)).unwrap();
        (g.start, g.end)
    })
}

/// Todas as frases entre aspas ou marcas, com a posição delas no arquivo.
pub fn entre_aspas(t: &str) -> Vec<(usize, usize)> {
    linhas(t, |_| false).into_iter().flat_map(|l| l.frases).collect()
}

/// O que aparece igual nos dois arquivos é identificador ou nome próprio: faz parte do esqueleto.
fn linhas(t: &str, comum: impl Fn(&str) -> bool) -> Vec<Linha> {
    let (mut lista, mut em) = (Vec::new(), 0);
    for l in t.split('\n') {
        if !l.trim().is_empty() && !tem(regra!(r"^\s*(?:\/\/|--|#|;|<!--)"), l) {
            let (mut frases, mut moldura, mut p) = (Vec::new(), String::new(), 0);
            for (de, ate) in textos(l) {
                let v = &l[de..ate];
                if v.trim().is_empty() || comum(v) {
                    continue;
                }
                moldura.push_str(&l[p..de]);
                moldura.push('\u{1}');
                p = ate;
                frases.push((em + de, em + ate));
            }
            moldura.push_str(&l[p..]);
            lista.push(Linha { moldura: moldura.split_whitespace().collect::<Vec<_>>().join(" "), frases });
        }
        em += l.len() + 1;
    }
    lista
}

fn valores(t: &str) -> HashSet<&str> {
    t.split('\n').flat_map(|l| textos(l).map(move |(de, ate)| &l[de..ate])).collect()
}

/// Linhas que só aparecem uma vez em cada lado, na maior sequência em que a ordem é a mesma.
fn ancoras(a: &[Linha], b: &[Linha], (a0, a1, b0, b1): (usize, usize, usize, usize)) -> Vec<(usize, usize)> {
    let mut lugares: HashMap<&str, [(usize, usize); 2]> = HashMap::new();
    for (lado, lista, de, ate) in [(0, a, a0, a1), (1, b, b0, b1)] {
        for em in de..ate {
            let l = &mut lugares.entry(&lista[em].moldura).or_default()[lado];
            *l = (l.0 + 1, em);
        }
    }
    let mut unicas: Vec<(usize, usize)> = lugares.values().filter(|l| l[0].0 == 1 && l[1].0 == 1).map(|l| (l[0].1, l[1].1)).collect();
    unicas.sort();
    // Maior subsequência crescente.
    let (mut pontas, mut anterior): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
    for (i, (_, p)) in unicas.iter().enumerate() {
        let n = pontas.partition_point(|x| unicas[*x].1 < *p);
        anterior.push(n.checked_sub(1).map(|n| pontas[n]));
        if n == pontas.len() { pontas.push(i) } else { pontas[n] = i }
    }
    let (mut corrente, mut i) = (Vec::new(), pontas.last().copied());
    while let Some(x) = i {
        corrente.push(unicas[x]);
        i = anterior[x];
    }
    corrente.reverse();
    corrente
}

/// Tantas frases seguidas sem nada único entre elas só têm a ordem como prova.
const CERTAS: usize = 12;

/// Um nome sem algarismos: os que acabam em número são tratados como sequência.
fn letras(n: usize) -> String {
    n.to_string().bytes().map(|b| (b - b'0' + b'a') as char).collect()
}

/// O comando em que a frase está, sem os números e os nomes que mudam de uma linha para a outra.
fn lugar(moldura: &str, item: usize) -> String {
    format!("{item}:{}", trocar(regra!(r"\d+"), &trocar(regra!(r#""[^"]*""#), moldura, "\"\""), "0"))
}

/// Um trecho curto, entre duas linhas certas, com os mesmos comandos nos dois arquivos: cada linha é a sua par, mesmo que o texto
/// original ainda apareça em outro lugar da tradução (numa coluna ao lado, por exemplo).
fn pela_forma(jogo: &str, a: &[Linha], outro: &str, b: &[Linha], comum: &dyn Fn(&str) -> bool) -> Option<Vec<(Linha, Linha)>> {
    if a.len() != b.len() || a.len() > CERTAS || a.iter().zip(b).any(|(x, y)| x.moldura != y.moldura) {
        return None;
    }
    Some(
        a.iter()
            .zip(b)
            .map(|(x, y)| {
                let (mut fx, mut fy) = (Vec::new(), Vec::new());
                for (p, q) in x.frases.iter().zip(&y.frases) {
                    let (v, t) = (&jogo[p.0..p.1], &outro[q.0..q.1]);
                    // Os dois existem nos dois arquivos: são nomes internos em outra ordem, não uma tradução.
                    if v != t && !(comum(v) && comum(t)) {
                        fx.push(*p);
                        fy.push(*q);
                    }
                }
                (Linha { moldura: x.moldura.clone(), frases: fx }, Linha { moldura: y.moldura.clone(), frases: fy })
            })
            .collect(),
    )
}

/// Nada: os esqueletos não combinam.
pub fn alinhar(jogo: &str, outro: &str) -> Option<(Frases, Frases)> {
    let (va, vb) = (valores(jogo), valores(outro));
    let comum = |v: &str| va.contains(v) && vb.contains(v);
    let (mut a, mut b) = (linhas(jogo, comum), linhas(outro, comum));
    let quantas = |l: &[Linha]| l.iter().map(|l| l.frases.len()).sum::<usize>();
    if quantas(&a).max(quantas(&b)) < 5 {
        return None;
    }
    // As mesmas linhas, sem nenhum texto.
    let (nua_a, nua_b) = (linhas(jogo, |_| false), linhas(outro, |_| false));

    let mut pares: Vec<(usize, usize, bool)> = Vec::new();
    let mut trechos = vec![(0, a.len(), 0, b.len())];
    while let Some(trecho) = trechos.pop() {
        let (a0, a1, b0, b1) = trecho;
        if let Some(l) = pela_forma(jogo, &nua_a[a0..a1], outro, &nua_b[b0..b1], &comum) {
            for (i, (x, y)) in l.into_iter().enumerate() {
                a[a0 + i] = x;
                b[b0 + i] = y;
                pares.push((a0 + i, b0 + i, true));
            }
            continue;
        }
        let esquerda: Vec<usize> = (a0..a1).filter(|i| !a[*i].frases.is_empty()).collect();
        let direita: Vec<usize> = (b0..b1).filter(|i| !b[*i].frases.is_empty()).collect();
        if esquerda.is_empty() || direita.is_empty() {
            continue;
        }
        let iguais = esquerda.len() == direita.len() && esquerda.iter().zip(&direita).all(|(x, y)| a[*x].moldura == b[*y].moldura);
        // Muitas de uma vez: primeiro tenta achar o que as separa.
        if iguais && esquerda.len() <= CERTAS {
            pares.extend(esquerda.iter().zip(&direita).map(|(x, y)| (*x, *y, true)));
            continue;
        }
        let ancoras = ancoras(&a, &b, trecho);
        if ancoras.is_empty() {
            if iguais {
                pares.extend(esquerda.iter().zip(&direita).map(|(x, y)| (*x, *y, false)));
            }
            continue;
        }
        let (mut pa, mut pb) = (a0, b0);
        for (x, y) in ancoras {
            pares.push((x, y, true));
            trechos.push((pa, x, pb, y));
            (pa, pb) = (x + 1, y + 1);
        }
        trechos.push((pa, a1, pb, b1));
    }

    // As certas ganham um nome só delas; as que só têm a ordem dividem o mesmo.
    let (mut ca, mut cb): (HashMap<usize, String>, HashMap<usize, String>) = Default::default();
    for (i, (x, y, certa)) in pares.iter().enumerate() {
        let chave = if *certa { format!("par:{}:", letras(i)) } else { String::new() };
        ca.insert(*x, chave.clone());
        cb.insert(*y, chave);
    }
    let casadas: usize = a.iter().enumerate().filter(|(i, _)| ca.contains_key(i)).map(|(_, l)| l.frases.len()).sum();
    if casadas == 0 || (casadas as f64) < quantas(&a) as f64 * 0.5 {
        return None;
    }
    // Comandos que recebem frases de verdade, com mais de uma palavra. Os que só recebem uma palavra (require "menu") usam nomes
    // internos, que não podem ser trocados.
    let falados: HashSet<String> =
        a.iter().flat_map(|l| l.frases.iter().enumerate().filter(|(_, f)| tem(regra!(r"\p{L}\S*\s+\S*\p{L}", "u"), &jogo[f.0..f.1])).map(|(i, _)| lugar(&l.moldura, i))).collect();
    let montar = |t: &str, l: &[Linha], sabidas: &HashMap<usize, String>, lado: &str| -> Vec<Frase> {
        l.iter()
            .enumerate()
            .flat_map(|(em, l)| {
                let chave = sabidas.get(&em).cloned().unwrap_or_else(|| format!("{lado}:{}:", letras(em)));
                l.frases
                    .iter()
                    .enumerate()
                    // HireCrewTutorial, menu2: nomes usados pelo código.
                    .filter(|(i, f)| falados.contains(&lugar(&l.moldura, *i)) && !tem(regra!(r"^\w*(?:[a-z][A-Z]|[A-Za-z]\d)\w*$"), &t[f.0..f.1]))
                    .map(|(i, f)| Frase { chave: if chave.is_empty() { String::new() } else { format!("{chave}{}", "x".repeat(i + 1)) }, de: f.0, ate: f.1 })
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let inteiro = a.len() == b.len();
    let f = |lista| Frases { formato: "esqueleto".into(), inteiro, lista };
    Some((f(montar(jogo, &a, &ca, "jogo")), f(montar(outro, &b, &cb, "traducao"))))
}
