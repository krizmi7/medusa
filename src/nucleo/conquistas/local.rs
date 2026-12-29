//! Conquistas que a Medusa comprova sozinha lendo o save, ou o registro que o próprio jogo grava. Só lê. Para cada jogo, guarda em
//! conquistas-locais.json como fazer isso; se os dados do jogo mudarem, a análise é refeita, e se ela não reconhecer a versão
//! nova, nada é marcado.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use super::instalacao::{self, ler_texto, Instalacao};
use super::registros::{self, Achadas};
use super::{esquema, registro, rpgmaker};
use crate::motor::{motor, registrar};
use crate::nucleo::saves::{self, locais, localizar};
use crate::nucleo::{banco, tempo, util};

/// Ao melhorar as regras da análise, este número sobe e as configurações antigas são refeitas.
const REGRAS: i64 = 2;
const CUPHEAD: &str = "268910";

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

// ---- o que se sabe de cada jogo ----

static VEZ: Mutex<()> = Mutex::new(());

fn arquivo() -> PathBuf {
    motor().pastas.dados.join("libre/conquistas-locais.json")
}

fn ler(arquivo: &Path) -> Map<String, Value> {
    std::fs::read(arquivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// A configuração deste jogo, mesmo pausada.
pub fn guardada(chave: &str) -> Value {
    ler(&arquivo()).remove(chave).unwrap_or(Value::Null)
}

fn em_uso(chave: &str) -> Option<Value> {
    Some(guardada(chave)).filter(|c| c.is_object() && c["stale"] != true)
}

fn guardar(chave: &str, c: &Value) {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut todas = ler(&arquivo());
    todas.insert(chave.into(), c.clone());
    if let Err(e) = util::gravar_arquivo(&arquivo(), &serde_json::to_vec_pretty(&todas).unwrap_or_default()) {
        registrar(&format!("conquistas pelo save: configuração não gravada: {e}"));
    }
}

fn pausar(chave: &str) {
    let mut c = guardada(chave);
    if c.is_object() && c["stale"] != true {
        c["stale"] = json!(true);
        guardar(chave, &c);
        registrar(&format!("conquistas pelo save de {chave}: o jogo mudou, pausadas"));
    }
}

fn configuracao(tipo: &str, pasta: &Path, a: &rpgmaker::Analise, antes: &Value) -> Value {
    let desde = if antes["enabledAt"].is_null() { json!(util::agora_ms()) } else { antes["enabledAt"].clone() };
    json!({ "provider": tipo, "gameDir": pasta, "fingerprint": rpgmaker::marca_dos_dados(pasta), "evidence": a.provas, "excluded": a.fora, "enabledAt": desde, "rules": REGRAS })
}

/// Tentativas que não deram em nada, para não repetir a análise até algo mudar.
static TENTADAS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn ja_tentada(chave: &str, qual: &str, como: &str) -> bool {
    TENTADAS.lock().unwrap().get_or_insert_default().insert(format!("{qual}|{chave}"), como.into()).is_some_and(|a| a == como)
}

fn pasta_do(i: &Instalacao) -> Option<PathBuf> {
    i.programa.as_deref().and_then(Path::parent).filter(|p| p.is_absolute()).map(Path::to_path_buf)
}

/// Este jogo é um BLACK SOULS que a Medusa sabe ler?
pub fn e_black_souls(jogo: &Value, i: &Instalacao) -> Option<PathBuf> {
    let pasta = pasta_do(i)?;
    if !rpgmaker::e_do_vx_ace(&pasta) {
        return None;
    }
    let ini = ler_texto(&pasta.join("Game.ini")).unwrap_or_default().to_lowercase();
    let pelo_ini = ini.lines().any(|l| l.split_once('=').is_some_and(|(c, v)| c.trim() == "title" && v.trim() == "black souls"));
    let titulo = t(jogo, "title").to_lowercase().replace(' ', "");
    let pelo_titulo = titulo.split_once("blacksouls").is_some_and(|(_, resto)| !["ii", "2", "3"].iter().any(|n| resto.starts_with(n)));
    (i.appids.iter().any(|(id, _)| id == rpgmaker::BLACK_SOULS) || pelo_ini || pelo_titulo).then_some(pasta)
}

/// Ativa sozinho o BLACK SOULS, se a versão instalada for a conhecida.
fn com_black_souls(chave: &str, jogo: &Value, i: &Instalacao) -> Option<Value> {
    let antes = guardada(chave);
    if antes.is_object() && antes["provider"] != "black-souls" {
        return None;
    }
    let pasta = e_black_souls(jogo, i)?;
    let marca = rpgmaker::marca_dos_dados(&pasta);
    if antes["stale"] != true && antes["rules"] == REGRAS && antes["fingerprint"] == marca.as_str() {
        return Some(antes);
    }
    if ja_tentada(chave, "black-souls", &marca) {
        return None;
    }
    let a = rpgmaker::analisar_black_souls(&pasta);
    if a.provas.is_empty() {
        registrar(&format!("conquistas pelo save de {}: {}", t(jogo, "title"), a.problemas.join(" ")));
        pausar(chave);
        return None;
    }
    let c = configuracao("black-souls", &pasta, &a, &antes);
    guardar(chave, &c);
    registrar(&format!("conquistas pelo save de {}: {} comprováveis", t(jogo, "title"), a.provas.len()));
    Some(c)
}

/// Qualquer outro RPG Maker: liga a lista da Steam aos dados instalados.
fn com_rpg_maker(chave: &str, jogo: &Value, i: &Instalacao) -> Option<Value> {
    let pasta = pasta_do(i)?;
    if matches!(rpgmaker::olhar(&pasta), rpgmaker::Achado::Nada) {
        return None;
    }
    let appid = i.appids.first().map(|(id, _)| id.clone())?;
    let marca = rpgmaker::marca_dos_dados(&pasta);
    let antes = guardada(chave);
    if antes["provider"] == "rpgmaker" && antes["stale"] != true && antes["rules"] == REGRAS && antes["fingerprint"] == marca.as_str() && antes["appId"] == appid.as_str() && antes["gameDir"] == json!(pasta) {
        return Some(antes);
    }
    // Sem a lista (sem internet, ou jogo sem conquistas), tenta de novo depois.
    let lista = esquema::buscar(&appid, "english").ok().flatten().filter(|l| !l.is_empty())?;
    if ja_tentada(chave, "rpgmaker", &format!("{appid}|{}|{marca}", pasta.display())) {
        return None;
    }
    let a = rpgmaker::analisar(&pasta, &lista);
    if a.provas.is_empty() {
        if antes["provider"] == "rpgmaker" {
            pausar(chave);
        }
        registrar(&format!("conquistas pelo save de {}: nenhuma ligação segura. {}", t(jogo, "title"), a.problemas.join(" ")));
        return None;
    }
    let mut c = configuracao("rpgmaker", &pasta, &a, if antes["provider"] == "rpgmaker" { &antes } else { &Value::Null });
    c["appId"] = json!(appid);
    guardar(chave, &c);
    registrar(&format!("conquistas pelo save de {}: {} de {} comprováveis", t(jogo, "title"), a.provas.len(), lista.len()));
    Some(c)
}

/// (empresa, produto) de um jogo da Unity: é onde ele guarda coisas no Registro.
fn da_unity(i: &Instalacao) -> Option<(String, String)> {
    let programa = i.programa.as_deref()?;
    let info = ler_texto(&programa.parent()?.join(format!("{}_Data/app.info", programa.file_stem()?.to_string_lossy())))?;
    let mut l = info.lines().map(|l| l.trim().to_string());
    Some((l.next()?, l.next()?)).filter(|(a, b)| !a.is_empty() && !b.is_empty())
}

/// O que muda quando o jogo grava no Registro.
fn marca_do_registro(jogo: &Value, i: &Instalacao) -> Option<String> {
    da_unity(i)?;
    #[cfg(windows)]
    return registro_da_unity(jogo, i).map(|t| sha1_smol::Sha1::from(t).digest().to_string());
    #[cfg(not(windows))]
    registro_do_prefixo(jogo).and_then(|r| std::fs::metadata(r).ok()).map(|m| localizar::quando(&m).to_string())
}

/// O Registro deste jogo, escrito como o Wine o guarda.
#[cfg(windows)]
fn registro_da_unity(_jogo: &Value, i: &Instalacao) -> Option<String> {
    let (empresa, produto) = da_unity(i)?;
    crate::sistema::registro::como_o_wine(&format!("Software\\{empresa}\\{produto}"))
}

/// O Registro do prefixo do jogo.
#[cfg(not(windows))]
fn registro_da_unity(jogo: &Value, _i: &Instalacao) -> Option<String> {
    ler_texto(&registro_do_prefixo(jogo)?)
}

#[cfg(not(windows))]
fn registro_do_prefixo(jogo: &Value) -> Option<PathBuf> {
    let p = locais::prefixo(jogo)?;
    [p.join("user.reg"), p.join("pfx/user.reg")].into_iter().find(|a| a.is_file())
}

/// Qualquer jogo: procura, nos saves dele, um registro de conquistas com os nomes da Steam.
fn com_registro_do_jogo(chave: &str, jogo: &Value, i: &Instalacao) -> Option<Value> {
    let antes = guardada(chave);
    if antes.is_object() && antes["stale"] != true && antes["provider"] != "game-record" {
        return None;
    }
    let ja = || Some(antes.clone()).filter(|a| a["provider"] == "game-record" && a["stale"] != true);
    let nomes: Vec<String> = esquema::pegar(chave, false).iter().map(|c| t(c, "name").to_string()).filter(|n| !n.is_empty()).collect();
    if nomes.is_empty() {
        return None;
    }
    let (mut arquivos, pastas) = saves::onde_estao(jogo);
    arquivos.truncate(400);
    let marca = |a: &PathBuf| std::fs::metadata(a).map_or(String::new(), |m| format!("{}:{}:{}", a.display(), m.len(), localizar::quando(&m)));
    let como = arquivos.iter().map(marca).chain(marca_do_registro(jogo, i)).collect::<Vec<_>>().join("|");
    if ja_tentada(chave, "registro", &format!("{}|{como}", nomes.len())) {
        return ja();
    }
    let mut achadas = Achadas::default();
    ler_registros(&arquivos, jogo, i, &nomes, &mut achadas);
    if achadas.vistas.is_empty() {
        return ja();
    }
    let c = json!({
        "provider": "game-record", "gameDir": pasta_do(i), "fingerprint": "", "evidence": {}, "excluded": {}, "rules": REGRAS,
        "enabledAt": if antes["enabledAt"].is_null() { json!(util::agora_ms()) } else { antes["enabledAt"].clone() },
        "record": { "files": arquivos, "folders": pastas, "registry": [], "seen": achadas.vistas, "names": nomes },
    });
    if antes["record"] != c["record"] {
        guardar(chave, &c);
        registrar(&format!("{} grava as próprias conquistas: {} de {} citadas", t(jogo, "title"), achadas.vistas.len(), nomes.len()));
    }
    Some(c)
}

fn ler_registros(arquivos: &[PathBuf], jogo: &Value, i: &Instalacao, nomes: &[String], achadas: &mut Achadas) {
    for a in arquivos {
        if let Ok(d) = std::fs::metadata(a).and_then(|m| if m.is_file() && m.len() <= 16 << 20 { std::fs::read(a) } else { Ok(Vec::new()) }) {
            registros::no_arquivo(&a.to_string_lossy(), &d, nomes, achadas);
        }
    }
    if let (Some((empresa, produto)), Some(reg)) = (da_unity(i), registro_da_unity(jogo, i)) {
        registros::no_registro(&reg, &empresa, &produto, nomes, achadas);
    }
}

// ---- ler o progresso ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tipo {
    Cuphead,
    RpgMaker,
    Registro,
}

pub struct Leitor {
    tipo: Tipo,
    config: Value,
}

/// Quem lê o progresso deste jogo, se alguém.
pub fn leitor(chave: &str, jogo: &Value, i: &Instalacao) -> Option<Leitor> {
    let cuphead = i.appids.iter().any(|(id, _)| id == CUPHEAD) || i.programa.as_deref().and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case("cuphead.exe"));
    if cuphead {
        return Some(Leitor { tipo: Tipo::Cuphead, config: Value::Null });
    }
    let config = em_uso(chave).or_else(|| com_black_souls(chave, jogo, i))?;
    let tipo = if config["provider"] == "game-record" { Tipo::Registro } else { Tipo::RpgMaker };
    Some(Leitor { tipo, config })
}

