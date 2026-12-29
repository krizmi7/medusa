//! O endereço direto do arquivo em cada site e serviço.
//!
//! Os erros são os mesmos textos e códigos de sempre: quem os explica para a pessoa é a tela de download.

use std::io::Read;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::{json, Value};

use super::http::{caminho_seguro, nome_do_endereco, Parte};
use crate::motor::registrar;
use crate::nucleo::{leituras, rede};

pub const REAL_DEBRID: i64 = 0;
pub const GOFILE: i64 = 2;
const PIXELDRAIN: i64 = 3;
const DATANODES: i64 = 4;
const MEDIAFIRE: i64 = 5;
const TORBOX: i64 = 6;
const FUCKINGFAST: i64 = 9;
const ROOTZ: i64 = 11;
const PREMIUMIZE: i64 = 12;
pub const ALLDEBRID: i64 = 13;

const NAVEGADOR: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:144.0) Gecko/20100101 Firefox/144.0";
/// Como a Medusa se apresenta aos serviços.
const QUEM: &str = "Hydra/3.9.9";

const SO_NO_NAVEGADOR: &str = "Este site está pedindo uma verificação que só funciona no navegador. Escolha outra opção.";

// ---- pedidos ----

pub(super) struct Resposta {
    pub(super) estado: u16,
    corpo: Vec<u8>,
}

impl Resposta {
    pub(super) fn texto(&self) -> String {
        String::from_utf8_lossy(&self.corpo).into_owned()
    }
    pub(super) fn json(&self) -> Value {
        serde_json::from_slice(&self.corpo).unwrap_or(Value::Null)
    }
    pub(super) fn certo(self) -> Result<Resposta, String> {
        if (200..300).contains(&self.estado) { Ok(self) } else { Err(format!("Request failed with status code {}", self.estado)) }
    }
}

#[derive(Default)]
pub(super) struct Pedido<'a> {
    pub(super) url: &'a str,
    pub(super) metodo: &'a str,
    pub(super) cabecalhos: &'a [(&'a str, &'a str)],
    /// Tipo e conteúdo.
    pub(super) corpo: Option<(String, String)>,
    pub(super) so_ipv4: bool,
}

pub(super) fn chamar(p: Pedido) -> Result<Resposta, String> {
    let url = rede::endereco(p.url);
    let mut pedido = ureq::http::Request::builder().method(p.metodo).uri(&*url);
    for (c, v) in p.cabecalhos {
        pedido = pedido.header(*c, *v);
    }
    let familia = if p.so_ipv4 { ureq::config::IpFamily::Ipv4Only } else { ureq::config::IpFamily::Any };
    let agente = crate::nucleo::dns::agente(ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).ip_family(familia).build());
    let falhou = |e: ureq::Error| format!("Network error: {e}");
    let resposta = match p.corpo {
        Some((tipo, corpo)) => agente.run(pedido.header("Content-Type", tipo).body(corpo).map_err(|e| e.to_string())?).map_err(falhou)?,
        None => agente.run(pedido.body(()).map_err(|e| e.to_string())?).map_err(falhou)?,
    };
    let estado = resposta.status().as_u16();
    // A página de "confirme que você é humano": não é para a Medusa passar por ela.
    if resposta.headers().get("cf-mitigated").is_some_and(|v| v == "challenge") {
        return Err(SO_NO_NAVEGADOR.into());
    }
    let mut corpo = Vec::new();
    resposta.into_body().into_reader().take(32 * 1024 * 1024).read_to_end(&mut corpo).map_err(|e| format!("Network error: {e}"))?;
    Ok(Resposta { estado, corpo })
}

pub(super) fn pegar(url: &str, cabecalhos: &[(&str, &str)]) -> Result<Resposta, String> {
    chamar(Pedido { url, metodo: "GET", cabecalhos, ..Default::default() })
}

fn formulario(campos: &[(&str, &str)]) -> String {
    campos.iter().map(|(c, v)| format!("{}={}", rede::no_endereco(c), rede::no_endereco(v))).collect::<Vec<_>>().join("&")
}

fn de_formulario(campos: &[(&str, &str)]) -> Option<(String, String)> {
    Some(("application/x-www-form-urlencoded".into(), formulario(campos)))
}

