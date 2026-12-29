//! O catálogo: os jogos das fontes da pessoa, juntos com as fichas da loja. É montado quando alguém precisa e refeito quando
//! uma fonte muda.

use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use medusa_motor::catalogo::{ler_fontes, Busca, Catalogo};
use medusa_motor::linux::nota;
use medusa_motor::loja::so_digitos;
use medusa_motor::titles::NameIndex;
use serde_json::{json, Map, Value};

use super::fichas::{self, Fichas};
use super::{fora, linux, mudou, usou, Tarefa};
use crate::motor::{motor, registrar};
use crate::nucleo::conquistas::esquema::idioma;
use crate::nucleo::{banco, rede, util};

/// Títulos que ganham o seu jogo chegam aos poucos: por eles, só se refaz de tempos em tempos.
const PELOS_APELIDOS: Duration = Duration::from_secs(3 * 60);

pub struct Pronto {
    catalogo: Catalogo,
    pub fichas: Arc<Fichas>,
    fontes: String,
    apelidos: u64,
    feito: Instant,
}
impl Deref for Pronto {
    type Target = Catalogo;
    fn deref(&self) -> &Catalogo {
        &self.catalogo
    }
}
impl Pronto {
    pub fn ids(&self) -> Vec<String> {
        self.jogos.iter().map(|j| self.id(j).to_string()).collect()
    }
}

static ATUAL: Mutex<Option<Arc<Pronto>>> = Mutex::new(None);

pub fn soltar() {
    *ATUAL.lock().unwrap() = None;
}

pub fn arquivo_da_fonte(id: &str) -> std::path::PathBuf {
    super::pasta().join("sources").join(format!("{id}.json"))
}

/// As fontes ligadas, com a data de cada arquivo: muda quando uma é regravada, até por outra parte da Medusa.
fn fontes() -> (Vec<String>, String) {
    let mut ids: Vec<String> = banco::todos("downloadSources")
        .into_iter()
        .filter_map(|(_, f)| f["id"].as_str().map(String::from))
        .filter(|id| id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .collect();
    ids.sort();
    let marca = ids
        .iter()
        .map(|id| {
            let m = std::fs::metadata(arquivo_da_fonte(id)).ok();
            let quando = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_micros());
            format!("{id}:{}:{quando}", m.map_or(0, |m| m.len()))
        })
        .collect::<Vec<_>>()
        .join("|");
    (ids, marca)
}

fn indice() -> Option<Arc<NameIndex>> {
    static INDICE: Mutex<Option<Arc<NameIndex>>> = Mutex::new(None);
    let mut indice = INDICE.lock().unwrap();
    if indice.is_none() {
        let libre = motor().pastas.recursos.join("libre");
        let listas = ["steam-names.json", "titles.json"].map(|n| libre.join(n).to_string_lossy().into_owned());
        // Já vem pronto e é lido direto do arquivo: quase não ocupa memória.
        let pronto = NameIndex::pronto(&listas).unwrap_or_else(|| NameIndex::build(&listas));
        pronto.avisos().iter().for_each(|a| registrar(&format!("lista de nomes da loja: {a}")));
        *indice = Some(Arc::new(pronto));
    }
    indice.clone()
}

/// O catálogo de agora. `fresco`: já com os últimos títulos achados na loja.
pub fn pegar(fresco: bool) -> Arc<Pronto> {
    usou();
    let fichas = fichas::abrir();
    let mut atual = ATUAL.lock().unwrap();
    let (ids, marca) = fontes();
    let apelidos = fichas.apelidos.load(Ordering::SeqCst);
    if let Some(c) = atual.as_ref().filter(|c| c.fontes == marca && Arc::ptr_eq(&c.fichas, &fichas)) {
        if c.apelidos == apelidos || (!fresco && c.feito.elapsed() < PELOS_APELIDOS) {
            return c.clone();
        }
    }
    let inicio = Instant::now();
    // O antigo sai antes: os dois juntos ocupariam o dobro.
    *atual = None;
    let caminhos: Vec<String> = ids.iter().map(|id| arquivo_da_fonte(id).to_string_lossy().into_owned()).collect();
    let indice = indice();
    let montagem = ler_fontes(&caminhos, indice.as_deref(), &fichas.loja);
    let datas = montagem.datas_estranhas.iter().map(|d| (d.clone(), data_solta(d).unwrap_or(0) as f64)).collect();
    let catalogo = Catalogo::terminar(montagem, &datas, indice, fichas.loja.clone(), Some(linux::abrir()), nomes_das_etiquetas().into_iter().map(|(n, t)| (n, t.into())).collect());
    let pronto = Arc::new(Pronto { catalogo, fichas, fontes: marca, apelidos, feito: Instant::now() });
    *atual = Some(pronto.clone());
    drop(atual);
    crate::sistema::soltar_memoria();
    let [jogos, ..] = pronto.numeros();
    if jogos > 0 {
        registrar(&format!("catálogo montado: {jogos} jogos em {} ms", inicio.elapsed().as_millis()));
    }
    pronto
}

