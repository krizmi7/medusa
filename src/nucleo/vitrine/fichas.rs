//! As fichas da loja da Steam (nome, imagens, etiquetas, análises), pedidas de 50 em 50 e guardadas no disco. Também acha um
//! jogo da loja pelo nome.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use medusa_motor::loja::{gravar, so_digitos, Loja, LojaViva};
use medusa_motor::titulo::norma;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::usou;
use crate::motor::registrar;
use crate::nucleo::conquistas::esquema::idioma;
use crate::nucleo::{rede, util};

const LOTE: usize = 50;
const DIA: f64 = 24.0 * 3600.0 * 1000.0;
const FORMATO: i32 = 2;
const CAMPOS: i32 = 3;
const PRAZO: f64 = 21.0 * DIA;
const PRAZO_DA_FALTA: f64 = 7.0 * DIA;
const LOJA: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=";
const BUSCA: &str = "https://store.steampowered.com/api/storesearch/?cc=US&l=english&term=";
const IMAGENS: &str = "https://shared.fastly.steamstatic.com/store_item_assets/";
const ICONES: &str = "https://shared.fastly.steamstatic.com/community_assets/images/apps/";

pub struct Fichas {
    pub loja: Arc<LojaViva>,
    /// Muda a cada ficha nova.
    versao: AtomicU64,
    /// Muda a cada lote que chega.
    pub lotes: AtomicU64,
    /// Muda quando um título ganha o seu jogo.
    pub apelidos: AtomicU64,
}

static ABERTAS: Mutex<Option<Arc<Fichas>>> = Mutex::new(None);
/// Desde quando há algo por gravar, e a última novidade.
static SUJAS: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);

fn arquivo() -> String {
    super::pasta().join("steam-assets.json").to_string_lossy().into_owned()
}

pub fn abrir() -> Arc<Fichas> {
    usou();
    let mut abertas = ABERTAS.lock().unwrap();
    if let Some(f) = &*abertas {
        return f.clone();
    }
    let f = Arc::new(Fichas { loja: Arc::new(RwLock::new(Loja::abrir(&arquivo()))), versao: AtomicU64::new(1), lotes: AtomicU64::new(0), apelidos: AtomicU64::new(1) });
    *abertas = Some(f.clone());
    f
}

pub fn gravar_se_preciso(agora: bool) {
    let mut sujas = SUJAS.lock().unwrap();
    // Durante o pré-carregamento chegam lotes sem parar, e cada gravação refaz o arquivo todo.
    let vence = sujas.is_some_and(|(desde, ultima)| agora || ultima.elapsed() > Duration::from_secs(15) || desde.elapsed() > Duration::from_secs(60));
    if !vence {
        return;
    }
    *sujas = None;
    drop(sujas);
    let abertas = ABERTAS.lock().unwrap().clone();
    if let Some(f) = abertas {
        if let Err(e) = gravar(&f.loja, &arquivo()) {
            registrar(&format!("fichas da loja não gravadas: {e}"));
        }
    }
}

pub fn soltar() {
    if SUJAS.lock().unwrap().is_none() {
        *ABERTAS.lock().unwrap() = None;
    }
}

impl Fichas {
    pub fn versao(&self) -> u64 {
        self.versao.load(Ordering::SeqCst)
    }

    pub fn guardar(&self, chave: &str, valor: &Value) {
        self.loja.write().unwrap().guardar(chave, valor.to_string());
        self.versao.fetch_add(1, Ordering::SeqCst);
        let agora = Instant::now();
        let mut sujas = SUJAS.lock().unwrap();
        *sujas = Some((sujas.map_or(agora, |s| s.0), agora));
    }

    fn entrada(&self, chave: &str) -> Value {
        self.loja.read().unwrap().entrada(chave).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
    }

