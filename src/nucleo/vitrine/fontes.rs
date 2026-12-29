//! As fontes de download: listas em .json (formato da Hydra Library) que a pessoa importa. As que vieram de um endereço
//! continuam sendo atualizadas, e só o que mudou é baixado. As importadas de arquivo ganham os jogos novos pela mesma lista no
//! site da Hydra Library, quando ela está lá.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use medusa_motor::titulo::aparar;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::catalogo::{self, arquivo_da_fonte};
use super::{linux, mudou, Tarefa};
use crate::motor::{motor, registrar, Aviso};
use crate::nucleo::{banco, rede, util};

pub const FONTES: &str = "downloadSources";
const MAIOR: u64 = 64 * 1024 * 1024;
const NAVEGADOR: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

fn codigo(texto: &str) -> String {
    Sha256::digest(texto.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// O que a versão guardada diz: quando cada download apareceu e o que o servidor respondeu.
#[derive(Default)]
struct Anterior {
    existe: bool,
    entrou: Option<String>,
    vistos: HashMap<String, String>,
    etag: Option<String>,
    modificada: Option<String>,
    mtime: Option<f64>,
    /// A marca da lista no site, para só baixar quando ela muda.
    marca_do_site: Option<String>,
    /// Quando cada título apareceu. Só para comparar com o site.
    titulos: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Guardada<'a> {
    #[serde(rename = "addedAt", default)]
    entrou: Option<String>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(rename = "lastModified", default)]
    modificada: Option<String>,
    #[serde(rename = "mtimeMs", default)]
    mtime: Option<f64>,
    #[serde(rename = "renewEtag", default)]
    marca_do_site: Option<String>,
    #[serde(borrow, default)]
    downloads: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
struct Visto {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(rename = "firstSeen", default)]
    visto: Option<String>,
}

impl Anterior {
    fn ler(id: &str, agora: &str) -> Anterior {
        let Ok(texto) = std::fs::read(arquivo_da_fonte(id)) else { return Anterior::default() };
        let Ok(g) = serde_json::from_slice::<Guardada>(&texto) else { return Anterior::default() };
        let falta = g.entrou.clone().unwrap_or_else(|| agora.into());
        let (mut vistos, mut titulos) = (HashMap::new(), HashMap::new());
        for v in g.downloads.iter().filter_map(|d| serde_json::from_str::<Visto>(d.get()).ok()) {
            let quando = v.visto.unwrap_or_else(|| falta.clone());
            titulos.insert(v.title, quando.clone());
            vistos.insert(v.id, quando);
        }
        Anterior { existe: true, entrou: g.entrou, vistos, etag: g.etag, modificada: g.modificada, mtime: g.mtime, marca_do_site: g.marca_do_site, titulos }
    }
}

struct Nova {
    /// Sem os downloads: o que fica no banco.
    resumo: Map<String, Value>,
    downloads: Vec<Value>,
}

fn ate_255(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(t) => t.encode_utf16().count() <= 255,
        outro => outro.to_string().len() <= 255,
    }
}

/// Confere o formato e monta a fonte. Entradas malfeitas são ignoradas, não estragam a fonte toda.
fn entender(json: &Value, url: &str, antes: &Anterior) -> Result<Nova, String> {
    let nome = json["name"].as_str().filter(|n| !aparar(n).is_empty() && n.encode_utf16().count() <= 255);
    let (Some(nome), Some(linhas)) = (nome, json["downloads"].as_array()) else { return Err("Este arquivo não é uma fonte de downloads válida.".into()) };
    let nome = aparar(nome);
    let (id, agora) = (codigo(url), util::agora_iso());
    let mut pulados = 0;
    let mut downloads = Vec::with_capacity(linhas.len());
    for l in linhas {
        let titulo = l["title"].as_str().filter(|t| !aparar(t).is_empty() && ate_255(&l["title"]));
        let (Some(titulo), Some(uris)) = (titulo, l["uris"].as_array().filter(|_| ate_255(&l["fileSize"]) && ate_255(&l["uploadDate"]))) else {
            pulados += 1;
            continue;
        };
        let comeca = |u: &str, c: &str| u.get(..c.len()).is_some_and(|x| x.eq_ignore_ascii_case(c));
        let uris: Vec<&str> = uris.iter().filter_map(Value::as_str).filter(|u| ["http://", "https://", "magnet:?xt=urn:bt"].iter().any(|c| comeca(u, c))).collect();
        if uris.is_empty() {
            pulados += 1;
            continue;
        }
        let da_linha = codigo(&json!([id, titulo, uris]).to_string());
        let visto = antes.vistos.get(&da_linha).unwrap_or(&agora).clone();
        let data = &l["uploadDate"];
        let vazia = data.is_null() || data == "" || data == 0 || data == false;
        let steam = match &l["steamId"] {
            Value::Null | Value::Bool(false) => Value::Null,
            Value::String(t) if t.is_empty() => Value::Null,
            Value::Number(n) if n.as_f64() == Some(0.0) => Value::Null,
            Value::String(t) => json!(t),
            outro => json!(outro.to_string()),
        };
        downloads.push(json!({
            "id": da_linha, "title": aparar(titulo), "uris": uris, "unavailableUris": [], "fileSize": l["fileSize"], "uploadDate": data,
            "createdAt": if vazia { json!("1970-01-01T00:00:00Z") } else { data.clone() },
            "downloadSourceId": id, "downloadSourceName": nome, "steamId": steam, "firstSeen": visto,
        }));
    }
    if downloads.is_empty() {
        return Err("A fonte não tem nenhum download válido.".into());
    }
    let resumo = json!({
        "id": id, "url": url, "name": nome, "status": "MATCHED", "downloadCount": downloads.len(), "skippedCount": pulados, "fingerprint": id,
        "addedAt": antes.entrou.clone().unwrap_or_else(|| agora.clone()), "checkedAt": agora,
    });
    let Value::Object(resumo) = resumo else { unreachable!() };
    Ok(Nova { resumo, downloads })
}