/// Os nomes das etiquetas da loja, em português. Um arquivo que vale 30 dias.
pub fn nomes_das_etiquetas() -> HashMap<u32, String> {
    let arquivo = super::pasta().join(format!("steam-tags-{}.json", idioma()));
    let ler = |v: &Value| -> HashMap<u32, String> {
        v["tags"].as_array().into_iter().flatten().filter_map(|t| Some((t[0].as_u64()? as u32, t[1].as_str().filter(|n| !n.is_empty())?.to_string()))).collect()
    };
    let guardado: Value = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let certo = guardado["language"] == idioma();
    if certo && util::agora_ms() - guardado["t"].as_i64().unwrap_or(0) < 30 * 24 * 3600 * 1000 {
        return ler(&guardado);
    }
    if rede::conectado() {
        if let Ok(r) = rede::json(&format!("https://api.steampowered.com/IStoreService/GetTagList/v1/?language={}", idioma()), 15) {
            let tags: Vec<Value> = r["response"]["tags"].as_array().into_iter().flatten().map(|t| json!([t["tagid"], t["name"]])).collect();
            if !tags.is_empty() {
                let novo = json!({ "language": idioma(), "t": util::agora_ms(), "tags": tags });
                let _ = util::gravar_arquivo(&arquivo, novo.to_string().as_bytes());
                return ler(&novo);
            }
        }
    }
    // Nomes velhos são melhores que nenhum.
    if certo { ler(&guardado) } else { HashMap::new() }
}

// ---- o que as telas pedem ----

fn texto(v: &Value) -> String {
    v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from)
}

fn procurar(p: &Value) -> Value {
    let c = pegar(false);
    let titulo = if p["title"].is_null() { &p["query"] } else { &p["title"] };
    let lista = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let numero = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| *n != 0.0);
    let busca = Busca {
        titulo: texto(titulo),
        fontes: Some(lista(&p["downloadSourceFingerprints"]).iter().map(texto).collect::<Vec<_>>()).filter(|l| !l.is_empty()),
        etiquetas: lista(&p["tags"]).iter().filter_map(numero).map(|n| n as u32).collect(),
        generos: lista(&p["genres"]).iter().map(|g| texto(g).to_lowercase()).collect(),
        desde: numero(&p["releaseYear"]["gte"]),
        ate: numero(&p["releaseYear"]["lte"]),
        linux: p["linuxSupport"].as_str().map_or(0, nota),
        ordem: texto(&p["sortBy"]),
        crescente: p["sortOrder"] == "asc",
        pular: numero(&p["skip"]).unwrap_or(0.0).max(0.0) as usize,
        quantos: numero(&p["take"]).or(numero(&p["limit"])).unwrap_or(24.0).clamp(1.0, 150.0) as usize,
    };
    c.buscar(&busca, c.fichas.versao())
}

fn tirar_lista(v: &mut Value) -> Vec<Value> {
    match v.take() {
        Value::Array(l) => l,
        _ => Vec::new(),
    }
}

/// Imagens da loja e, para o que ela não conhece, as de fora.
pub fn com_imagens(itens: Vec<Value>, pagina_de_um_jogo: bool) -> Vec<Value> {
    fora::aplicar(fichas::com_imagens(itens, pagina_de_um_jogo), pagina_de_um_jogo)
}

pub fn pesquisa(p: &Value) -> Value {
    linux::conferir_catalogo();
    let mut r = procurar(p);
    let itens = com_imagens(tirar_lista(&mut r["edges"]), false);
    r["edges"] = Value::Array(linux::com_selo(itens));
    r["linuxIndex"] = linux::andamento();
    r
}

pub fn sugestoes_da_busca(p: &Value) -> Value {
    Value::Array(com_imagens(tirar_lista(&mut procurar(p)["edges"]), false))
}

/// Etiqueta → número, das mais comuns às menos comuns.
pub fn etiquetas() -> Value {
    let c = pegar(false);
    let nomes = c.etiquetas.read().unwrap();
    let mut contagem = c.contar_etiquetas();
    contagem.retain(|(_, n)| *n >= 3);
    contagem.sort_by(|a, b| b.1.cmp(&a.1));
    let mut saida = Map::new();
    for (etiqueta, _) in contagem.into_iter().take(250) {
        if let Some(nome) = nomes.get(&etiqueta) {
            saida.entry(nome.to_string()).or_insert(json!(etiqueta));
        }
    }
    Value::Object(saida)
}