    /// A ficha guardada, sem internet.
    pub fn pegar(&self, id: &str) -> Option<Value> {
        so_digitos(id).then(|| self.entrada(id)).filter(|e| e.is_object() && e["miss"] != true)
    }

    /// A loja respondeu que este número não é um jogo (pode ser um pacote).
    pub fn faltou(&self, id: &str) -> bool {
        self.loja.read().unwrap().faltou(id)
    }

    /// As fichas destes jogos. As que faltam são pedidas (e esperadas, se `esperar`); as velhas são renovadas em seguida.
    pub fn resolver(self: &Arc<Self>, ids: &[String], esperar: bool) -> HashMap<String, Value> {
        let faltam = self.pedir(ids);
        if esperar {
            let prazo = Instant::now() + Duration::from_secs(45);
            let mut fila = FILA.0.lock().unwrap();
            while faltam.iter().any(|id| fila.pendentes.contains(id)) && Instant::now() < prazo {
                fila = FILA.1.wait_timeout(fila, Duration::from_millis(500)).unwrap().0;
            }
        }
        ids.iter().filter_map(|id| Some((id.clone(), self.pegar(id)?))).collect()
    }

    /// Pede as que faltam e as velhas, sem esperar. Devolve as que faltam.
    pub fn pedir(self: &Arc<Self>, ids: &[String]) -> Vec<String> {
        let mut vistos = HashSet::new();
        let ids: Vec<String> = ids.iter().filter(|id| so_digitos(id) && vistos.insert(id.as_str())).cloned().collect();
        let (faltam, velhas) = self.loja.read().unwrap().conferir(&ids, idioma(), util::agora_ms() as f64, FORMATO, CAMPOS, PRAZO, PRAZO_DA_FALTA);
        self.por_na_fila(&faltam);
        self.por_na_fila(&velhas);
        faltam
    }

    fn por_na_fila(self: &Arc<Self>, ids: &[String]) {
        let mut fila = FILA.0.lock().unwrap();
        let novos: Vec<String> = ids.iter().filter(|id| !fila.pendentes.contains(*id)).cloned().collect();
        for lote in novos.chunks(LOTE) {
            fila.pendentes.extend(lote.iter().cloned());
            fila.lotes.push_back(lote.to_vec());
        }
        if fila.lotes.is_empty() || std::mem::replace(&mut fila.andando, true) {
            return;
        }
        let fichas = self.clone();
        std::thread::spawn(move || fichas.trabalhar());
    }

    fn trabalhar(self: Arc<Self>) {
        let _tarefa = super::Tarefa::nova();
        let mut falhas = 0;
        loop {
            let lote = {
                let mut fila = FILA.0.lock().unwrap();
                match fila.lotes.pop_front() {
                    Some(lote) => lote,
                    None => {
                        fila.andando = false;
                        return;
                    }
                }
            };
            falhas = if self.buscar(&lote).is_ok() { 0 } else { falhas + 1 };
            let mut fila = FILA.0.lock().unwrap();
            fila.pendentes.retain(|id| !lote.contains(id));
            // Sem internet, ou a loja pediu para parar: o resto fica para outra hora.
            if falhas >= 3 {
                fila.lotes.clear();
                fila.pendentes.clear();
            }
            FILA.1.notify_all();
        }
    }