impl Leitor {
    pub fn nome(&self) -> &'static str {
        match (self.tipo, t(&self.config, "provider")) {
            (Tipo::Registro, _) => "Registro de conquistas do próprio jogo",
            (_, "rpgmaker") => "Arquivo de save (RPG Maker)",
            _ => "Arquivo de save",
        }
    }

    pub fn arquivos(&self, jogo: &Value) -> Vec<PathBuf> {
        match self.tipo {
            Tipo::Cuphead => (0..3).map(|n| locais::pastas(jogo).roaming.join(format!("Cuphead/cuphead_player_data_v1_slot_{n}.sav"))).collect(),
            Tipo::RpgMaker => {
                let geral = |a: &PathBuf| ["global.", "config."].iter().any(|n| a.file_name().is_some_and(|f| f.to_string_lossy().to_lowercase().starts_with(n)));
                tempo::saves_na_instalacao(&Path::new(t(&self.config, "gameDir")).join("Game.exe").to_string_lossy()).into_iter().filter(|a| !geral(a)).collect()
            }
            Tipo::Registro => {
                let r = &self.config["record"];
                let textos = |c: &str| r[c].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(PathBuf::from)).collect::<Vec<_>>();
                let mut l = textos("files");
                // Um save novo nas mesmas pastas.
                for p in textos("folders").iter().take(8) {
                    l.extend(std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| e.path()).filter(|a| !l.contains(a)).collect::<Vec<_>>());
                }
                l.truncate(400);
                l
            }
        }
    }

    /// As conquistas que ele consegue comprovar.
    pub fn comprovaveis(&self) -> Vec<String> {
        let nomes = |v: &Value| v.as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect::<Vec<_>>();
        match self.tipo {
            Tipo::Cuphead => DO_CUPHEAD.iter().map(|n| n.to_string()).collect(),
            Tipo::RpgMaker => self.config["evidence"].as_object().into_iter().flatten().map(|(n, _)| n.clone()).collect(),
            Tipo::Registro => nomes(if self.config["record"]["names"].is_array() { &self.config["record"]["names"] } else { &self.config["record"]["seen"] }),
        }
    }

    /// (conquista → quando, se todos os arquivos puderam ser lidos).
    fn ler(&self, jogo: &Value, i: &Instalacao) -> (BTreeMap<String, i64>, bool) {
        let (mut feitas, mut inteiros) = (BTreeMap::new(), true);
        if self.tipo == Tipo::Registro {
            let mut achadas = Achadas::default();
            let nomes = self.comprovaveis();
            ler_registros(&[], jogo, i, &nomes, &mut achadas);
            feitas.extend(achadas.feitas.into_iter().map(|n| (n, util::agora_ms())));
            for a in self.arquivos(jogo) {
                let mut achadas = Achadas::default();
                ler_registros(std::slice::from_ref(&a), &Value::Null, &Instalacao::default(), &nomes, &mut achadas);
                let quando = std::fs::metadata(&a).map_or(util::agora_ms(), |m| localizar::quando(&m));
                achadas.feitas.into_iter().for_each(|n| { feitas.entry(n).or_insert(quando); });
            }
            return (feitas, true);
        }
        for a in self.arquivos(jogo).into_iter().filter(|a| a.is_file()) {
            let (Ok(d), Ok(m)) = (std::fs::read(&a), std::fs::metadata(&a)) else { continue };
            let nomes: Option<Vec<String>> = match self.tipo {
                Tipo::Cuphead => serde_json::from_slice(d.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&d)).ok().map(|v| do_cuphead(&v).into_iter().map(String::from).collect()),
                _ => rpgmaker::ler_save(&a.to_string_lossy(), &d).and_then(|s| Some(s.comprovadas(self.config["evidence"].as_object()?).into_iter().map(String::from).collect())),
            };
            // Pela metade: o jogo está gravando agora.
            let Some(nomes) = nomes else {
                inteiros = false;
                continue;
            };
            let quando = localizar::quando(&m);
            nomes.into_iter().for_each(|n| {
                feitas.entry(n).and_modify(|q: &mut i64| *q = (*q).min(quando)).or_insert(quando);
            });
        }
        (feitas, inteiros)
    }
}