fn ler_json(texto: &[u8], pagina: &str, invalido: &str) -> Result<Value, String> {
    let texto = texto.strip_prefix(b"\xef\xbb\xbf").unwrap_or(texto);
    if texto.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'<') {
        return Err(pagina.into());
    }
    serde_json::from_slice(texto).map_err(|_| invalido.into())
}

fn caminho_do_endereco(url: &str) -> Option<String> {
    let resto = url.strip_prefix("file://")?;
    Some(percent_encoding::percent_decode_str(resto).decode_utf8_lossy().into_owned())
}

/// Traz a fonte e confere. Nada: não mudou desde a última vez.
fn trazer(url: &str, antes: &Anterior) -> Result<Option<Nova>, String> {
    if let Some(caminho) = caminho_do_endereco(url) {
        let m = std::fs::metadata(&caminho).ok().filter(|m| m.is_file()).ok_or("Arquivo não encontrado.")?;
        if m.len() > MAIOR {
            return Err("O arquivo da fonte passa de 64 MB.".into());
        }
        let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_nanos() as f64 / 1e6);
        if antes.mtime.is_some_and(|a| (a - mtime).abs() < 0.001) {
            return Ok(None);
        }
        let texto = std::fs::read(&caminho).map_err(|e| e.to_string())?;
        let json = ler_json(&texto, "O arquivo é uma página da web salva, não a lista de downloads.", "O arquivo não é um .json válido.")?;
        let mut nova = entender(&json, url, antes)?;
        nova.resumo.insert("mtimeMs".into(), json!(mtime));
        return Ok(Some(nova));
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Escolha um arquivo .json de fonte.".into());
    }
    let mut pedido = crate::nucleo::rede::agente().get(&*rede::endereco(url)).header("accept", "application/json,text/plain,*/*").header("user-agent", NAVEGADOR);
    for (cabecalho, valor) in [("if-none-match", &antes.etag), ("if-modified-since", &antes.modificada)] {
        if let Some(v) = valor {
            pedido = pedido.header(cabecalho, v);
        }
    }
    let resposta = pedido.config().timeout_global(Some(Duration::from_secs(90))).http_status_as_error(false).build().call().map_err(|e| e.to_string())?;
    let estado = resposta.status().as_u16();
    if estado == 304 {
        return Ok(None);
    }
    if !(200..300).contains(&estado) {
        return Err(format!("O site da fonte recusou o acesso (HTTP {estado}). Baixe o .json pelo navegador e importe o arquivo."));
    }
    let cabecalho = |n: &str| resposta.headers().get(n).and_then(|v| v.to_str().ok()).map_or(Value::Null, |v| json!(v));
    let (etag, modificada) = (cabecalho("etag"), cabecalho("last-modified"));
    let mut texto = Vec::new();
    use std::io::Read;
    resposta.into_body().into_reader().take(MAIOR + 1).read_to_end(&mut texto).map_err(|e| e.to_string())?;
    if texto.len() as u64 > MAIOR {
        return Err("A fonte passa de 64 MB.".into());
    }
    let json = ler_json(&texto, "O site devolveu uma página, não a lista. Baixe o .json pelo navegador e importe o arquivo.", "O conteúdo da fonte não é um .json válido.")?;
    let mut nova = entender(&json, url, antes)?;
    nova.resumo.insert("etag".into(), etag);
    nova.resumo.insert("lastModified".into(), modificada);
    Ok(Some(nova))
}

// ---- os jogos novos das fontes importadas de arquivo ----

/// Onde a Hydra Library publica cada lista.
const SITE: &str = "https://hydralinks.cloud/sources/";

