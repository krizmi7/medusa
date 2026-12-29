//! O que a pasta do jogo conta sobre ele: número na Steam, dados da GOG, a DLL da Steam e o emulador, se houver. Só lê.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use regex::bytes::Regex as RegexBytes;
use regex::{Regex, RegexBuilder};
use serde_json::Value;
use sha2::Digest;

use crate::nucleo::partidas;

pub const GOLDBERG: &str = "Goldberg / GSE";
const DISFARCADO: &str = "Emulador da Steam";

#[derive(Clone, Debug, Default)]
pub struct Dll {
    pub arquivo: PathBuf,
    pub bits: Option<u8>,
    /// A original, com a assinatura da Valve conferida.
    pub da_valve: bool,
    pub goldberg: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Instalacao {
    pub programa: Option<PathBuf>,
    /// Pasta do programa e até 2 acima.
    pub pastas: Vec<PathBuf>,
    /// (número na Steam, de onde veio), do mais confiável ao menos.
    pub appids: Vec<(String, String)>,
    pub gog: Option<String>,
    /// O número com que o jogo se apresenta ao GOG Galaxy.
    pub cliente_da_gog: Option<String>,
    pub tem_galaxy: bool,
    pub emulador_da_gog: bool,
    pub tem_steam_api: bool,
    pub emuladores: BTreeSet<String>,
    /// Pastas em que o Goldberg/GSE está: é nelas que fica o steam_settings.
    pub com_goldberg: Vec<PathBuf>,
    pub dlls: Vec<Dll>,
    /// 32 ou 64: o do programa escolhido vem primeiro.
    pub bits_dos_programas: Vec<u8>,
}

fn regra(t: &str) -> Regex {
    RegexBuilder::new(t).case_insensitive(true).multi_line(true).build().unwrap()
}

static APPID: LazyLock<Regex> = LazyLock::new(|| regra(r"^\s*(?:real_?app_?id|app_?id|fake_?app_?id)\s*=\s*(\d+)"));
static GOGGAME: LazyLock<Regex> = LazyLock::new(|| regra(r"^goggame-(\d+)\.info$"));

pub fn ler_texto(arquivo: &Path) -> Option<String> {
    let dados = std::fs::read(arquivo).ok()?;
    Some(String::from_utf8_lossy(&dados).trim_start_matches('\u{feff}').to_string())
}

fn dentro(pasta: &Path) -> Vec<String> {
    let mut nomes: Vec<String> = std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    nomes.sort();
    nomes
}

// ---- a DLL ----

fn u16_em(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?))
}
fn u32_em(d: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize)
}

fn cabecalho(d: &[u8]) -> Option<usize> {
    let em = (u16_em(d, 0)? == 0x5a4d).then(|| u32_em(d, 0x3c)).flatten()?;
    (em.checked_add(0xb8)? <= d.len() && u32_em(d, em)? == 0x4550).then_some(em)
}

fn bits(d: &[u8]) -> Option<u8> {
    match u16_em(d, cabecalho(d)? + 4)? {
        0x14c => Some(32),
        0x8664 => Some(64),
        _ => None,
    }
}

fn contem(d: &[u8], procurado: &[u8]) -> bool {
    RegexBytes::new(&format!("(?-u){}", procurado.iter().map(|b| format!("\\x{b:02x}")).collect::<String>())).is_ok_and(|r| r.is_match(d))
}

/// Emuladores como CODEX e RUNE copiam a assinatura da Valve para passar pela original: neles, o resumo do arquivo não
/// bate com o que está assinado. Some(true) = a original; Some(false) = disfarçada.
fn assinatura_da_valve(d: &[u8]) -> Option<bool> {
    let em = cabecalho(d)?;
    let soma = em + 24 + 64;
    let entrada = em + 24 + if bits(d)? == 64 { 112 } else { 96 } + 32;
    let (comeco, tamanho) = (u32_em(d, entrada)?, u32_em(d, entrada + 4)?);
    if tamanho == 0 || comeco < entrada + 8 || comeco.checked_add(tamanho)? > d.len() {
        return None;
    }
    let assinatura = &d[comeco..comeco + tamanho];
    if !contem(assinatura, b"Valve") {
        return None;
    }
    // Fica de fora o que muda ao assinar: a soma do cabeçalho, o apontador e a própria assinatura.
    let partes = [&d[..soma], &d[soma + 4..entrada], &d[entrada + 8..comeco], &d[comeco + tamanho..]];
    let (mut um, mut dois) = (sha1_smol::Sha1::new(), sha2::Sha256::new());
    for p in partes {
        um.update(p);
        dois.update(p);
    }
    Some(contem(assinatura, &um.digest().bytes()) || contem(assinatura, &dois.finalize()))
}