/// O que já foi lido de cada jogo: a data e o tamanho dos saves.
static LIDOS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static MARCAS: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// Depois de zerar as conquistas, os saves são lidos de novo.
pub fn esquecer(chave: &str) {
    LIDOS.lock().unwrap().get_or_insert_default().remove(chave);
}

/// O jogo foi atualizado desde a análise? Confere no máximo uma vez por minuto: são centenas de arquivos.
fn em_dia(chave: &str, jogo: &Value, i: &Instalacao, l: &Leitor) -> bool {
    if l.tipo != Tipo::RpgMaker || MARCAS.lock().unwrap().get_or_insert_default().get(chave).is_some_and(|q| q.elapsed() < Duration::from_secs(60)) {
        return true;
    }
    MARCAS.lock().unwrap().get_or_insert_default().insert(chave.into(), Instant::now());
    let c = &l.config;
    if c["rules"] == REGRAS && c["fingerprint"] == rpgmaker::marca_dos_dados(Path::new(t(c, "gameDir"))).as_str() {
        return true;
    }
    if c["provider"] == "black-souls" {
        com_black_souls(chave, jogo, i);
    } else {
        pausar(chave);
    }
    esquecer(chave);
    false
}

/// Lê o progresso salvo e registra as conquistas comprovadas. Quase de graça quando nada mudou. Devolve quantas são novas.
pub fn conferir(chave: &str, jogo: &Value, avisar: bool) -> usize {
    let i = instalacao::ver(jogo);
    let Some(l) = leitor(chave, jogo, &i) else { return 0 };
    if !em_dia(chave, jogo, &i, &l) {
        return 0;
    }
    let mut vistos: Vec<String> = l.arquivos(jogo).iter().filter_map(|a| std::fs::metadata(a).ok().map(|m| format!("{}:{}:{}", a.display(), localizar::quando(&m), m.len()))).collect();
    if l.tipo == Tipo::Registro {
        vistos.extend(marca_do_registro(jogo, &i));
    }
    let marca = vistos.join("|");
    let antes = LIDOS.lock().unwrap().get_or_insert_default().insert(chave.into(), marca.clone());
    if marca.is_empty() || antes.as_ref() == Some(&marca) {
        return 0;
    }
    let reler = || drop(LIDOS.lock().unwrap().get_or_insert_default().insert(chave.into(), "reler".into()));
    let (feitas, inteiros) = l.ler(jogo, &i);
    if !inteiros {
        reler();
    }
    if feitas.is_empty() {
        return 0;
    }
    // Só nomes que existem na lista do jogo. Sem ela, nada é marcado agora, e o save é relido quando ela chegar.
    let nomes: HashSet<String> = esquema::pegar(chave, false).iter().map(|c| t(c, "name").to_uppercase()).collect();
    if nomes.is_empty() {
        if antes.is_none() { esquecer(chave) } else { reler() }
        return 0;
    }
    let valem: Vec<Value> = feitas.iter().filter(|(n, _)| nomes.contains(&n.to_uppercase())).map(|(n, q)| json!({ "name": n, "unlockTime": q, "origin": "medusa-local" })).collect();
    // A primeira leitura é o progresso antigo: entra sem avisar.
    registro::juntar(chave, &valem, avisar && antes.is_some()).unwrap_or_else(|e| {
        registrar(&format!("conquistas pelo save de {chave}: {e}"));
        reler();
        0
    })
}

