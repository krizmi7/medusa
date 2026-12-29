//! A DLL do Goldberg que a pessoa guardou (Ajustes → Compatibilidade → Conquistas). A Medusa não baixa nem traz nenhuma: usa a
//! que está guardada, só no jogo que precisa dela e que roda sem a Steam, com o jogo fechado, e deixa a original ao lado com
//! outro nome. Se algo falha no meio, a original volta para o lugar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(not(windows))]
use std::time::Duration;
use std::time::Instant;

use serde_json::{json, Map, Value};

use super::instalacao::{self, Dll, Instalacao};
use super::{emulador, esquema, local, registro};
use crate::motor::{motor, registrar};
use crate::nucleo::{banco, partidas, util};

fn pasta() -> PathBuf {
    motor().pastas.dados.join("libre/dll-mod")
}

fn nome_de(bits: u8) -> &'static str {
    if bits == 64 { "steam_api64.dll" } else { "steam_api.dll" }
}

fn bits_do_nome(a: &Path) -> u8 {
    if a.to_string_lossy().to_lowercase().ends_with("64.dll") { 64 } else { 32 }
}

pub fn guardadas() -> Value {
    [32u8, 64].iter().map(|b| json!({ "bits": b, "name": nome_de(*b), "isStored": esta_guardada(*b) })).collect()
}

pub fn esta_guardada(bits: u8) -> bool {
    pasta().join(nome_de(bits)).is_file()
}