/// Os endereços possíveis de uma lista, pelo nome do arquivo e pelo nome da fonte: "DODI" → dodi, "AtopGames" → atop-games.
fn enderecos_no_site(url: &str, nome: &str) -> Vec<String> {
    let arquivo = caminho_do_endereco(url).and_then(|c| Some(Path::new(&c).file_stem()?.to_string_lossy().into_owned())).unwrap_or_default();
    // "dodi (1).json": o navegador numera os repetidos.
    let arquivo = arquivo.split(" (").next().unwrap_or("").trim();
    let mut saida: Vec<String> = Vec::new();
    for t in [arquivo, nome] {
        let junto: String = t.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        let mut separado = String::new();
        let mut antes = ' ';
        for c in t.trim().chars() {
            if c.is_ascii_alphanumeric() {
                if c.is_ascii_uppercase() && antes.is_ascii_lowercase() {
                    separado.push('-');
                }
                separado.push(c.to_ascii_lowercase());
            } else if !separado.ends_with('-') {
                separado.push('-');
            }
            antes = c;
        }
        for n in [junto, separado.trim_matches('-').to_string()] {
            let e = format!("{SITE}{n}.json");
            if n.len() >= 2 && !saida.contains(&e) {
                saida.push(e);
            }
        }
    }
    saida
}

/// A lista do site é a mesma que a pessoa importou? Trocar por outra apagaria o que ela escolheu.
fn mesma_lista(nova: &Nova, nome: &str, antes: &Anterior) -> bool {
    let novos: HashSet<&str> = nova.downloads.iter().filter_map(|d| d["title"].as_str()).collect();
    let iguais = antes.titulos.keys().filter(|t| novos.contains(t.as_str())).count();
    let limpo = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let precisa = if limpo(nome) == limpo(nova.resumo["name"].as_str().unwrap_or("")) { 30 } else { 80 };
    !antes.titulos.is_empty() && iguais * 100 >= antes.titulos.len() * precisa && nova.downloads.len() * 2 >= antes.vistos.len()
}

enum NoSite {
    Nova(Box<Nova>),
    Igual,
    /// Esta lista não está lá.
    Fora,
}

/// A versão do site de uma fonte importada de arquivo. O código dela aqui continua o mesmo.
fn do_site(url: &str, fonte: &Value, antes: &Anterior) -> Result<NoSite, String> {
    let nome = fonte["name"].as_str().unwrap_or("");
    let conhecido = fonte["renewUrl"].as_str().map(String::from);
    let enderecos = conhecido.clone().map_or_else(|| enderecos_no_site(url, nome), |e| vec![e]);
    for e in enderecos {
        let mut pedido = rede::agente().get(&*rede::endereco(&e)).header("accept", "application/json").header("user-agent", concat!("Medusa/", env!("CARGO_PKG_VERSION")));
        if let Some(m) = antes.marca_do_site.as_ref().filter(|_| conhecido.is_some()) {
            pedido = pedido.header("if-none-match", m);
        }
        let resposta = pedido.config().timeout_global(Some(Duration::from_secs(120))).http_status_as_error(false).build().call().map_err(|e| e.to_string())?;
        let estado = resposta.status().as_u16();
        // O site pediu uma verificação: não se insiste. Na próxima conferência tenta de novo.
        if resposta.headers().contains_key("cf-mitigated") || matches!(estado, 401 | 403 | 429 | 500..) {
            return Err(format!("o site recusou o acesso (HTTP {estado})"));
        }
        if estado == 304 {
            return Ok(NoSite::Igual);
        }
        if estado != 200 {
            continue;
        }
        let marca = resposta.headers().get("etag").and_then(|v| v.to_str().ok()).map_or(Value::Null, |v| json!(v));
        let mut texto = Vec::new();
        use std::io::Read;
        resposta.into_body().into_reader().take(MAIOR + 1).read_to_end(&mut texto).map_err(|e| e.to_string())?;
        if texto.len() as u64 > MAIOR {
            return Err("a lista passa de 64 MB".into());
        }
        let json = ler_json(&texto, "o site devolveu uma página, não a lista", "a lista do site não é um .json válido")?;
        drop(texto);
        let mut nova = entender(&json, url, antes)?;
        if !mesma_lista(&nova, nome, antes) {
            continue;
        }
        for d in &mut nova.downloads {
            // Mudou só o link: o download não é novidade.
            if let Some(visto) = d["title"].as_str().and_then(|t| antes.titulos.get(t)) {
                d["firstSeen"] = json!(visto);
            }
        }
        // O arquivo só volta a ser lido se a pessoa trocar por outro.
        nova.resumo.insert("mtimeMs".into(), json!(antes.mtime));
        nova.resumo.insert("renewUrl".into(), json!(e));
        nova.resumo.insert("renewEtag".into(), marca);
        nova.resumo.insert("renewedAt".into(), json!(util::agora_iso()));
        return Ok(NoSite::Nova(Box::new(nova)));
    }
    Ok(NoSite::Fora)
}