/// O que cada emulador cita dentro da DLL dele. A da Valve não cita nenhum.
const MARCAS: &[(&str, &[&str])] = &[
    (GOLDBERG, &["steam_settings", "Goldberg", "gbe_fork"]),
    ("CODEX / RUNE", &["steam_emu.ini"]),
    ("SmartSteamEmu", &["SmartSteamEmu"]),
    ("CreamAPI", &["cream_api.ini", "CreamAPI"]),
    ("OnlineFix", &["OnlineFix"]),
    ("UniverseLAN", &["UniverseLAN"]),
    ("Nemirtingas Galaxy", &["NemirtingasGalaxyEmu"]),
];

#[derive(Clone, Default)]
struct Fatos {
    emuladores: Vec<&'static str>,
    bits: Option<u8>,
    da_valve: bool,
}

type Visto = (Option<SystemTime>, u64);
static DLLS: Mutex<Option<HashMap<PathBuf, (Visto, Fatos)>>> = Mutex::new(None);

fn ler_dll(arquivo: &Path) -> Fatos {
    let Ok(m) = std::fs::metadata(arquivo) else { return Fatos::default() };
    if !m.is_file() || m.len() > 64 * 1024 * 1024 {
        return Fatos::default();
    }
    let visto = (m.modified().ok(), m.len());
    if let Some((quando, fatos)) = DLLS.lock().unwrap().get_or_insert_default().get(arquivo) {
        if *quando == visto {
            return fatos.clone();
        }
    }
    let Ok(dados) = std::fs::read(arquivo) else { return Fatos::default() };
    let largo = |t: &str| t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let mut emuladores: Vec<&'static str> = MARCAS.iter().filter(|(_, m)| m.iter().any(|m| contem(&dados, m.as_bytes()) || contem(&dados, &largo(m)))).map(|(n, _)| *n).collect();
    let assinada = if emuladores.is_empty() { assinatura_da_valve(&dados) } else { None };
    if assinada == Some(false) {
        emuladores.push(DISFARCADO);
    }
    let fatos = Fatos { emuladores, bits: bits(&dados), da_valve: assinada == Some(true) };
    DLLS.lock().unwrap().get_or_insert_default().insert(arquivo.to_path_buf(), (visto, fatos.clone()));
    fatos
}

// ---- a pasta ----

/// Arquivos e pastas de configuração que identificam cada emulador.
const EMULADORES: &[(&str, &[&str])] = &[
    ("CODEX / RUNE", &["steam_emu.ini"]),
    ("OnlineFix", &["onlinefix.ini", "onlinefix64.dll", "onlinefix.dll"]),
    ("CreamAPI", &["cream_api.ini"]),
    ("SmartSteamEmu", &["smartsteamemu.ini", "smartsteamemu"]),
    ("ALI213", &["ali213.ini"]),
    ("3DM", &["3dmgame.ini", "3dmgame"]),
    ("SKIDROW", &["skidrow.ini"]),
    ("Steam emu (steam_api.ini)", &["steam_api.ini"]),
];
const INIS: &[&str] = &["steam_emu.ini", "cream_api.ini", "smartsteamemu.ini", "onlinefix.ini", "steam_api.ini", "ali213.ini", "3dmgame.ini", "skidrow.ini", "coldclientloader.ini"];

/// Pastas de plugins da Unity.
fn da_unity(pasta: &Path) -> Vec<PathBuf> {
    let dados = dentro(pasta).into_iter().filter(|n| n.to_lowercase().ends_with("_data")).map(|n| pasta.join(n).join("Plugins"));
    dados.flat_map(|p| [p.clone(), p.join("x86_64"), p.join("x86")]).filter(|p| p.is_dir()).collect()
}