/// Copia para o lado e só então troca o nome: nunca fica um arquivo pela metade no lugar.
fn por_no_lugar(de: &Path, para: &Path) -> Result<(), String> {
    let rascunho = PathBuf::from(format!("{}.medusa", para.display()));
    let fazer = || -> std::io::Result<bool> {
        std::fs::copy(de, &rascunho)?;
        if std::fs::read(&rascunho)? != std::fs::read(de)? {
            return Ok(false);
        }
        crate::so::renomear(&rascunho, para).map(|_| true)
    };
    let r = fazer();
    let _ = std::fs::remove_file(&rascunho);
    match r {
        Ok(true) => Ok(()),
        Ok(false) => Err("A cópia da DLL ficou diferente.".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Os botões dos Ajustes: guardar, tirar ou só ver.
pub fn pelos_ajustes(p: &Value) -> Result<Value, String> {
    if let Some(arquivo) = p["add"].as_str() {
        // Vale o que há dentro dela, seja qual for o nome do arquivo.
        let bits = instalacao::bits_do_goldberg(Path::new(arquivo)).ok_or("Este arquivo não é a steam_api do Goldberg.")?;
        std::fs::create_dir_all(pasta()).map_err(|e| e.to_string())?;
        por_no_lugar(Path::new(arquivo), &pasta().join(nome_de(bits)))?;
    } else if let Some(bits) = p["remove"].as_u64().filter(|b| [32, 64].contains(b)) {
        let _ = std::fs::remove_file(pasta().join(nome_de(bits as u8)));
    }
    Ok(guardadas())
}

// ---- o que foi trocado ----

static VEZ: Mutex<()> = Mutex::new(());

fn ler(nome: &str) -> Map<String, Value> {
    std::fs::read(pasta().join(nome)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn anotar(arquivo: &str, chave: &str, v: Value) {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut todos = ler(arquivo);
    todos.insert(chave.into(), v);
    if let Err(e) = util::gravar_arquivo(&pasta().join(arquivo), &serde_json::to_vec_pretty(&todos).unwrap_or_default()) {
        registrar(&format!("DLL do Goldberg: {arquivo} não gravado: {e}"));
    }
}

/// {folder, name, backup (nada = não está trocada), isOff (a pessoa pediu a original), problem}
pub fn troca_de(chave: &str) -> Value {
    ler("jogos.json").remove(chave).unwrap_or(Value::Null)
}

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Falta {
    /// Há uma do Goldberg, mas de outros bits: o jogo nem a carrega.
    pub bits_trocados: bool,
    pub pasta: PathBuf,
    /// Como está escrito no disco.
    pub arquivo: String,
    pub bits: u8,
}

/// A DLL do Goldberg que falta para as conquistas passarem por ela. `programas`: os bits dos programas do jogo.
fn o_que_falta(dlls: &[Dll], programas: &[u8]) -> Option<Falta> {
    let falta = |d: &Dll, bits_trocados: bool| Falta {
        bits_trocados,
        pasta: d.arquivo.parent().unwrap_or(Path::new("/")).into(),
        arquivo: d.arquivo.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        bits: bits_do_nome(&d.arquivo),
    };
    if let Some(d) = dlls.iter().find(|d| d.goldberg && d.bits.is_some_and(|b| b != bits_do_nome(&d.arquivo))) {
        return Some(falta(d, true));
    }
    let originais: Vec<&Dll> = dlls.iter().filter(|d| d.da_valve).collect();
    let meu = programas.first();
    let do_meu = originais.iter().find(|d| Some(&bits_do_nome(&d.arquivo)) == meu);
    let prontas: Vec<&Dll> = dlls.iter().filter(|d| d.goldberg).collect();
    if !prontas.is_empty() {
        // Só falta outra se todos os programas do jogo são dos outros bits.
        let usada = meu.is_none() || prontas.iter().any(|d| programas.contains(&bits_do_nome(&d.arquivo)));
        return do_meu.filter(|_| !usada).map(|d| falta(d, false));
    }
    do_meu.or(originais.first()).map(|d| falta(d, false))
}

fn trocar(chave: &str, f: &Falta) -> bool {
    if troca_de(chave)["isOff"] == true || !esta_guardada(f.bits) {
        return false;
    }
    let alvo = f.pasta.join(&f.arquivo);
    let base = f.arquivo[..f.arquivo.len() - 4].to_string();
    let guardada = (1..).map(|n| if n == 1 { format!("{base}_original.dll") } else { format!("{base}_original_{n}.dll") }).find(|n| !f.pasta.join(n).exists()).unwrap();
    let r = crate::so::renomear(&alvo, f.pasta.join(&guardada)).map_err(|e| e.to_string()).and_then(|_| {
        por_no_lugar(&pasta().join(nome_de(f.bits)), &alvo).inspect_err(|_| drop(crate::so::renomear(f.pasta.join(&guardada), &alvo)))
    });
    let mut v = json!({ "folder": f.pasta, "name": f.arquivo, "backup": guardada });
    if let Err(e) = &r {
        v["backup"] = Value::Null;
        v["problem"] = json!(format!("A Medusa não conseguiu colocar a DLL do Goldberg: {e}"));
    }
    anotar("jogos.json", chave, v);
    r.is_ok()
}

/// Devolve a original. `desligada`: a pessoa pediu, então não é trocada de novo sozinha.
fn devolver(chave: &str, desligada: bool, problema: Option<&str>) -> Result<bool, String> {
    let r = troca_de(chave);
    if !r["backup"].is_string() {
        return Ok(false);
    }
    let pasta = Path::new(t(&r, "folder"));
    let original = pasta.join(t(&r, "backup"));
    if !original.exists() {
        return Err("A DLL original não está mais na pasta do jogo.".into());
    }
    crate::so::renomear(&original, pasta.join(t(&r, "name"))).map_err(|e| e.to_string())?;
    let mut v = json!({ "folder": r["folder"], "name": r["name"], "backup": null, "isOff": desligada });
    if let Some(p) = problema {
        v["problem"] = json!(p);
    }
    anotar("jogos.json", chave, v);
    Ok(true)
}

/// Os botões da página do jogo.
pub fn no_jogo(p: &Value) -> Result<Value, String> {
    let chave = format!("{}:{}", t(p, "shop"), t(p, "objectId"));
    let jogo = banco::pegar(banco::JOGOS, &chave);
    if !jogo.is_object() || jogo["isDeleted"] == true {
        return Err("Jogo inválido.".into());
    }
    if partidas::aberto(&chave) || partidas::rodando(&jogo) {
        return Err("Feche o jogo primeiro.".into());
    }
    if p["use"] == true {
        let mut r = troca_de(&chave);
        if r.is_object() {
            r["isOff"] = json!(false);
            r.as_object_mut().unwrap().shift_remove("problem");
            anotar("jogos.json", &chave, r);
        }
        preparar(&chave, &jogo);
    } else {
        devolver(&chave, true, None)?;
    }
    instalacao::esquecer(&chave);
    Ok(Value::Null)
}

// ---- o jogo roda sem a Steam? ----

/// Atualizado, o jogo pode ter mudado: o que foi visto vale para aquele programa.
pub fn marca(programa: &Path) -> Option<String> {
    let m = std::fs::metadata(programa).ok()?;
    Some(format!("{}|{}", m.len(), crate::nucleo::saves::localizar::quando(&m)))
}

pub fn rodou_sozinho(chave: &str, programa: &Path) -> bool {
    marca(programa).is_some_and(|m| ler("sem-steam.json").get(chave) == Some(&json!(m)))
}

pub fn da_steam(i: &Instalacao) -> bool {
    i.programa.as_deref().is_some_and(|p| p.to_string_lossy().to_lowercase().replace('\\', "/").contains("/steamapps/"))
}

/// O jogo só abre com a Steam: é ela que registra.
pub fn precisa_da_steam(chave: &str, programa: &Path) -> bool {
    marca(programa).is_some_and(|m| ler("sem-steam.json").get(chave) == Some(&json!(m + "|steam")))
}

/// A cada conferência dos programas, com o jogo aberto.
#[cfg(windows)]
pub fn olhar_aberto(chave: &str, jogo: &Value, steam_aberta: bool, pids: &[u32]) {
    use crate::nucleo::processos;
    let provou = super::sozinho::olhar(chave, steam_aberta, Instant::now(), || {
        let i = instalacao::ver(jogo);
        i.programa.as_ref()?;
        let f = o_que_falta(&i.dlls, &i.bits_dos_programas).filter(|f| !f.bits_trocados)?;
        if i.gog.is_some() || !i.emuladores.is_empty() || da_steam(&i) {
            return None;
        }
        let alvo = f.pasta.join(&f.arquivo).to_string_lossy().to_lowercase();
        let atendendo = if steam_aberta { crate::nucleo::leituras::jogo_da_steam() } else { None };
        Some(super::sozinho::Olhada {
            com_janela: processos::com_janela(pids),
            com_a_dll: pids.iter().any(|p| processos::usa(*p, &alvo)),
            // Atendendo a outro jogo: não diz nada deste.
            com_a_steam: match atendendo.as_deref() {
                Some("0") => Some(false),
                Some(n) if jogo["objectId"] == n || i.appids.iter().any(|a| a.0 == n) => Some(true),
                _ => None,
            },
        })
    });
    if provou {
        let i = instalacao::ver(jogo);
        // Reiniciar só resolve se a DLL está guardada: ela entra quando o jogo fechar.
        let entrega = |p: &Path| !esquema::pegar(chave, false).is_empty() && codigo_do(p).chama_a_steam;
        if troca_de(chave)["isOff"] != true && local::leitor(chave, jogo, &i).is_none() && plano_com(&i, entrega, |_| true).is_some_and(|p| esta_guardada(p.falta.bits)) {
            registrar(&format!("{chave} roda sem a Steam"));
            registro::pedir_para_reiniciar(t(jogo, "iconUrl"));
        }
    }
}

#[cfg(windows)]
pub fn fechou(chave: &str) {
    use super::sozinho::Fim;
    let fim = super::sozinho::fechou(chave);
    let i = instalacao::ver(&crate::nucleo::banco::pegar(crate::nucleo::banco::JOGOS, chave));
    if let Some(m) = i.programa.as_deref().and_then(marca).filter(|_| fim != Fim::NaoSei) {
        anotar("sem-steam.json", chave, json!(if fim == Fim::Sozinho { m } else { m + "|steam" }));
    }
}

/// Tempo aberto com a DLL da Steam carregada e a Steam fechada. Um jogo que depende dela fecha ou abre a Steam.
#[cfg(not(windows))]
const BASTA: Duration = Duration::from_secs(45);
#[cfg(not(windows))]
static ABERTOS: Mutex<Option<HashMap<String, Option<Instant>>>> = Mutex::new(None);

/// A cada conferência dos programas, com o jogo aberto.
#[cfg(not(windows))]
pub fn olhar_aberto(chave: &str, jogo: &Value, steam_aberta: bool, pids: &[u32]) {
    let i = instalacao::ver(jogo);
    let Some(programa) = i.programa.clone() else { return };
    let Some(f) = o_que_falta(&i.dlls, &i.bits_dos_programas).filter(|f| !f.bits_trocados) else { return };
    if i.gog.is_some() || !i.emuladores.is_empty() || da_steam(&i) || rodou_sozinho(chave, &programa) {
        return;
    }
    let alvo = f.pasta.join(&f.arquivo).to_string_lossy().to_lowercase();
    let carregada = || pids.iter().any(|p| crate::nucleo::processos::usa(*p, &alvo));
    let desde = {
        let mut abertos = ABERTOS.lock().unwrap();
        let desde = abertos.get_or_insert_default().entry(chave.into()).or_insert(None);
        if steam_aberta || desde.is_none() && !carregada() {
            *desde = None;
            return;
        }
        *desde.get_or_insert_with(Instant::now)
    };
    if desde.elapsed() < BASTA {
        return;
    }
    if let Some(m) = marca(&programa) {
        anotar("sem-steam.json", chave, json!(m));
        registrar(&format!("{chave} roda sem a Steam"));
        // Reiniciar só resolve se a DLL está guardada: ela entra quando o jogo fechar.
        if esta_guardada(f.bits) && troca_de(chave)["isOff"] != true && plano(chave, &i).is_some_and(|p| p.provado) {
            registro::pedir_para_reiniciar(t(jogo, "iconUrl"));
        }
    }
}

#[cfg(not(windows))]
pub fn fechou(chave: &str) {
    ABERTOS.lock().unwrap().get_or_insert_default().remove(chave);
}

// ---- o que fazer em cada jogo ----

pub struct Plano {
    pub falta: Falta,
    /// Pode ser colocada já: o jogo roda sem a Steam.
    pub provado: bool,
}

/// A DLL que falta, em jogo de qualquer loja: ele tem conquistas na Steam, o programa as entrega à Steam, a DLL em uso é
/// mesmo a da Valve e ele não foi instalado pela Steam.
pub fn plano(chave: &str, i: &Instalacao) -> Option<Plano> {
    let tem = |p: &Path| !esquema::pegar(chave, false).is_empty() && codigo_do(p).chama_a_steam;
    plano_com(i, tem, |p| rodou_sozinho(chave, p))
}

pub fn plano_com(i: &Instalacao, entrega_a_steam: impl Fn(&Path) -> bool, rodou_sozinho: impl Fn(&Path) -> bool) -> Option<Plano> {
    let falta = o_que_falta(&i.dlls, &i.bits_dos_programas)?;
    if falta.bits_trocados || !i.com_goldberg.is_empty() {
        return Some(Plano { falta, provado: true });
    }
    let programa = i.programa.as_deref()?;
    if !i.emuladores.is_empty() || super::pela_gog(i) && i.tem_galaxy || da_steam(i) {
        return None;
    }
    if !entrega_a_steam(programa) {
        return None;
    }
    Some(Plano { falta, provado: i.gog.is_some() || rodou_sozinho(programa) })
}

/// Antes de o jogo abrir (e depois que fecha): coloca a DLL guardada, se for o caso, e completa o emulador.
pub fn preparar(chave: &str, jogo: &Value) {
    let r = troca_de(chave);
    // Sumiu depois da troca (um antivírus pode apagar): sem nenhuma, o jogo não abre.
    if r["backup"].is_string() && !Path::new(t(&r, "folder")).join(t(&r, "name")).exists() {
        let _ = devolver(chave, true, Some("A DLL do Goldberg sumiu da pasta do jogo, então a Medusa devolveu a original."));
        instalacao::esquecer(chave);
    }
    if (esta_guardada(32) || esta_guardada(64)) && r["isOff"] != true {
        instalacao::esquecer(chave);
        let i = instalacao::ver(jogo);
        if local::leitor(chave, jogo, &i).is_none() {
            if let Some(p) = plano(chave, &i).filter(|p| p.provado && esta_guardada(p.falta.bits)) {
                let certo = trocar(chave, &p.falta);
                registrar(&format!("DLL do Goldberg em {}: {}", t(jogo, "title"), if certo { "colocada".into() } else { troca_de(chave)["problem"].to_string() }));
                instalacao::esquecer(chave);
            }
        }
    }
    emulador::completar(chave, jogo);
}

// ---- a quem o programa entrega as conquistas ----

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Codigo {
    pub chama_a_steam: bool,
    pub chama_a_gog: bool,
    /// Tudo o que interessa foi lido.
    pub inteiro: bool,
}

type Lidos = HashMap<PathBuf, (String, Codigo)>;
static CODIGOS: Mutex<Option<Lidos>> = Mutex::new(None);

/// Procura, no programa e nas bibliotecas dele, a parte que registra conquistas na Steam ou na GOG. Só lê.
pub fn codigo_do(programa: &Path) -> Codigo {
    let Some(m) = marca(programa) else { return Codigo::default() };
    if let Some((antes, c)) = CODIGOS.lock().unwrap().get_or_insert_default().get(programa) {
        if *antes == m {
            return *c;
        }
    }
    let c = ler_codigo(programa);
    CODIGOS.lock().unwrap().get_or_insert_default().insert(programa.into(), (m, c));
    c
}

fn ler_codigo(programa: &Path) -> Codigo {
    use memchr::memmem::Finder;
    use std::io::Read;
    // Da Steam, do Galaxy, do Windows e de instaladores: citam as chamadas, mas não são o jogo.
    const NAO: [&str; 22] = [
        "steam_api", "steamclient", "eossdk", "galaxy", "gog", "unins", "uninstall", "vcredist", "vc_redist", "dxsetup", "dotnet", "crash", "unitycrash", "d3d", "xinput", "msvc", "vcruntime", "ucrtbase", "api-ms",
        "mscorlib", "system.", "mono",
    ];
    let mut arquivos: Vec<(PathBuf, u64)> = Vec::new();
    let mut pastas = std::collections::VecDeque::from([(programa.parent().unwrap_or(Path::new("/")).to_path_buf(), 0)]);
    while let Some((p, fundo)) = pastas.pop_front().filter(|_| arquivos.len() < 400) {
        for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
            let (nome, Ok(m)) = (e.file_name().to_string_lossy().to_lowercase(), e.metadata()) else { continue };
            if m.is_dir() {
                if fundo < 4 && !nome.contains("redist") && !nome.contains("directx") && !nome.starts_with('.') {
                    pastas.push_back((e.path(), fundo + 1));
                }
            } else if (nome.ends_with(".exe") || nome.ends_with(".dll") || nome == "global-metadata.dat") && !NAO.iter().any(|n| nome.starts_with(n)) {
                arquivos.push((e.path(), m.len()));
            }
        }
    }
    // O programa escolhido vem primeiro; depois, do menor para o maior.
    arquivos.sort_by_key(|(a, tamanho)| (a != programa, *tamanho));
    let formas = |l: &[&str]| l.iter().flat_map(|s| [s.as_bytes().to_vec(), s.encode_utf16().flat_map(u16::to_le_bytes).collect()]).collect::<Vec<Vec<u8>>>();
    let (steam, gog) = (formas(&["SteamUserStats", "STEAMUSERSTATS_INTERFACE", "SteamAPI_ISteamUserStats"]), formas(&["galaxy::api", "GalaxyPeer", "Galaxy.Api", "IStats@api@galaxy"]));
    let (steam, gog): (Vec<Finder>, Vec<Finder>) = (steam.iter().map(Finder::new).collect(), gog.iter().map(Finder::new).collect());
    const PEDACO: usize = 2 << 20;
    const SOBRA: usize = 64;
    let mut c = Codigo { inteiro: true, ..Default::default() };
    let mut resta: usize = 256 << 20;
    let mut d = vec![0u8; PEDACO + SOBRA];
    for (a, _) in arquivos {
        let Ok(mut f) = std::fs::File::open(&a) else {
            c.inteiro = false;
            continue;
        };
        let mut ficou = 0;
        loop {
            if resta == 0 {
                c.inteiro = false;
                break;
            }
            let n = f.read(&mut d[ficou..]).unwrap_or(0);
            if n == 0 {
                break;
            }
            resta = resta.saturating_sub(n);
            let tem = ficou + n;
            c.chama_a_steam |= steam.iter().any(|s| s.find(&d[..tem]).is_some());
            c.chama_a_gog |= gog.iter().any(|s| s.find(&d[..tem]).is_some());
            if c.chama_a_steam && c.chama_a_gog {
                return c;
            }
            // O fim de um pedaço se repete no começo do outro.
            ficou = tem.min(SOBRA);
            d.copy_within(tem - ficou..tem, 0);
        }
    }
    c
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn qual_dll_falta() {
        let d = |a: &str, bits: u8, da_valve: bool, goldberg: bool| Dll { arquivo: a.into(), bits: Some(bits), da_valve, goldberg };
        let (v32, v64) = (d("/j/steam_api.dll", 32, true, false), d("/j/bin/Steam_API64.dll", 64, true, false));
        let f = o_que_falta(&[v32.clone(), v64.clone()], &[64]).unwrap();
        assert_eq!((f.bits_trocados, f.pasta.to_str().unwrap(), f.arquivo.as_str(), f.bits), (false, "/j/bin", "Steam_API64.dll", 64));
        assert_eq!(o_que_falta(&[v32.clone()], &[]).unwrap().bits, 32);
        assert!(o_que_falta(&[d("/j/steam_api.dll", 64, false, true)], &[32]).unwrap().bits_trocados);
        let g32 = d("/j/steam_api.dll", 32, false, true);
        assert_eq!(o_que_falta(&[g32.clone(), v64.clone()], &[32]), None);
        assert_eq!(o_que_falta(&[g32, v64], &[64]).unwrap().bits, 64);
        assert_eq!(o_que_falta(&[d("/j/steam_api.dll", 32, false, false)], &[32]), None);
    }

    #[test]
    fn acha_as_chamadas() {
        let raiz = std::env::temp_dir().join(format!("medusa-codigo-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("Jogo_Data/Managed")).unwrap();
        std::fs::write(raiz.join("jogo.exe"), "nada").unwrap();
        // Bem na divisa entre dois pedaços.
        let mut dll = vec![b'x'; (2 << 20) + 64 - 5];
        dll.extend(b"SteamUserStats");
        std::fs::write(raiz.join("Jogo_Data/Managed/Assembly-CSharp.dll"), dll).unwrap();
        std::fs::write(raiz.join("Galaxy64.dll"), "GalaxyPeer").unwrap();
        assert_eq!(ler_codigo(&raiz.join("jogo.exe")), Codigo { chama_a_steam: true, chama_a_gog: false, inteiro: true });
        let _ = std::fs::remove_dir_all(raiz);
    }
}
