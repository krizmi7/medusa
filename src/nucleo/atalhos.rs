//! Arquivos .desktop (ícone no menu, links medusa://, iniciar com o sistema, atalhos dos jogos) e atalhos na Steam. Seguem a
//! especificação do freedesktop, então valem para qualquer distribuição.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use super::{banco, leituras, partidas, proton, rede, util, vitrine};
use crate::motor::{motor, registrar};
use crate::sistema;

const ENTRADA: &str = "medusa.desktop";
const PROTOCOLO: &str = "x-scheme-handler/medusa";

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

fn pasta_do_sistema(variavel: &str, padrao: &str) -> PathBuf {
    std::env::var_os(variavel).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| motor().pastas.casa.join(padrao))
}

/// Texto de uma linha do arquivo: "\" e quebras de linha têm significado próprio.
fn texto(v: &str) -> String {
    v.replace('\\', "\\\\").replace(['\r', '\n'], " ").trim().to_string()
}

/// Argumento do Exec: entre aspas, com os sinais do terminal escapados e "%" dobrado.
fn argumento(v: &str) -> String {
    let mut saida = String::from("\"");
    for c in v.chars() {
        if "\"`$\\".contains(c) {
            saida.push('\\');
        }
        saida.push(c);
        if c == '%' {
            saida.push('%');
        }
    }
    saida.push('"');
    texto(&saida)
}

fn entrada(linhas: &[(&str, String)]) -> String {
    let corpo: String = linhas.iter().filter(|(_, v)| !v.is_empty()).map(|(c, v)| format!("{c}={v}\n")).collect();
    format!("[Desktop Entry]\nType=Application\n{corpo}")
}

/// Só grava quando muda: o menu do sistema não é refeito a cada abertura.
fn gravar(arquivo: &Path, dados: &[u8], modo: u32) -> std::io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    if std::fs::read(arquivo).is_ok_and(|d| d == dados) {
        return Ok(false);
    }
    util::gravar_arquivo(arquivo, dados)?;
    std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(modo))?;
    Ok(true)
}

fn programa() -> String {
    motor().pastas.programa.to_string_lossy().into_owned()
}

/// Modo portátil (medusa-portatil.txt): nada fora da pasta. E nem durante o desenvolvimento.
fn pode() -> bool {
    std::env::var_os("APPIMAGE").is_some() && !motor().pastas.programa.with_file_name("medusa-portatil.txt").exists()
}

