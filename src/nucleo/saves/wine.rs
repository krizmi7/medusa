//! Os saves de um jogo de Windows vistos como o Windows os veria. O Proton guarda cada jogo num "prefixo": uma pasta com um
//! Windows em miniatura (drive_c, usuário steamuser). O pacote que vai para o Google Drive é escrito com caminhos do Windows,
//! no formato "simple" do Ludusavi: a Medusa do Windows lê e grava o mesmo pacote. As mesmas regras de libre/wine-space.cjs.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::nucleo::util;

/// (tipo da pasta, caminho), na ordem em que são procuradas.
pub type Raizes = Vec<(String, String)>;

/// Os nomes de uma pasta, em ordem. O que não dá para ler fica vazio.
pub fn nomes(pasta: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    l.sort_unstable();
    l
}

/// Pastas onde os jogos de Windows gravam, dentro do prefixo (caminhos do Linux).
#[derive(Clone, Debug, Default)]
pub struct Pastas {
    /// Um jogo de Windows: neste PC ou no prefixo do Proton.
    pub wine: bool,
    pub roaming: PathBuf,
    pub local: PathBuf,
    pub low: PathBuf,
    pub documentos: PathBuf,
    pub salvos: PathBuf,
    pub publicos: Option<PathBuf>,
    pub programas: Option<PathBuf>,
}

impl Pastas {
    /// As deste Windows, onde a pessoa as deixou.
    #[cfg(windows)]
    pub fn deste_pc() -> Pastas {
        use windows_sys::Win32::UI::Shell::*;
        let casa = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let achar = |qual, padrao: &str| crate::pastas::do_windows(qual).unwrap_or_else(|| casa.join(padrao));
        Pastas {
            wine: true,
            roaming: achar(&FOLDERID_RoamingAppData, "AppData\\Roaming"),
            local: achar(&FOLDERID_LocalAppData, "AppData\\Local"),
            low: achar(&FOLDERID_LocalAppDataLow, "AppData\\LocalLow"),
            documentos: achar(&FOLDERID_Documents, "Documents"),
            salvos: achar(&FOLDERID_SavedGames, "Saved Games"),
            publicos: Some(crate::pastas::do_windows(&FOLDERID_PublicDocuments).unwrap_or_else(|| "C:\\Users\\Public\\Documents".into())),
            programas: Some(crate::pastas::do_windows(&FOLDERID_ProgramData).unwrap_or_else(|| "C:\\ProgramData".into())),
        }
    }

    #[cfg(any(not(windows), test))]
    pub fn do_prefixo(prefixo: &Path) -> Pastas {
        // O Proton usa sempre "steamuser"; o Wine comum, o nome da conta.
        let usuarios = prefixo.join("drive_c/users");
        let achados: Vec<String> = nomes(&usuarios).into_iter().filter(|n| !n.eq_ignore_ascii_case("public") && usuarios.join(n).is_dir()).collect();
        let casa = usuarios.join(if achados.is_empty() || achados.iter().any(|n| n == "steamuser") { "steamuser" } else { &achados[0] });
        Pastas {
            wine: true,
            roaming: casa.join("AppData/Roaming"),
            local: casa.join("AppData/Local"),
            low: casa.join("AppData/LocalLow"),
            documentos: casa.join("Documents"),
            salvos: casa.join("Saved Games"),
            publicos: Some(prefixo.join("drive_c/users/Public/Documents")),
            programas: Some(prefixo.join("drive_c/ProgramData")),
        }
    }

    /// Com os nomes que vão no pacote, e os caminhos do Windows.
    pub fn para_o_pacote(&self, espaco: &Espaco) -> Raizes {
        let mut r = Raizes::new();
        let mut por = |nome: &str, p: Option<&PathBuf>| {
            if let Some(p) = p {
                r.push((nome.into(), espaco.no_windows(p)));
            }
        };
        por("roaming", Some(&self.roaming));
        por("local", Some(&self.local));
        por("low", Some(&self.low));
        por("documents", Some(&self.documentos));
        por("savedGames", Some(&self.salvos));
        por("publicDocuments", self.publicos.as_ref());
        por("programData", self.programas.as_ref());
        r
    }
}

/// Simplifica um caminho do Windows, como o `path.win32.normalize`.
pub fn normal(caminho: &str) -> String {
    let c = caminho.replace('/', "\\");
    let com_letra = c.len() >= 2 && c.as_bytes()[0].is_ascii_alphabetic() && c.as_bytes()[1] == b':';
    let (disco, resto) = if com_letra { c.split_at(2) } else { ("", c.as_str()) };
    let mut partes: Vec<&str> = Vec::new();
    for p in resto.split('\\') {
        match p {
            "" | "." => {}
            ".." => drop(partes.pop()),
            p => partes.push(p),
        }
    }
    format!("{disco}\\{}", partes.join("\\"))
}

