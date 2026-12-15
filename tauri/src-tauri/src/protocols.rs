//! Endereços próprios da interface (iguais aos protocol.handle de src/main/index.ts):
//!  • local:<caminho>         → arquivo do PC (capas, ícones e logos personalizados);
//!  • gradient:<css>          → imagem SVG com um degradê (capas geradas).
//! No Windows o WebView2 só aceita esquemas próprios como http://<nome>.localhost/, então
//! medusa-window.js troca "local:X" por "http://local.localhost/<X codificado>".

use std::borrow::Cow;
use std::path::PathBuf;

use percent_encoding::percent_decode_str;
use tauri::http::{Request, Response, StatusCode};

fn decode(value: &str) -> String {
    percent_decode_str(value).decode_utf8_lossy().into_owned()
}

fn payload(uri_path: &str) -> String {
    decode(uri_path.trim_start_matches('/'))
}

fn mime(path: &PathBuf) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("avif") => "image/avif",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn respond(status: StatusCode, content_type: &str, body: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-cache")
        .body(Cow::Owned(body))
        .unwrap()
}

/// Só imagens, vídeos e sons são servidos à interface. Sem esta conferência, qualquer página ou tema com um
/// endereço "local:" podia ler arquivos da pasta de dados (inclusive o rclone.conf, com a conta do Drive).
/// Ícones de emulador às vezes vêm sem extensão: para esses vale o começo do arquivo.
fn is_media(path: &PathBuf, bytes: &[u8]) -> bool {
    let kind = mime(path);
    if kind.starts_with("image/") || kind.starts_with("video/") || kind.starts_with("audio/") {
        return true;
    }
    kind == "application/octet-stream"
        && [&b"\x89PNG\r\n"[..], b"\xFF\xD8\xFF", b"GIF8", b"BM", b"\x00\x00\x01\x00"]
            .iter()
            .any(|start| bytes.starts_with(start))
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]))
}

/// Endereço de rede (\\servidor\pasta): abrir um manda o usuário e a senha cifrada do Windows ao servidor.
fn is_network_path(text: &str) -> bool {
    text.starts_with("\\\\") || text.starts_with("//") || text.starts_with("\\/") || text.starts_with("/\\")
}

/// Identificador da versão do arquivo (tamanho + data de modificação): com ele o WebView2 confirma
/// que a imagem não mudou (304) sem o arquivo ser lido de novo. Continua "no-cache" (sempre
/// confere), então uma capa trocada no mesmo caminho aparece na hora, como antes.
fn etag(meta: &std::fs::Metadata) -> String {
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("\"{:x}-{:x}\"", meta.len(), modified)
}

/// Chamado fora da thread principal (protocolo assíncrono, ver main.rs): ler capas do disco não
/// segura mais a janela, a bandeja nem as respostas da interface.
pub fn local(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    // O texto depois de "local:" chega codificado uma vez (medusa-window.js) e, como no Electron
    // (decodeURI), pode trazer outra camada de %XX.
    let raw = payload(request.uri().path());
    let mut text = decode(&raw);
    if text.starts_with("file:///") {
        text = text.trim_start_matches("file:///").to_string();
    }
    // "/C:/Jogos/capa.png" → "C:/Jogos/capa.png"
    if cfg!(windows) && text.len() > 3 && text.starts_with('/') && text.as_bytes()[2] == b':' {
        text.remove(0);
    }
    if is_network_path(&text) {
        return respond(StatusCode::FORBIDDEN, "text/plain", b"forbidden".to_vec());
    }
    let path = PathBuf::from(&text);
    let tag = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| etag(&m));
    if let Some(tag) = &tag {
        let unchanged = request
            .headers()
            .get("If-None-Match")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(',').any(|item| item.trim() == tag));
        if unchanged {
            return Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header("ETag", tag.as_str())
                .header("Access-Control-Allow-Origin", "*")
                .header("Cache-Control", "no-cache")
                .body(Cow::Owned(Vec::new()))
                .unwrap();
        }
    }
    match std::fs::read(&path) {
        Ok(bytes) if !is_media(&path, &bytes) => respond(StatusCode::FORBIDDEN, "text/plain", b"forbidden".to_vec()),
        Ok(bytes) => {
            let mut response = respond(StatusCode::OK, mime(&path), bytes);
            if let Some(tag) = tag.and_then(|t| t.parse().ok()) {
                response.headers_mut().insert("ETag", tag);
            }
            response
        }
        Err(_) => respond(StatusCode::NOT_FOUND, "text/plain", b"not found".to_vec()),
    }
}

fn escape_attr(value: &str) -> String {
    value.chars().filter(|c| !matches!(c, '<' | '>' | '"' | '\'' | '&')).collect()
}

pub fn gradient(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let css = decode(&payload(request.uri().path()));
    let mut direction = "45deg".to_string();
    let mut color1 = "#4a90e2".to_string();
    let mut color2 = "#7b68ee".to_string();
    if let Some(content) = css.strip_prefix("linear-gradient(").and_then(|c| c.strip_suffix(')')) {
        let parts: Vec<&str> = content.split(',').map(str::trim).collect();
        if parts.len() >= 3 {
            direction = parts[0].to_string();
            color1 = escape_attr(parts[1]);
            color2 = escape_attr(parts[2]);
        }
    }
    let (mut x1, mut y1, mut x2, mut y2) = ("0%", "0%", "100%", "100%");
    match direction.as_str() {
        "to right" => y2 = "0%",
        "to bottom" => x2 = "0%",
        "45deg" => {
            y1 = "100%";
            y2 = "0%";
        }
        "225deg" => {
            x1 = "100%";
            x2 = "0%";
        }
        "315deg" => {
            x1 = "100%";
            y1 = "100%";
            x2 = "0%";
            y2 = "0%";
        }
        _ => {}
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><defs><linearGradient id="grad" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"><stop offset="0%" style="stop-color:{color1};stop-opacity:1" /><stop offset="100%" style="stop-color:{color2};stop-opacity:1" /></linearGradient></defs><rect width="100%" height="100%" fill="url(#grad)" /></svg>"#
    );
    respond(StatusCode::OK, "image/svg+xml", svg.into_bytes())
}
