//! O catálogo: todos os downloads das fontes instaladas, juntos por jogo. Tradução de libre/catalogue.cjs.
//!
//! Os downloads ficam nos arquivos das fontes; aqui só se guarda onde cada um está. Na memória ficam os nomes e o que a
//! busca olha.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::arquivo::{posicao, Arquivo};
use crate::linux::Linux;
use crate::loja::{numero, so_digitos, Ficha, Loja, LojaViva};
use crate::titles::{compact, key, utf16_len, NameIndex};
use crate::titulo::{self, norma};

#[derive(Clone, Copy)]
struct Linha {
    fonte: u16,
    inicio: u32,
    tamanho: u32,
}

/// Pedaço de `Catalogo::texto`.
#[derive(Clone, Copy)]
struct Trecho {
    em: u32,
    tamanho: u32,
}

/// Vários itens seguidos de uma lista.
#[derive(Clone, Copy)]
struct Faixa {
    de: u32,
    ate: u32,
}

impl Faixa {
    fn faixa(self) -> std::ops::Range<usize> {
        self.de as usize..self.ate as usize
    }
}

pub struct Jogo {
    id: Trecho,
    pub num: Option<u32>,
    /// Nome-base mais comum nas fontes.
    nome: Trecho,
    /// Textos pesquisáveis: nome-base e apelidos.
    chaves: Faixa,
    linhas: Faixa,
    /// Quando saiu o download mais novo (ms).
    novo: f64,
    /// Números das fontes, na ordem em que aparecem.
    fontes: Arc<[u16]>,
    pub nomes: Arc<[u16]>,
}

/// ID local ("local-" e 20 letras de 0 a f), em número.
type Local = [u8; 10];

/// Tudo em poucos blocos grandes: milhares de textinhos soltos ocupariam o dobro.
pub struct Catalogo {
    pub jogos: Vec<Jogo>,
    texto: String,
    chaves: Vec<Trecho>,
    linhas: Vec<Linha>,
    /// Posição dos jogos, em ordem de ID.
    por_id: Vec<u32>,
    /// ID antigo → jogo, em ordem.
    mudaram: Vec<(Local, u32)>,
    arquivos: Vec<Option<Arquivo>>,
    /// IDs e nomes de fontes.
    textos: Vec<Box<str>>,
    indice: Option<Arc<NameIndex>>,
    pub loja: Arc<LojaViva>,
    linux: Option<Arc<RwLock<Linux>>>,
    pub etiquetas: RwLock<HashMap<u32, Box<str>>>,
    /// Começo de nome → jogo mais popular, em ordem.
    series: OnceLock<Vec<(u64, u32)>>,
    /// Chave do nome exibido de cada jogo, com a versão das fichas em que foi feita.
    titulos: Mutex<Option<(u64, Arc<Titulos>)>>,
}

/// Chaves dos nomes exibidos, uma atrás da outra.
struct Titulos {
    texto: String,
    fim: Vec<u32>,
}

impl Titulos {
    fn de(&self, i: usize) -> &str {
        &self.texto[if i == 0 { 0 } else { self.fim[i - 1] as usize }..self.fim[i] as usize]
    }
}

fn local(id: &str) -> Option<Local> {
    let hex = id.strip_prefix("local-").filter(|h| h.len() == 20)?.as_bytes();
    let mut r = [0; 10];
    let n = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    for (i, par) in hex.chunks_exact(2).enumerate() {
        r[i] = n(par[0])? << 4 | n(par[1])?;
    }
    Some(r)
}

/// Uma linha como está no arquivo da fonte.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Crua<'a> {
    #[serde(borrow, default)]
    title: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    uris: Option<Vec<Cow<'a, str>>>,
    #[serde(borrow, default)]
    upload_date: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    steam_id: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    download_source_id: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    download_source_name: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct Fonte<'a> {
    #[serde(borrow)]
    downloads: Vec<&'a RawValue>,
}

/// Uma linha já entendida.
struct Lida {
    linha: Linha,
    titulo: titulo::Titulo,
    id: Option<String>,
    local: String,
    antigos: Vec<String>,
    /// key(base), key de cada apelido, key(base + ano).
    chave_base: String,
    chaves: Vec<String>,
    chave_ano: Option<String>,
    quando: Data,
    fonte: u16,
    nome: u16,
    igual: u64,
}

/// Data de um download. As que não estão no formato comum quem entende é o JavaScript.
#[derive(Clone)]
enum Data {
    Certa(f64),
    Estranha(String),
}