/// Como o navegador manda um formulário com partes. Os valores são todos texto.
fn em_partes(campos: &[(&str, &str)]) -> Option<(String, String)> {
    let divisa = format!("----medusa{}", crate::nucleo::util::codigo_novo());
    let mut corpo: String = campos.iter().map(|(c, v)| format!("--{divisa}\r\nContent-Disposition: form-data; name=\"{c}\"\r\n\r\n{v}\r\n")).collect();
    corpo.push_str(&format!("--{divisa}--\r\n"));
    Some((format!("multipart/form-data; boundary={divisa}"), corpo))
}

pub(super) fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

/// Alguns serviços devolvem o endereço inteiro codificado ("https%3A%2F%2F…").
fn endereco_limpo(url: &str) -> String {
    let url = url.trim();
    if url.starts_with("http://") || url.starts_with("https://") { url.into() } else { percent_decode_str(url).decode_utf8_lossy().into_owned() }
}

/// As partes do caminho de um endereço: "https://a.b/c/d?e#f" → ["c", "d"]
fn caminho(url: &str) -> Vec<&str> {
    let sem = url.split(['?', '#']).next().unwrap_or("");
    let depois = sem.split_once("://").map_or(sem, |(_, r)| r);
    depois.split('/').skip(1).filter(|p| !p.is_empty()).collect()
}

/// O código do torrent num magnet, sempre em hexadecimal minúsculo.
fn codigo_do_torrent(magnet: &str) -> Option<String> {
    static CODIGO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)xt=urn:btih:([a-z0-9]+)").unwrap());
    let achar = |m: &str| CODIGO.captures(m).map(|c| c[1].to_lowercase());
    let codigo = achar(magnet).or_else(|| achar(&percent_decode_str(magnet).decode_utf8_lossy()))?;
    if codigo.len() != 32 {
        return Some(codigo);
    }
    // Os magnets antigos trazem o código em base32.
    let (mut bits, mut n, mut saida) = (0u32, 0, String::new());
    for c in codigo.bytes() {
        let valor = match c {
            b'a'..=b'z' => c - b'a',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return Some(codigo),
        };
        bits = (bits << 5) | valor as u32;
        n += 5;
        while n >= 4 {
            n -= 4;
            saida.push(char::from_digit((bits >> n) & 15, 16).unwrap());
        }
        bits &= (1 << n) - 1;
    }
    Some(saida)
}

// ---- os sites ----

fn pixeldrain(uri: &str) -> Result<String, String> {
    let partes = caminho(uri);
    let (Some(&"u"), Some(id)) = (partes.first(), partes.get(1)) else { return Err(format!("Invalid pixeldrain URL: {uri}")) };
    let pagina = format!("https://pixeldrain.com/u/{id}");
    if chamar(Pedido { url: &pagina, metodo: "HEAD", cabecalhos: &[("User-Agent", NAVEGADOR)], ..Default::default() })?.estado == 404 {
        return Err("File not found".into());
    }
    Ok(format!("https://pixeldrain.com/api/file/{id}?download"))
}