/// Ícone no menu, links medusa:// e "iniciar com o sistema". Refeito sozinho se o arquivo da Medusa mudar de lugar.
pub fn integrar() {
    if !pode() {
        return;
    }
    let r = || -> std::io::Result<()> {
        let sozinha = pasta_do_sistema("XDG_CONFIG_HOME", ".config").join("autostart").join(ENTRADA);
        if let Ok(antes) = std::fs::read_to_string(&sozinha) {
            iniciar_junto(true, antes.lines().any(|l| l.starts_with("Exec=") && l.ends_with(" --hidden")))?;
        }
        let dados = pasta_do_sistema("XDG_DATA_HOME", ".local/share");
        gravar(&dados.join("icons/hicolor/512x512/apps/medusa.png"), &std::fs::read(motor().pastas.recursos.join("icon.png"))?, 0o644)?;
        let menu = dados.join("applications");
        let mudou = gravar(
            &menu.join(ENTRADA),
            entrada(&[
                ("Name", "Medusa".into()),
                ("Comment", "Launcher de jogos".into()),
                ("Comment[en]", "Game launcher".into()),
                ("Exec", format!("{} %u", argumento(&programa()))),
                ("TryExec", texto(&programa())),
                ("Icon", "medusa".into()),
                ("Terminal", "false".into()),
                ("Categories", "Game;".into()),
                ("MimeType", format!("{PROTOCOLO};")),
                ("StartupWMClass", "medusa".into()),
            ])
            .as_bytes(),
            0o644,
        )?;
        if mudou {
            // Podem não existir: sem eles, o ícone e os links aparecem mais tarde.
            for (nome, args) in [("update-desktop-database", vec!["-q".to_string(), menu.to_string_lossy().into_owned()]), ("xdg-mime", vec!["default".into(), ENTRADA.into(), PROTOCOLO.into()])] {
                let mut c = Command::new(nome);
                sistema::ambiente_original(&mut c);
                let _ = c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
        Ok(())
    };
    if let Err(e) = r() {
        registrar(&format!("ícone do menu não criado: {e}"));
    }
}

/// "Iniciar com o sistema".
pub fn iniciar_junto(sim: bool, minimizada: bool) -> std::io::Result<()> {
    let arquivo = pasta_do_sistema("XDG_CONFIG_HOME", ".config").join("autostart").join(ENTRADA);
    if !sim {
        return match std::fs::remove_file(arquivo) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let abrir = format!("{}{}", argumento(&programa()), if minimizada { " --hidden" } else { "" });
    let linhas = [("Name", "Medusa".into()), ("Exec", abrir), ("TryExec", texto(&programa())), ("Icon", "medusa".into()), ("Terminal", "false".into())];
    gravar(&arquivo, entrada(&linhas).as_bytes(), 0o644).map(|_| ())
}

// ---- atalho de um jogo ----

/// Uma imagem de um endereço (da internet ou uma cópia da Medusa).
fn baixar(url: &str) -> Option<Vec<u8>> {
    match url.strip_prefix("local:") {
        Some(arquivo) => std::fs::read(percent_encoding::percent_decode_str(arquivo).decode_utf8_lossy().as_ref()).or_else(|_| std::fs::read(arquivo)).ok(),
        None if url.starts_with("http") => rede::bytes(url, 20, 32 * 1024 * 1024).ok(),
        None => None,
    }
}

/// O ícone do jogo em PNG quadrado: é o que os menus e as áreas de trabalho esperam.
fn icone(chave: &str, opcoes: &[&str]) -> Option<PathBuf> {
    for url in opcoes.iter().filter(|u| !u.is_empty()) {
        let nome = sha1_smol::Sha1::from(*url).digest().to_string();
        let arquivo = motor().pastas.dados.join("Assets").join(chave.replace([':', '/'], "-")).join(format!("icon-{}.png", &nome[..16]));
        if arquivo.exists() {
            return Some(arquivo);
        }
        let Some(imagem) = baixar(url).and_then(|d| crate::imagens::decifrar(&d)) else { continue };
        let mut png = std::io::Cursor::new(Vec::new());
        let quadrada = imagem.resize_to_fill(256, 256, image::imageops::FilterType::CatmullRom).into_rgba8();
        if quadrada.write_to(&mut png, image::ImageFormat::Png).is_ok() && util::gravar_arquivo(&arquivo, png.get_ref()).is_ok() {
            return Some(arquivo);
        }
    }
    None
}

fn ficha(jogo: &Value) -> Value {
    leituras::ficha(t(jogo, "objectId"), t(jogo, "shop")).unwrap_or_else(|| vitrine::jogo::buscar_capas(t(jogo, "objectId")))
}

/// Atalho do jogo na área de trabalho.
pub fn do_jogo(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return Err("Could not find this game in your library.".into());
    }
    let ficha = ficha(&jogo);
    let imagem = icone(chave, &[t(&jogo, "customIconUrl"), t(&ficha, "iconUrl"), t(&jogo, "iconUrl"), t(&ficha, "coverImageUrl")]);
    let nome = t(&jogo, "title").replace(['/', '\0', '\n', '\r'], " ").trim().trim_start_matches('.').to_string();
    let nome = if nome.is_empty() { t(&jogo, "objectId").to_string() } else { nome };
    let abrir = format!("medusa://run?shop={}&objectId={}", rede::no_endereco(t(&jogo, "shop")), rede::no_endereco(t(&jogo, "objectId")));
    let area = motor().pastas.da_pessoa()["desktop"].as_str().map(PathBuf::from).ok_or("área de trabalho não achada")?;
    let linhas = [
        ("Name", texto(&nome)),
        ("Exec", format!("{} {}", argumento(&programa()), argumento(&abrir))),
        ("Icon", texto(&imagem.map_or("medusa".into(), |i| i.to_string_lossy().into_owned()))),
        ("Terminal", "false".into()),
        ("Categories", "Game;".into()),
    ];
    // Executável: é assim que KDE, GNOME e outros aceitam abrir pela área de trabalho.
    gravar(&area.join(format!("{nome}.desktop")), entrada(&linhas).as_bytes(), 0o755).map_err(|e| e.to_string())?;
    Ok(json!(true))
}

/// O jogo de um link "medusa://run?…" (o que os atalhos abrem).
pub fn jogo_do_link(url: &str) -> Option<String> {
    let (_, busca) = url.strip_prefix("medusa://run").or_else(|| url.strip_prefix("hydralauncher://run"))?.split_once('?')?;
    let campo = |nome: &str| {
        busca.split('&').find_map(|p| p.strip_prefix(nome)?.strip_prefix('=')).map(|v| percent_encoding::percent_decode_str(&v.replace('+', " ")).decode_utf8_lossy().into_owned()).filter(|v| !v.is_empty())
    };
    let chave = format!("{}:{}", campo("shop")?, campo("objectId")?);
    // Uma entrada repetida que foi juntada a outra: abre a que ficou.
    let jogo = banco::pegar(banco::JOGOS, &chave);
    let ficou = t(&jogo, "libreUnitedInto");
    let vale = jogo["isDeleted"] == true && !ficou.is_empty() && banco::pegar(banco::JOGOS, ficou)["isDeleted"] == false;
    Some(if vale { ficou.into() } else { chave })
}

// ---- atalhos na Steam ----

/// Onde cada atalho começa e termina no arquivo da Steam, e o número dele. O formato: 0 abre um grupo, 1 é texto, 2 é número e
/// 8 fecha o grupo. Nada: o arquivo não é o esperado, e não se mexe nele.
fn partes(dados: &[u8]) -> Option<(Vec<(usize, usize, Option<u32>, String)>, usize)> {
    let mut i = 0;
    let texto = |i: &mut usize| -> Option<String> {
        let fim = *i + dados.get(*i..)?.iter().position(|b| *b == 0)?;
        let t = String::from_utf8_lossy(&dados[*i..fim]).into_owned();
        *i = fim + 1;
        Some(t)
    };
    if *dados.first()? != 0 {
        return None;
    }
    i += 1;
    if !texto(&mut i)?.eq_ignore_ascii_case("shortcuts") {
        return None;
    }
    let mut atalhos = Vec::new();
    loop {
        let comeco = i;
        match *dados.get(i)? {
            8 => return Some((atalhos, i)),
            0 => {}
            _ => return None,
        }
        i += 1;
        texto(&mut i)?;
        let (mut fundo, mut appid, mut nome) = (1, None, String::new());
        while fundo > 0 {
            let tipo = *dados.get(i)?;
            i += 1;
            if tipo == 8 {
                fundo -= 1;
                continue;
            }
            let campo = texto(&mut i)?;
            match tipo {
                0 => fundo += 1,
                1 => {
                    let valor = texto(&mut i)?;
                    if fundo == 1 && campo.eq_ignore_ascii_case("appname") {
                        nome = valor;
                    }
                }
                2 => {
                    let n = u32::from_le_bytes(dados.get(i..i + 4)?.try_into().ok()?);
                    i += 4;
                    if fundo == 1 && campo.eq_ignore_ascii_case("appid") {
                        appid = Some(n);
                    }
                }
                7 => i += 8,
                _ => return None,
            }
        }
        atalhos.push((comeco, i, appid, nome));
    }
}

const VAZIO: &[u8] = b"\0shortcuts\0\x08\x08";

fn com_mais_um(dados: &[u8], campos: &[u8]) -> Option<Vec<u8>> {
    let dados = if dados.is_empty() { VAZIO } else { dados };
    let (atalhos, fim) = partes(dados)?;
    let mut novo = dados[..fim].to_vec();
    novo.push(0);
    novo.extend(atalhos.len().to_string().bytes());
    novo.push(0);
    novo.extend(campos);
    novo.push(8);
    novo.extend(&dados[fim..]);
    Some(novo)
}

/// Sem os atalhos com este número. Os outros ficam byte a byte como estavam, só com a ordem refeita.
fn sem_este(dados: &[u8], appid: u32) -> Option<Vec<u8>> {
    let (atalhos, fim) = partes(dados)?;
    if !atalhos.iter().any(|a| a.2 == Some(appid)) {
        return None;
    }
    let mut novo = dados[..atalhos[0].0].to_vec();
    for (n, (de, ate, ..)) in atalhos.iter().filter(|a| a.2 != Some(appid)).enumerate() {
        let depois_do_nome = de + 1 + dados[de + 1..].iter().position(|b| *b == 0)? + 1;
        novo.push(0);
        novo.extend(n.to_string().bytes());
        novo.push(0);
        novo.extend(&dados[depois_do_nome..*ate]);
    }
    novo.extend(&dados[fim..]);
    Some(novo)
}

fn crc32(dados: &[u8]) -> u32 {
    !dados.iter().fold(!0u32, |mut c, b| {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 };
        }
        c
    })
}