fn sha(texto: &str) -> String {
    Sha256::digest(texto.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn id_local(base: &str) -> String {
    format!("local-{}", &sha(&format!("v2:{}", key(base)))[..20])
}

fn id_antigo(titulo: &str) -> String {
    format!("local-{}", &sha(&norma(&titulo::limpeza_antiga(titulo), false))[..20])
}

fn espalhar(partes: &[&str]) -> u64 {
    let mut h = DefaultHasher::new();
    partes.hash(&mut h);
    h.finish()
}

fn dias(ano: i64, mes: i64, dia: i64) -> i64 {
    let a = if mes <= 2 { ano - 1 } else { ano };
    let era = a.div_euclid(400);
    let yoe = a - era * 400;
    let doy = (153 * (if mes > 2 { mes - 3 } else { mes + 9 }) + 2) / 5 + dia - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Date.parse() só do que não depende do PC: "2024-08-31", "2024-08-31T10:00:00Z", com ou sem frações e fuso.
fn data(texto: &str) -> Data {
    let estranha = || Data::Estranha(texto.to_string());
    if texto.is_empty() {
        return Data::Certa(0.0);
    }
    let b = texto.as_bytes();
    let n = |de: usize, ate: usize| -> Option<i64> {
        let p = b.get(de..ate)?;
        p.iter().all(u8::is_ascii_digit).then(|| p.iter().fold(0, |t, d| t * 10 + (d - b'0') as i64))
    };
    let (Some(ano), Some(b'-'), Some(mes), Some(b'-'), Some(dia)) = (n(0, 4), b.get(4), n(5, 7), b.get(7), n(8, 10)) else { return estranha() };
    let limite = [31, if ano % 4 == 0 && (ano % 100 != 0 || ano % 400 == 0) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=12).contains(&mes) || dia < 1 || dia > limite[mes as usize - 1] {
        return estranha();
    }
    let base = dias(ano, mes, dia) * 86_400_000;
    if b.len() == 10 {
        return Data::Certa(base as f64);
    }
    let (Some(b'T'), Some(h), Some(b':'), Some(m)) = (b.get(10), n(11, 13), b.get(13), n(14, 16)) else { return estranha() };
    let mut i = 16;
    let mut s = 0;
    let mut ms = 0;
    if b.get(i) == Some(&b':') {
        let Some(v) = n(17, 19) else { return estranha() };
        s = v;
        i = 19;
        if b.get(i) == Some(&b'.') {
            let casas = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            if casas == 0 {
                return estranha();
            }
            for c in 0..3 {
                ms = ms * 10 + if c < casas { (b[i + 1 + c] - b'0') as i64 } else { 0 };
            }
            i += 1 + casas;
        }
    }
    if h > 23 || m > 59 || s > 59 {
        return estranha();
    }
    let fuso = match b.get(i) {
        Some(b'Z') if b.len() == i + 1 => 0,
        Some(sinal @ (b'+' | b'-')) if b.len() == i + 6 && b[i + 3] == b':' => match (n(i + 1, i + 3), n(i + 4, i + 6)) {
            (Some(fh), Some(fm)) if fh < 24 && fm < 60 => (fh * 60 + fm) * if *sinal == b'+' { 1 } else { -1 },
            _ => return estranha(),
        },
        // Sem fuso, vale o do PC.
        _ => return estranha(),
    };
    Data::Certa((base + (h * 3600 + m * 60 + s) * 1000 + ms - fuso * 60_000) as f64)
}

fn por_ultimo<T: Clone>(lista: &mut Vec<T>, x: T, igual: impl Fn(&T, &T) -> bool) {
    if !lista.iter().any(|y| igual(y, &x)) {
        lista.push(x);
    }
}

/// Ano do lançamento, como o catálogo mostra.
pub fn ano_de(lancamento: i64) -> Option<i64> {
    if lancamento == 0 {
        return None;
    }
    let d = lancamento.div_euclid(86_400) + 719_468;
    let era = d.div_euclid(146_097);
    let doe = d - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let ano = yoe + era * 400 + i64::from((5 * doy + 2) / 153 >= 10);
    (ano > 1980).then_some(ano)
}

/// O que falta saber para terminar o catálogo.
pub struct Montagem {
    lidas: Vec<Lida>,
    arquivos: Vec<Option<Arquivo>>,
    textos: Vec<Box<str>>,
    pub datas_estranhas: Vec<String>,
}

#[derive(Default)]
struct Textos {
    lista: Vec<Box<str>>,
    em: HashMap<Box<str>, u16>,
}

impl Textos {
    fn numero(&mut self, t: &str) -> u16 {
        if let Some(n) = self.em.get(t) {
            return *n;
        }
        let n = self.lista.len() as u16;
        self.lista.push(t.into());
        self.em.insert(t.into(), n);
        n
    }
}

/// Lê as fontes e identifica cada download. É a parte demorada.
pub fn ler_fontes(caminhos: &[String], indice: Option<&NameIndex>, loja: &LojaViva) -> Montagem {
    let mut montagem = Montagem { lidas: Vec::new(), arquivos: Vec::new(), textos: Vec::new(), datas_estranhas: Vec::new() };
    let mut textos = Textos::default();
    if let Some(indice) = indice {
        indice.preparar();
    }
    for caminho in caminhos {
        let Ok((arquivo, texto)) = Arquivo::abrir(caminho) else { continue };
        // Inexistente ou incompleta: fica de fora.
        let Ok(fonte) = serde_json::from_slice::<Fonte>(&texto) else { continue };
        let numero_da_fonte = montagem.arquivos.len() as u16;
        montagem.arquivos.push(Some(arquivo));
        let loja = loja.read().unwrap();
        let partes = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
        let tamanho = fonte.downloads.len().div_ceil(partes).max(1);
        std::thread::scope(|s| {
            let trabalhos: Vec<_> = fonte
                .downloads
                .chunks(tamanho)
                .map(|linhas| {
                    let (loja, texto) = (&*loja, &texto);
                    s.spawn(move || {
                        let mut textos = Textos::default();
                        let mut lidas = Vec::with_capacity(linhas.len());
                        for cru in linhas {
                            let linha = Linha { fonte: numero_da_fonte, inicio: posicao(texto, cru.get()), tamanho: cru.get().len() as u32 };
                            let Ok(c) = serde_json::from_str::<Crua>(cru.get()) else { continue };
                            let fonte = textos.numero(c.download_source_id.as_deref().unwrap_or(""));
                            let nome = textos.numero(c.download_source_name.as_deref().unwrap_or(""));
                            lidas.push(entender(&c, linha, fonte, nome, indice, loja));
                        }
                        (lidas, textos)
                    })
                })
                .collect();
            for t in trabalhos {
                let (mut lidas, seus) = t.join().unwrap_or_default();
                // Cada parte numerou os nomes do seu jeito: passa para a numeração de todas.
                let certos: Vec<u16> = seus.lista.iter().map(|t| textos.numero(t)).collect();
                for l in &mut lidas {
                    (l.fonte, l.nome) = (certos[l.fonte as usize], certos[l.nome as usize]);
                }
                montagem.lidas.append(&mut lidas);
            }
        });
    }
    if let Some(indice) = indice {
        indice.soltar();
    }
    let mut vistas = HashSet::new();
    for l in &montagem.lidas {
        if let Data::Estranha(d) = &l.quando {
            if vistas.insert(d) {
                montagem.datas_estranhas.push(d.clone());
            }
        }
    }
    montagem.textos = textos.lista;
    montagem
}

fn entender(c: &Crua, linha: Linha, fonte: u16, nome: u16, indice: Option<&NameIndex>, loja: &Loja) -> Lida {
    let cru = c.title.as_deref().unwrap_or("");
    let t = titulo::ler(cru);
    let da_fonte = c.steam_id.as_deref().filter(|id| so_digitos(id)).map(String::from);
    let apelido = |c: &str| loja.apelidos.get(norma(c, false).as_str()).map(|id| id.to_string());
    let id = da_fonte
        .or_else(|| {
            let indice = indice?;
            t.candidatos.iter().find_map(|(c, fraco)| {
                let k = key(c);
                indice.lookup_key(&k, *fraco).filter(|id| !id.is_empty()).or_else(|| if *fraco && !k.contains(' ') { None } else { apelido(c) })
            })
        })
        .or_else(|| t.candidatos.iter().find_map(|(c, _)| apelido(c)));
    let local = id_local(&t.base);
    let mut antigos = vec![id_antigo(cru)];
    if !id.as_deref().is_some_and(so_digitos) {
        antigos.push(id_local(&titulo::base_antiga(cru)));
    }
    let chave_base = key(&t.base);
    let mut chaves = vec![chave_base.clone()];
    for parte in titulo::apelidos(&t.base) {
        por_ultimo(&mut chaves, key(parte), |a, b| a == b);
    }
    let chave_ano = t.ano.as_ref().map(|ano| key(&format!("{} {ano}", t.base)));
    let uris = c.uris.as_deref().unwrap_or(&[]);
    Lida {
        linha,
        id,
        local,
        antigos,
        chave_base,
        chaves,
        chave_ano,
        quando: data(c.upload_date.as_deref().unwrap_or("")),
        fonte,
        nome,
        igual: espalhar(&[c.download_source_name.as_deref().unwrap_or(""), cru, uris.first().map_or("", |u| u)]),
        titulo: t,
    }
}

#[derive(Default)]
struct Grupo {
    linhas: Vec<u32>,
    bases: Vec<(String, u32)>,
    chaves: Vec<String>,
    chaves_ano: Vec<String>,
    anos: Vec<i64>,
    vivo: bool,
}

impl Catalogo {
    pub fn terminar(
        m: Montagem,
        datas: &HashMap<String, f64>,
        indice: Option<Arc<NameIndex>>,
        loja: Arc<LojaViva>,
        linux: Option<Arc<RwLock<Linux>>>,
        etiquetas: HashMap<u32, Box<str>>,
    ) -> Catalogo {
        let mut ids: Vec<String> = Vec::new();
        let mut em: HashMap<String, usize> = HashMap::new();
        let mut grupos: Vec<Grupo> = Vec::new();
        let mut mudaram: HashMap<String, String> = HashMap::new();
        for (i, l) in m.lidas.iter().enumerate() {
            let id = l.id.clone().unwrap_or_else(|| l.local.clone());
            for antigo in std::iter::once(&l.antigos[0]).chain(std::iter::once(&l.local)).chain(l.antigos.get(1)) {
                if *antigo != id {
                    mudaram.insert(antigo.clone(), id.clone());
                }
            }
            let g = *em.entry(id.clone()).or_insert_with(|| {
                ids.push(id);
                grupos.push(Grupo { vivo: true, ..Default::default() });
                grupos.len() - 1
            });
            let g = &mut grupos[g];
            g.linhas.push(i as u32);
            match g.bases.iter_mut().find(|(b, _)| *b == l.titulo.base) {
                Some((_, n)) => *n += 1,
                None => g.bases.push((l.titulo.base.clone(), 1)),
            }
            debug_assert_eq!(l.chaves[0], l.chave_base);
            for c in &l.chaves {
                por_ultimo(&mut g.chaves, c.clone(), |a, b| a == b);
            }
            if let (Some(c), Some(ano)) = (&l.chave_ano, &l.titulo.ano) {
                por_ultimo(&mut g.chaves_ano, c.clone(), |a, b| a == b);
                por_ultimo(&mut g.anos, ano.parse().unwrap_or(0), |a, b| a == b);
            }
        }

        // Segunda passada: um jogo sem appid cujo nome é igual ao de um já identificado se junta a ele.
        {
            let loja = loja.read().unwrap();
            let mut por_chave: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, id) in ids.iter().enumerate().filter(|(_, id)| so_digitos(id)) {
                let _ = id;
                for c in grupos[i].chaves.iter().chain(&grupos[i].chaves_ano) {
                    let lista = por_chave.entry(c.clone()).or_default();
                    if !lista.contains(&i) {
                        lista.push(i);
                    }
                }
            }
            let mut destino: HashMap<String, String> = HashMap::new();
            for i in 0..grupos.len() {
                if so_digitos(&ids[i]) {
                    continue;
                }
                let g = &grupos[i];
                let com_ano = !g.chaves_ano.is_empty();
                let primeiras = if com_ano { &g.chaves_ano } else { &g.chaves };
                let alvo = primeiras.iter().find_map(|c| por_chave.get(c).map(|l| l[0])).or_else(|| {
                    if !com_ano {
                        return None;
                    }
                    g.chaves.iter().find_map(|c| {
                        let lista = por_chave.get(c).filter(|l| l.len() == 1)?;
                        let ano = numero(&ids[lista[0]]).and_then(|n| loja.ficha(n)).and_then(|f| ano_de(f.lancamento));
                        let perto = ano.is_none_or(|ano| g.anos.is_empty() || g.anos.iter().any(|a| (a - ano).abs() <= 1));
                        perto.then_some(lista[0])
                    })
                });
                let Some(alvo) = alvo else { continue };
                let g = std::mem::take(&mut grupos[i]);
                let t = &mut grupos[alvo];
                t.linhas.extend(g.linhas);
                for (b, n) in g.bases {
                    match t.bases.iter_mut().find(|(x, _)| *x == b) {
                        Some((_, m)) => *m += n,
                        None => t.bases.push((b, n)),
                    }
                }
                for c in g.chaves {
                    por_ultimo(&mut t.chaves, c, |a, b| a == b);
                }
                destino.insert(ids[i].clone(), ids[alvo].clone());
            }
            for para in mudaram.values_mut() {
                if let Some(novo) = destino.get(para) {
                    *para = novo.clone();
                }
            }
            mudaram.extend(destino);
        }

        let quando = |l: &Lida| match &l.quando {
            Data::Certa(v) => *v,
            Data::Estranha(d) => datas.get(d).copied().filter(|v| v.is_finite()).unwrap_or(0.0),
        };
        let mut listas: HashMap<Vec<u16>, Arc<[u16]>> = HashMap::new();
        let mut dividida = |l: Vec<u16>| listas.entry(l.clone()).or_insert_with(|| l.into()).clone();
        let mut jogos = Vec::with_capacity(grupos.iter().filter(|g| g.vivo).count());
        let (mut texto, mut chaves, mut linhas) = (String::new(), Vec::new(), Vec::with_capacity(m.lidas.len()));
        for (id, mut g) in ids.into_iter().zip(grupos) {
            if !g.vivo {
                continue;
            }
            // A mesma fonte importada duas vezes aparece uma vez só.
            if g.linhas.len() > 1 {
                let mut vistas = HashSet::new();
                g.linhas.retain(|i| vistas.insert(m.lidas[*i as usize].igual));
            }
            g.linhas.sort_by(|a, b| quando(&m.lidas[*b as usize]).total_cmp(&quando(&m.lidas[*a as usize])));
            let (mut fontes, mut nomes) = (Vec::new(), Vec::new());
            for l in g.linhas.iter().map(|i| &m.lidas[*i as usize]) {
                por_ultimo(&mut fontes, l.fonte, |a, b| a == b);
                por_ultimo(&mut nomes, l.nome, |a, b| a == b);
            }
            g.bases.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| utf16_len(&a.0).cmp(&utf16_len(&b.0))));
            let mut por = |t: &str| {
                let em = texto.len() as u32;
                texto.push_str(t);
                Trecho { em, tamanho: t.len() as u32 }
            };
            let de = chaves.len() as u32;
            chaves.extend(g.chaves.iter().map(|c| por(c)));
            let da_linha = linhas.len() as u32;
            linhas.extend(g.linhas.iter().map(|i| m.lidas[*i as usize].linha));
            jogos.push(Jogo {
                num: numero(&id),
                id: por(&id),
                nome: por(&g.bases[0].0),
                chaves: Faixa { de, ate: chaves.len() as u32 },
                novo: g.linhas.first().map_or(0.0, |i| quando(&m.lidas[*i as usize])),
                linhas: Faixa { de: da_linha, ate: linhas.len() as u32 },
                fontes: dividida(fontes),
                nomes: dividida(nomes),
            });
        }
        texto.shrink_to_fit();
        chaves.shrink_to_fit();
        linhas.shrink_to_fit();
        let trecho = |t: Trecho| &texto[t.em as usize..(t.em + t.tamanho) as usize];
        let mut por_id: Vec<u32> = (0..jogos.len() as u32).collect();
        por_id.sort_unstable_by(|a, b| trecho(jogos[*a as usize].id).cmp(trecho(jogos[*b as usize].id)));
        let achar = |id: &str| por_id.binary_search_by(|i| trecho(jogos[*i as usize].id).cmp(id)).ok().map(|n| por_id[n]);
        let mut mudou: Vec<(Local, u32)> = mudaram.iter().filter_map(|(de, para)| Some((local(de)?, achar(para)?))).collect();
        mudou.sort_unstable();
        Catalogo {
            por_id,
            jogos,
            texto,
            chaves,
            linhas,
            mudaram: mudou,
            arquivos: m.arquivos,
            textos: m.textos,
            indice,
            loja,
            linux,
            etiquetas: RwLock::new(etiquetas),
            series: OnceLock::new(),
            titulos: Mutex::new(None),
        }
    }

    fn trecho(&self, t: Trecho) -> &str {
        &self.texto[t.em as usize..(t.em + t.tamanho) as usize]
    }

    pub fn id(&self, jogo: &Jogo) -> &str {
        self.trecho(jogo.id)
    }

    fn achar(&self, id: &str) -> Option<&Jogo> {
        let n = self.por_id.binary_search_by(|i| self.id(&self.jogos[*i as usize]).cmp(id)).ok()?;
        Some(&self.jogos[self.por_id[n] as usize])
    }

    pub fn resolver<'a>(&'a self, id: &'a str) -> &'a str {
        if self.achar(id).is_some() {
            return id;
        }
        let Some(antigo) = local(id) else { return id };
        self.mudaram.binary_search_by(|(de, _)| de.cmp(&antigo)).map_or(id, |n| self.id(&self.jogos[self.mudaram[n].1 as usize]))
    }

    pub fn jogo(&self, id: &str) -> Option<&Jogo> {
        self.achar(id)
    }

    fn nome_na_loja(&self, id: &str) -> Option<String> {
        self.indice.as_ref()?.name(id.to_string()).filter(|n| !n.is_empty())
    }

    /// Nome exibido: o da loja; sem appid, o nome-base mais comum nas fontes.
    pub fn titulo_com(&self, loja: &Loja, id: &str) -> Option<String> {
        if let Some(ficha) = numero(id).and_then(|n| loja.ficha(n)).filter(|f| !f.nome.is_empty()) {
            return Some(ficha.nome.to_string());
        }
        so_digitos(id).then(|| self.nome_na_loja(id)).flatten().or_else(|| self.jogo(id).map(|j| self.trecho(j.nome).to_string()))
    }

    pub fn titulo(&self, id: &str) -> Option<String> {
        self.titulo_com(&self.loja.read().unwrap(), self.resolver(id))
    }

    fn generos(&self, ficha: Option<&Ficha>) -> Vec<String> {
        let Some(ficha) = ficha else { return Vec::new() };
        let nomes = self.etiquetas.read().unwrap();
        let mut ordem: Vec<&(u32, f32)> = ficha.etiquetas.iter().collect();
        ordem.sort_by(|a, b| b.1.total_cmp(&a.1));
        ordem.iter().filter_map(|(e, _)| nomes.get(e).filter(|n| !n.is_empty())).take(3).map(|n| n.to_string()).collect()
    }

    fn popularidade(&self, loja: &Loja, num: Option<u32>) -> f64 {
        num.and_then(|n| loja.ficha(n)).and_then(|f| f.analises).map_or(0.0, |a| a.quantas)
    }

    /// O jogo mais popular de cada começo de nome: dele sai a arte provisória de quem não tem imagem.
    fn series(&self, loja: &Loja) -> &[(u64, u32)] {
        self.series.get_or_init(|| {
            let mut series: HashMap<u64, (u32, f64)> = HashMap::new();
            for (i, jogo) in self.jogos.iter().enumerate() {
                if !jogo.num.and_then(|n| loja.arte(n)).is_some_and(|f| f.com_arte) {
                    continue;
                }
                let chave = key(&self.titulo_com(loja, self.id(jogo)).unwrap_or_default());
                let palavras = palavras_da_serie(&chave);
                let pop = self.popularidade(loja, jogo.num);
                for n in 1..=palavras.len().min(4) {
                    let lugar = series.entry(espalhar(&palavras[..n])).or_insert((i as u32, pop));
                    if pop > lugar.1 {
                        *lugar = (i as u32, pop);
                    }
                }
            }
            let mut series: Vec<(u64, u32)> = series.into_iter().map(|(c, (i, _))| (c, i)).collect();
            series.sort_unstable();
            series
        })
    }

    fn arte_provisoria(&self, loja: &Loja, id: &str) -> Value {
        let chave = key(&self.titulo_com(loja, id).unwrap_or_default());
        let palavras = palavras_da_serie(&chave);
        let series = self.series(loja);
        let mut achado = None;
        for n in (1..=palavras.len().min(4)).rev() {
            if n == 1 && utf16_len(palavras[0]) < 6 {
                break;
            }
            let procurada = espalhar(&palavras[..n]);
            if let Ok(em) = series.binary_search_by(|(c, _)| c.cmp(&procurada)) {
                let jogo = &self.jogos[series[em].1 as usize];
                if self.id(jogo) != id {
                    achado = Some(jogo);
                    break;
                }
            }
        }
        let Some(jogo) = achado else { return Value::Null };
        let Some(entrada) = loja.entrada(self.id(jogo)).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return Value::Null };
        let primeiro = |nomes: &[&str]| nomes.iter().map(|n| &entrada[*n]).find(|v| v.as_str().is_some_and(|t| !t.is_empty())).cloned().unwrap_or(Value::Null);
        if primeiro(&["hero", "capsule", "cover"]).is_null() {
            return Value::Null;
        }
        json!({
            "image": primeiro(&["hero", "capsule", "cover"]),
            "cover": primeiro(&["library", "cover"]),
            "similarTitle": self.titulo_com(loja, self.id(jogo)),
            "similarId": self.id(jogo),
            "genres": self.generos(jogo.num.and_then(|n| loja.ficha(n))),
        })
    }

    pub fn item(&self, id: &str) -> Value {
        self.item_com(&self.loja.read().unwrap(), id)
    }

    fn item_com(&self, loja: &Loja, cru: &str) -> Value {
        let id = self.resolver(cru);
        let jogo = self.jogo(id);
        let da_steam = so_digitos(id);
        if jogo.is_none() && !(da_steam && self.indice.as_ref().is_some_and(|i| i.has(id.to_string()))) {
            return Value::Null;
        }
        let num = numero(id);
        let ficha = num.and_then(|n| loja.ficha(n));
        let imagem = |arquivo: &str| if da_steam { json!(format!("https://cdn.akamai.steamstatic.com/steam/apps/{id}/{arquivo}")) } else { Value::Null };
        // Análises e descrição, como estão guardadas.
        let meta = ficha.and_then(|_| loja.entrada(id)).and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|mut e| e["meta"].take()).unwrap_or(Value::Null);
        let notas = &meta["reviews"];
        json!({
            "shop": "steam", "objectId": id, "id": id,
            "title": self.titulo_com(loja, id),
            "genres": self.generos(ficha),
            "releaseYear": ficha.and_then(|f| ano_de(f.lancamento)),
            "downloadSources": jogo.map_or(Vec::new(), |j| j.nomes.iter().map(|n| self.textos[*n as usize].to_string()).collect()),
            "libraryImageUrl": imagem("header.jpg"), "iconUrl": null, "capsuleImageUrl": imagem("capsule_616x353.jpg"),
            "libraryHeroImageUrl": imagem("library_hero.jpg"), "coverImageUrl": imagem("library_600x900.jpg"), "logoImageUrl": imagem("logo.png"),
            "logoPosition": null, "description": meta["desc"], "uri": format!("hydralivre://game/steam/{id}"),
            "releaseDate": meta["release"],
            "reviews": if notas.is_object() { json!({ "percent": notas["percent"], "count": notas["count"], "score": notas["score"] }) } else { Value::Null },
            "fallbackArt": self.arte_provisoria(loja, id),
        })
    }

    /// Os downloads de um jogo, em JSON, do mais novo para o mais antigo.
    pub fn downloads(&self, id: &str) -> String {
        let linhas = self.jogo(self.resolver(id)).map_or(&[][..], |j| &self.linhas[j.linhas.faixa()]);
        let mut texto = String::from("[");
        for linha in linhas {
            let Some(pedaco) = self.arquivos[linha.fonte as usize].as_ref().and_then(|a| a.ler(linha.inicio, linha.tamanho)) else { continue };
            if texto.len() > 1 {
                texto.push(',');
            }
            texto.push_str(&pedaco);
        }
        texto.push(']');
        texto
    }

    pub fn quantos(&self, id: &str) -> usize {
        self.jogo(id).map_or(0, |j| j.linhas.faixa().len())
    }

    /// Chave do nome exibido de cada jogo. Refeita quando chegam fichas novas.
    fn titulos(&self, loja: &Loja, versao: u64) -> Arc<Titulos> {
        let mut guardados = self.titulos.lock().unwrap();
        if let Some((v, titulos)) = guardados.as_ref() {
            if *v == versao {
                return titulos.clone();
            }
        }
        let mut novos = Titulos { texto: String::with_capacity(self.jogos.len() * 24), fim: Vec::with_capacity(self.jogos.len()) };
        for jogo in &self.jogos {
            novos.texto.push_str(&key(&self.titulo_com(loja, self.id(jogo)).unwrap_or_default()));
            novos.fim.push(novos.texto.len() as u32);
        }
        novos.texto.shrink_to_fit();
        let novos = Arc::new(novos);
        *guardados = Some((versao, novos.clone()));
        novos
    }

    pub fn buscar(&self, q: &Busca, versao: u64) -> Value {
        let loja = self.loja.read().unwrap();
        let linux = self.linux.as_ref().map(|l| l.read().unwrap());
        let nota_linux = |j: &Jogo| linux.as_ref().map_or(0, |l| l.nota(self.id(j)));
        let nomes_de_etiqueta = self.etiquetas.read().unwrap();
        let titulos = self.titulos(&loja, versao);
        let agulha = key(&q.titulo);
        let palavras: Vec<&str> = agulha.split(' ').collect();
        let colada = compact(&agulha);
        let tamanho = utf16_len(&agulha);
        let escolhidas: Option<Vec<u16>> =
            q.fontes.as_ref().map(|f| self.textos.iter().enumerate().filter(|(_, t)| f.iter().any(|x| **x == ***t)).map(|(i, _)| i as u16).collect());

        let relevancia = |i: usize| -> f64 {
            if agulha.is_empty() {
                return 0.0;
            }
            let q = agulha.as_str();
            let titulo = titulos.de(i);
            let outras = || self.chaves[self.jogos[i].chaves.faixa()].iter().map(|c| self.trecho(*c)).filter(|c| *c != titulo);
            let todas = || std::iter::once(titulo).chain(outras());
            if todas().any(|k| k == q) {
                return 6.0;
            }
            if titulo.starts_with(q) {
                return 5.0;
            }
            if todas().any(|k| k.starts_with(q)) {
                return 4.0;
            }
            let siglas: Vec<String> = todas().flat_map(titulo::siglas).collect();
            if siglas.iter().any(|k| k.strip_prefix(q).is_some_and(|r| r.is_empty() || r.starts_with(' '))) {
                return 3.5;
            }
            let tem_todas = |k: &str| palavras.iter().all(|p| k.split(' ').any(|x| x.starts_with(p)));
            if tem_todas(titulo) {
                return 3.0;
            }
            if todas().any(tem_todas) {
                return 2.0;
            }
            if siglas.iter().any(|k| k.starts_with(q)) {
                return 1.5;
            }
            if tamanho >= 4 && todas().any(|k| k.contains(q) || (tamanho >= 6 && compact(k).contains(&colada))) {
                return 0.5;
            }
            -1.0
        };

        let mut achados: Vec<(u32, f64)> = Vec::new();
        for (i, jogo) in self.jogos.iter().enumerate() {
            if escolhidas.as_ref().is_some_and(|e| !jogo.fontes.iter().any(|f| e.contains(f))) {
                continue;
            }
            let ficha = jogo.num.and_then(|n| loja.ficha(n));
            let etiquetas = ficha.map_or(&[][..], |f| &f.etiquetas);
            if !q.etiquetas.iter().all(|t| etiquetas.iter().any(|(e, _)| e == t)) {
                continue;
            }
            if !q.generos.iter().all(|g| etiquetas.iter().any(|(e, _)| nomes_de_etiqueta.get(e).is_some_and(|n| n.to_lowercase() == *g) || (g.is_empty() && !nomes_de_etiqueta.contains_key(e)))) {
                continue;
            }
            if q.desde.is_some() || q.ate.is_some() {
                let Some(ano) = ficha.and_then(|f| ano_de(f.lancamento)).map(|a| a as f64) else { continue };
                if q.desde.is_some_and(|d| ano < d) || q.ate.is_some_and(|a| ano > a) {
                    continue;
                }
            }
            if q.linux > 0 && nota_linux(jogo) < q.linux {
                continue;
            }
            let pontos = relevancia(i);
            if !agulha.is_empty() && pontos < 0.0 {
                continue;
            }
            achados.push((i as u32, pontos));
        }

        // Uma vez por jogo, e não a cada comparação.
        let titulo_de = |i: u32| self.titulo_com(&loja, self.id(&self.jogos[i as usize])).unwrap_or_else(|| "null".into());
        let analises = |i: u32| self.jogos[i as usize].num.and_then(|n| loja.ficha(n)).and_then(|f| f.analises);
        let popular = |i: u32| analises(i).map_or(0.0, |a| a.quantas);
        let medida: Box<dyn Fn(u32) -> (f64, f64)> = match q.ordem.as_str() {
            "alphabetical" => Box::new(|_| (0.0, 0.0)),
            "releaseDate" => Box::new(|i| (self.jogos[i as usize].num.and_then(|n| loja.ficha(n)).map_or(0.0, |f| f.lancamento as f64), 0.0)),
            "hydraScore" | "reviewScore" => Box::new(|i| (analises(i).filter(|a| a.quantas != 0.0).map_or(0.0, |a| (a.positivas * a.quantas + 3000.0) / (a.quantas + 50.0)), 0.0)),
            "linuxSupport" => Box::new(|i| (nota_linux(&self.jogos[i as usize]) as f64, popular(i))),
            _ => Box::new(|i| (popular(i), 0.0)),
        };
        let alfabetica = q.ordem == "alphabetical";
        let por_pontos = !agulha.is_empty() && matches!(q.ordem.as_str(), "" | "popularity");
        let colador = colador();
        struct Item {
            i: u32,
            pontos: f64,
            medida: (f64, f64),
            quantos: usize,
            titulo: String,
        }
        let mut itens: Vec<Item> = achados.iter().map(|(i, pontos)| Item { i: *i, pontos: *pontos, medida: medida(*i), quantos: self.jogos[*i as usize].linhas.faixa().len(), titulo: titulo_de(*i) }).collect();
        let total = itens.len();
        let comparar = |a: &Item, b: &Item| {
            let mut c = if por_pontos { b.pontos.total_cmp(&a.pontos) } else { std::cmp::Ordering::Equal };
            c = c.then_with(|| {
                let (x, y) = if q.crescente { (a, b) } else { (b, a) };
                if alfabetica { colador.compare(&x.titulo, &y.titulo) } else { x.medida.0.total_cmp(&y.medida.0).then_with(|| x.medida.1.total_cmp(&y.medida.1)) }
            });
            c.then_with(|| b.quantos.cmp(&a.quantos)).then_with(|| colador.compare(&a.titulo, &b.titulo)).then_with(|| a.i.cmp(&b.i))
        };
        let fim = q.pular.saturating_add(q.quantos).min(total);
        // Só a parte que vai aparecer precisa ficar em ordem.
        if fim > 0 && fim < total {
            itens.select_nth_unstable_by(fim - 1, comparar);
            itens.truncate(fim);
        }
        itens.sort_unstable_by(comparar);
        let pagina: Vec<Value> = itens.get(q.pular.min(total)..fim).unwrap_or(&[]).iter().map(|x| self.item_com(&loja, self.id(&self.jogos[x.i as usize]))).collect();
        json!({ "edges": pagina, "count": total })
    }

    /// Etiquetas presentes no catálogo, com quantos jogos têm cada uma.
    pub fn contar_etiquetas(&self) -> Vec<(u32, u32)> {
        let loja = self.loja.read().unwrap();
        let mut ordem: Vec<(u32, u32)> = Vec::new();
        let mut em: HashMap<u32, usize> = HashMap::new();
        for jogo in &self.jogos {
            for (e, _) in jogo.num.and_then(|n| loja.ficha(n)).map_or(&[][..], |f| &f.etiquetas) {
                let i = *em.entry(*e).or_insert_with(|| {
                    ordem.push((*e, 0));
                    ordem.len() - 1
                });
                ordem[i].1 += 1;
            }
        }
        ordem
    }

    /// Jogos ainda sem appid, os mais recentes primeiro.
    pub fn sem_loja(&self) -> Vec<String> {
        let loja = self.loja.read().unwrap();
        let mut lista: Vec<&Jogo> = self.jogos.iter().filter(|j| !so_digitos(self.id(j))).collect();
        lista.sort_by(|a, b| b.novo.total_cmp(&a.novo));
        lista.into_iter().map(|j| self.titulo_com(&loja, self.id(j)).unwrap_or_default()).collect()
    }

    /// [jogos, da Steam, locais, downloads, em mais de uma fonte]
    pub fn numeros(&self) -> [u32; 5] {
        let locais = self.jogos.iter().filter(|j| !so_digitos(self.id(j))).count();
        [
            self.jogos.len(),
            self.jogos.len() - locais,
            locais,
            self.linhas.len(),
            self.jogos.iter().filter(|j| j.fontes.len() > 1).count(),
        ]
        .map(|n| n as u32)
    }
}

fn palavras_da_serie(chave: &str) -> Vec<&str> {
    chave.split(' ').filter(|p| !p.is_empty() && *p != "the").collect()
}

/// localeCompare() do JavaScript.
pub fn colador() -> &'static CollatorBorrowed<'static> {
    static COLADOR: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    COLADOR.get_or_init(|| Collator::try_new(icu_locale_core::locale!("en").into(), CollatorOptions::default()).expect("regras de ordem"))
}

pub struct Busca {
    pub titulo: String,
    pub fontes: Option<Vec<String>>,
    pub etiquetas: Vec<u32>,
    pub generos: Vec<String>,
    pub desde: Option<f64>,
    pub ate: Option<f64>,
    pub linux: u8,
    pub ordem: String,
    pub crescente: bool,
    pub pular: usize,
    pub quantos: usize,
}