/// Os downloads de um jogo, dos mais novos aos mais antigos.
pub fn downloads(id: &str, so_destas: &Value) -> Result<Value, String> {
    let mut lista: Vec<Value> = serde_json::from_str(&pegar(false).downloads(id)).map_err(|e| e.to_string())?;
    if let Some(fontes) = so_destas.as_array() {
        lista.retain(|d| fontes.contains(&d["downloadSourceId"]));
    }
    Ok(Value::Array(lista))
}

/// A ficha do catálogo com as imagens certas, para a página e a biblioteca.
pub fn capas_do_jogo(id: &str) -> Value {
    let item = pegar(false).item(id);
    if item.is_null() { item } else { com_imagens(vec![item], true).pop().unwrap_or(Value::Null) }
}

// ---- em segundo plano ----

/// As fichas de todos os jogos das fontes e da biblioteca. No fim, as telas se atualizam.
pub fn baixar_fichas() {
    static ANDANDO: AtomicBool = AtomicBool::new(false);
    if !rede::conectado() || ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let _tarefa = Tarefa::nova();
        let c = pegar(false);
        let antes = (c.fichas.lotes.load(Ordering::SeqCst), c.fichas.apelidos.load(Ordering::SeqCst));
        let mut vistos = HashSet::new();
        let ids: Vec<String> = na_biblioteca().into_iter().map(|(id, _)| id).chain(c.ids()).filter(|id| so_digitos(id) && vistos.insert(id.clone())).collect();
        c.fichas.pedir(&ids);
        let fichas = c.fichas.clone();
        drop(c);
        fichas.esperar_a_fila();
        if (fichas.lotes.load(Ordering::SeqCst), fichas.apelidos.load(Ordering::SeqCst)) != antes {
            mudou();
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

/// Os jogos da biblioteca que têm número na Steam, com o registro de cada um.
pub fn na_biblioteca() -> Vec<(String, Value)> {
    banco::todos(banco::JOGOS)
        .into_iter()
        .filter(|(_, j)| j["isDeleted"] != true)
        .filter_map(|(_, j)| {
            let id = if j["shop"] == "steam" { &j["objectId"] } else { &j["libreSteamAppId"] };
            Some((id.as_str().filter(|i| !i.is_empty())?.to_string(), j))
        })
        .collect()
}

/// Títulos que não bateram com nenhum jogo: procura um por vez na loja, sem pressa.
pub fn casar_titulos() {
    static ANDANDO: AtomicBool = AtomicBool::new(false);
    if ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let _tarefa = Tarefa::nova();
        // Por jogo novo na loja de verdade: com centenas de títulos isto leva muitos minutos, e o catálogo sai da memória.
        let titulos: Vec<String> = pegar(false).sem_loja().into_iter().filter(|t| !fichas::ja_procurado(t)).collect();
        soltar();
        let (mut achados, mut falhas) = (0, 0);
        for titulo in &titulos {
            if motor().saindo.load(Ordering::SeqCst) || !rede::conectado() || falhas >= 5 {
                break;
            }
            match fichas::pelo_nome(titulo, false) {
                Some(ids) => {
                    falhas = 0;
                    achados += !ids.is_empty() as usize;
                    if !ids.is_empty() && achados % 50 == 0 {
                        baixar_fichas();
                    }
                }
                None => falhas += 1,
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
        if !titulos.is_empty() {
            registrar(&format!("títulos das fontes procurados na loja: {}, achados {achados}", titulos.len()));
        }
        if achados > 0 {
            pegar(true);
            mudou();
            baixar_fichas();
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

// ---- datas escritas de qualquer jeito ----

/// As datas que as fontes escrevem fora do padrão ("Jan 5, 2025 10:30 PM", "2024-12-20 05:00:00"), como o Date.parse().
/// Sem fuso, vale o deste PC. Em milésimos.
pub fn data_solta(texto: &str) -> Option<i64> {
    const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let texto = texto.to_ascii_lowercase();
    let b = texto.as_bytes();
    let (mut numeros, mut mes, mut hora, mut fuso, mut tarde) = (Vec::<(i64, usize)>::new(), None, None, None::<i64>, None);
    let mut i = 0;
    let digitos = |de: usize| b[de..].iter().take_while(|c| c.is_ascii_digit()).count();
    let valor = |de: usize, n: usize| texto[de..de + n].parse::<i64>().ok();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            let n = digitos(i);
            let v = valor(i, n)?;
            if hora.is_none() && b.get(i + n) == Some(&b':') && digitos(i + n + 1) > 0 {
                let nm = digitos(i + n + 1);
                let (m, mut j) = (valor(i + n + 1, nm)?, i + n + 1 + nm);
                let mut s = 0;
                if b.get(j) == Some(&b':') && digitos(j + 1) > 0 {
                    let ns = digitos(j + 1);
                    (s, j) = (valor(j + 1, ns)?, j + 1 + ns);
                    if b.get(j) == Some(&b'.') {
                        j += 1 + digitos(j + 1);
                    }
                }
                hora = Some((v, m, s));
                i = j;
                continue;
            }
            numeros.push((v, n));
            i += n;
        } else if c.is_ascii_alphabetic() {
            let n = b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            let palavra = &texto[i..i + n];
            match palavra {
                "am" => tarde = Some(false),
                "pm" => tarde = Some(true),
                "z" | "utc" | "gmt" | "ut" => fuso = Some(fuso.unwrap_or(0)),
                _ if mes.is_none() && n >= 3 => mes = MESES.iter().position(|m| palavra.starts_with(m)).map(|m| m as i64 + 1),
                _ => {}
            }
            i += n;
        } else if matches!(c, b'+' | b'-') && hora.is_some() && digitos(i + 1) >= 2 {
            let n = digitos(i + 1);
            let v = valor(i + 1, n)?;
            let (h, m, fim) = if b.get(i + 1 + n) == Some(&b':') && digitos(i + 2 + n) == 2 { (v, valor(i + 2 + n, 2)?, i + 4 + n) } else if n >= 3 { (v / 100, v % 100, i + 1 + n) } else { (v, 0, i + 1 + n) };
            fuso = Some((h * 60 + m) * if c == b'-' { -1 } else { 1 });
            i = fim;
        } else if c == b'(' {
            i += b[i..].iter().position(|c| *c == b')').unwrap_or(b.len() - i) + 1;
        } else {
            i += 1;
        }
    }
    let n = |i: usize| numeros.get(i).copied();
    let (ano, mes, dia) = match (mes, n(0), n(1), n(2)) {
        (Some(m), Some(a), Some(b), _) if a.1 >= 3 || a.0 > 31 => (a, m, b.0),
        (Some(m), Some(a), Some(b), _) => (b, m, a.0),
        (None, Some(a), Some(b), Some(c)) if a.1 >= 3 || a.0 > 31 => (a, b.0, c.0),
        (None, Some(a), Some(b), Some(c)) => (c, a.0, b.0),
        _ => return None,
    };
    let ano = match ano {
        (a, n) if n <= 2 && a < 50 => a + 2000,
        (a, n) if n <= 2 => a + 1900,
        (a, _) => a,
    };
    let (mut h, m, s) = hora.unwrap_or((0, 0, 0));
    match tarde {
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    if !(1..=12).contains(&mes) || !(1..=31).contains(&dia) || h > 24 || m > 59 || s > 59 {
        return None;
    }
    let mut partes: libc::tm = unsafe { std::mem::zeroed() };
    (partes.tm_year, partes.tm_mon, partes.tm_mday) = (ano as i32 - 1900, mes as i32 - 1, dia as i32);
    (partes.tm_hour, partes.tm_min, partes.tm_sec, partes.tm_isdst) = (h as i32, m as i32, s as i32, -1);
    let segundos = unsafe { if fuso.is_some() { libc::timegm(&mut partes) } else { libc::mktime(&mut partes) } };
    Some((segundos - fuso.unwrap_or(0) * 60) * 1000)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas_soltas() {
        let iso = |t: &str| data_solta(t).map(util::iso);
        assert_eq!(iso("Sun, 05 Jan 2025 10:30:15 GMT").unwrap(), "2025-01-05T10:30:15.000Z");
        assert_eq!(iso("2024-12-20 05:00:00 +03:00").unwrap(), "2024-12-20T02:00:00.000Z");
        assert_eq!(iso("January 5, 2025 10:30 PM UTC").unwrap(), "2025-01-05T22:30:00.000Z");
        assert_eq!(iso("3/14/24 12:05 AM Z").unwrap(), "2024-03-14T00:05:00.000Z");
        assert_eq!(iso("2023/2/9 GMT-0300").map(|d| d[..10].to_string()).unwrap(), "2023-02-09");
        assert_eq!(data_solta("há 2 dias"), None);
        assert_eq!(data_solta("5 Jan 2025"), data_solta("2025-01-05 00:00"));
    }
}