    fn buscar(&self, ids: &[String]) -> Result<(), String> {
        let pedido = json!({
            "ids": ids.iter().filter_map(|id| id.parse::<u64>().ok()).map(|n| json!({ "appid": n })).collect::<Vec<_>>(),
            "context": contexto(),
            "data_request": { "include_assets": true, "include_tag_count": 12, "include_reviews": true, "include_release": true, "include_basic_info": true },
        });
        let resposta = rede::json(&format!("{LOJA}{}", rede::no_endereco(&pedido.to_string())), 20)?;
        let agora = util::agora_ms();
        let mut achados = HashSet::new();
        for item in resposta["response"]["store_items"].as_array().into_iter().flatten() {
            let Some(id) = item["appid"].as_u64().filter(|n| *n > 0).map(|n| n.to_string()) else { continue };
            let ficha = match arte(&id, &item["assets"]) {
                Some(mut ficha) => {
                    ficha.insert("meta".into(), dados(item));
                    ficha.insert("v".into(), json!(FORMATO));
                    ficha.insert("lang".into(), json!(idioma()));
                    ficha.insert("t".into(), json!(agora));
                    Value::Object(ficha)
                }
                None => json!({ "miss": true, "t": agora }),
            };
            self.guardar(&id, &ficha);
            achados.insert(id);
        }
        for id in ids.iter().filter(|id| !achados.contains(*id)) {
            self.guardar(id, &json!({ "miss": true, "t": agora }));
        }
        self.lotes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Espera a fila esvaziar.
    pub fn esperar_a_fila(&self) {
        let mut fila = FILA.0.lock().unwrap();
        while fila.andando && !crate::motor::motor().saindo.load(Ordering::SeqCst) {
            fila = FILA.1.wait_timeout(fila, Duration::from_millis(500)).unwrap().0;
        }
    }
}

/// O idioma e o país das perguntas à loja.
pub fn contexto() -> Value {
    let pais = match idioma() {
        "brazilian" => "BR",
        "portuguese" => "PT",
        _ => "US",
    };
    json!({ "language": idioma(), "country_code": pais })
}

#[derive(Default)]
struct Fila {
    pendentes: HashSet<String>,
    lotes: VecDeque<Vec<String>>,
    andando: bool,
}
static FILA: LazyLock<(Mutex<Fila>, Condvar)> = LazyLock::new(Default::default);

fn cheio(v: &Value) -> Option<&str> {
    v.as_str().filter(|t| !t.is_empty())
}

fn arte(id: &str, a: &Value) -> Option<Map<String, Value>> {
    let modelo = a["asset_url_format"].as_str()?;
    let url = |nome: &str| cheio(&a[nome]).map(|arquivo| json!(format!("{IMAGENS}{}", modelo.replacen("${FILENAME}", arquivo, 1))));
    let um = |nomes: &[&str]| nomes.iter().find_map(|n| url(n));
    let capa = um(&["header", "main_capsule", "small_capsule"]);
    let ou_capa = |v: Option<Value>| v.or_else(|| capa.clone()).unwrap_or(Value::Null);
    let icone = cheio(&a["community_icon"]).filter(|i| i.len() == 40 && i.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    let mut m = Map::new();
    // O arquivo sem "_2x" tem metade do tamanho e fica borrado nas capas grandes.
    m.insert("library".into(), ou_capa(um(&["library_capsule_2x", "library_capsule"])));
    m.insert("hero".into(), ou_capa(um(&["library_hero", "library_hero_2x", "page_background"])));
    m.insert("cover".into(), ou_capa(None));
    m.insert("capsule".into(), ou_capa(um(&["main_capsule"])));
    m.insert("icon".into(), icone.map_or(Value::Null, |i| json!(format!("{ICONES}{id}/{i}.jpg"))));
    m.insert("logo".into(), json!(format!("{IMAGENS}{}", modelo.replacen("${FILENAME}", "logo.png", 1))));
    Some(m)
}

fn dados(i: &Value) -> Value {
    let notas = &i["reviews"]["summary_filtered"];
    let ou = |v: &Value, falta: Value| if v.is_null() { falta } else { v.clone() };
    let etiquetas: Value = match i["tags"].as_array() {
        Some(tags) => tags.iter().map(|t| json!([t["tagid"], ou(&t["weight"], json!(0))])).collect(),
        None => i["tagids"].as_array().into_iter().flatten().enumerate().map(|(n, id)| json!([id, 100 - n as i64])).collect(),
    };
    json!({
        "type": if i["type"].is_number() { i["type"].clone() } else { Value::Null },
        "name": i["name"],
        "tags": etiquetas,
        "features": ou(&i["categories"]["feature_categoryids"], json!([])),
        "players": ou(&i["categories"]["supported_player_categoryids"], json!([])),
        "reviews": if notas.is_object() {
            json!({ "count": ou(&notas["review_count"], json!(0)), "percent": ou(&notas["percent_positive"], json!(0)), "score": ou(&notas["review_score"], json!(0)), "label": notas["review_score_label"] })
        } else { Value::Null },
        "release": ou(&i["release"]["steam_release_date"], i["release"]["original_release_date"].clone()),
        "adult": i["content_descriptorids"].as_array().is_some_and(|l| l.iter().any(|c| *c == 3 || *c == 4)),
        "desc": i["basic_info"]["short_description"],
        "franchise": i["basic_info"]["franchises"][0]["name"],
        "fv": CAMPOS,
    })
}

// ---- achar pelo nome ----

const ROMANOS: [&str; 21] = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx"];

fn e_numero(p: &str) -> bool {
    !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())
}

/// Palavras do nome, com os números romanos em algarismos ("Black Souls II" e "Black Souls 2" são o mesmo).
fn palavras(nome: &str) -> Vec<String> {
    let n = norma(nome, false);
    let todas: Vec<&str> = n.split(' ').filter(|p| !p.is_empty()).collect();
    let ultima = todas.len().saturating_sub(1);
    todas
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // "i" no meio de uma frase é uma palavra.
            if *p == "i" && i < ultima {
                return p.to_string();
            }
            if e_numero(p) {
                let sem_zeros = p.trim_start_matches('0');
                return if sem_zeros.is_empty() { "0".into() } else { sem_zeros.into() };
            }
            ROMANOS.iter().skip(1).position(|r| r == p).map_or_else(|| p.to_string(), |n| (n + 1).to_string())
        })
        .collect()
}

