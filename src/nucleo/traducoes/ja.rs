//! O jogo instalado já está em português? Vale para traduções postas fora da Medusa: por instalador, à mão ou já embutidas no
//! jogo baixado. Só lê. Nenhum jogo é tratado à parte.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::fatos;
use super::regras::{decompor, regra, tem};

struct Arquivo {
    /// A partir da pasta do jogo, com "/".
    nome: String,
    tamanho: u64,
    mudou: i64,
}

fn arquivos(raiz: &Path) -> Vec<Arquivo> {
    // Cópias de segurança, inclusive as da própria Medusa, e o que não é do jogo.
    let fora = regra!(r"^(?:\.medusa-traducao|.*backup.*|_?commonredist|_?redist(?:ributables?)?|directx|node_modules)$", "i");
    let (mut lista, mut faltam) = (Vec::new(), VecDeque::from([String::new()]));
    while let Some(pasta) = faltam.pop_front().filter(|_| lista.len() < 30_000) {
        for e in std::fs::read_dir(raiz.join(&pasta)).into_iter().flatten().flatten() {
            let Ok(tipo) = e.file_type() else { continue };
            let so = e.file_name().to_string_lossy().into_owned();
            let nome = if pasta.is_empty() { so.clone() } else { format!("{pasta}/{so}") };
            if tipo.is_file() {
                if let Ok(m) = e.metadata() {
                    lista.push(Arquivo { nome, tamanho: m.len(), mudou: m.mtime() * 1000 + m.mtime_nsec() / 1_000_000 });
                }
            } else if tipo.is_dir() && !tem(fora, &so) {
                faltam.push_back(nome);
            }
        }
    }
    lista
}

const E_TRADUCAO: &str = r"tradu[çc](?:[ãa]o|[õo]es)|dublagem|(?<![a-z])pt[-_ ]?br(?![a-z])";

