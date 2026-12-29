//! Capas do que a loja da Steam não conhece como jogo: pacotes e coleções dela (o número é de pacote, não de jogo) e jogos que
//! não estão lá, com a capa da página da Wikipédia. Só vale quando o nome bate. Um pedido por vez à Wikipédia.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{mpsc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use medusa_motor::loja::so_digitos;
use medusa_motor::titulo::norma;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::fichas::{self, contexto, id_de};
use super::{mudou, usou};
use crate::motor::registrar;
use crate::nucleo::{rede, util};

const DIA: i64 = 24 * 3600 * 1000;
const FORMATO: i64 = 1;
const QUEM: (&str, &str) = ("Api-User-Agent", "Medusa/4.0 (launcher open source; capas de jogos)");
const ITENS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=";
const PACOTE: &str = "https://store.steampowered.com/api/packagedetails?packageids=";
const IMAGENS: &str = "https://shared.fastly.steamstatic.com/store_item_assets/";

// ---- comparar nomes ----

const ROMANOS: [&str; 21] = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx"];
const VAZIAS: [&str; 15] = ["the", "a", "an", "of", "and", "e", "o", "os", "as", "da", "do", "das", "dos", "de", ""];

fn palavras(titulo: &str) -> Vec<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\((?:[0-9]{4}\s+)?(?:video ?game|videojogo|jogo eletr[oô]nico|jogo|game)\)").unwrap());
    norma(&R.replace_all(titulo, " ").replace('&', " and "), false)
        .split(' ')
        .map(|p| match p.parse::<usize>() {
            Ok(n) if n > 0 && n < ROMANOS.len() && p.bytes().all(|b| b.is_ascii_digit()) => ROMANOS[n].to_string(),
            _ => p.to_string(),
        })
        .filter(|p| !VAZIAS.contains(&p.as_str()))
        .collect()
}