fn programa_da_unreal(pasta: &Path) -> bool {
    let p = pasta.to_string_lossy().to_lowercase().replace('\\', "/");
    p.ends_with("/binaries/win64") || p.ends_with("/binaries/win32")
}

fn acima(pasta: &Path, quantas: usize) -> &Path {
    pasta.ancestors().nth(quantas).unwrap_or(Path::new("/"))
}

/// Na Unreal, a DLL da Steam fica longe do programa, e a da GOG nos plugins do projeto.
fn da_unreal(pasta: &Path) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    for raiz in [pasta, acima(pasta, 3)] {
        let base = raiz.join("Engine/Binaries/ThirdParty/Steamworks");
        lista.extend(dentro(&base).iter().flat_map(|v| [base.join(v).join("Win64"), base.join(v).join("Win32")]));
    }
    let raiz = if programa_da_unreal(pasta) { acima(pasta, 3) } else { pasta };
    for projeto in dentro(raiz).iter().map(|n| raiz.join(n)).filter(|p| p.join("Binaries").is_dir() && p.join("Plugins").is_dir()) {
        lista.extend([projeto.join("Binaries/Win64"), projeto.join("Binaries/Win32")]);
        for plugin in dentro(&projeto.join("Plugins")) {
            let base = projeto.join("Plugins").join(plugin).join("Source/ThirdParty");
            lista.extend(dentro(&base).iter().flat_map(|k| [base.join(k), base.join(k).join("Libraries")]));
        }
    }
    lista.retain(|p| p.is_dir());
    lista
}

fn por_appid(lista: &mut Vec<(String, String)>, id: &str, de: &str) {
    let id = id.trim();
    if !id.is_empty() && id != "0" && id.bytes().all(|b| b.is_ascii_digit()) && !lista.iter().any(|(x, _)| x == id) {
        lista.push((id.into(), de.into()));
    }
}

/// Os bits de uma steam_api do Goldberg, seja qual for o nome dela. Nada: é outra coisa.
pub fn bits_do_goldberg(arquivo: &Path) -> Option<u8> {
    let f = ler_dll(arquivo);
    f.bits.filter(|_| f.emuladores.contains(&GOLDBERG))
}

/// Só o começo do arquivo: o programa de um jogo pode ter centenas de MB.
fn bits_dos_programas(programa: &Path) -> Vec<u8> {
    static NAO: LazyLock<Regex> = LazyLock::new(|| regra(r"unins|setup|redist|crash|dotnet|dxwebsetup"));
    let pasta = programa.parent().unwrap_or(Path::new("/"));
    let outros = dentro(pasta).into_iter().filter(|n| n.to_lowercase().ends_with(".exe") && !NAO.is_match(n)).take(20).map(|n| pasta.join(n));
    let mut lista = Vec::new();
    for a in std::iter::once(programa.to_path_buf()).chain(outros) {
        let mut d = vec![0u8; 4096];
        let lidos = std::fs::File::open(&a).and_then(|mut f| std::io::Read::read(&mut f, &mut d)).unwrap_or(0);
        if let Some(b) = bits(&d[..lidos]).filter(|b| !lista.contains(b)) {
            lista.push(b);
        }
    }
    lista
}

