//! As postagens do Central de Traduções (centraldetraducoes.net.br), lidas do feed público do próprio site. Nada é copiado nem
//! hospedado: a Medusa guarda os dados da postagem, mostra os créditos e baixa do endereço que ela indica.

use serde_json::{json, Value};

use super::regras::{do_achado, grupo, regra, tem, trocar, trocar_com, trocar_um};

pub const SITE: &str = "https://www.centraldetraducoes.net.br";
/// Senha pública dos pacotes, escrita em todas as postagens.
const SENHA: &str = "centraldetraducoes.net.br";

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn letra(codigo: Option<u32>) -> String {
    codigo.and_then(char::from_u32).unwrap_or('\u{fffd}').to_string()
}

fn sem_codigos(texto: &str) -> String {
    trocar_com(regra!(r"&(?:#(\d+)|#x([\da-f]+)|(\w+));", "i"), texto, |m| {
        if let Some(d) = do_achado(m, texto, 1) {
            return letra(d.parse().ok());
        }
        if let Some(h) = do_achado(m, texto, 2) {
            return letra(u32::from_str_radix(h, 16).ok());
        }
        match do_achado(m, texto, 3).unwrap_or("").to_lowercase().as_str() {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" => " ",
            "ndash" => "–",
            "mdash" => "—",
            _ => &texto[m.range()],
        }
        .to_string()
    })
}

fn linhas(html: &str) -> Vec<String> {
    let s = trocar(regra!(r"<(script|style)[\s\S]*?<\/\1>", "i"), html, "");
    let s = trocar(regra!(r"<br\s*\/?>|<\/(?:li|p|div|h\d|ul|ol)>", "i"), &s, "\n");
    let s = sem_codigos(&trocar(regra!(r"<[^>]+>"), &s, ""));
    s.split('\n').map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect()
}

/// Só o repositório oficial do site: um endereço diferente na postagem abre no navegador da pessoa.
fn arquivo(href: &str) -> Option<Value> {
    let url = sem_codigos(href);
    let url = url.trim();
    let resto = url.strip_prefix("https://huggingface.co")?;
    let caminho = resto.split(['?', '#']).next()?;
    if !caminho.starts_with("/CentralDeTraducoes/") || !tem(regra!(r"\.(?:rar|zip|7z)$", "i"), caminho) {
        return None;
    }
    let partes: Vec<String> = caminho.split('/').map(|p| percent_encoding::percent_decode_str(p).decode_utf8().map(|p| p.into_owned()).unwrap_or(p.into())).collect();
    let equipe = partes.iter().find(|p| tem(regra!(r"^TRADUÇÕES ", "i"), p)).map(|p| p.chars().skip(10).collect::<String>().to_uppercase()).unwrap_or_default();
    let equipe = match equipe.as_str() {
        "CDT" => json!("Central de Traduções"),
        "TG" => json!("Tribo Gamer"),
        "GV" => json!("GameVicio"),
        "SCUMMBR" => json!("ScummBR"),
        _ => Value::Null,
    };
    let nome = trocar_um(regra!(r"\.\w+$"), partes.last()?, "");
    // Como o new URL(): espaços e letras com acento viram %xx.
    const FORA: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS.add(b' ').add(b'"').add(b'<').add(b'>');
    Some(json!({ "url": percent_encoding::utf8_percent_encode(url, FORA).to_string(), "name": trocar_um(regra!(r"\s*\[CentralDeTraducoes\.net\.br\]", "i"), &nome, ""), "team": equipe }))
}

fn data(texto: &str) -> Option<String> {
    let m = regra!(r"(\d{1,2})\/(\d{1,2})\/(\d{4})").find(texto)?;
    let g = |n| do_achado(&m, texto, n).unwrap_or("");
    Some(format!("{}-{:0>2}-{:0>2}", g(3), g(2), g(1)))
}

/// Sem data de lançamento: o mês em que a postagem nasceu, que faz parte do endereço dela.
fn data_da_postagem(link: &str) -> Option<String> {
    let m = regra!(r"\/(\d{4})\/(\d{2})\/").find(link)?;
    Some(format!("{}-{}-01", do_achado(&m, link, 1)?, do_achado(&m, link, 2)?))
}