fn campos_do_atalho(appid: u32, titulo: &str, programa: &str, icone: &str) -> Vec<u8> {
    let mut b = Vec::new();
    let mut texto = |nome: &str, valor: &str| {
        let limpo = valor.replace('\0', "");
        b.extend([&[1], nome.as_bytes(), &[0], limpo.as_bytes(), &[0]].concat());
    };
    let pasta = Path::new(programa).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let (exe, dentro) = (format!("\"{programa}\""), format!("\"{pasta}\""));
    texto("AppName", titulo);
    texto("Exe", &exe);
    texto("StartDir", &dentro);
    texto("icon", icone);
    texto("ShortcutPath", "");
    texto("LaunchOptions", "");
    texto("DevkitGameID", "");
    texto("FlatpakAppID", "");
    for (nome, valor) in [("appid", appid), ("IsHidden", 0), ("AllowDesktopConfig", 1), ("AllowOverlay", 1), ("OpenVR", 0), ("Devkit", 0), ("DevkitOverrideAppID", 0), ("LastPlayTime", 0)] {
        b.extend([&[2], nome.as_bytes(), &[0], &valor.to_le_bytes()].concat());
    }
    b.extend(b"\0tags\0\x08");
    b
}

/// As contas da Steam que já entraram neste PC.
fn contas() -> Vec<PathBuf> {
    let e_conta = |p: &PathBuf| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().parse::<u64>().is_ok_and(|n| n > 0));
    std::fs::read_dir(leituras::pasta_da_steam().join("userdata")).into_iter().flatten().flatten().map(|e| e.path()).filter(e_conta).collect()
}