pub(super) fn olhar(jogo: &Value) -> Instalacao {
    let mut i = Instalacao::default();
    if jogo["shop"] == "steam" {
        por_appid(&mut i.appids, jogo["objectId"].as_str().unwrap_or(""), "loja Steam");
    }
    por_appid(&mut i.appids, jogo["libreSteamAppId"].as_str().unwrap_or(""), "título casado com a loja Steam");

    let programa = jogo["executablePath"].as_str().filter(|p| Path::new(p).is_absolute()).map(PathBuf::from);
    let Some(pasta) = programa.as_deref().and_then(Path::parent).map(Path::to_path_buf) else {
        i.programa = jogo["executablePath"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from);
        return i;
    };
    // Na Unreal, a pasta do jogo fica 3 acima do programa (<jogo>/<Projeto>/Binaries/Win64).
    let niveis = if programa_da_unreal(&pasta) { 4 } else { 3 };
    let pastas: Vec<PathBuf> = pasta.ancestors().take(niveis).filter(|p| p.parent().is_some()).map(Path::to_path_buf).collect();
    let mut olhadas: Vec<PathBuf> = Vec::new();
    for p in pastas.iter().cloned().chain(da_unity(&pasta)).chain(da_unreal(&pasta)) {
        if !olhadas.contains(&p) {
            olhadas.push(p);
        }
    }

    let mut sinal_do_goldberg = false;
    let mut originais: Vec<PathBuf> = Vec::new();
    for aqui in &olhadas {
        let nomes = dentro(aqui);
        // O Linux diferencia maiúsculas; os jogos, não.
        let achar = |n: &str| nomes.iter().find(|x| x.eq_ignore_ascii_case(n)).map(|x| aqui.join(x));
        let onde = aqui.strip_prefix(&pasta).ok().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| if *aqui == pasta { "pasta do jogo".into() } else { aqui.display().to_string() }, |p| p.display().to_string());
        let ajustes = achar("steam_settings");
        for arquivo in [achar("steam_appid.txt"), ajustes.as_ref().map(|a| a.join("steam_appid.txt"))].into_iter().flatten() {
            if let Some(t) = ler_texto(&arquivo) {
                por_appid(&mut i.appids, t.lines().next().unwrap_or(""), &format!("steam_appid.txt ({onde})"));
            }
        }
        for ini in INIS {
            let Some(t) = achar(ini).and_then(|a| ler_texto(&a)) else { continue };
            for c in APPID.captures_iter(&t) {
                por_appid(&mut i.appids, &c[1], &format!("{ini} ({onde})"));
            }
        }
        i.emuladores.extend(EMULADORES.iter().filter(|(_, m)| m.iter().any(|m| achar(m).is_some())).map(|(n, _)| n.to_string()));

        let mut aqui_ha = Vec::new();
        for dll in ["steam_api.dll", "steam_api64.dll"].iter().filter_map(|d| achar(d)) {
            i.tem_steam_api = true;
            let f = ler_dll(&dll);
            let goldberg = f.emuladores.contains(&GOLDBERG);
            i.emuladores.extend(f.emuladores.iter().map(|e| e.to_string()));
            if goldberg && !i.com_goldberg.contains(aqui) {
                i.com_goldberg.push(aqui.clone());
            } else if f.emuladores.is_empty() {
                originais.push(aqui.clone());
            }
            aqui_ha.push(f.da_valve);
            i.dlls.push(Dll { arquivo: dll, bits: f.bits, da_valve: f.da_valve, goldberg });
        }
        // A variante com programa próprio do Goldberg/GSE usa outra DLL.
        let cliente: Vec<PathBuf> = ["steamclient.dll", "steamclient64.dll"].iter().filter_map(|d| achar(d)).collect();
        for dll in &cliente {
            let f = ler_dll(dll);
            i.emuladores.extend(f.emuladores.iter().map(|e| e.to_string()));
            if f.emuladores.contains(&GOLDBERG) && !i.com_goldberg.contains(aqui) {
                i.com_goldberg.push(aqui.clone());
            }
        }
        // steam_settings ao lado de uma DLL da Steam é do Goldberg/GSE, a não ser que a DLL seja a da Valve: aí é o que
        // sobrou de um que saiu, ou de um que ainda não foi colocado.
        sinal_do_goldberg |= ajustes.is_some() || achar("steam_interfaces.txt").is_some();
        let tem_dll = if aqui_ha.is_empty() { !cliente.is_empty() } else { aqui_ha.contains(&false) };
        if (achar("coldclientloader.ini").is_some() || ajustes.is_some() && tem_dll) && !i.com_goldberg.contains(aqui) {
            i.com_goldberg.push(aqui.clone());
            i.emuladores.insert(GOLDBERG.into());
        }
        for dll in ["galaxy.dll", "galaxy64.dll"].iter().filter_map(|d| achar(d)) {
            i.tem_galaxy = true;
            if let Some(e) = ler_dll(&dll).emuladores.iter().find(|e| ["UniverseLAN", "Nemirtingas Galaxy"].contains(e)) {
                i.emulador_da_gog = true;
                i.emuladores.insert(e.to_string());
            }
        }
        if i.gog.is_none() {
            if let Some(c) = nomes.iter().find_map(|n| GOGGAME.captures(n)) {
                let dados: Value = ler_texto(&aqui.join(&c[0])).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
                let id = [&dados["rootGameId"], &dados["gameId"]].into_iter().find(|v| !v.is_null()).map(|v| v.as_str().map_or_else(|| v.to_string(), String::from));
                i.cliente_da_gog = Some(&dados["clientId"]).filter(|v| !v.is_null()).map(|v| v.as_str().map_or_else(|| v.to_string(), String::from));
                i.gog = Some(id.unwrap_or_else(|| c[1].to_string()));
            }
        }
    }
    if sinal_do_goldberg && !i.dlls.iter().any(|d| d.da_valve) {
        i.emuladores.insert(GOLDBERG.into());
    }
    // O nome do emulador, visto num arquivo dele, vale mais que "um emulador qualquer".
    if i.emuladores.len() > 1 {
        i.emuladores.remove(DISFARCADO);
    }
    i.bits_dos_programas = programa.as_deref().map(bits_dos_programas).unwrap_or_default();
    i.programa = programa;
    i.pastas = pastas;
    i
}