/// No Windows, os caminhos do pacote já são os deste PC.
#[cfg(windows)]
#[derive(Clone, Debug)]
pub struct Espaco;

#[cfg(windows)]
impl Espaco {
    pub fn novo(_prefixo: &Path) -> Espaco {
        Espaco
    }

    pub fn no_windows(&self, arquivo: &Path) -> String {
        normal(&arquivo.to_string_lossy())
    }

    pub fn neste_pc(&self, arquivo: &str) -> Result<PathBuf, String> {
        let inteiro = normal(arquivo);
        let disco = inteiro.get(..3).filter(|d| d.as_bytes()[1] == b':' && Path::new(d).exists());
        if disco.is_none() {
            return Err(format!("Pasta sem equivalente neste PC: {arquivo}"));
        }
        Ok(PathBuf::from(inteiro))
    }
}

/// Tradução de caminhos: C: é o drive_c do prefixo e Z: é o Linux inteiro, como no Wine.
#[cfg(not(windows))]
#[derive(Clone, Debug)]
pub struct Espaco {
    disco: String,
}

#[cfg(not(windows))]
impl Espaco {
    pub fn novo(prefixo: &Path) -> Espaco {
        Espaco { disco: util::juntar(&prefixo.to_string_lossy(), "drive_c") }
    }

    pub fn no_windows(&self, arquivo: &Path) -> String {
        let inteiro = util::juntar(&arquivo.to_string_lossy(), "");
        let dentro = inteiro.strip_prefix(&self.disco).filter(|r| r.is_empty() || r.starts_with('/'));
        match dentro {
            Some(r) => format!("C:\\{}", r.trim_start_matches('/').replace('/', "\\")),
            None => format!("Z:\\{}", inteiro.trim_start_matches('/').replace('/', "\\")),
        }
    }

    pub fn neste_pc(&self, arquivo: &str) -> Result<PathBuf, String> {
        let inteiro = normal(arquivo);
        let base = match inteiro.get(..3).map(str::to_uppercase).as_deref() {
            Some("C:\\") => &self.disco,
            Some("Z:\\") => "/",
            _ => return Err(format!("Pasta sem equivalente neste PC: {arquivo}")),
        };
        // Acha cada parte sem ligar para maiúsculas, como o Windows. O que não existe fica como foi pedido.
        let mut atual = PathBuf::from(base);
        for parte in inteiro[3..].split('\\').filter(|p| !p.is_empty()) {
            let exato = atual.join(parte);
            if exato.exists() {
                atual = exato;
                continue;
            }
            let minusculo = parte.to_lowercase();
            let nome = nomes(&atual).into_iter().find(|n| n.to_lowercase() == minusculo);
            atual = atual.join(nome.as_deref().unwrap_or(parte));
        }
        Ok(atual)
    }
}

/// Onde cada emulador da Steam guarda o "Steam Cloud" do jogo, pelo número dele.
pub fn pastas_dos_emuladores(appids: &[String], p: &Pastas) -> Vec<PathBuf> {
    let vazio = PathBuf::new();
    let (publicos, programas) = (p.publicos.as_ref().unwrap_or(&vazio), p.programas.as_ref().unwrap_or(&vazio));
    let mut saida = Vec::new();
    for id in appids.iter().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) {
        saida.extend([
            p.roaming.join(format!("Goldberg SteamEmu Saves/{id}/remote")),
            p.roaming.join(format!("GSE Saves/{id}/remote")),
            p.roaming.join(format!("SmartSteamEmu/{id}/remote")),
            p.roaming.join(format!("Steam/CODEX/{id}/remote")),
            p.roaming.join(format!("EMPRESS/remote/{id}")),
            publicos.join(format!("Steam/CODEX/{id}/remote")),
            publicos.join(format!("Steam/RUNE/{id}/remote")),
            publicos.join(format!("EMPRESS/{id}/remote")),
            publicos.join(format!("OnlineFix/{id}/Saves")),
            p.documentos.join(format!("SKIDROW/{id}/SteamEmu/remote")),
            p.documentos.join(format!("Player/{id}/SteamEmu/remote")),
            p.local.join(format!("SKIDROW/{id}/SteamEmu/remote")),
            programas.join(format!("Steam/RLD!/{id}/remote")),
            programas.join(format!("Steam/Player/{id}/remote")),
            programas.join(format!("Steam/dodi/{id}/remote")),
        ]);
    }
    saida
}