pub fn por_na_steam(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let (titulo, programa) = (t(&jogo, "title"), t(&jogo, "executablePath"));
    if programa.is_empty() {
        return Err("No executable path found for game".into());
    }
    let contas = contas();
    if contas.is_empty() {
        return Err("No Steam user ID found".into());
    }
    // O atalho que já existe é refeito com o mesmo número: a Steam guarda por ele as escolhas da pessoa.
    let de_antes = jogo["steamShortcutAppId"].as_u64().filter(|n| *n > 0).map(|n| n as u32);
    let com_o_nome = || contas.iter().find_map(|c| partes(&std::fs::read(c.join("config/shortcuts.vdf")).ok()?)?.0.into_iter().find(|a| a.3 == titulo)?.2);
    let appid = de_antes.or_else(com_o_nome).unwrap_or(crc32(format!("{programa}{titulo}").as_bytes()) | 0x8000_0000);
    let ficha = ficha(&jogo);
    let desenho = icone(chave, &[t(&jogo, "customIconUrl"), t(&ficha, "iconUrl"), t(&jogo, "iconUrl")]).map(|i| i.to_string_lossy().into_owned()).unwrap_or_default();
    let imagens: Vec<(String, Vec<u8>)> = [("_hero.jpg", "libraryHeroImageUrl"), ("_logo.png", "logoImageUrl"), ("p.jpg", "coverImageUrl"), (".jpg", "libraryImageUrl")]
        .iter()
        .filter_map(|(fim, campo)| Some((format!("{appid}{fim}"), baixar(t(&ficha, campo))?)))
        .collect();
    for conta in &contas {
        let arquivo = conta.join("config/shortcuts.vdf");
        let antes = std::fs::read(&arquivo).unwrap_or_default();
        if !antes.is_empty() && partes(&antes).is_none() {
            return Err("O arquivo de atalhos da Steam não foi entendido, e a Medusa não mexeu nele.".into());
        }
        let antes = match partes(&antes) {
            // Posto à mão pela pessoa: fica como ela fez.
            Some((l, _)) if de_antes.is_none() && l.iter().any(|a| a.3 == titulo) => continue,
            _ => sem_este(&antes, appid).unwrap_or(antes),
        };
        let grade = conta.join("config/grid");
        let _ = std::fs::create_dir_all(&grade);
        for (nome, dados) in &imagens {
            let _ = std::fs::write(grade.join(nome), dados);
        }
        let novo = com_mais_um(&antes, &campos_do_atalho(appid, titulo, programa, &desenho)).ok_or("O arquivo de atalhos da Steam não foi entendido.")?;
        util::gravar_arquivo(&arquivo, &novo).map_err(|e| e.to_string())?;
    }
    // Pela Steam, o jogo roda no prefixo dela. Se ainda não jogou por aqui, os dois usam o mesmo, e o save é um só.
    let daqui = proton::prefixo_padrao(&motor().pastas, t(&jogo, "objectId"));
    let da_steam = leituras::pasta_da_steam().join("steamapps/compatdata").join(appid.to_string()).join("pfx");
    let juntar = t(&jogo, "winePrefixPath").is_empty() && !daqui.join("drive_c").exists() && super::abrir::e_do_windows(programa) && std::fs::create_dir_all(&da_steam).is_ok();
    partidas::mudar_jogo(chave, |j| {
        j["steamShortcutAppId"] = json!(appid);
        if juntar {
            j["winePrefixPath"] = json!(da_steam.to_string_lossy());
        }
    });
    Ok(Value::Null)
}