// ---- ativar sozinho ----

fn verificados() -> PathBuf {
    motor().pastas.dados.join("libre/registros-verificados.json")
}

/// Vê se dá para comprovar as conquistas deste jogo pelo save. `rapido`: ao abrir a Medusa, a busca nos saves só se repete em
/// quem foi jogado desde a última vez, ou a cada 7 dias.
pub fn ativar(chave: &str, rapido: bool) {
    static UM: Mutex<()> = Mutex::new(());
    let _vez = UM.lock().unwrap_or_else(|e| e.into_inner());
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() || jogo["isDeleted"] == true || t(&jogo, "executablePath").is_empty() {
        return;
    }
    let i = instalacao::ver(&jogo);
    let antes = em_uso(chave);
    let mut c = com_black_souls(chave, &jogo, &i).or_else(|| com_rpg_maker(chave, &jogo, &i));
    if c.is_none() {
        let visto = ler(&verificados()).get(chave).and_then(Value::as_i64).unwrap_or(0);
        let jogou = util::instante_de(&jogo["lastTimePlayed"]);
        if !rapido || jogou > visto || util::agora_ms() - visto > 7 * 24 * 3600 * 1000 || antes.as_ref().is_some_and(|a| a["provider"] == "game-record") {
            c = com_registro_do_jogo(chave, &jogo, &i);
            let mut v = ler(&verificados());
            v.insert(chave.into(), json!(util::agora_ms()));
            let _ = util::gravar_arquivo(&verificados(), Value::Object(v).to_string().as_bytes());
        }
    }
    if c.is_some() && c != antes {
        esquecer(chave);
        conferir(chave, &jogo, false);
        registro::mudou_na_tela(chave);
    }
}