/// Dos resultados da loja, os que têm este nome, do mais certo ao menos certo.
fn escolher(titulo: &str, itens: &[Value], exato: bool) -> Vec<String> {
    static ANO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\s*(?:19|20)[0-9][0-9]\s*\)\s*$").unwrap());
    let q = palavras(titulo);
    let lista: Vec<(String, &str)> = itens
        .iter()
        .filter_map(|i| {
            let id = i["id"].as_u64().filter(|n| *n > 0).map(|n| n.to_string()).or_else(|| cheio(&i["id"]).map(String::from))?;
            Some((id, cheio(&i["name"])?))
        })
        .collect();
    let sem_ano = |nome: &str| palavras(&ANO.replace(nome, ""));
    let mut saida: Vec<String> = Vec::new();
    let mut por = |serve: &dyn Fn(&str) -> bool| {
        for (id, nome) in &lista {
            if serve(nome) && !saida.contains(id) {
                saida.push(id.clone());
            }
        }
    };
    por(&|n| palavras(n) == q);
    por(&|n| sem_ano(n) == q);
    let junto = q.concat();
    por(&|n| palavras(n).concat() == junto || sem_ano(n).concat() == junto);
    if exato {
        return saida;
    }
    // Os números têm de bater: "Portal" não é "Portal 2".
    let numeros = |p: &[String]| {
        let mut n: Vec<String> = p.iter().filter(|x| e_numero(x)).cloned().collect();
        n.sort();
        n
    };
    let meus: HashSet<&String> = q.iter().filter(|x| !e_numero(x)).collect();
    por(&|n| {
        let p = palavras(n);
        if p.is_empty() || numeros(&p) != numeros(&q) {
            return false;
        }
        let nomes: Vec<&String> = p.iter().filter(|x| !e_numero(x)).collect();
        let iguais = nomes.iter().filter(|x| meus.contains(**x)).count();
        iguais >= 2 && iguais as f64 / meus.len().min(nomes.len()) as f64 >= 0.9
    });
    saida
}