pub fn tirar_da_steam(chave: &str) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let Some(appid) = jogo["steamShortcutAppId"].as_u64().filter(|n| *n > 0).map(|n| n as u32) else { return Ok(json!(false)) };
    for conta in contas() {
        let arquivo = conta.join("config/shortcuts.vdf");
        if let Some(novo) = std::fs::read(&arquivo).ok().and_then(|d| sem_este(&d, appid)) {
            util::gravar_arquivo(&arquivo, &novo).map_err(|e| e.to_string())?;
        }
        for fim in ["_hero.jpg", "_logo.png", "p.jpg", ".jpg", ".ico"] {
            let _ = std::fs::remove_file(conta.join("config/grid").join(format!("{appid}{fim}")));
        }
    }
    partidas::mudar_jogo(chave, |j| drop(j.as_object_mut().map(|j| j.shift_remove("steamShortcutAppId"))));
    Ok(json!(true))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn atalhos_da_steam_sem_estragar_os_outros() {
        let um = campos_do_atalho(0x8000_0001, "Um", "/j/um.exe", "");
        let dois = campos_do_atalho(0x8000_0002, "Dois ç", "/j/dois.exe", "/i.png");
        let com_um = com_mais_um(&[], &um).unwrap();
        assert!(com_um.starts_with(b"\0shortcuts\0\x000\0") && com_um.ends_with(b"\x08\x08\x08\x08"));
        let com_dois = com_mais_um(&com_um, &dois).unwrap();
        let (lista, _) = partes(&com_dois).unwrap();
        assert_eq!(lista.iter().map(|a| (a.2, a.3.as_str())).collect::<Vec<_>>(), [(Some(0x8000_0001), "Um"), (Some(0x8000_0002), "Dois ç")]);
        assert_eq!(sem_este(&com_dois, 0x8000_0002).unwrap(), com_um);
        assert_eq!(sem_este(&com_dois, 0x8000_0001).unwrap(), com_mais_um(&[], &dois).unwrap());
        assert_eq!(sem_este(&com_um, 0x8000_0001).unwrap(), VAZIO);
        assert!(sem_este(&com_um, 5).is_none());
        assert!(partes(b"outra coisa").is_none());
        assert!(partes(&com_dois[..com_dois.len() - 9]).is_none());
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn linhas_do_desktop() {
        assert_eq!(argumento("/a b/$x\"%`\\"), r#""/a b/\\$x\\"%%\\`\\\\""#);
        assert_eq!(entrada(&[("Name", "Ç".into()), ("Icon", String::new())]), "[Desktop Entry]\nType=Application\nName=Ç\n");
    }
}