pub fn ativar_todos() {
    for (chave, _) in banco::todos(banco::JOGOS) {
        if motor().saindo.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        ativar(&chave, true);
    }
}

/// O progresso de uma versão do save, para comparar com outra: horas de jogo e conquistas. Nada: não dá para saber.
pub fn progresso_de(jogo: &Value, copias: &[(PathBuf, String)]) -> Value {
    let chave = format!("{}:{}", t(jogo, "shop"), t(jogo, "objectId"));
    let i = instalacao::ver(jogo);
    let ms = copias.iter().filter_map(|(p, original)| tempo::no_save(original, &std::fs::read(p).ok()?)).max().unwrap_or(0);
    let mut provadas = None;
    if let Some(l) = leitor(&chave, jogo, &i).filter(|l| l.tipo != Tipo::Registro) {
        let nome = |a: &str| a.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
        let dele: HashSet<String> = l.arquivos(jogo).iter().map(|a| nome(&a.to_string_lossy())).collect();
        let mut feitas = HashSet::new();
        for (p, original) in copias.iter().filter(|(_, o)| dele.contains(&nome(o)) || l.tipo == Tipo::RpgMaker && tempo::e_save_do_rpg_maker(o)) {
            provadas.get_or_insert(0);
            let Ok(d) = std::fs::read(p) else { continue };
            if l.tipo == Tipo::Cuphead {
                feitas.extend(serde_json::from_slice(&d).map(|v| do_cuphead(&v)).unwrap_or_default().into_iter().map(String::from));
            } else if let (Some(s), Some(e)) = (rpgmaker::ler_save(original, &d), l.config["evidence"].as_object()) {
                feitas.extend(s.comprovadas(e).into_iter().map(String::from));
            }
        }
        provadas = provadas.map(|_| feitas.len());
    }
    let mut partes = Vec::new();
    if ms > 0 {
        let h = format!("{:.1}", ms as f64 / 3_600_000.0);
        partes.push(format!("{} h de jogo", h.strip_suffix(".0").unwrap_or(&h).replace('.', ",")));
    }
    if let Some(n) = provadas {
        partes.push(format!("{n} {} no save", if n == 1 { "conquista" } else { "conquistas" }));
    }
    // As horas pesam mais; as conquistas desempatam.
    if partes.is_empty() { Value::Null } else { json!({ "score": (ms as f64 / 1000.0 * 60.0).round() * 1000.0 + provadas.unwrap_or(0) as f64, "label": partes.join(" · ") }) }
}