fn datanodes(uri: &str) -> Result<String, String> {
    let partes = caminho(uri);
    let codigo = partes.first().ok_or("Invalid datanodes URL")?;
    let r = chamar(Pedido {
        url: "https://datanodes.to/download",
        metodo: "POST",
        // Os mesmos de sempre: é com eles que o site responde.
        cabecalhos: &[
            ("Accept", "*/*"),
            ("Accept-Language", "en-US,en;q=0.9"),
            ("Cookie", "lang=english"),
            ("Referer", "https://datanodes.to/download"),
            ("User-Agent", NAVEGADOR),
            ("sec-ch-ua", r#""Google Chrome";v="141", "Not?A_Brand";v="8", "Chromium";v="141""#),
            ("sec-ch-ua-mobile", "?0"),
            ("sec-ch-ua-platform", "\"Windows\""),
            ("sec-fetch-dest", "empty"),
            ("sec-fetch-mode", "cors"),
            ("sec-fetch-site", "same-origin"),
        ],
        corpo: em_partes(&[
            ("op", "download2"),
            ("id", codigo),
            ("rand", ""),
            ("referer", "https://datanodes.to/download"),
            ("method_free", "Free Download >>"),
            ("method_premium", ""),
            ("__dl", "1"),
            ("g_captch__a", "1"),
        ]),
        ..Default::default()
    })?
    .certo()?
    .json();
    if t(&r, "url").is_empty() { Err("Failed to get the download link".into()) } else { Ok(endereco_limpo(t(&r, "url"))) }
}

fn fuckingfast(uri: &str) -> Result<String, String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"window\.open\("(https://fuckingfast\.co/dl/[^"]*)"\)"#).unwrap());
    // O que vem depois de "#" é só o nome do arquivo.
    let pagina = uri.split('#').next().unwrap_or(uri);
    if !pagina.to_lowercase().contains("fuckingfast.co") {
        return Err("Unsupported domain. Supported domains: fuckingfast.co".into());
    }
    let r = pegar(pagina, &[("User-Agent", NAVEGADOR)])?;
    match r.estado {
        200..=299 => {}
        404 => return Err("File not found".into()),
        429 => return Err("Rate limit exceeded. Please try again later.".into()),
        403 => return Err("Access denied. File may be private or deleted.".into()),
        e => return Err(format!("Network error: {e}")),
    }
    let html = r.texto();
    if html.to_lowercase().contains("rate limit") {
        return Err("Rate limit exceeded. Please wait a few minutes and try again.".into());
    }
    if html.contains("File Not Found Or Deleted") {
        return Err("File not found or deleted".into());
    }
    LINK.captures(&html).map(|c| c[1].to_string()).ok_or_else(|| "Could not extract download link from page".into())
}

fn link_do_mediafire(html: &str) -> Option<String> {
    static PAGINA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"['"]((?:https?:)?(?://)?(?:www\.)?mediafire\.com/(?:file|view|download)/[^'"?]+\?dkey=[^'"]+)['"]"#).unwrap());
    static DIRETO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"['"](https?://download\d+\.mediafire\.com/[^'"]+)['"]"#).unwrap());
    let achado = PAGINA.captures(html).or_else(|| DIRETO.captures(html))?[1].to_string();
    Some(match achado {
        a if a.starts_with("//") => format!("https:{a}"),
        a if !a.starts_with("http") => format!("https://{a}"),
        a => a,
    })
}

fn mediafire(uri: &str) -> Result<String, String> {
    let mut pagina = uri.replacen("http://", "https://", 1);
    if !pagina.starts_with("https://") {
        pagina = if pagina.chars().all(|c| c.is_ascii_alphanumeric()) { format!("https://mediafire.com/?{pagina}") } else { format!("https://{}", pagina.trim_start_matches("//")) };
    }
    let r = pegar(&pagina, &[("User-Agent", NAVEGADOR)])?.certo().map_err(|_| "Failed to get download URL")?;
    link_do_mediafire(&r.texto()).ok_or_else(|| "Failed to get download URL".into())
}

fn rootz(uri: &str) -> Result<String, String> {
    let partes = caminho(uri);
    let (Some(&"d"), Some(id)) = (partes.first(), partes.get(1)) else { return Err("Invalid rootz URL format".into()) };
    let r = pegar(&format!("https://www.rootz.so/api/files/download-by-short/{id}"), &[("User-Agent", NAVEGADOR)])?;
    let v = r.json();
    if (200..300).contains(&r.estado) {
        let link = t(&v["data"], "url");
        return if v["success"] == true && !link.is_empty() { Ok(link.into()) } else { Err("Failed to get download URL from rootz API".into()) };
    }
    match t(&v, "error") {
        "" if r.estado == 404 => Err("File not found".into()),
        "" => r.certo().map(|_| String::new()),
        e => Err(e.into()),
    }
}

// ---- Real-Debrid ----

struct RealDebrid(String);

impl RealDebrid {
    fn pedir(&self, metodo: &str, caminho: &str, campos: &[(&str, &str)]) -> Result<Value, String> {
        let r = chamar(Pedido {
            url: &format!("https://api.real-debrid.com/rest/1.0{caminho}"),
            metodo,
            cabecalhos: &[("Authorization", &format!("Bearer {}", self.0))],
            corpo: (metodo == "POST").then(|| de_formulario(campos)).flatten(),
            so_ipv4: true,
        })?;
        if matches!(r.estado, 401 | 403) {
            return Err("download_error_real_debrid_account_not_authorized".into());
        }
        Ok(r.certo()?.json())
    }

    fn liberar(&self, link: &str) -> Result<String, String> {
        let r = self.pedir("POST", "/unrestrict/link", &[("link", link)])?;
        if t(&r, "download").is_empty() { Err("Failed to get the download link".into()) } else { Ok(endereco_limpo(t(&r, "download"))) }
    }

    fn achar(&self, uri: &str) -> Result<String, String> {
        if !uri.starts_with("magnet:") {
            return self.liberar(uri);
        }
        let codigo = codigo_do_torrent(uri).ok_or("download_error_invalid_magnet")?;
        let meus = self.pedir("GET", "/torrents", &[])?;
        let ja = meus.as_array().into_iter().flatten().find(|x| t(x, "hash").eq_ignore_ascii_case(&codigo)).map(|x| t(x, "id").to_string());
        let id = match ja {
            Some(id) => id,
            None => t(&self.pedir("POST", "/torrents/addMagnet", &[("magnet", uri)])?, "id").to_string(),
        };
        let mut info = self.pedir("GET", &format!("/torrents/info/{id}"), &[])?;
        if info["status"] == "waiting_files_selection" {
            self.pedir("POST", &format!("/torrents/selectFiles/{id}"), &[("files", "all")])?;
            info = self.pedir("GET", &format!("/torrents/info/{id}"), &[])?;
        }
        match info["links"][0].as_str() {
            Some(link) if info["status"] == "downloaded" => self.liberar(link),
            _ => Err("download_error_not_cached_on_real_debrid".into()),
        }
    }
}

/// Confere a chave e devolve a conta.
pub fn conta_do_real_debrid(chave: &str) -> Result<Value, String> {
    RealDebrid(chave.into()).pedir("GET", "/user", &[]).map_err(|e| if e.starts_with("download_error_") { "Request failed with status code 403".into() } else { e })
}

// ---- TorBox ----

fn torbox(chave: &str, uri: &str) -> Result<Parte, String> {
    let pedir = |metodo: &str, caminho: &str, corpo: Option<(String, String)>| -> Result<Value, String> {
        let r = chamar(Pedido {
            url: &format!("https://api.torbox.app/v1/api{caminho}"),
            metodo,
            cabecalhos: &[("Authorization", &format!("Bearer {chave}")), ("User-Agent", QUEM)],
            corpo,
            ..Default::default()
        })?;
        let v = r.json();
        match t(&v, "detail") {
            // O próprio serviço explica o que houve.
            motivo if !motivo.is_empty() && (r.estado >= 400 || v["success"] == false) => Err(motivo.into()),
            _ => r.certo().map(|_| v["data"].clone()),
        }
    };
    let codigo = codigo_do_torrent(uri).ok_or("download_error_invalid_magnet")?;
    let meus = pedir("GET", "/torrents/mylist", None)?;
    let (id, nome) = match meus.as_array().into_iter().flatten().find(|x| t(x, "hash").eq_ignore_ascii_case(&codigo)) {
        Some(x) => (x["id"].clone(), t(x, "name").to_string()),
        None => {
            let novo = pedir("POST", "/torrents/createtorrent", em_partes(&[("magnet", uri)]))?;
            (novo["torrent_id"].clone(), t(&novo, "name").to_string())
        }
    };
    let link = pedir("GET", &format!("/torrents/requestdl?{}", formulario(&[("token", chave), ("torrent_id", &id.to_string()), ("zip_link", "true")])), None)?;
    let url = link.as_str().filter(|l| !l.is_empty()).ok_or("download_error_not_cached_on_torbox")?.to_string();
    Ok(Parte { url, nome: Some(nome).filter(|n| !n.is_empty()).and_then(|n| caminho_seguro(&format!("{}.zip", n.replace(['/', '\\'], "_")))), ..Default::default() })
}

// ---- AllDebrid ----

struct AllDebrid(String);

impl AllDebrid {
    fn pedir(&self, url: &str, campos: &[(&str, &str)]) -> Result<Value, String> {
        let mut tentativa = 0;
        let r = loop {
            let r = chamar(Pedido { url, metodo: "POST", cabecalhos: &[("Authorization", &format!("Bearer {}", self.0))], corpo: de_formulario(campos), ..Default::default() })?;
            // Pediu para ir mais devagar.
            if !matches!(r.estado, 429 | 503) || tentativa == 5 {
                break r;
            }
            std::thread::sleep(Duration::from_secs(2 << tentativa));
            tentativa += 1;
        };
        match r.estado {
            401 | 403 => return Err("download_error_alldebrid_account_not_authorized".into()),
            429 => return Err("download_error_alldebrid_rate_limit_exceeded".into()),
            503 => return Err("download_error_alldebrid_unavailable".into()),
            _ => {}
        }
        let v = r.certo()?.json();
        if v["status"] == "error" {
            return Err(Some(t(&v["error"], "message")).filter(|m| !m.is_empty()).unwrap_or("AllDebrid API error").into());
        }
        Ok(v["data"].clone())
    }

    fn com_chave(&self, caminho: &str) -> String {
        format!("https://api.alldebrid.com/v4{caminho}?{}", formulario(&[("apikey", &self.0), ("agent", QUEM)]))
    }

    fn liberar(&self, link: &str, continuar: &dyn Fn() -> bool) -> Result<Value, String> {
        let mut r = self.pedir(&self.com_chave("/link/unlock"), &[("link", link)])?;
        if let Some(espera) = r["delayed"].as_i64().filter(|n| *n != 0) {
            // O serviço ainda está preparando o arquivo.
            for _ in 0..120 {
                esperar(5, continuar)?;
                let d = self.pedir(&self.com_chave("/link/delayed"), &[("id", &espera.to_string())])?;
                match (d["status"].as_i64(), t(&d, "link")) {
                    (Some(2), l) if !l.is_empty() => {
                        r["link"] = json!(l);
                        return Ok(r);
                    }
                    (Some(3), _) => break,
                    _ => {}
                }
            }
            return Err("Failed to get the download link".into());
        }
        if t(&r, "link").is_empty() { Err("Failed to get the download link".into()) } else { Ok(r) }
    }

    fn achar(&self, uri: &str, continuar: &dyn Fn() -> bool) -> Result<Vec<Parte>, String> {
        const NAO_TEM: &str = "download_error_not_cached_on_alldebrid";
        if !uri.starts_with("magnet:") {
            let r = self.liberar(uri, continuar)?;
            let url = endereco_limpo(t(&r, "link"));
            let nome = Some(t(&r, "filename")).filter(|n| !n.is_empty()).and_then(caminho_seguro).or_else(|| nome_do_endereco(&url));
            return Ok(vec![Parte { url, nome, tamanho: r["filesize"].as_u64(), ..Default::default() }]);
        }
        let codigo = codigo_do_torrent(uri).ok_or(NAO_TEM)?;
        let estado = |id: Option<&str>| {
            let mut campos = vec![("agent", QUEM)];
            campos.extend(id.map(|id| ("id", id)));
            self.pedir("https://api.alldebrid.com/v4.1/magnet/status", &campos).map(|v| em_lista(&v["magnets"]))
        };
        let ja = estado(None)?.iter().find(|m| t(m, "hash").eq_ignore_ascii_case(&codigo)).map(|m| m["id"].clone());
        let id = match ja {
            Some(id) => id,
            None => em_lista(&self.pedir(&self.com_chave("/magnet/upload"), &[("agent", QUEM), ("magnets[]", uri)])?["magnets"]).first().map(|m| m["id"].clone()).unwrap_or_default(),
        };
        if id.is_null() {
            return Err(NAO_TEM.into());
        }
        let id = id.to_string();
        // 4: pronto. Antes disso ainda está baixando lá; depois, deu errado.
        if let Some(situacao) = estado(Some(&id))?.first().and_then(|m| m["statusCode"].as_i64()).filter(|s| *s != 4) {
            registrar(&format!("AllDebrid: o torrent não está pronto (situação {situacao})"));
            return Err(NAO_TEM.into());
        }
        let campos = [("agent", QUEM), ("id[]", id.as_str())];
        let r = self.pedir("https://api.alldebrid.com/v4.1/magnet/files", &campos).or_else(|_| self.pedir("https://api.alldebrid.com/v4/magnet/files", &campos))?;
        let mut partes = Vec::new();
        if let Some(m) = em_lista(&r["magnets"]).first() {
            arquivos_do_alldebrid(&m["files"], "", &mut partes);
        }
        if partes.is_empty() { Err(NAO_TEM.into()) } else { Ok(partes) }
    }
}

/// O serviço manda uma lista, um item só, ou os itens numerados.
fn em_lista(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) => l.clone(),
        Value::Object(o) if o.contains_key("id") => vec![v.clone()],
        Value::Object(o) => o.values().cloned().collect(),
        _ => Vec::new(),
    }
}