type Olhada = (Instant, String, Arc<Instalacao>);
static VISTAS: Mutex<Option<HashMap<String, Olhada>>> = Mutex::new(None);

/// O que há na pasta deste jogo. Aberto, ele é olhado de novo a cada minuto; parado, a cada dez.
pub fn ver(jogo: &Value) -> Arc<Instalacao> {
    let t = |c: &str| jogo[c].as_str().unwrap_or("");
    let chave = format!("{}:{}", t("shop"), t("objectId"));
    let fatos = format!("{}|{}", t("executablePath"), t("libreSteamAppId"));
    let validade = Duration::from_secs(if partidas::aberto(&chave) { 60 } else { 600 });
    if let Some((quando, antes, vista)) = VISTAS.lock().unwrap().get_or_insert_default().get(&chave) {
        if *antes == fatos && quando.elapsed() < validade {
            return vista.clone();
        }
    }
    let vista = Arc::new(olhar(jogo));
    VISTAS.lock().unwrap().get_or_insert_default().insert(chave, (Instant::now(), fatos, vista.clone()));
    vista
}

pub fn esquecer(chave: &str) {
    VISTAS.lock().unwrap().get_or_insert_default().remove(chave);
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn dll(marca: &str) -> Vec<u8> {
        let mut d = vec![0u8; 0x200];
        d[..2].copy_from_slice(b"MZ");
        d[0x3c] = 0x80;
        d[0x80..0x84].copy_from_slice(b"PE\0\0");
        d[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        d.extend(marca.bytes());
        d
    }

    #[test]
    fn le_a_pasta_do_jogo() {
        let raiz = std::env::temp_dir().join(format!("medusa-instalacao-{}", std::process::id()));
        let por = |n: &str, d: &[u8]| {
            let a = raiz.join(n);
            std::fs::create_dir_all(a.parent().unwrap()).unwrap();
            std::fs::write(a, d).unwrap();
        };
        por("um/jogo.exe", b"");
        por("um/Steam_API64.dll", &dll("xx steam_settings xx"));
        por("um/steam_settings/steam_appid.txt", b"\xef\xbb\xbf480\r\n");
        let jogo = |n: &str| json!({ "shop": "custom", "objectId": "x", "executablePath": raiz.join(n).to_str() });
        let i = olhar(&jogo("um/jogo.exe"));
        assert_eq!(i.appids[0].0, "480");
        assert_eq!(i.com_goldberg, [raiz.join("um")]);
        assert_eq!((i.dlls[0].bits, i.dlls[0].goldberg, i.dlls[0].da_valve), (Some(64), true, false));

        por("dois/bin/jogo.exe", b"");
        por("dois/steam_emu.ini", b"[Settings]\nAppId=730\n");
        por("dois/goggame-123.info", br#"{"gameId":"9","rootGameId":"7"}"#);
        por("dois/bin/Galaxy64.dll", &dll("nada"));
        let i = olhar(&jogo("dois/bin/jogo.exe"));
        assert_eq!((i.appids[0].0.as_str(), i.gog.as_deref(), i.tem_galaxy, i.emulador_da_gog), ("730", Some("7"), true, false));
        assert!(i.emuladores.contains("CODEX / RUNE"));
        let _ = std::fs::remove_dir_all(raiz);
    }
}