fn gravar(nova: &Nova) -> Result<(), String> {
    use std::io::Write;
    let id = nova.resumo["id"].as_str().unwrap_or("");
    let destino = arquivo_da_fonte(id);
    let erro = |e: std::io::Error| format!("A fonte não foi guardada: {e}");
    std::fs::create_dir_all(destino.parent().unwrap()).map_err(erro)?;
    let provisorio = destino.with_extension(format!("json.{}", util::codigo_novo()));
    let escrever = || -> std::io::Result<()> {
        let mut saida = std::io::BufWriter::with_capacity(1 << 18, std::fs::File::create(&provisorio)?);
        // Os downloads ficam entre "checkedAt" e o que o servidor respondeu, como nas fontes já guardadas.
        saida.write_all(b"{")?;
        let mut primeiro = true;
        let mut campo = |saida: &mut std::io::BufWriter<std::fs::File>, nome: &str| -> std::io::Result<()> {
            if !std::mem::take(&mut primeiro) {
                saida.write_all(b",")?;
            }
            serde_json::to_writer(&mut *saida, nome)?;
            saida.write_all(b":")
        };
        for (nome, valor) in &nova.resumo {
            campo(&mut saida, nome)?;
            serde_json::to_writer(&mut saida, valor)?;
            if nome == "checkedAt" {
                campo(&mut saida, "downloads")?;
                serde_json::to_writer(&mut saida, &nova.downloads)?;
            }
        }
        saida.write_all(b"}")?;
        saida.into_inner().map_err(|e| e.into_error())?.sync_all()
    };
    let r = escrever().and_then(|_| std::fs::rename(&provisorio, &destino));
    if r.is_err() {
        let _ = std::fs::remove_file(&provisorio);
    }
    r.map_err(erro)
}

/// A conta no Google Drive leva as fontes junto.
fn avisar_a_conta() {
    crate::nucleo::conta::depois(Duration::from_secs(10));
}

/// Importa um arquivo .json escolhido no PC.
pub fn importar(arquivo: &str) -> Result<Value, String> {
    let caminho = Path::new(arquivo);
    if !caminho.is_absolute() || !caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return Err("Escolha um arquivo .json de fonte.".into());
    }
    if !caminho.is_file() {
        return Err("Arquivo não encontrado.".into());
    }
    let url = format!("file://{}", percent_encoding::utf8_percent_encode(arquivo, crate::sistema::CAMINHO));
    if banco::todos(FONTES).iter().any(|(_, f)| f["url"] == url.as_str()) {
        return Err("Esta fonte já foi importada.".into());
    }
    let _tarefa = Tarefa::nova();
    let mut antes = Anterior::ler(&codigo(&url), &util::agora_iso());
    // Importar de novo sempre lê o arquivo, mesmo sem ter mudado.
    antes.mtime = None;
    let nova = trazer(&url, &antes)?.ok_or("A fonte não mudou.")?;
    gravar(&nova)?;
    let resumo = Value::Object(nova.resumo);
    let mut no_banco = resumo.clone();
    (no_banco["isRemote"], no_banco["createdAt"]) = (json!(true), json!(util::agora_iso()));
    banco::por(FONTES, resumo["id"].as_str().unwrap_or(""), &no_banco)?;
    mudou();
    catalogo::baixar_fichas();
    depois_casar();
    avisar_a_conta();
    // O arquivo pode ser antigo: o que falta vem do site.
    std::thread::spawn(|| {
        renovar(false);
        mudou();
    });
    Ok(resumo)
}

fn depois_casar() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(30));
        if rede::conferir() {
            linux::conferir_catalogo();
            catalogo::casar_titulos();
        }
    });
}

pub fn remover(todas: bool, id: &str) -> Result<(), String> {
    let quais: Vec<String> = if todas { banco::todos(FONTES).into_iter().map(|(c, _)| c).collect() } else { vec![id.to_string()] };
    banco::gravar_varios(&quais.iter().filter(|c| !c.is_empty()).map(|c| (banco::chave(FONTES, c), None)).collect::<Vec<_>>())?;
    mudou();
    avisar_a_conta();
    Ok(())
}

fn mudar(id: &str, mudancas: &Value) -> Result<(), String> {
    let mut fonte = banco::pegar(FONTES, id);
    if !fonte.is_object() {
        return Ok(());
    }
    for (campo, valor) in mudancas.as_object().into_iter().flatten() {
        fonte[campo] = valor.clone();
    }
    banco::por(FONTES, id, &fonte)
}

pub fn atualizar(id: &str, mudancas: &Value) -> Result<(), String> {
    mudar(id, mudancas)
}