fn arquivos_do_alldebrid(nos: &Value, dentro_de: &str, saida: &mut Vec<Parte>) {
    let junto = |nome: &str| if dentro_de.is_empty() { nome.to_string() } else { format!("{dentro_de}/{nome}") };
    for no in nos.as_array().into_iter().flatten() {
        let nome = t(no, "n");
        if let Some(link) = no["l"].as_str().filter(|l| !l.is_empty()) {
            let nome = if nome.is_empty() { caminho(link).last().copied().unwrap_or("file") } else { nome };
            saida.push(Parte { url: link.into(), nome: caminho_seguro(&junto(nome)), tamanho: no["s"].as_u64(), trancado: true, ..Default::default() });
        }
        if no["e"].is_array() {
            arquivos_do_alldebrid(&no["e"], &if nome.is_empty() { dentro_de.to_string() } else { junto(nome) }, saida);
        }
    }
}

/// Um item da lista do AllDebrid, na hora de baixar.
pub fn liberar(link: &str, continuar: &dyn Fn() -> bool) -> Result<String, String> {
    AllDebrid(chave("allDebridApiToken")?).liberar(link, continuar).map(|r| endereco_limpo(t(&r, "link")))
}

// ---- Premiumize ----

struct Premiumize<'a> {
    chave: String,
    continuar: &'a dyn Fn() -> bool,
}

