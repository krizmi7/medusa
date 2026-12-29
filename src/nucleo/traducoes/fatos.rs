//! Loja e versão de um jogo instalado, lidas da pasta dele (sem alterar nada).

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::regras::{do_achado, regra, tem};

pub fn nome(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn nomes_em(pasta: &Path) -> Vec<String> {
    std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

/// Pastas que guardam vários jogos ou o sistema: nunca são "a pasta do jogo".
pub fn compartilhada(pasta: &Path) -> bool {
    pasta.parent().is_none()
        || tem(regra!(r"^(?:program files(?: \(x86\))?|users|windows|system32|appdata|programdata|steamapps|common|desktop|documents|downloads|games|jogos|área de trabalho|documentos|home|drive_c|mnt|media)$", "i"), &nome(pasta))
}

/// Da pasta que só guarda o executável para a do jogo.
pub fn subir(comeco: &Path) -> Option<PathBuf> {
    let so_do_programa = regra!(r"^(?:bin|binaries|system|release|retail|shipping|exe|(?:bin_?)?(?:x64|x86|win32|win64|32|64)(?:_?(?:master|release|retail|shipping))?|wingdk)$", "i");
    let mut pasta = comeco;
    while let Some(acima) = pasta.parent().filter(|a| tem(so_do_programa, &nome(pasta)) && !compartilhada(a)) {
        pasta = acima;
    }
    // Unreal: <jogo>/<Projeto>/Binaries/Win64, com a pasta Engine ao lado do projeto.
    if let Some(acima) = pasta.parent().filter(|a| pasta != comeco && !compartilhada(a) && a.join("Engine").exists()) {
        pasta = acima;
    }
    (!compartilhada(pasta)).then(|| pasta.to_path_buf())
}

pub fn loja(raiz: &Path, programa: &Path) -> Option<&'static str> {
    let nomes: Vec<String> = nomes_em(raiz).into_iter().chain(nomes_em(programa.parent().unwrap_or(raiz))).map(|n| n.to_lowercase()).collect();
    let ha = |r: &regress::Regex| nomes.iter().any(|n| tem(r, n));
    if ha(regra!(r"^goggame-\d+\.(?:info|hashdb|ico|dll)$|^galaxy(?:64)?\.dll$")) {
        return Some("GOG");
    }
    if ha(regra!(r"^\.egstore$|^eossdk-win\d+-shipping\.dll$")) && !ha(regra!("^steam_api")) {
        return Some("Epic Games");
    }
    if ha(regra!(r"^microsoftgame\.config$|^appxmanifest\.xml$")) {
        return Some("Microsoft");
    }
    if ha(regra!(r"^(?:uplay_r\d*_loader(?:64)?|upc_r2_loader(?:64)?)\.dll$")) {
        return Some("Ubisoft");
    }
    let da_steam = programa.to_string_lossy().to_lowercase().contains("/steamapps/common/");
    (da_steam || ha(regra!(r"^(?:steam_api(?:64)?|steamclient(?:64)?)\.dll$|^libsteam_api\.so$|^steam_appid\.txt$|^(?:steam_emu|smartsteamemu)\.ini$|^steam_settings$|_install\.vdf$"))).then_some("Steam")
}

/// Versão numérica gravada no .exe (VS_FIXEDFILEINFO): a do arquivo e a do produto.
pub fn versoes_do_programa(programa: &Path) -> Vec<String> {
    const FIM: u64 = 32 * 1024 * 1024;
    let ler = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(programa)?;
        let tamanho = f.metadata()?.len();
        f.seek(SeekFrom::Start(tamanho.saturating_sub(FIM)))?;
        let mut d = Vec::new();
        f.read_to_end(&mut d)?;
        Ok(d)
    };
    let Ok(d) = ler() else { return Vec::new() };
    let Some(em) = memchr::memmem::rfind(&d, &[0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]).filter(|em| em + 24 <= d.len()) else { return Vec::new() };
    let numero = |i: usize| u32::from_le_bytes(d[em + i..em + i + 4].try_into().unwrap());
    let mut saida: Vec<String> = Vec::new();
    for i in [8, 16] {
        let (a, b) = (numero(i), numero(i + 4));
        let mut v = format!("{}.{}.{}.{}", a >> 16, a & 0xffff, b >> 16, b & 0xffff);
        while let Some(s) = v.strip_suffix(".0") {
            v = s.to_string();
        }
        if v.contains('.') && !saida.contains(&v) {
            saida.push(v);
        }
    }
    saida
}

/// "Jogo v1.2.3 [grupo]" → 1.2.3
pub fn versoes_no_nome(nome: &str) -> Vec<String> {
    regra!(r"(?:^|[\s._([-])v\.?\s?(\d+(?:\.\d+)+)", "i").find_iter(nome).filter_map(|m| do_achado(&m, nome, 1).map(String::from)).collect()
}

/// O arquivo com este caminho, sem ligar para maiúsculas: os pacotes são feitos para o Windows, onde "Data" e "data" são a
/// mesma pasta. O que não existe fica como veio.
pub fn no_disco(pasta: &Path, relativo: &str) -> PathBuf {
    let mut aqui = pasta.to_path_buf();
    let exato = pasta.join(relativo);
    if exato.exists() {
        return exato;
    }
    for parte in relativo.split('/').filter(|p| !p.is_empty()) {
        let deste_jeito = aqui.join(parte);
        aqui = if parte == ".." || parte == "." || deste_jeito.exists() {
            deste_jeito
        } else {
            let minusculo = parte.to_lowercase();
            nomes_em(&aqui).into_iter().find(|n| n.to_lowercase() == minusculo).map_or(deste_jeito, |n| aqui.join(n))
        };
    }
    aqui
}