// ---- Cuphead ----
// O save guarda tudo o que as regras do próprio jogo olham para liberar estas. As que dependem de algo que ele não guarda
// (terminar uma fase sem tomar dano) ficam de fora.

const DO_CUPHEAD: [&str; 18] = [
    "DefeatBoss", "CompleteWorld1", "CompleteWorld2", "CompleteWorld3", "ARankWorld1", "ARankWorld2", "ARankWorld3", "ARankWorld4", "NewGamePlus", "PacifistRun", "SRank", "CompleteDicePalace", "CompleteDevil",
    "GoodEnding", "FoundAllMoney", "FoundAllLevelMoney", "UnlockedAllSupers", "ParryChain",
];

fn do_cuphead(save: &Value) -> Vec<&'static str> {
    const MUNDOS: [&[i64]; 4] = [
        &[6, 1450863107, 1449745424, 1450266910, 7],
        &[1451300935, 1456125457, 1460200177, 1432722919, 1428495827],
        &[1429976377, 2, 1456740288, 1430652919, 1452935394, 1446558823, 5],
        &[1465296077, 1466688317],
    ];
    const CORRIDA: [i64; 6] = [1464969490, 1464969491, 1499704951, 1496818712, 1464969492, 1464969493];
    const SUPERS: [i64; 3] = [1456815409, 1467617939, 1495012282];
    const A_MENOS: i64 = 9;
    const S: i64 = 12;
    const PACIFISTA: i64 = 13;
    let fases: HashMap<i64, &Value> = save["levelDataManager"]["levelObjects"].as_array().into_iter().flatten().filter_map(|f| Some((f["levelID"].as_i64()?, f))).collect();
    let feita = |id: &i64| fases.get(id).is_some_and(|f| f["completed"] == true);
    let ao_menos = |ids: &[i64], campo: &str, minimo: i64| ids.iter().all(|id| feita(id) && fases[id][campo].as_i64().unwrap_or(-1) >= minimo);
    let chefes: Vec<i64> = MUNDOS.concat();
    let mut l = Vec::new();
    let mut se = |vale: bool, nome: &'static str| if vale { l.push(nome) };
    se(chefes.iter().any(feita), "DefeatBoss");
    for (i, m) in MUNDOS.iter().enumerate() {
        // "CompleteWorld4" pode ser a ilha da expansão na Steam de hoje: só as três primeiras.
        if i < 3 {
            se(m.iter().all(feita), DO_CUPHEAD[1 + i]);
        }
        se(ao_menos(m, "grade", A_MENOS), DO_CUPHEAD[4 + i]);
    }
    se(ao_menos(&chefes, "difficultyBeaten", 2), "NewGamePlus");
    se(ao_menos(&CORRIDA, "grade", PACIFISTA), "PacifistRun");
    se(chefes.iter().any(|id| feita(id) && fases[id]["grade"] == S), "SRank");
    se(feita(&1465296077), "CompleteDicePalace");
    se(feita(&1466688317), "CompleteDevil");
    se(feita(&1466688317), "GoodEnding");
    let moedas = &save["coinManager"];
    se(moedas["coins"].as_array().is_some_and(|c| c.iter().filter(|c| c["collected"] == true).count() >= 40), "FoundAllMoney");
    let todas = |f: &Value| f["level"].as_i64().is_some_and(|n| CORRIDA.contains(&n)) && (1..=5).all(|n| f[format!("Coin{n}Collected")] == true);
    se(moedas["LevelsAndCoins"].as_array().is_some_and(|f| f.iter().any(todas)), "FoundAllLevelMoney");
    for quem in ["playerOne", "playerTwo"] {
        se(save["inventories"][quem]["_supers"].as_array().is_some_and(|s| SUPERS.iter().all(|x| s.contains(&json!(x)))), "UnlockedAllSupers");
        se(save["statictics"][quem]["numParriesInRow"].as_i64().unwrap_or(0) >= 5, "ParryChain");
    }
    l.dedup();
    l
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cuphead() {
        let fase = |id: i64, nota: i64| json!({ "levelID": id, "completed": true, "grade": nota, "difficultyBeaten": 1 });
        let mundo1: Vec<Value> = [6, 1450863107, 1449745424, 1450266910, 7].map(|i| fase(i, if i == 6 { 12 } else { 9 })).into();
        let save = json!({ "levelDataManager": { "levelObjects": mundo1 }, "statictics": { "playerOne": { "numParriesInRow": 5 }, "playerTwo": 0 }, "coinManager": { "coins": [], "LevelsAndCoins": [] } });
        assert_eq!(do_cuphead(&save), ["DefeatBoss", "CompleteWorld1", "ARankWorld1", "SRank", "ParryChain"]);
        assert!(do_cuphead(&json!({})).is_empty());
    }

}