const ACABOU: [&str; 2] = ["finished", "seeding"];
const DEU_ERRADO: [&str; 3] = ["error", "banned", "timeout"];

impl Premiumize<'_> {
    fn pedir(&self, caminho: &str, campos: &[(&str, &str)]) -> Result<Value, String> {
        let mut todos = vec![("apikey", self.chave.as_str())];
        todos.extend_from_slice(campos);
        let r = chamar(Pedido { url: &format!("https://www.premiumize.me/api{caminho}"), metodo: "POST", corpo: de_formulario(&todos), ..Default::default() })?;
        match r.estado {
            401 | 403 => return Err("download_error_premiumize_account_not_authorized".into()),
            429 => return Err("download_error_premiumize_rate_limit_exceeded".into()),
            503 => return Err("download_error_premiumize_unavailable".into()),
            _ => {}
        }
        let v = r.certo()?.json();
        if v["status"] == "success" {
            return Ok(v);
        }
        let motivo = [t(&v, "message"), t(&v, "error")].into_iter().find(|m| !m.is_empty()).unwrap_or("Premiumize API error").to_string();
        Err(motivo)
    }

    fn transferencias(&self) -> Result<Vec<Value>, String> {
        Ok(self.pedir("/transfer/list", &[])?["transfers"].as_array().cloned().unwrap_or_default())
    }

    /// Quantos arquivos há, e o endereço quando é um só.
    fn direto(&self, uri: &str) -> Result<(usize, Option<String>), String> {
        let r = match self.pedir("/transfer/directdl", &[("src", uri)]) {
            Ok(r) => r,
            // Problema da conta ou do serviço: insistir não resolve. O resto é só "não está pronto lá".
            Err(e) if e.starts_with("download_error_") => return Err(e),
            Err(e) => {
                registrar(&format!("Premiumize: {e}"));
                return Ok((0, None));
            }
        };
        let arquivos = r["content"].as_array().cloned().unwrap_or_default();
        let link = (arquivos.len() == 1).then(|| t(&arquivos[0], "link")).filter(|l| !l.is_empty()).map(endereco_limpo);
        Ok((arquivos.len(), link))
    }

    fn esta(&self, uri: &str) -> Result<Option<Value>, String> {
        let codigo = codigo_do_torrent(uri).filter(|_| uri.starts_with("magnet:"));
        Ok(self.transferencias()?.into_iter().find(|x| t(x, "src") == uri || codigo.as_ref().is_some_and(|c| t(x, "src").to_lowercase().contains(c.as_str()))))
    }

    fn esperar(&self, id: &str) -> Result<Value, String> {
        // Até meia hora.
        for _ in 0..360 {
            let Some(x) = self.transferencias()?.into_iter().find(|x| t(x, "id") == id) else { return Ok(json!({ "id": id })) };
            let situacao = t(&x, "status").to_lowercase();
            if ACABOU.contains(&situacao.as_str()) {
                return Ok(x);
            }
            if DEU_ERRADO.contains(&situacao.as_str()) {
                return Err(format!("Premiumize: {}", x["message"].as_str().unwrap_or(&situacao)));
            }
            esperar(5, self.continuar)?;
        }
        Err("Premiumize: timeout".into())
    }

    /// Faz o serviço baixar tudo e junta os arquivos num .zip.
    fn em_um_zip(&self, uri: &str) -> Result<Option<String>, String> {
        let nova = self.pedir("/transfer/create", &[("src", uri)]).ok().and_then(|r| r["id"].as_str().map(String::from));
        let mut pronta = match nova {
            Some(id) => self.esperar(&id).inspect_err(|e| registrar(e)).ok(),
            None => None,
        };
        if !(self.continuar)() {
            return Err(PAROU.into());
        }
        if pronta.is_none() {
            pronta = match self.esta(uri)? {
                Some(x) if DEU_ERRADO.contains(&t(&x, "status").to_lowercase().as_str()) => None,
                Some(x) => Some(self.esperar(t(&x, "id"))?),
                None => None,
            };
        }
        let Some(x) = pronta else { return Ok(None) };
        let campo = match (t(&x, "folder_id"), t(&x, "file_id")) {
            ("", "") => return Ok(None),
            ("", arquivo) => ("files[]", arquivo),
            (pasta, _) => ("folders[]", pasta),
        };
        let r = self.pedir("/zip/generate", &[campo])?;
        Ok(r["location"].as_str().map(String::from))
    }

    fn achar(&self, uri: &str) -> Result<String, String> {
        const NAO_TEM: &str = "download_error_not_cached_on_premiumize";
        let (quantos, link) = self.direto(uri)?;
        if let Some(link) = link {
            return Ok(link);
        }
        if quantos > 1 {
            return self.em_um_zip(uri)?.ok_or_else(|| NAO_TEM.into());
        }
        if uri.starts_with("magnet:") {
            // Demora: começa lá, e a pessoa tenta de novo depois.
            let comecou = self.pedir("/transfer/create", &[("src", uri)]).is_ok_and(|r| r["id"].is_string());
            let ja_ia = || self.esta(uri).ok().flatten().is_some_and(|x| !DEU_ERRADO.contains(&t(&x, "status").to_lowercase().as_str()));
            return Err(if comecou || ja_ia() { "download_error_premiumize_transfer_started" } else { NAO_TEM }.into());
        }
        let zip = self.em_um_zip(uri)?;
        self.direto(uri)?.1.or(zip).ok_or_else(|| NAO_TEM.into())
    }
}