pub fn reordenar(ids: &Value) -> Result<(), String> {
    ids.as_array().into_iter().flatten().filter_map(Value::as_str).enumerate().try_for_each(|(i, id)| mudar(id, &json!({ "order": i })))
}

// ---- a cópia no Google Drive ----

/// Um download como no arquivo original da Hydra Library.
#[derive(Deserialize, serde::Serialize)]
pub struct Linha {
    title: String,
    uris: Vec<String>,
    #[serde(rename = "uploadDate", default, skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
    #[serde(rename = "fileSize", default, skip_serializing_if = "Option::is_none")]
    tamanho: Option<Value>,
    #[serde(rename = "steamId", default, skip_serializing_if = "Option::is_none")]
    steam: Option<Value>,
}
#[derive(Deserialize, serde::Serialize)]
pub struct Original {
    name: String,
    downloads: Vec<Linha>,
}

/// A fonte guardada, no formato em que ela foi importada.
pub fn original(id: &str) -> Option<Original> {
    let texto = std::fs::read(arquivo_da_fonte(id)).ok()?;
    serde_json::from_slice(&texto).ok()
}

/// As fontes que vieram do Drive e não estão neste PC. O arquivo original pode nem existir aqui. Devolve quantas entraram.
pub fn juntar_do_drive(de_la: impl std::io::Read) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct Fonte {
        #[serde(default)]
        url: String,
        #[serde(default)]
        order: Value,
        #[serde(default)]
        pinned: Value,
        #[serde(rename = "createdAt", default)]
        criada: Value,
        #[serde(default)]
        conteudo: Option<Box<RawValue>>,
    }
    #[derive(Deserialize)]
    struct Todas {
        formato: String,
        #[serde(default)]
        fontes: Vec<Fonte>,
    }
    let todas: Todas = serde_json::from_reader(std::io::BufReader::new(de_la)).map_err(|e| e.to_string())?;
    if todas.formato != "medusa-fontes" {
        return Ok(0);
    }
    let mut tem: HashSet<String> = banco::todos(FONTES).into_iter().filter_map(|(_, f)| f["url"].as_str().map(String::from)).collect();
    let mut entraram = 0;
    for f in todas.fontes {
        let Some(conteudo) = f.conteudo.filter(|_| !f.url.is_empty() && !tem.contains(&f.url)) else { continue };
        let guardar = || -> Result<(), String> {
            let json: Value = serde_json::from_str(conteudo.get()).map_err(|e| e.to_string())?;
            let nova = entender(&json, &f.url, &Anterior::ler(&codigo(&f.url), &util::agora_iso()))?;
            gravar(&nova)?;
            let mut resumo = Value::Object(nova.resumo);
            for (c, v) in [("order", &f.order), ("pinned", &f.pinned)] {
                if !v.is_null() {
                    resumo[c] = v.clone();
                }
            }
            (resumo["isRemote"], resumo["createdAt"]) = (json!(true), if f.criada.is_null() { json!(util::agora_iso()) } else { f.criada.clone() });
            banco::por(FONTES, resumo["id"].as_str().unwrap_or(""), &resumo)
        };
        match guardar() {
            Ok(()) => {
                entraram += 1;
                tem.insert(f.url.clone());
            }
            Err(e) => registrar(&format!("fonte do Drive não restaurada ({}): {e}", f.url)),
        }
    }
    if entraram > 0 {
        catalogo::baixar_fichas();
        depois_casar();
    }
    Ok(entraram)
}

