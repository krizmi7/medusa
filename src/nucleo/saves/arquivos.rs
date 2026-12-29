//! O pacote de saves por dentro: ler, comparar e aplicar neste PC sem nunca perder o que estava aqui.
//! As mesmas regras de libre/save-files.cjs.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};
use sha2::Digest;

use super::wine::{normal, Raizes};
use crate::nucleo::util;

#[derive(Clone, Debug, Default)]
pub struct Arquivo {
    /// Caminho do Windows no PC de onde veio.
    pub original: String,
    pub hash: String,
    /// A cópia dentro do pacote.
    pub fonte: PathBuf,
    /// Para onde vai neste PC (caminho do Windows).
    pub destino: String,
}

#[derive(Clone, Debug, Default)]
pub struct Pacote {
    pub arquivos: Vec<Arquivo>,
    pub raizes: Option<Raizes>,
    pub registro: Option<String>,
}

pub type Chaves = BTreeMap<String, String>;

static PARTE_RUIM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)[<>:"|?*\x00-\x1f]|[ .]$|^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:\.|$)"#).unwrap());

fn tem_disco(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

pub fn caminho_do_windows(c: &str) -> Result<String, String> {
    if !tem_disco(c) || c.replace('/', "\\")[3..].split('\\').any(|p| !p.is_empty() && PARTE_RUIM.is_match(p)) {
        return Err("O backup contém um caminho do Windows inválido.".into());
    }
    Ok(normal(c))
}

/// O que sobra do caminho depois da pasta, sem ligar para maiúsculas.
pub fn relativo(pasta: &str, arquivo: &str) -> Option<String> {
    let mut partes = arquivo.split('\\');
    for p in pasta.trim_end_matches('\\').split('\\') {
        if partes.next()?.to_lowercase() != p.to_lowercase() {
            return None;
        }
    }
    let resto = partes.collect::<Vec<_>>().join("\\");
    (!resto.is_empty()).then_some(resto)
}

/// Pacotes antigos não dizem as pastas: saem do próprio caminho, quando é de um usuário do Windows.
pub fn raizes_antigas(arquivo: &str) -> Raizes {
    let mut p = arquivo.split('\\');
    let (Some(disco), Some(usuarios), Some(nome), Some(_)) = (p.next(), p.next(), p.next(), p.next()) else { return Raizes::new() };
    if disco.len() != 2 || !usuarios.eq_ignore_ascii_case("users") || nome.is_empty() {
        return Raizes::new();
    }
    let casa = format!("{disco}\\{usuarios}\\{nome}");
    [("roaming", "AppData\\Roaming"), ("local", "AppData\\Local"), ("low", "AppData\\LocalLow"), ("documents", "Documents"), ("savedGames", "Saved Games")]
        .map(|(n, c)| (n.to_string(), format!("{casa}\\{c}")))
        .into()
}

/// Um arquivo comum, sem seguir atalhos.
fn e_arquivo(a: &Path) -> bool {
    std::fs::symlink_metadata(a).is_ok_and(|m| m.is_file())
}

pub fn ler_pacote(pasta: &Path, titulo: &str) -> Result<Pacote, String> {
    let mut achados = Vec::new();
    for e in std::fs::read_dir(pasta).map_err(|e| e.to_string())?.flatten() {
        let mapa = e.path().join("mapping.yaml");
        if !e.file_type().is_ok_and(|t| t.is_dir()) || !e_arquivo(&mapa) {
            continue;
        }
        let texto = std::fs::read_to_string(&mapa).map_err(|e| e.to_string())?;
        let m: Value = serde_yaml_ng::from_str(&texto).map_err(|_| "O backup do jogo não pôde ser lido.")?;
        if m["name"] == titulo {
            achados.push((m, e.path()));
        }
    }
    let [(mapa, dir)] = &achados[..] else { return Err("O backup do jogo não pôde ser identificado.".into()) };
    let versoes = mapa["backups"].as_array().map(Vec::as_slice).unwrap_or_default();
    let versao = match versoes {
        [v] if v["name"] == "." && v["children"].as_array().is_none_or(Vec::is_empty) && v["os"] == "windows" => v,
        _ => return Err("Este formato de backup precisa ser restaurado pelo Ludusavi.".into()),
    };
    let meta = pasta.join("hydralivre.json");
    let dados: Value = if e_arquivo(&meta) {
        serde_json::from_slice(&std::fs::read(&meta).map_err(|e| e.to_string())?).map_err(|_| "Metadados de backup inválidos.")?
    } else {
        Value::Null
    };
    if !dados.is_null() && (dados["title"] != titulo || dados["version"] != 1) {
        return Err("Metadados de backup inválidos.".into());
    }
    let mut arquivos = Vec::new();
    for (arquivo, valor) in versao["files"].as_object().into_iter().flatten() {
        let original = caminho_do_windows(arquivo)?;
        let hash = valor["hash"].as_str().unwrap_or("").to_lowercase();
        let disco = mapa["drives"].as_object().into_iter().flatten().find(|(_, r)| r.as_str().is_some_and(|r| r.eq_ignore_ascii_case(&original[..2])));
        let disco = disco.map(|(d, _)| d).filter(|d| d.len() == 7 && d[..6].eq_ignore_ascii_case("drive-") && d.as_bytes()[6].is_ascii_alphabetic());
        let (Some(disco), true) = (disco, hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())) else {
            return Err("Mapeamento de arquivo inválido.".into());
        };
        let fonte = original[3..].split('\\').fold(dir.join(disco), |p, parte| p.join(parte));
        arquivos.push(Arquivo { original, hash, fonte, destino: String::new() });
    }
    Ok(Pacote {
        arquivos,
        raizes: dados["roots"].as_object().map(|r| r.iter().filter_map(|(n, p)| Some((n.clone(), p.as_str().filter(|p| !p.is_empty())?.to_string()))).collect()),
        registro: versao["registry"]["hash"].as_str().map(String::from),
    })
}

/// Decide para onde cada arquivo do pacote vai neste PC. Um que não tem destino seguro impede tudo.
pub fn planejar(p: &Pacote, raizes: &Raizes, permitir: &dyn Fn(&str, &str) -> bool, existentes: &HashSet<String>) -> Result<Pacote, String> {
    let mut vistos = HashSet::new();
    let mut arquivos = Vec::with_capacity(p.arquivos.len());
    for a in &p.arquivos {
        let de = super::wine::completar(p.raizes.clone().unwrap_or_else(|| raizes_antigas(&a.original)));
        let mut candidatos = Vec::new();
        for (tipo, destino) in raizes {
            let Some((_, raiz)) = de.iter().find(|(t, _)| t == tipo) else { continue };
            let raiz = caminho_do_windows(raiz)?;
            if let Some(r) = relativo(&raiz, &a.original) {
                candidatos.push((tipo, normal(&format!("{}\\{r}", caminho_do_windows(destino)?)), r, raiz.len()));
            }
        }
        candidatos.sort_by(|a, b| b.3.cmp(&a.3));
        let certo = candidatos.into_iter().find(|(tipo, alvo, r, _)| *tipo == "custom" || permitir(tipo, r) || existentes.contains(&alvo.to_lowercase()));
        // Um pacote antigo ainda serve para um arquivo que já existe neste lugar.
        let destino = certo.map(|c| c.1).or_else(|| existentes.contains(&a.original.to_lowercase()).then(|| a.original.clone()));
        let Some(destino) = destino else {
            return Err(format!("Pasta local não validada para {}. Escolha a pasta de saves do jogo na aba Saves.", a.original));
        };
        if !vistos.insert(destino.to_lowercase()) {
            return Err("Dois arquivos do backup apontam para o mesmo destino.".into());
        }
        arquivos.push(Arquivo { destino, ..a.clone() });
    }
    Ok(Pacote { arquivos, raizes: None, registro: p.registro.clone() })
}

/// Ordem de texto do JavaScript.
fn como_js(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Um código que muda se qualquer arquivo, ou o lugar dele, mudar.
pub fn digital(p: &Pacote) -> String {
    let mut linhas: Vec<(String, &str)> =
        p.arquivos.iter().map(|a| ((if a.destino.is_empty() { &a.original } else { &a.destino }).to_lowercase(), a.hash.as_str())).collect();
    linhas.sort_by(|a, b| como_js(&format!("{},{}", a.0, a.1), &format!("{},{}", b.0, b.1)));
    hex(&sha2::Sha256::digest(json!([linhas, p.registro]).to_string()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash_do_arquivo(a: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(a).map_err(|e| format!("{}: {e}", a.display()))?;
    let (mut conta, mut pedaco) = (sha1_smol::Sha1::new(), vec![0u8; 256 * 1024]);
    loop {
        match f.read(&mut pedaco).map_err(|e| format!("{}: {e}", a.display()))? {
            0 => return Ok(conta.digest().to_string()),
            n => conta.update(&pedaco[..n]),
        }
    }
}

/// O código da pasta inteira, igual ao que as outras versões da Medusa calculam.
pub fn hash_da_pasta(raiz: &Path) -> Result<String, String> {
    fn visitar(pasta: &Path, relativo: &str, conta: &mut sha2::Sha256) -> Result<(), String> {
        let mut nomes: Vec<String> = Vec::new();
        for e in std::fs::read_dir(pasta).map_err(|e| e.to_string())? {
            nomes.push(e.map_err(|e| e.to_string())?.file_name().to_string_lossy().into_owned());
        }
        nomes.sort_by(|a, b| como_js(a, b));
        for nome in nomes {
            let (p, r) = (pasta.join(&nome), if relativo.is_empty() { nome.clone() } else { format!("{relativo}/{nome}") });
            let tipo = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if tipo.is_dir() {
                visitar(&p, &r, conta)?;
                continue;
            }
            if !tipo.is_file() {
                return Err("Arquivo especial no backup".into());
            }
            conta.update(json!(r).to_string());
            let mut f = std::fs::File::open(&p).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, conta).map_err(|e| e.to_string())?;
            conta.update(b"\0");
        }
        Ok(())
    }
    let mut conta = sha2::Sha256::new();
    visitar(raiz, "", &mut conta)?;
    Ok(hex(&conta.finalize()))
}

/// Chave que não muda quando o jogo é movido ou reinstalado: tipo da pasta e o caminho dentro dela ("install:saves/1.sav").
pub fn chave_portatil(original: &str, raizes: &Raizes) -> String {
    let mut melhor: Option<(String, String, usize)> = None;
    for (tipo, pasta) in raizes {
        let Ok(raiz) = caminho_do_windows(pasta) else { continue };
        if let Some(r) = relativo(&raiz, original) {
            if melhor.as_ref().is_none_or(|m| raiz.len() > m.2) {
                melhor = Some((tipo.clone(), r, raiz.len()));
            }
        }
    }
    match melhor {
        Some((tipo, r, _)) => format!("{tipo}:{}", r.to_lowercase().replace('\\', "/")),
        None => format!("abs:{}", original.to_lowercase()),
    }
}

pub fn chaves(arquivos: &[Arquivo], raizes: Option<&Raizes>) -> Chaves {
    arquivos.iter().map(|a| (raizes.map_or_else(|| chave_portatil(&a.original, &raizes_antigas(&a.original)), |r| chave_portatil(&a.original, r)), a.hash.clone())).collect()
}

type NestePc<'a> = &'a dyn Fn(&str) -> Result<PathBuf, String>;

fn pasta_de(alvo: &str) -> &str {
    alvo.rsplit_once('\\').map_or(alvo, |(p, _)| p)
}

/// O destino é um arquivo comum (ou nada), em pastas de verdade. Devolve se ele já existe.
fn conferir_destino(alvo: &str, neste_pc: NestePc) -> Result<bool, String> {
    let existe = match std::fs::symlink_metadata(neste_pc(alvo)?) {
        Ok(m) if !m.is_file() => return Err(format!("Destino de save inválido: {alvo}")),
        Ok(_) => true,
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => false,
        Err(e) => return Err(e.to_string()),
    };
    let mut pasta = pasta_de(alvo);
    while pasta.len() > 2 {
        if std::fs::metadata(neste_pc(pasta)?).is_ok_and(|m| !m.is_dir()) {
            return Err(format!("A pasta do save contém um destino inválido: {pasta}"));
        }
        pasta = pasta_de(pasta);
    }
    Ok(existe)
}

/// Troca o arquivo de uma vez: ou fica o antigo inteiro, ou o novo inteiro.
fn trocar(fonte: &Path, alvo: &Path) -> Result<(), String> {
    let parcial = alvo.with_file_name(format!(".hydralivre-{}", util::codigo_novo()));
    let r = std::fs::copy(fonte, &parcial).and_then(|_| std::fs::File::options().write(true).open(&parcial)?.sync_all()).and_then(|_| crate::so::renomear(&parcial, alvo));
    if r.is_err() {
        let _ = std::fs::remove_file(&parcial);
    }
    r.map_err(|e| format!("Não foi possível gravar {}: {e}", alvo.display()))
}

/// Aplica o plano. Antes de tocar em qualquer save, guarda uma cópia dele em `guarda`; se algo falhar no meio, desfaz tudo.
pub fn aplicar(
    plano: &Pacote,
    atual: &Pacote,
    guarda: &Path,
    parado: &dyn Fn() -> Result<bool, String>,
    conferir: &mut dyn FnMut() -> Result<String, String>,
    neste_pc: NestePc,
) -> Result<String, String> {
    if plano.arquivos.is_empty() {
        return Err("O backup não contém arquivos que possam ser aplicados automaticamente.".into());
    }
    if crate::teste::copia() && plano.arquivos.iter().any(|a| !a.destino.contains("Medusa Conferencia Teste")) {
        return Err("cópia de teste: os saves de verdade não são mudados".into());
    }
    struct Mudanca<'a> {
        arquivo: &'a Arquivo,
        antes: Option<String>,
        copia: PathBuf,
    }
    let agora = |alvo: &str| -> Result<Option<String>, String> { if conferir_destino(alvo, neste_pc)? { hash_do_arquivo(&neste_pc(alvo)?).map(Some) } else { Ok(None) } };
    let deste_pc: HashMap<String, &str> = atual.arquivos.iter().map(|a| (a.original.to_lowercase(), a.hash.as_str())).collect();
    let mut mudancas: Vec<Mudanca> = Vec::new();
    for arquivo in &plano.arquivos {
        if hash_do_arquivo(&arquivo.fonte)? != arquivo.hash {
            return Err("Um arquivo do backup está corrompido.".into());
        }
        let antes = agora(&arquivo.destino)?;
        if antes.as_deref() != deste_pc.get(&arquivo.destino.to_lowercase()).copied() {
            return Err("O save local mudou durante a sincronização. Tente novamente.".into());
        }
        if antes.as_deref() != Some(&arquivo.hash) {
            mudancas.push(Mudanca { arquivo, antes, copia: guarda.join(mudancas.len().to_string()) });
        }
    }
    if mudancas.is_empty() {
        return conferir();
    }
    std::fs::create_dir_all(guarda).map_err(|e| e.to_string())?;
    for m in mudancas.iter().filter(|m| m.antes.is_some()) {
        if m.copia.exists() {
            return Err("A cópia de recuperação já existe.".into());
        }
        std::fs::copy(neste_pc(&m.arquivo.destino)?, &m.copia).map_err(|e| e.to_string())?;
        if Some(hash_do_arquivo(&m.copia)?) != m.antes {
            return Err("O save mudou enquanto a cópia de recuperação era criada.".into());
        }
    }
    let lista: Vec<Value> = mudancas
        .iter()
        .map(|m| json!({ "destino": m.arquivo.destino, "copia": m.antes.as_ref().map(|_| m.copia.file_name().unwrap_or_default().to_string_lossy().into_owned()) }))
        .collect();
    std::fs::write(guarda.join("arquivos.json"), serde_json::to_vec_pretty(&lista).unwrap()).map_err(|e| e.to_string())?;

    let mut feitas = 0;
    let resultado = (|| {
        if !parado()? {
            return Err("Feche o jogo antes de restaurar o save.".to_string());
        }
        for m in &mudancas {
            let alvo = &m.arquivo.destino;
            std::fs::create_dir_all(neste_pc(pasta_de(alvo))?).map_err(|e| e.to_string())?;
            if agora(alvo)? != m.antes {
                return Err("O save local mudou antes de aplicar o backup.".into());
            }
            trocar(&m.arquivo.fonte, &neste_pc(alvo)?)?;
            feitas += 1;
            if hash_do_arquivo(&neste_pc(alvo)?)? != m.arquivo.hash {
                return Err("O arquivo restaurado não corresponde ao backup.".into());
            }
        }
        conferir()
    })();
    let Err(erro) = resultado else { return resultado };
    let mut faltou = false;
    for m in mudancas[..feitas].iter().rev() {
        let desfazer = || -> Result<(), String> {
            let alvo = neste_pc(&m.arquivo.destino)?;
            if agora(&m.arquivo.destino)?.as_deref() != Some(&m.arquivo.hash) {
                return Err("mudou".into());
            }
            if m.antes.is_none() { std::fs::remove_file(alvo).map_err(|e| e.to_string()) } else { trocar(&m.copia, &alvo) }
        };
        faltou |= desfazer().is_err();
    }
    Err(if faltou { format!("A restauração foi interrompida ({erro}). Cópias para recuperação em {}", guarda.display()) } else { erro })
}