/// Pastas de um pacote vindo do Windows que as versões de lá não escrevem, mas dão para saber: a de documentos públicos é
/// igual em qualquer PC. Sem ela, o save de um emulador não teria para onde voltar no Linux.
pub fn completar(mut raizes: Raizes) -> Raizes {
    if !raizes.iter().any(|(n, _)| n == "publicDocuments") {
        raizes.retain(|(n, _)| n != "programData");
        raizes.push(("publicDocuments".into(), "C:\\Users\\Public\\Documents".into()));
        raizes.push(("programData".into(), "C:\\ProgramData".into()));
    }
    raizes
}

static NOME_RUIM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[<>:"|?*\\\x00-\x1f]|[ .]$"#).unwrap());

/// Escreve em `pasta` o pacote de saves. Devolve se havia o que guardar.
/// `registro`: o arquivo do Ludusavi com a parte do save que fica no Registro do Windows, e o código dele.
pub fn escrever_pacote(pasta: &Path, titulo: &str, arquivos: &[PathBuf], espaco: &Espaco, registro: Option<(PathBuf, String)>) -> Result<bool, String> {
    let ruim = |c: char| "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20;
    let mut nome: String = titulo.chars().map(|c| if ruim(c) { '_' } else { c }).collect();
    let certo = nome.trim_end_matches([' ', '.']).len();
    if certo < nome.len() {
        nome.truncate(certo);
        nome.push('_');
    }
    let destino = pasta.join(nome);
    let mut lista: Vec<PathBuf> = arquivos.iter().map(|a| PathBuf::from(util::juntar(&a.to_string_lossy(), ""))).collect();
    lista.sort();
    lista.dedup();
    let (mut mapa, mut discos) = (Map::new(), Map::new());
    for arquivo in lista {
        let mut de = match std::fs::File::open(&arquivo) {
            Ok(a) => a,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Não foi possível ler {}: {e}", arquivo.display())),
        };
        if !cfg!(windows) && arquivo.to_string_lossy()[1..].split('/').any(|p| NOME_RUIM.is_match(p)) {
            return Err(format!("Nome de arquivo que o Windows não aceita: {}", arquivo.file_name().unwrap_or_default().to_string_lossy()));
        }
        let original = espaco.no_windows(&arquivo);
        let disco = format!("drive-{}", &original[..1]);
        discos.insert(disco.clone(), json!(original[..2]));
        let para = original[3..].split('\\').fold(destino.join(disco), |p, parte| p.join(parte));
        let feito = (|| -> std::io::Result<(String, u64)> {
            std::fs::create_dir_all(para.parent().unwrap())?;
            let mut para = std::fs::File::create(&para)?;
            let (mut conta, mut total, mut pedaco) = (sha1_smol::Sha1::new(), 0, vec![0u8; 256 * 1024]);
            loop {
                let n = de.read(&mut pedaco)?;
                if n == 0 {
                    return Ok((conta.digest().to_string(), total));
                }
                conta.update(&pedaco[..n]);
                para.write_all(&pedaco[..n])?;
                total += n as u64;
            }
        })();
        let (hash, tamanho) = feito.map_err(|e| format!("Não foi possível copiar {}: {e}", arquivo.display()))?;
        mapa.insert(original.replace('\\', "/"), json!({ "hash": hash, "size": tamanho }));
    }
    if mapa.is_empty() && registro.is_none() {
        return Ok(false);
    }
    std::fs::create_dir_all(&destino).map_err(|e| e.to_string())?;
    let codigo = match registro {
        Some((arquivo, codigo)) => std::fs::copy(&arquivo, destino.join(arquivo.file_name().unwrap_or("registry.reg".as_ref()))).map(|_| json!(codigo)).map_err(|e| e.to_string())?,
        None => Value::Null,
    };
    // JSON também é YAML: o Ludusavi e a Medusa do Windows leem os dois.
    let mapeamento: Value = json!({
        "name": titulo, "drives": discos,
        "backups": [{ "name": ".", "when": util::agora_iso(), "os": "windows", "files": mapa, "registry": { "hash": codigo }, "children": [] }],
    });
    std::fs::write(destino.join("mapping.yaml"), serde_json::to_vec_pretty(&mapeamento).unwrap()).map_err(|e| e.to_string())?;
    Ok(true)
}