/// O nome original e versões limpas dele.
fn variantes(titulo: &str) -> Vec<String> {
    static R: LazyLock<[Regex; 7]> = LazyLock::new(|| {
        [r"[\s,;:.-]+$", r"[_.]+", r"([a-z])([A-Z])", r"([A-Za-z])([0-9])", r"^(\s*[(\[][^)\]]*[)\]]\s*:?\s*)+", r"\s+\+\s+", r"\s*[:\u{2013}\u{2014}-]\s+"].map(|r| Regex::new(r).unwrap())
    });
    let base = R[0].replace(titulo, "");
    let base = R[1].replace_all(&base, " ");
    let base = R[2].replace_all(&base, "$1 $2");
    let base = R[3].replace_all(&base, "$1 $2").into_owned();
    let sem_comeco = R[4].replace(&base, "").into_owned();
    let antes = |r: &Regex, t: &str| r.splitn(t, 2).next().unwrap_or("").to_string();
    let curto = antes(&R[6], &antes(&R[5], &sem_comeco));
    let mut saida: Vec<String> = Vec::new();
    for v in [base.clone(), sem_comeco, antes(&R[5], &base), curto] {
        let v = medusa_motor::titulo::aparar(&v).to_string();
        if v.encode_utf16().count() >= 2 && !saida.contains(&v) {
            saida.push(v);
        }
    }
    saida
}

/// Os jogos da loja com este nome. Lista vazia: ela respondeu e não achou. Nada: não respondeu.
pub fn pelo_nome(titulo: &str, exato: bool) -> Option<Vec<String>> {
    let fichas = abrir();
    let chave = format!("{}{}", if exato { "n5s:" } else { "n5:" }, norma(titulo, false));
    let guardada = fichas.entrada(&chave);
    if guardada.is_object() {
        if guardada["miss"] != true {
            let texto = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
            return Some(guardada["ids"].as_array().map_or_else(|| vec![texto(&guardada["appid"])], |l| l.iter().map(texto).collect()));
        }
        if util::agora_ms() as f64 - guardada["t"].as_f64().unwrap_or(0.0) < PRAZO_DA_FALTA {
            return Some(Vec::new());
        }
    }
    let mut ids = Vec::new();
    for termo in variantes(titulo) {
        let resposta = rede::json(&format!("{BUSCA}{}", rede::no_endereco(&termo)), 15).ok()?;
        ids = escolher(&termo, resposta["items"].as_array().map_or(&[], Vec::as_slice), exato);
        if !ids.is_empty() {
            break;
        }
    }
    let agora = util::agora_ms();
    match ids.first() {
        Some(primeiro) => {
            fichas.guardar(&chave, &json!({ "appid": primeiro, "ids": ids, "t": agora }));
            fichas.apelidos.fetch_add(1, Ordering::SeqCst);
        }
        None => fichas.guardar(&chave, &json!({ "miss": true, "t": agora })),
    }
    Some(ids)
}

/// Este título já foi procurado há pouco?
pub fn ja_procurado(titulo: &str) -> bool {
    let e = abrir().entrada(&format!("n5:{}", norma(titulo, false)));
    e.is_object() && (e["miss"] != true || util::agora_ms() as f64 - e["t"].as_f64().unwrap_or(0.0) < PRAZO_DA_FALTA)
}

/// Vários de uma vez, quatro por vez.
fn pelos_nomes(titulos: Vec<String>) -> BTreeMap<String, String> {
    let mut unicos: Vec<String> = Vec::new();
    titulos.into_iter().filter(|t| !t.is_empty()).for_each(|t| if !unicos.contains(&t) { unicos.push(t) });
    let mut achados = BTreeMap::new();
    for quatro in unicos[..unicos.len().min(60)].chunks(4) {
        std::thread::scope(|s| {
            let pedidos: Vec<_> = quatro.iter().map(|t| (t, s.spawn(move || pelo_nome(t, false)))).collect();
            for (t, p) in pedidos {
                if let Some(id) = p.join().ok().flatten().and_then(|ids| ids.into_iter().next()) {
                    achados.insert(t.clone(), id);
                }
            }
        });
    }
    achados
}