/// Uma postagem → tradução para PC; nada para consoles e postagens fora do padrão.
pub fn ler(postagem: &Value) -> Option<Value> {
    let titulo = sem_codigos(t(&postagem["title"]["$t"])).split_whitespace().collect::<Vec<_>>().join(" ");
    let m = regra!(r"^(Tradução \+ Dublagem|Dublagem \+ Tradução|Tradução|Dublagem)\s+(?:d[aeo]s?\s+)?(.+?)\s*[–—-]\s*PC\s*\[(PT-BR|PT-PT)\]", "i").find(&titulo)?;
    let link = postagem["link"].as_array()?.iter().find(|l| l["rel"] == "alternate").map(|l| t(&l["href"]))?;
    let html = t(&postagem["content"]["$t"]);
    let linhas = linhas(html);
    let campo = |r: &regress::Regex| linhas.iter().find_map(|l| r.find(l).map(|m| l[m.end()..].trim().to_string())).unwrap_or_default();

    let mut notas: Vec<&String> = Vec::new();
    if let Some(i) = linhas.iter().position(|l| tem(regra!(r"^Observaç(?:ão|ões)\s*:", "i"), l)) {
        for l in &linhas[i + 1..] {
            if tem(regra!(r"^(?:Senha para Descompactar|DOWNLOAD|Cr[eé]ditos)", "i"), l) || notas.len() == 12 {
                break;
            }
            if l.encode_utf16().count() > 3 {
                notas.push(l);
            }
        }
    }
    let equipes: Vec<&str> = linhas.iter().filter_map(|l| grupo(regra!(r"^Cr[eé]ditos\s+(.+?)\s*:$", "i"), l, 1)).collect();
    let pessoas = campo(regra!(r"^Tradutor(?:\(es\)|es)?\s*:", "i"));
    let creditos: Vec<String> = [equipes.join(", "), pessoas].into_iter().filter(|c| !c.is_empty()).collect();
    let mut arquivos: Vec<Value> = Vec::new();
    for a in regra!(r#"href\s*=\s*(?:"([^"]*)"|'([^']*)')"#, "i").find_iter(html) {
        if let Some(a) = do_achado(&a, html, 1).or(do_achado(&a, html, 2)).and_then(arquivo) {
            match arquivos.iter_mut().find(|x| x["url"] == a["url"]) {
                Some(x) => *x = a,
                None => arquivos.push(a),
            }
        }
    }

    let rotulo = do_achado(&m, &titulo, 1)?;
    let jogo = do_achado(&m, &titulo, 2)?;
    let adicional = regra!(r"\((?:DLC|Expans[aã]o)\)\s*$", "i");
    let lancada = linhas.iter().find(|l| tem(regra!(r"^Lançamento\s*:", "i"), l)).and_then(|l| data(l)).or_else(|| data_da_postagem(link));
    let revista = linhas.iter().filter(|l| tem(regra!(r"^(?:Lançamento|Atualização)\s*:", "i"), l)).filter_map(|l| data(l)).chain(data_da_postagem(link)).max();
    let senha = campo(regra!(r"^Senha para Descompactar\s*:", "i"));
    Some(json!({
        "id": postagem["id"]["$t"],
        "title": titulo,
        "game": trocar_um(adicional, jogo, "").trim(),
        "kind": if rotulo.contains('+') { "texto-dublagem" } else if rotulo.to_lowercase().starts_with("dublagem") { "dublagem" } else { "texto" },
        "language": if do_achado(&m, &titulo, 3)?.eq_ignore_ascii_case("PT-PT") { "pt-PT" } else { "pt-BR" },
        "addon": tem(adicional, jogo),
        "version": campo(regra!(r"^Versão\s*:", "i")),
        "supported": campo(regra!(r"^Versão Suportada\s*:", "i")),
        "sourceLanguage": campo(regra!(r"^Idioma Suportado\s*:", "i")),
        "size": campo(regra!(r"^Tamanho\s*:", "i")),
        "released": lancada,
        "revised": revista,
        "updated": postagem["updated"]["$t"],
        "link": link.strip_prefix("http:").map_or(link.to_string(), |r| format!("https:{r}")),
        "credits": creditos.join(" · "),
        "notes": notas,
        "password": if senha.is_empty() { SENHA } else { &senha },
        "files": arquivos,
    }))
}