/// Confere todas as fontes. Devolve quantos downloads novos cada jogo ganhou.
fn renovar(pela_pessoa: bool) -> HashMap<String, usize> {
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap();
    let _tarefa = Tarefa::nova();
    let conectado = rede::conferir();
    let mut novos: HashSet<(String, String)> = HashSet::new();
    let mut alguma = false;
    // Recusou uma vez: as outras ficam para a próxima conferência.
    let mut site_responde = true;
    for (id, fonte) in banco::todos(FONTES) {
        let url = fonte["url"].as_str().unwrap_or("").to_string();
        // Sem internet ainda dá para reler as importadas de arquivo.
        if url.is_empty() || (!conectado && !url.starts_with("file:")) || motor().saindo.load(std::sync::atomic::Ordering::SeqCst) {
            continue;
        }
        let nome = fonte["name"].as_str().unwrap_or(&url).to_string();
        let mut guardar = |nova: Nova, antes: &Anterior, pelo_site: bool| {
            let conhecido = |d: &Value| antes.vistos.contains_key(d["id"].as_str().unwrap_or("")) || pelo_site && antes.titulos.contains_key(d["title"].as_str().unwrap_or(""));
            let chegaram: Vec<&Value> = nova.downloads.iter().filter(|d| !conhecido(d)).collect();
            if pelo_site {
                registrar(&format!("fonte {nome}: {} downloads novos pelo site", chegaram.len()));
            }
            if !antes.existe || !chegaram.is_empty() || antes.vistos.len() != nova.downloads.len() {
                alguma = true;
                let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
                novos.extend(chegaram.iter().map(|d| (texto(&d["downloadSourceId"]), texto(&d["title"]))));
            }
            if let Err(e) = gravar(&nova) {
                return registrar(&e);
            }
            let mut mudancas = json!({ "name": nova.resumo["name"], "downloadCount": nova.resumo["downloadCount"] });
            for c in ["renewUrl", "renewedAt"] {
                if let Some(v) = nova.resumo.get(c) {
                    mudancas[c] = v.clone();
                }
            }
            let _ = mudar(&id, &mudancas);
        };
        let mut antes = Anterior::ler(&codigo(&url), &util::agora_iso());
        let mut erro = None;
        match trazer(&url, &antes) {
            Ok(Some(nova)) => {
                guardar(nova, &antes, false);
                antes = Anterior::ler(&codigo(&url), &util::agora_iso());
            }
            Ok(None) => {}
            Err(e) => erro = Some(e),
        }
        // Quem não está no site é procurada de novo uma vez por semana.
        let ha_pouco = fonte["renewTriedAt"].as_i64().is_some_and(|t| (0..7 * 24 * 3_600_000).contains(&(util::agora_ms() - t)));
        if conectado && site_responde && url.starts_with("file:") && antes.existe && (pela_pessoa || fonte["renewUrl"].is_string() || !ha_pouco) {
            match do_site(&url, &fonte, &antes) {
                Ok(NoSite::Nova(nova)) => {
                    guardar(*nova, &antes, true);
                    erro = None;
                }
                Ok(NoSite::Igual) => erro = None,
                Ok(NoSite::Fora) => {
                    let _ = mudar(&id, &json!({ "renewUrl": null, "renewTriedAt": util::agora_ms() }));
                }
                Err(e) => {
                    site_responde = false;
                    erro = Some(e);
                }
            }
        }
        if let Some(e) = erro {
            registrar(&format!("fonte {} não atualizada: {e}", fonte["name"].as_str().unwrap_or(&url)));
        }
    }
    let mut por_jogo = HashMap::new();
    if alguma {
        // Só se conta para os jogos da biblioteca: os outros não mostram o aviso.
        let c = catalogo::pegar(true);
        for (chave, jogo) in banco::todos(banco::JOGOS).into_iter().filter(|(_, j)| j["isDeleted"] != true && j["shop"] == "steam") {
            let id = jogo["objectId"].as_str().unwrap_or("");
            if c.quantos(c.resolver(id)) == 0 {
                continue;
            }
            let linhas: Vec<Value> = serde_json::from_str(&c.downloads(id)).unwrap_or_default();
            let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
            let n = linhas.iter().filter(|d| novos.contains(&(texto(&d["downloadSourceId"]), texto(&d["title"])))).count();
            if n > 0 {
                por_jogo.insert(chave, n);
            }
        }
        mudou();
        catalogo::baixar_fichas();
        if conectado {
            depois_casar();
        }
    }
    por_jogo
}

/// O botão "Sincronizar".
pub fn sincronizar() -> Result<(), String> {
    marcar_novidades(renovar(true));
    for (id, _) in banco::todos(FONTES) {
        let Some(resumo) = std::fs::read(arquivo_da_fonte(&id)).ok().and_then(|b| resumo_do_arquivo(&b)) else { continue };
        mudar(&id, &Value::Object(resumo))?;
    }
    mudou();
    Ok(())
}

/// Os campos da fonte guardada, sem montar os downloads na memória.
fn resumo_do_arquivo(texto: &[u8]) -> Option<Map<String, Value>> {
    let campos: std::collections::BTreeMap<String, &RawValue> = serde_json::from_slice(texto).ok()?;
    Some(campos.into_iter().filter(|(c, _)| c != "downloads").filter_map(|(c, v)| Some((c, serde_json::from_str(v.get()).ok()?))).collect())
}

/// O aviso "novas opções de download" nos jogos da biblioteca.
fn marcar_novidades(novas: HashMap<String, usize>) {
    let mut avisos = Vec::new();
    for (chave, mut jogo) in banco::todos(banco::JOGOS) {
        let tinha = jogo["newDownloadOptionsCount"].as_u64().unwrap_or(0);
        let tem = novas.get(&chave).copied().unwrap_or(0) as u64;
        if jogo["shop"] == "custom" || (tem == 0 && tinha == 0) {
            continue;
        }
        if tem > 0 {
            jogo["newDownloadOptionsCount"] = json!(tem);
        } else if let Some(j) = jogo.as_object_mut() {
            j.shift_remove("newDownloadOptionsCount");
        }
        let _ = banco::por(banco::JOGOS, &chave, &jogo);
        avisos.push(json!({ "gameId": chave, "count": tem }));
    }
    if !avisos.is_empty() {
        motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-new-download-options".into(), args: json!([avisos]) });
    }
}