/// O nome do que foi instalado, no registro de desinstalação do Inno Setup.
fn nome_instalado(a: &Path) -> Option<String> {
    let mut d = [0u8; 320];
    let mut f = std::fs::File::open(a).ok()?;
    let mut n = 0;
    while let Ok(l @ 1..) = f.read(&mut d[n..]) {
        n += l;
    }
    if !d.starts_with(b"Inno Setup Uninstall Log") {
        return None;
    }
    let campo = d[192..].split(|b| *b == 0).next()?;
    let texto = std::str::from_utf8(campo).map(String::from).unwrap_or_else(|_| campo.iter().map(|b| *b as char).collect());
    Some(texto.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
}

fn simples(nome: &str) -> String {
    decompor(nome).chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn criado(p: &Path) -> Option<std::time::SystemTime> {
    let m = std::fs::metadata(p).ok()?;
    m.created().or_else(|_| m.modified()).ok()
}

/// Equipes cujos instaladores guardam o desinstalador em Arquivos de Programas/<equipe>/<jogo>.
fn desinstalador_da_equipe(raiz: &Path, nomes: &[String], pastas: &[PathBuf]) -> bool {
    let procurados: HashSet<String> = nomes.iter().map(|n| simples(n)).filter(|n| !n.is_empty()).collect();
    let Some(instalado) = criado(raiz) else { return false };
    for base in pastas {
        for equipe in ["Tribo Gamer", "GameVicio", "Central de Traduções"] {
            let casa = base.join(equipe);
            for jogo in fatos::nomes_em(&casa).into_iter().filter(|n| procurados.contains(&simples(n))) {
                let achado = fatos::nomes_em(&casa.join(&jogo)).into_iter().find(|n| tem(regra!(r"^desinst.*\.exe$", "i"), n));
                // Mais velho que a pasta: de uma instalação anterior do jogo, não diz nada sobre esta.
                if achado.and_then(|a| criado(&casa.join(&jogo).join(a))).is_some_and(|q| q >= instalado) {
                    return true;
                }
            }
        }
    }
    false
}

// ---- frases em português dentro dos arquivos ----

fn e_letra(c: Option<&u8>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphabetic() || *c >= 0xc0)
}

/// O maior número de "não" e "você" que aparece numa mesma codificação. Só existem em português e aparecem em qualquer jogo
/// traduzido; procurar os bytes serve também para formatos que a Medusa não conhece, desde que não estejam compactados.
pub fn contar_portugues(d: &[u8]) -> usize {
    type Dois = [(&'static [u8], &'static [u8]); 2];
    const LATINO: Dois = [(b"n", b"\xe3o"), (b"voc", b"\xea")];
    const UTF8: Dois = [(b"n", b"\xc3\xa3o"), (b"voc", b"\xc3\xaa")];
    const LARGO: Dois = [(b"n\0", b"\xe3\0o\0"), (b"v\0o\0c\0", b"\xea\0")];
    [(1, LATINO), (1, UTF8), (2, LARGO)]
        .iter()
        .map(|(largura, palavras)| {
            let mut n = 0;
            for (comeco, fim) in palavras {
                for em in memchr::memmem::find_iter(d, fim) {
                    let Some(de) = em.checked_sub(comeco.len()) else { continue };
                    let palavra = &d[de..em];
                    let certa = palavra[1..] == comeco[1..] && palavra[0].eq_ignore_ascii_case(&comeco[0]);
                    n += (certa && !e_letra(de.checked_sub(*largura).and_then(|i| d.get(i))) && !e_letra(d.get(em + fim.len()))) as usize;
                }
            }
            n
        })
        .max()
        .unwrap_or(0)
}

fn tem_portugues(raiz: &Path, lista: &[Arquivo]) -> bool {
    // Programas, imagens, sons, avisos de quem distribuiu e licenças em vários idiomas.
    let nao = regra!(r"\.(?:exe|dll|so|pdb|mo|qm|cat|png|jpe?g|bmp|tga|dds|gif|ico|wav|ogg|mp3|wma|fsb|bnk|wem|bik|bk2|usm|wmv|avi|mp4|webm|ogv|ttf|otf|zip|rar|7z|cso|spv)$|(?:^|\/)[^/]*(?:eula|licen[cs]e|licen[cç]a|privacy|unins|leia.?me|read.?me|credit|cr.dito|notas)[^/]*$|(?:^|\/)(?:pt[-_](?:br|pt))\.pak$", "i");
    // Onde é mais provável que as frases estejam.
    let provavel = regra!(r"lang|locali|text|msg|messag|string|subtit|dialog|script|engl|portug|brazil|(?:^|[/_.-])(?:en|us|pt|br|int)(?:[/_.-]|$)", "i");
    let mut candidatos: Vec<(bool, &Arquivo)> = lista.iter().filter(|a| a.tamanho > 200 && !tem(nao, &a.nome)).map(|a| (!tem(provavel, &a.nome), a)).collect();
    candidatos.sort_by_key(|(longe, a)| (*longe, a.tamanho));
    let (mut resta, mut achados, mut pedaco) = (256i64 * 1024 * 1024, 0, vec![0u8; 4 * 1024 * 1024]);
    for (_, a) in candidatos {
        if resta <= 0 {
            break;
        }
        let Ok(mut f) = std::fs::File::open(raiz.join(&a.nome)) else { continue };
        loop {
            let mut n = 0;
            while n < pedaco.len() {
                match f.read(&mut pedaco[n..]) {
                    Ok(l @ 1..) => n += l,
                    _ => break,
                }
            }
            resta -= n as i64;
            achados += contar_portugues(&pedaco[..n]);
            if achados >= 30 {
                return true;
            }
            if n < pedaco.len() || resta <= 0 {
                break;
            }
        }
    }
    false
}

pub struct Pergunta {
    pub raiz: PathBuf,
    /// Nomes do jogo: na biblioteca, na loja e no site.
    pub nomes: Vec<String>,
    /// A loja diz que o jogo já vem em português: textos em português não provam uma tradução.
    pub oficial: bool,
    /// Arquivos de Programas do prefixo do jogo.
    pub programas: Vec<PathBuf>,
}

fn procurar(p: &Pergunta, lista: &[Arquivo]) -> Option<Value> {
    let e_traducao = regra!(E_TRADUCAO, "i");
    for a in lista.iter().filter(|a| tem(regra!(r"(?:^|\/)unins\d+\.dat$", "i"), &a.nome)) {
        if let Some(n) = nome_instalado(&p.raiz.join(&a.nome)).filter(|n| tem(e_traducao, n)) {
            return Some(json!({ "kind": "instalador", "name": n }));
        }
    }
    // Ícone do instalador do Central de Traduções e desinstaladores de tradução.
    let marcas = regra!(r"(?:^|\/)(?:logo-ct\.ico|desinst[^/]*tradu[^/]*\.exe|central de tradu[^/]*\.url)$", "i");
    if lista.iter().any(|a| tem(marcas, &a.nome)) || desinstalador_da_equipe(&p.raiz, &p.nomes, &p.programas) {
        return Some(json!({ "kind": "instalador", "name": null }));
    }
    if p.oficial {
        return None;
    }
    if tem(e_traducao, &fatos::nome(&p.raiz)) || p.nomes.iter().any(|n| tem(e_traducao, n)) {
        return Some(json!({ "kind": "nome", "name": null }));
    }
    tem_portugues(&p.raiz, lista).then(|| json!({ "kind": "textos", "name": null }))
}

/// Nada: nenhum sinal de que já esteja em português. Só procura de novo quando algo na pasta muda.
pub fn sinal(p: &Pergunta) -> Option<Value> {
    static SABIDOS: Mutex<Option<HashMap<PathBuf, (String, Option<Value>)>>> = Mutex::new(None);
    let lista = arquivos(&p.raiz);
    let selo = json!([lista.len(), lista.iter().map(|a| a.tamanho).sum::<u64>(), lista.iter().map(|a| a.mudou).max(), p.nomes, p.oficial]).to_string();
    if let Some((s, r)) = SABIDOS.lock().unwrap().get_or_insert_default().get(&p.raiz) {
        if *s == selo {
            return r.clone();
        }
    }
    let r = procurar(p, &lista);
    SABIDOS.lock().unwrap().get_or_insert_default().insert(p.raiz.clone(), (selo, r.clone()));
    r
}