// ---- achar ----

const PAROU: &str = "cancelado";

fn esperar(segundos: u64, continuar: &dyn Fn() -> bool) -> Result<(), String> {
    let inicio = Instant::now();
    while inicio.elapsed() < Duration::from_secs(segundos) {
        if !continuar() {
            return Err(PAROU.into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn chave(qual: &str) -> Result<String, String> {
    leituras::preferencias()[qual].as_str().filter(|c| !c.is_empty()).map(String::from).ok_or_else(|| "Falta entrar na conta deste serviço nos Ajustes.".into())
}

/// Os arquivos de um download. `continuar`: a pessoa ainda quer (alguns serviços demoram minutos).
pub fn achar(meio: i64, uri: &str, continuar: &dyn Fn() -> bool) -> Result<Vec<Parte>, String> {
    let url = match meio {
        PIXELDRAIN => pixeldrain(uri)?,
        DATANODES => datanodes(uri)?,
        MEDIAFIRE => mediafire(uri)?,
        FUCKINGFAST => fuckingfast(uri)?,
        ROOTZ => rootz(uri)?,
        REAL_DEBRID => RealDebrid(chave("realDebridApiToken")?).achar(uri)?,
        PREMIUMIZE => Premiumize { chave: chave("premiumizeApiToken")?, continuar }.achar(uri)?,
        TORBOX => return Ok(vec![torbox(&chave("torBoxApiToken")?, uri)?]),
        ALLDEBRID => return AllDebrid(chave("allDebridApiToken")?).achar(uri, continuar),
        // VikingFile e Hydra passam por servidores do Hydra, que a Medusa não usa.
        _ => return Err("A Medusa não baixa deste site. Escolha outra opção.".into()),
    };
    let nome = nome_do_endereco(uri).filter(|_| !uri.starts_with("magnet:")).or_else(|| nome_do_endereco(&url));
    Ok(vec![Parte { url, nome, ..Default::default() }])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn codigo_do_magnet() {
        let hex = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
        assert_eq!(codigo_do_torrent(&format!("magnet:?xt=urn:btih:{}&dn=x", hex.to_uppercase())).as_deref(), Some(hex));
        assert_eq!(codigo_do_torrent(&format!("magnet:?xt=urn%3Abtih%3A{hex}&dn=x")).as_deref(), Some(hex));
        // O mesmo código em base32.
        assert_eq!(codigo_do_torrent("magnet:?xt=urn:btih:YEX6DQDLXISUVHOJ6UM3GNNKPQJWPKEK").as_deref(), Some(hex));
        assert_eq!(codigo_do_torrent("magnet:?dn=x"), None);
    }

    #[test]
    fn enderecos() {
        assert_eq!(caminho("https://a.b/u/abc?x=1#y/z"), ["u", "abc"]);
        assert!(caminho("https://a.b").is_empty());
        assert_eq!(endereco_limpo("https%3A%2F%2Fa.b%2Fc%20d.rar"), "https://a.b/c d.rar");
        assert_eq!(endereco_limpo("https://a.b/c%20d.rar?s=a%2Bb"), "https://a.b/c%20d.rar?s=a%2Bb");
        assert!(pixeldrain("https://pixeldrain.com/l/abc").is_err());
        assert!(rootz("https://www.rootz.so/x/abc").is_err());
    }

    #[test]
    fn pagina_do_mediafire() {
        assert_eq!(link_do_mediafire(r#"<a href="https://download1500.mediafire.com/abc/Jogo.rar">"#).as_deref(), Some("https://download1500.mediafire.com/abc/Jogo.rar"));
        assert_eq!(link_do_mediafire(r#"<a href='//www.mediafire.com/file/x/Jogo.rar/file?dkey=abc&r=1'>"#).as_deref(), Some("https://www.mediafire.com/file/x/Jogo.rar/file?dkey=abc&r=1"));
        assert_eq!(link_do_mediafire("<html>nada</html>"), None);
    }

    #[test]
    fn lista_do_alldebrid() {
        let mut partes = Vec::new();
        arquivos_do_alldebrid(&json!([{ "n": "Jogo", "e": [{ "n": "a.rar", "s": 5, "l": "https://x/f/1" }, { "n": "Extra", "e": [{ "n": "../b.bin", "l": "https://x/f/2" }] }] }]), "", &mut partes);
        let nomes: Vec<_> = partes.iter().map(|p| p.nome.clone().unwrap()).collect();
        assert_eq!(nomes, ["Jogo/a.rar", "Jogo/Extra/b.bin"]);
        assert!(partes.iter().all(|p| p.trancado) && partes[0].tamanho == Some(5));
    }
}