/// Na abertura e de tempos em tempos: há downloads novos para os jogos da biblioteca?
pub fn conferir() {
    static ULTIMA: Mutex<Option<i64>> = Mutex::new(None);
    {
        let mut ultima = ULTIMA.lock().unwrap();
        if ultima.is_some_and(|u| (0..3_600_000).contains(&(util::agora_ms() - u))) {
            return;
        }
        *ultima = Some(util::agora_ms());
    }
    std::thread::spawn(|| {
        if banco::todos(FONTES).is_empty() {
            return;
        }
        let novas = renovar(false);
        if crate::nucleo::leituras::preferencias()["enableNewDownloadOptionsBadges"] != false && banco::todos(banco::JOGOS).iter().any(|(_, j)| j["shop"] != "custom") {
            marcar_novidades(novas);
            let agora = util::agora_iso();
            let antes = banco::ler("downloadSourcesCheckBaseline").ok().flatten().map(|t| t.replace('"', "")).filter(|t| !t.is_empty()).unwrap_or_else(|| util::iso(util::agora_ms() - 24 * 3600 * 1000));
            let _ = banco::gravar("downloadSourcesSinceValue".into(), antes);
            let _ = banco::gravar("downloadSourcesCheckBaseline".into(), agora);
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fonte_com_linhas_malfeitas() {
        let j = json!({ "name": " Minha fonte ", "downloads": [
            { "title": " Jogo A ", "uris": ["magnet:?xt=urn:btih:1", "ftp://x", 5], "uploadDate": "2025-01-01", "fileSize": "3 GB" },
            { "title": "Sem link", "uris": ["ftp://x"] }, { "title": "", "uris": ["https://x"] }, { "uris": [] }, { "title": "Jogo B", "uris": ["HTTPS://x/y"], "steamId": 10 },
        ] });
        let mut antes = Anterior::default();
        let n = entender(&j, "file:///f.json", &antes).unwrap();
        assert_eq!((n.resumo["name"].as_str(), n.resumo["downloadCount"].as_u64(), n.resumo["skippedCount"].as_u64()), (Some("Minha fonte"), Some(2), Some(3)));
        assert_eq!(n.downloads[0]["uris"], json!(["magnet:?xt=urn:btih:1"]));
        assert_eq!((&n.downloads[1]["steamId"], &n.downloads[1]["createdAt"]), (&json!("10"), &json!("1970-01-01T00:00:00Z")));
        // O que já se conhecia guarda a data em que apareceu.
        antes.vistos.insert(n.downloads[0]["id"].as_str().unwrap().into(), "2020-01-01T00:00:00.000Z".into());
        assert_eq!(entender(&j, "file:///f.json", &antes).unwrap().downloads[0]["firstSeen"], "2020-01-01T00:00:00.000Z");
        assert!(entender(&json!({ "name": "x", "downloads": [] }), "u", &antes).is_err());
        assert!(entender(&json!([1]), "u", &antes).is_err());
    }

    #[test]
    fn onde_a_lista_esta_no_site() {
        let nomes = |url: &str, nome: &str| enderecos_no_site(url, nome).into_iter().map(|e| e.replace(SITE, "").replace(".json", "")).collect::<Vec<_>>();
        assert_eq!(nomes("file:///home/x/dodi%20(1).json", "DODI"), ["dodi"]);
        assert_eq!(nomes("file:///x/lista.json", "AtopGames"), ["lista", "atopgames", "atop-games"]);
        assert_eq!(nomes("file:///x/KaOsKrew.json", "KaOsKrew")[0], "kaoskrew");
        assert_eq!(nomes("file:///x/%C3%A7.json", "§"), [""; 0]);
    }

    #[test]
    fn so_troca_pela_mesma_lista() {
        let lista = |nome: &str, jogos: std::ops::Range<i32>| entender(&json!({ "name": nome, "downloads": jogos.map(|i| json!({ "title": format!("Jogo {i}"), "uris": [format!("https://x/{i}")] })).collect::<Vec<_>>() }), "file:///x.json", &Anterior::default()).unwrap();
        let antes = |n: &Nova| Anterior {
            existe: true,
            titulos: n.downloads.iter().map(|d| (d["title"].as_str().unwrap().into(), String::new())).collect(),
            vistos: n.downloads.iter().map(|d| (d["id"].as_str().unwrap().into(), String::new())).collect(),
            ..Default::default()
        };
        let minha = antes(&lista("DODI", 0..100));
        assert!(mesma_lista(&lista("DODI", 0..130), "DODI", &minha));
        // Um arquivo velho: metade já saiu ou mudou de nome.
        assert!(mesma_lista(&lista("DODI", 50..300), "dodi", &minha));
        // Outra lista com o mesmo nome, uma lista pela metade, e uma lista própria feita a partir da DODI.
        assert!(!mesma_lista(&lista("DODI", 500..900), "DODI", &minha));
        assert!(!mesma_lista(&lista("DODI", 0..40), "DODI", &minha));
        assert!(!mesma_lista(&lista("DODI", 0..60), "Minha lista", &minha));
    }

    /// Com internet: a lista de verdade, comparada com uma cópia velha dela. Rodar com `--ignored site_de_verdade`.
    #[test]
    #[ignore]
    fn site_de_verdade() {
        for nome in ["dodi", "fitgirl"] {
            let r = rede::agente().get(format!("{SITE}{nome}.json")).header("user-agent", "Medusa/1.5.0").call().unwrap();
            let mut json: Value = serde_json::from_str(&r.into_body().into_with_config().limit(MAIOR).read_to_string().unwrap()).unwrap();
            // Faltam os 50 primeiros, como num arquivo baixado há um tempo.
            json["downloads"].as_array_mut().unwrap().drain(..50);
            let url = format!("file:///x/{nome}.json");
            let velha = entender(&json, &url, &Anterior::default()).unwrap();
            let campo = |c: &str| velha.downloads.iter().map(|d| (d[c].as_str().unwrap().to_string(), "2020-01-01T00:00:00.000Z".to_string())).collect::<HashMap<_, _>>();
            let mut antes = Anterior { existe: true, vistos: campo("id"), titulos: campo("title"), ..Default::default() };
            let mut fonte = json!({ "name": json["name"] });
            let comeco = std::time::Instant::now();
            let NoSite::Nova(nova) = do_site(&url, &fonte, &antes).unwrap() else { panic!("{nome}: não achou no site") };
            let novos = nova.downloads.iter().filter(|d| d["firstSeen"] != "2020-01-01T00:00:00.000Z").count();
            println!("{nome}: {} downloads, {novos} novos, {:.1} s, {}", nova.downloads.len(), comeco.elapsed().as_secs_f32(), nova.resumo["renewUrl"]);
            assert!(novos > 0 && novos <= 50);
            // Sem mudança, nada é baixado de novo.
            antes.marca_do_site = nova.resumo["renewEtag"].as_str().map(String::from);
            fonte["renewUrl"] = nova.resumo["renewUrl"].clone();
            let comeco = std::time::Instant::now();
            assert!(matches!(do_site(&url, &fonte, &antes).unwrap(), NoSite::Igual));
            println!("{nome}: nada mudou, {:.1} s", comeco.elapsed().as_secs_f32());
        }
    }

    /// Um site de fonte que ganha um jogo novo depois da segunda visita.
    #[test]
    fn fonte_de_endereco_traz_jogo_novo() {
        use std::io::{BufRead, Write};
        let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/fonte.json", porta.local_addr().unwrap());
        let site = std::thread::spawn(move || {
            for visita in 1..=3 {
                let (mut c, _) = porta.accept().unwrap();
                let pedido: Vec<String> = std::io::BufReader::new(c.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
                let marca = if visita < 3 { "\"um\"" } else { "\"dois\"" };
                let ja_tem = pedido.iter().any(|l| l.to_lowercase() == format!("if-none-match: {marca}"));
                let novo = if visita == 3 { r#",{"title":"Jogo Novo","uris":["https://x/novo"]}"# } else { "" };
                let corpo = format!(r#"{{"name":"Site","downloads":[{{"title":"Jogo Velho","uris":["https://x/velho"]}}{novo}]}}"#);
                if ja_tem {
                    write!(c, "HTTP/1.1 304 Not Modified\r\nconnection: close\r\n\r\n").unwrap();
                } else {
                    write!(c, "HTTP/1.1 200 OK\r\netag: {marca}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}", corpo.len()).unwrap();
                }
            }
        });
        let primeira = trazer(&url, &Anterior::default()).unwrap().unwrap();
        let mut antes = Anterior { etag: primeira.resumo["etag"].as_str().map(String::from), ..Default::default() };
        antes.vistos.insert(primeira.downloads[0]["id"].as_str().unwrap().into(), "2020-01-01T00:00:00.000Z".into());
        // Nada mudou: nada é baixado de novo.
        assert!(trazer(&url, &antes).unwrap().is_none());
        let terceira = trazer(&url, &antes).unwrap().unwrap();
        assert_eq!(terceira.downloads.iter().map(|d| d["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Jogo Velho", "Jogo Novo"]);
        assert_eq!(terceira.downloads[0]["firstSeen"], "2020-01-01T00:00:00.000Z");
        assert_ne!(terceira.downloads[1]["firstSeen"], "2020-01-01T00:00:00.000Z");
        site.join().unwrap();
    }
}