/// De 0 a 1: quanto dois nomes são o mesmo jogo. Com números diferentes, nada.
fn semelhanca(a: &str, b: &str) -> f64 {
    let (a, b) = (palavras(a), palavras(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.concat() == b.concat() {
        return 0.98;
    }
    let numeros = |l: &[String]| {
        let mut n: Vec<String> = l.iter().filter(|p| p.bytes().all(|b| b.is_ascii_digit()) || ROMANOS[1..].contains(&p.as_str())).cloned().collect();
        n.sort();
        n
    };
    if numeros(&a) != numeros(&b) {
        return 0.0;
    }
    let (a, b): (HashSet<&String>, HashSet<&String>) = (a.iter().collect(), b.iter().collect());
    2.0 * a.intersection(&b).count() as f64 / (a.len() + b.len()) as f64
}

// ---- o que já foi achado ----

struct Guardadas {
    tudo: Map<String, Value>,
    suja: Option<Instant>,
}
static GUARDADAS: Mutex<Option<Guardadas>> = Mutex::new(None);

fn arquivo() -> std::path::PathBuf {
    super::pasta().join("cover-resolver.json")
}

fn com<T>(f: impl FnOnce(&mut Guardadas) -> T) -> T {
    let mut g = GUARDADAS.lock().unwrap();
    f(g.get_or_insert_with(|| Guardadas { tudo: std::fs::read(arquivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(), suja: None }))
}

pub fn gravar_se_preciso(agora: bool) {
    let mut g = GUARDADAS.lock().unwrap();
    if let Some(g) = g.as_mut().filter(|g| g.suja.is_some_and(|s| agora || s.elapsed() > Duration::from_secs(10))) {
        g.suja = None;
        let _ = util::gravar_arquivo(&arquivo(), &serde_json::to_vec(&g.tudo).unwrap_or_default());
    }
}

pub fn soltar() {
    let mut g = GUARDADAS.lock().unwrap();
    if g.as_ref().is_some_and(|g| g.suja.is_none()) {
        *g = None;
    }
    DETALHES.lock().unwrap().clear();
}

fn chave(id: &str, titulo: &str) -> String {
    if so_digitos(id) { format!("id:{id}") } else { format!("t:{}", palavras(titulo).join(" ")) }
}

fn vale(e: &Value) -> bool {
    let prazo = if e["miss"] == true { 3 * DIA } else { 30 * DIA };
    e["f"] == FORMATO && util::agora_ms() - e["t"].as_i64().unwrap_or(0) < prazo
}

/// O que está guardado: nada se não foi procurado; `Null` dentro se procurou e não achou.
fn guardada(id: &str, titulo: &str) -> Option<Option<Value>> {
    let e = com(|g| g.tudo.get(&chave(id, titulo)).cloned())?;
    vale(&e).then(|| (e["miss"] != true).then_some(e))
}

// ---- procurar ----

fn da_steam(tipo: &str, id: &str) -> Option<Value> {
    let pedido = json!({ "ids": [{ tipo: id.parse::<u64>().ok()? }], "context": contexto(), "data_request": { "include_assets": true, "include_basic_info": true, "include_release": true } });
    let resposta = rede::json_de(&format!("{ITENS}{}", rede::no_endereco(&pedido.to_string())), 15, QUEM).ok()?;
    let i = &resposta["response"]["store_items"][0];
    let nome = i["name"].as_str().filter(|n| !n.is_empty() && i["success"] == 1)?;
    let url = |campo: &str| {
        let arquivo = i["assets"][campo].as_str().filter(|a| !a.is_empty())?;
        Some(json!(format!("{IMAGENS}{}", i["assets"]["asset_url_format"].as_str()?.replacen("${FILENAME}", arquivo, 1))))
    };
    let capa = url("header").or_else(|| url("package_header"));
    let capsula = url("main_capsule").or_else(|| capa.clone())?;
    let nomes = |campo: &str| -> Value { i["basic_info"][campo].as_array().into_iter().flatten().map(|d| d["name"].clone()).filter(|n| n.as_str().is_some_and(|n| !n.is_empty())).collect() };
    let texto = |v: &Value| json!(v.as_str().map_or_else(|| v.to_string(), String::from));
    Some(json!({
        "kind": if tipo == "packageid" { "package" } else { "bundle" }, "id": id, "name": nome,
        "appids": i["included_appids"].as_array().into_iter().flatten().map(texto).collect::<Vec<_>>(),
        "release": i["release"]["steam_release_date"], "developers": nomes("developers"), "publishers": nomes("publishers"), "header": capa, "capsule": capsula,
    }))
}

fn wikipedia(lingua: &str, campos: &[(&str, &str)]) -> Result<Value, String> {
    // Um por vez, com uma pausa curta entre eles.
    static VEZ: Mutex<Option<Instant>> = Mutex::new(None);
    let mut vez = VEZ.lock().unwrap();
    if let Some(falta) = vez.and_then(|v| Duration::from_millis(250).checked_sub(v.elapsed())) {
        std::thread::sleep(falta);
    }
    let pergunta: Vec<String> = [("action", "query"), ("format", "json"), ("formatversion", "2"), ("redirects", "1")].iter().chain(campos).map(|(c, v)| format!("{c}={}", rede::no_endereco(v))).collect();
    let r = rede::json_de(&format!("https://{lingua}.wikipedia.org/w/api.php?{}", pergunta.join("&")), 15, QUEM);
    *vez = Some(Instant::now());
    r
}

fn pagina(titulo: &str, lingua: &str) -> Result<Option<Value>, String> {
    static JOGO: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)video ?game|videojogo|jogo eletr[oô]nico|jogo de |visual novel|compila|remaster|expansion pack|pacote de expans").unwrap());
    static OUTRA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)series|s[eé]rie|franchise|franquia|character|personagem|\bfilm|filme|trailer|soundtrack|trilha sonora|\balbum|[aá]lbum|television|televis|engine|motor de jogo|company|empresa|developer|desenvolvedora").unwrap()
    });
    static SVG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.svg(?:[?#]|$)").unwrap());
    let campos = [
        ("generator", "search"), ("gsrsearch", titulo), ("gsrlimit", "6"), ("gsrnamespace", "0"),
        ("prop", "pageimages|description"), ("piprop", "thumbnail|original"), ("pithumbsize", "640"), ("pilicense", "any"),
    ];
    let resposta = wikipedia(lingua, &campos)?;
    let mut melhor: Option<(f64, i64, Value)> = None;
    for p in resposta["query"]["pages"].as_array().into_iter().flatten() {
        let descricao = p["description"].as_str().unwrap_or("");
        if !JOGO.is_match(descricao) || OUTRA.is_match(descricao) {
            continue;
        }
        let imagem = if p["thumbnail"].is_object() { &p["thumbnail"] } else { &p["original"] };
        let (Some(fonte), Some(nome)) = (imagem["source"].as_str(), p["title"].as_str()) else { continue };
        let nota = semelhanca(nome, titulo);
        let ordem = p["index"].as_i64().unwrap_or(99);
        if SVG.is_match(p["original"]["source"].as_str().unwrap_or("")) || nota < 0.86 {
            continue;
        }
        if melhor.as_ref().is_none_or(|(n, o, _)| nota > *n || (nota == *n && ordem < *o)) {
            let lado = |c: &str| imagem[c].as_f64().unwrap_or(0.0);
            melhor = Some((nota, ordem, json!({ "title": nome, "lang": lingua, "image": fonte, "em_pe": lado("height") >= lado("width") * 1.05 })));
        }
    }
    Ok(melhor.map(|m| m.2))
}

fn identificar(id: &str, titulo: &str) -> Result<Value, String> {
    let agora = util::agora_ms();
    // O número vem de uma lista de terceiros: só vale se o nome da loja for o do jogo.
    let steam = if so_digitos(id) {
        ["packageid", "bundleid"].iter().find_map(|t| da_steam(t, id).filter(|s| titulo.is_empty() || semelhanca(s["name"].as_str().unwrap_or(""), titulo) >= 0.5))
    } else {
        None
    };
    let nome = steam.as_ref().and_then(|s| s["name"].as_str()).unwrap_or(titulo).to_string();
    let mut wiki = None;
    if !nome.is_empty() {
        for lingua in ["en", "pt"] {
            wiki = pagina(&nome, lingua)?;
            if wiki.is_some() {
                break;
            }
        }
    }
    let da_wiki = wiki.as_ref().map_or(Value::Null, |w| json!({ "title": w["title"], "lang": w["lang"] }));
    let Some(s) = steam else {
        let Some(w) = wiki else { return Ok(json!({ "f": FORMATO, "t": agora, "miss": true })) };
        let i = &w["image"];
        return Ok(json!({
            "f": FORMATO, "t": agora, "source": "wikipedia", "name": w["title"], "wiki": da_wiki,
            "art": { "cover": i, "capsule": i, "library": i, "hero": i, "poster": w["em_pe"] },
        }));
    };
    // O fundo é o de um dos jogos incluídos; sem ele, a cápsula.
    let ids: Vec<String> = s["appids"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect();
    let artes = if ids.is_empty() { HashMap::new() } else { fichas::abrir().resolver(&ids[..ids.len().min(4)], true) };
    let fundo = ids.iter().filter_map(|i| artes.get(i)).find(|a| a["hero"].is_string() && a["hero"] != a["cover"]).map_or(&s["capsule"], |a| &a["hero"]);
    let em_pe = wiki.as_ref().filter(|w| w["em_pe"] == true).map_or(&s["capsule"], |w| &w["image"]);
    Ok(json!({
        "f": FORMATO, "t": agora, "source": format!("steam-{}", s["kind"].as_str().unwrap_or("")), "name": s["name"],
        "steam": { "kind": s["kind"], "id": s["id"], "appids": s["appids"], "release": s["release"], "developers": s["developers"], "publishers": s["publishers"] },
        "wiki": da_wiki,
        "art": { "cover": s["header"], "capsule": s["capsule"], "library": em_pe, "hero": fundo, "poster": false },
    }))
}

/// Identifica o jogo e acha a capa. Falha de rede não conta como "não achou".
pub fn achar(id: &str, titulo: &str) -> Option<Value> {
    static BUSCANDO: LazyLock<(Mutex<HashSet<String>>, Condvar)> = LazyLock::new(Default::default);
    /// A Wikipédia não respondeu: insistir a cada tela aberta só atrapalharia.
    static FALHAS: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
    usou();
    let chave = chave(id, titulo);
    {
        let mut buscando = BUSCANDO.0.lock().unwrap();
        while buscando.contains(&chave) {
            buscando = BUSCANDO.1.wait(buscando).unwrap();
        }
        if let Some(e) = guardada(id, titulo) {
            return e;
        }
        if !rede::conectado() || FALHAS.lock().unwrap().get(&chave).is_some_and(|q| q.elapsed() < Duration::from_secs(15 * 60)) {
            return None;
        }
        buscando.insert(chave.clone());
    }
    let achado = identificar(id, titulo);
    let r = match achado {
        Ok(e) => {
            com(|g| {
                g.tudo.insert(chave.clone(), e.clone());
                g.suja.get_or_insert_with(Instant::now);
            });
            (e["miss"] != true).then_some(e)
        }
        Err(e) => {
            registrar(&format!("capa de {titulo} fica para depois: {e}"));
            FALHAS.lock().unwrap().insert(chave.clone(), Instant::now());
            None
        }
    };
    BUSCANDO.0.lock().unwrap().remove(&chave);
    BUSCANDO.1.notify_all();
    r
}

/// Procura em segundo plano e avisa as telas quando acha.
fn procurar_depois(lista: Vec<(String, String)>) {
    #[derive(Default)]
    struct Fila {
        itens: VecDeque<(String, String)>,
        chaves: HashSet<String>,
        andando: bool,
    }
    static FILA: LazyLock<Mutex<Fila>> = LazyLock::new(Default::default);
    let mut fila = FILA.lock().unwrap();
    for (id, titulo) in lista {
        let chave = chave(&id, &titulo);
        if guardada(&id, &titulo).is_none() && fila.chaves.insert(chave) {
            fila.itens.push_back((id, titulo));
        }
    }
    if fila.itens.is_empty() || std::mem::replace(&mut fila.andando, true) {
        return;
    }
    std::thread::spawn(|| {
        let _tarefa = super::Tarefa::nova();
        let mut achadas = 0;
        loop {
            let Some((id, titulo)) = ({
                let mut fila = FILA.lock().unwrap();
                let proximo = fila.itens.pop_front();
                fila.andando = proximo.is_some();
                proximo
            }) else {
                break;
            };
            let achou = achar(&id, &titulo).is_some();
            FILA.lock().unwrap().chaves.remove(&chave(&id, &titulo));
            if achou {
                achadas += 1;
                if achadas % 4 == 1 {
                    mudou();
                }
            }
        }
        if achadas > 0 {
            mudou();
        }
    });
}

/// A loja disse que não é um jogo, ou ele não tem número nem imagem.
fn precisa(item: &Value) -> bool {
    let id = id_de(item);
    if so_digitos(&id) { fichas::abrir().faltou(&id) } else { !item["libraryImageUrl"].as_str().is_some_and(|i| !i.is_empty()) && item["title"].as_str().is_some_and(|t| !t.is_empty()) }
}

/// Completa os itens que a loja não resolveu. `esperar`: até 8 segundos (página de um jogo).
pub fn aplicar(mut itens: Vec<Value>, esperar: bool) -> Vec<Value> {
    let quem = |i: &Value| (id_de(i), i["title"].as_str().unwrap_or("").to_string());
    let quais: Vec<usize> = (0..itens.len()).filter(|n| itens[*n].is_object() && precisa(&itens[*n])).collect();
    if quais.is_empty() {
        return itens;
    }
    if esperar {
        let faltam: Vec<(String, String)> = quais.iter().map(|n| quem(&itens[*n])).filter(|(id, t)| guardada(id, t).is_none()).take(4).collect();
        let (pronto, chegou) = mpsc::channel();
        let quantos = faltam.len();
        for (id, titulo) in faltam {
            let pronto = pronto.clone();
            std::thread::spawn(move || {
                achar(&id, &titulo);
                let _ = pronto.send(());
            });
        }
        let prazo = Instant::now() + Duration::from_secs(8);
        for _ in 0..quantos {
            if chegou.recv_timeout(prazo.saturating_duration_since(Instant::now())).is_err() {
                break;
            }
        }
    } else {
        procurar_depois(quais.iter().take(48).map(|n| quem(&itens[*n])).collect());
    }
    for n in quais {
        let item = &mut itens[n];
        let (id, titulo) = quem(item);
        match guardada(&id, &titulo).flatten() {
            Some(e) => {
                let a = &e["art"];
                for (campo, valor) in [("libraryImageUrl", &a["cover"]), ("capsuleImageUrl", &a["capsule"]), ("coverImageUrl", &a["library"]), ("libraryHeroImageUrl", &a["hero"])] {
                    item[campo] = valor.clone();
                }
                item["logoImageUrl"] = Value::Null;
                item["artSource"] = e["source"].clone();
                item["artPoster"] = json!(a["poster"] == true);
                if item["releaseYear"].is_null() {
                    let ano = e["steam"]["release"].as_i64().filter(|r| *r != 0).and_then(|r| util::iso(r * 1000)[..4].parse::<i64>().ok());
                    item["releaseYear"] = json!(ano);
                }
            }
            // Os endereços montados pelo número só dariam imagem quebrada.
            None if so_digitos(&id) => {
                for campo in ["libraryImageUrl", "libraryHeroImageUrl", "coverImageUrl", "capsuleImageUrl", "logoImageUrl"] {
                    item[campo] = Value::Null;
                }
            }
            None => {}
        }
    }
    itens
}

// ---- a página do jogo ----

static DETALHES: LazyLock<Mutex<HashMap<String, Value>>> = LazyLock::new(Default::default);

fn resumo(wiki: &Value, em_portugues: bool) -> Option<String> {
    let ler = |lingua: &str, titulo: &str| -> Option<(Option<String>, Option<String>)> {
        let campos = [("prop", "extracts|langlinks"), ("exintro", "1"), ("explaintext", "1"), ("lllang", "pt"), ("titles", titulo)];
        let p = wikipedia(lingua, &campos).ok()?["query"]["pages"][0].take();
        let texto = |v: &Value| v.as_str().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        Some((texto(&p["extract"]), texto(&p["langlinks"][0]["title"])))
    };
    let titulo = wiki["title"].as_str().filter(|t| !t.is_empty())?;
    if wiki["lang"] == "pt" {
        return ler("pt", titulo)?.0;
    }
    let (texto, irma) = ler("en", titulo)?;
    irma.filter(|_| em_portugues).and_then(|i| ler("pt", &i)?.0).or(texto)
}

/// Texto e ficha para a página de um jogo que a loja não tem.
pub fn detalhes(id: &str, titulo: &str, idioma: &str) -> Option<Value> {
    let e = achar(id, titulo)?;
    let s = &e["steam"];
    let chave = format!("{}:{}:{idioma}", e["source"], if s["id"].is_null() { &e["wiki"]["title"] } else { &s["id"] });
    if let Some(d) = DETALHES.lock().unwrap().get(&chave) {
        return Some(d.clone());
    }
    let em_portugues = matches!(idioma, "brazilian" | "portuguese");
    let (mut descricao, mut apps, mut data) = (None, Vec::new(), Value::Null);
    if s["kind"] == "package" {
        let numero = s["id"].as_str().unwrap_or("");
        let url = format!("{PACOTE}{numero}&cc={}&l={}", if em_portugues { "BR" } else { "US" }, rede::no_endereco(idioma));
        if let Ok(r) = rede::json_de(&url, 15, QUEM) {
            let d = &r[numero]["data"];
            descricao = d["page_content"].as_str().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
            apps = d["apps"].as_array().into_iter().flatten().map(|a| json!({ "id": id_de(a), "name": a["name"] })).collect();
            data = d["release_date"]["date"].as_str().filter(|t| !t.is_empty()).map_or(Value::Null, |t| json!(t));
        }
    }
    if descricao.is_none() {
        let pagina = if e["wiki"].is_null() { json!({ "title": e["name"], "lang": "en" }) } else { e["wiki"].clone() };
        descricao = resumo(&pagina, em_portugues);
    }
    if apps.is_empty() {
        apps = s["appids"].as_array().into_iter().flatten().map(|a| json!({ "id": a, "name": null })).collect();
    }
    let lista = |v: &Value| if v.is_array() { v.clone() } else { json!([]) };
    let r = json!({
        "source": e["source"], "name": e["name"], "description": descricao, "apps": apps, "developers": lista(&s["developers"]), "publishers": lista(&s["publishers"]),
        "release": s["release"], "releaseDate": data, "art": e["art"], "wiki": e["wiki"],
    });
    DETALHES.lock().unwrap().insert(chave, r.clone());
    Some(r)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_parecidos() {
        assert_eq!(semelhanca("Grand Theft Auto VI", "grand theft auto 6"), 1.0);
        assert_eq!(semelhanca("GTA VI", "GTA V"), 0.0);
        assert_eq!(semelhanca("Portal (video game)", "Portal"), 1.0);
        assert_eq!(semelhanca("BioShock", "Bio Shock"), 0.98);
        assert!(semelhanca("Halo Wars Definitive", "Halo Wars") > 0.7);
    }
}