pub fn id_de(item: &Value) -> String {
    let id = if item["objectId"].is_null() { &item["id"] } else { &item["objectId"] };
    id.as_str().map_or_else(|| id.to_string(), String::from)
}

/// Põe as imagens da loja nos itens. `procurar`: os que não têm número da Steam são procurados pelo nome.
pub fn com_imagens(mut itens: Vec<Value>, procurar: bool) -> Vec<Value> {
    if itens.iter().all(Value::is_null) {
        return itens;
    }
    let fichas = abrir();
    let sem_numero: Vec<String> = itens.iter().filter(|i| i.is_object() && !so_digitos(&id_de(i))).filter_map(|i| cheio(&i["title"]).map(String::from)).collect();
    let por_nome = if procurar { pelos_nomes(sem_numero) } else { BTreeMap::new() };
    let ids: Vec<String> = itens.iter().filter(|i| i.is_object()).map(id_de).chain(por_nome.values().cloned()).collect();
    let artes = fichas.resolver(&ids, true);
    for item in itens.iter_mut().filter(|i| i.is_object()) {
        let id = id_de(item);
        let Some(arte) = artes.get(&id).or_else(|| artes.get(por_nome.get(item["title"].as_str()?)?)) else { continue };
        let trocas = [("libraryImageUrl", &arte["cover"]), ("libraryHeroImageUrl", &arte["hero"]), ("coverImageUrl", &arte["library"]), ("logoImageUrl", &arte["logo"])];
        for (campo, valor) in trocas {
            if !valor.is_null() {
                item[campo] = valor.clone();
            }
        }
        if arte["v"] == FORMATO && !arte["icon"].is_null() {
            item["iconUrl"] = arte["icon"].clone();
        }
        let capsula = if arte["capsule"].is_null() { &arte["cover"] } else { &arte["capsule"] };
        if !capsula.is_null() {
            item["capsuleImageUrl"] = capsula.clone();
        }
        if item["description"].is_null() {
            item["description"] = arte["meta"]["desc"].clone();
        }
    }
    itens
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_da_loja() {
        let l = |nomes: &[(u32, &str)]| nomes.iter().map(|(i, n)| json!({ "id": i, "name": n })).collect::<Vec<_>>();
        assert_eq!(escolher("Black Souls 2", &l(&[(1, "BLACK SOULS"), (2, "BLACK SOULS II")]), false), ["2"]);
        assert_eq!(escolher("Resident Evil 4", &l(&[(1, "Resident Evil 4 (2005)"), (2, "Resident Evil 4"), (3, "Resident Evil 5")]), false), ["2", "1"]);
        assert_eq!(escolher("AnotherCrabsTreasure", &l(&[(7, "Another Crab's Treasure")]), true), ["7"]);
        assert!(escolher("Portal", &l(&[(1, "Portal 2")]), false).is_empty());
        assert_eq!(escolher("The Witcher Wild Hunt 3", &l(&[(1, "The Witcher 3 Wild Hunt")]), false), ["1"]);
        assert!(escolher("The Witcher Wild Hunt 3", &l(&[(1, "The Witcher 3 Wild Hunt")]), true).is_empty());
    }

    #[test]
    fn versoes_do_titulo() {
        assert_eq!(variantes("[PT-BR] HalfLife2.Update + Bonus: Extra -"), ["[PT-BR] Half Life 2 Update + Bonus: Extra", "Half Life 2 Update + Bonus: Extra", "[PT-BR] Half Life 2 Update", "Half Life 2 Update"]);
        assert_eq!(variantes("Hades"), ["Hades"]);
    }
}
