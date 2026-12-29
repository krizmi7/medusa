//! Onde estão os saves deste jogo neste PC, e de onde veio essa informação. A pasta escolhida pela pessoa vale mais; depois a
//! lista do Ludusavi (jogos conhecidos) e, por fim, o que a Medusa descobre sozinha. As mesmas regras de save-locations.ts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use super::localizar::{self, Jogo, Lugar, Resultado};
use super::wine::{Espaco, Pastas};
use crate::motor::{motor, registrar};
#[cfg(not(windows))]
use crate::nucleo::{abrir::e_do_windows, proton};
use crate::nucleo::{conquistas, util};
use crate::sistema;

#[derive(Clone, Debug, Default)]
pub struct Local {
    pub fonte: String,
    /// De onde veio a informação, para a tela.
    pub motivo: String,
    pub motor: Option<String>,
    pub lugares: Vec<Lugar>,
    /// Como estão escritos na lista do Ludusavi (vazio quando o jogo é conhecido por ele).
    pub padroes: Vec<String>,
    pub arquivos: Vec<(PathBuf, u64)>,
    /// Parte do save fica no Registro do Windows.
    pub registro: bool,
    /// A pasta que a pessoa escolheu, mesmo que a Medusa use outra.
    pub escolhida: Option<String>,
    pub aviso: Option<String>,
}

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

/// Prefixo do Proton de um jogo de Windows. Nada nos jogos feitos para Linux.
#[cfg(windows)]
pub fn prefixo(_jogo: &Value) -> Option<PathBuf> {
    Some(PathBuf::new())
}

/// Prefixo do Proton de um jogo de Windows. Nada nos jogos feitos para Linux.
#[cfg(not(windows))]
pub fn prefixo(jogo: &Value) -> Option<PathBuf> {
    let programa = t(jogo, "executablePath").to_lowercase();
    let do_windows = e_do_windows(&programa) || [".bat", ".cmd", ".lnk"].iter().any(|f| programa.ends_with(f));
    do_windows.then(|| proton::prefixo_do_jogo(&motor().pastas, t(jogo, "winePrefixPath"), t(jogo, "objectId")).into())
}

#[cfg(windows)]
pub fn pastas(_jogo: &Value) -> Pastas {
    Pastas::deste_pc()
}

#[cfg(not(windows))]
pub fn pastas(jogo: &Value) -> Pastas {
    if let Some(p) = prefixo(jogo) {
        return Pastas::do_prefixo(&p);
    }
    // Jogo feito para Linux.
    let casa = &motor().pastas.casa;
    let do_ambiente = |nome: &str, padrao: &str| std::env::var_os(nome).filter(|v| !v.is_empty()).map_or_else(|| casa.join(padrao), PathBuf::from);
    let ajustes = do_ambiente("XDG_CONFIG_HOME", ".config");
    let documentos = motor().pastas.da_pessoa()["documents"].as_str().map_or_else(|| casa.join("Documents"), PathBuf::from);
    Pastas {
        wine: false,
        low: ajustes.join("unity3d"),
        roaming: ajustes,
        local: do_ambiente("XDG_DATA_HOME", ".local/share"),
        documentos,
        salvos: casa.join("Saved Games"),
        publicos: None,
        programas: None,
    }
}

fn para_localizar(jogo: &Value) -> Jogo {
    let mut appids: Vec<String> = conquistas::instalacao::ver(jogo).appids.iter().map(|a| a.0.clone()).collect();
    let id = t(jogo, "objectId");
    if t(jogo, "shop") == "steam" && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && !appids.iter().any(|a| a == id) {
        appids.push(id.into());
    }
    Jogo { titulo: t(jogo, "title").into(), programa: Some(t(jogo, "executablePath")).filter(|p| !p.is_empty()).map(PathBuf::from), appids }
}

/// As pastas em que cada emulador da Steam guardaria o save deste jogo: pelo número dele, só ele as usa.
pub fn dos_emuladores(jogo: &Value) -> Vec<PathBuf> {
    super::wine::pastas_dos_emuladores(&para_localizar(jogo).appids, &pastas(jogo))
}

// ---- a lista do Ludusavi ----

fn pasta_do_ludusavi() -> PathBuf {
    motor().pastas.dados.join("ludusavi")
}

/// A configuração e a lista de saves do Ludusavi entram na pasta de dados na primeira vez.
pub fn preparar() {
    let (de, para) = (motor().pastas.recursos.join("ludusavi"), pasta_do_ludusavi());
    let _ = std::fs::create_dir_all(&para);
    for nome in ["config.yaml", "manifest.yaml"] {
        if !para.join(nome).exists() {
            if let Err(e) = std::fs::copy(de.join(nome), para.join(nome)) {
                registrar(&format!("Ludusavi: {nome} não foi copiado: {e}"));
            }
        }
    }
}

/// A lista de onde cada jogo salva, conferida no máximo uma vez por semana.
pub fn atualizar_lista() {
    const LISTA: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
    let (alvo, marca) = (pasta_do_ludusavi().join("manifest.yaml"), pasta_do_ludusavi().join("manifest-medusa.json"));
    let mut estado: Value = std::fs::read(&marca).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or(json!({}));
    if estado["checkedAt"].as_i64().is_some_and(|q| util::agora_ms() - q < 7 * 24 * 3600 * 1000) {
        return;
    }
    let baixar = || -> Result<Option<(String, Value)>, String> {
        let mut p = crate::nucleo::rede::agente().get(&*crate::nucleo::rede::endereco(LISTA)).config().timeout_global(Some(Duration::from_secs(180))).http_status_as_error(false).build();
        if let Some(e) = estado["etag"].as_str().filter(|_| alvo.exists()) {
            p = p.header("if-none-match", e);
        }
        let mut r = p.call().map_err(|e| e.to_string())?;
        if r.status().as_u16() == 304 {
            return Ok(None);
        }
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        let etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map_or(Value::Null, |v| json!(v));
        let texto = r.body_mut().with_config().limit(256 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
        // A lista de verdade tem milhares de jogos; uma página de erro ou um corte não passa daqui.
        let jogos = texto.lines().filter(|l| l.ends_with(':') && l.chars().next().is_some_and(|c| !c.is_whitespace())).count();
        if texto.len() < 5_000_000 || jogos < 10_000 {
            return Err("a lista veio incompleta".into());
        }
        Ok(Some((texto, etag)))
    };
    match baixar() {
        Ok(nova) => {
            if let Some((texto, etag)) = nova {
                if let Err(e) = util::gravar_arquivo(&alvo, texto.as_bytes()) {
                    return registrar(&format!("lista de saves não gravada: {e}"));
                }
                estado["etag"] = etag;
                registrar("lista de saves atualizada");
            }
            estado["checkedAt"] = json!(util::agora_ms());
            let _ = util::gravar_arquivo(&marca, estado.to_string().as_bytes());
        }
        Err(e) => registrar(&format!("lista de saves não atualizada: {e}")),
    }
}

fn configuracao() -> Option<Value> {
    serde_yaml_ng::from_str(&std::fs::read_to_string(pasta_do_ludusavi().join("config.yaml")).ok()?).ok()
}

/// Os padrões guardados para este jogo.
fn guardados(id: &str) -> Option<Vec<String>> {
    let c = configuracao()?;
    let jogo = c["customGames"].as_array()?.iter().find(|g| g["name"] == id)?;
    let l: Vec<String> = jogo["files"].as_array()?.iter().filter_map(|f| f.as_str().map(String::from)).collect();
    (!l.is_empty()).then_some(l)
}

/// Uma cópia da configuração para um pedido só. O Ludusavi não entende "pasta/**" como "tudo dentro da pasta".
pub fn configuracao_para(pasta: &Path) -> Result<(), String> {
    let mut c = configuracao().ok_or("A configuração dos saves não pôde ser lida.")?;
    for arquivo in c["customGames"].as_array_mut().into_iter().flatten().filter_map(|g| g["files"].as_array_mut()).flatten() {
        if let Some(inteira) = arquivo.as_str().and_then(|a| a.strip_suffix("/**")).map(String::from) {
            *arquivo = json!(inteira);
        }
    }
    let texto = serde_yaml_ng::to_string(&c).map_err(|e| e.to_string())?;
    std::fs::write(pasta.join("config.yaml"), texto).and_then(|_| crate::so::ligar_arquivo(&pasta_do_ludusavi().join("manifest.yaml"), &pasta.join("manifest.yaml"))).map_err(|e| e.to_string())
}

pub fn primeiro_guardado(id: &str) -> Option<String> {
    guardados(id)?.into_iter().next()
}

fn guardar(id: &str, padroes: &[String]) -> Result<(), String> {
    let mut c = configuracao().ok_or("A configuração dos saves não pôde ser lida.")?;
    let mut jogos: Vec<Value> = c["customGames"].as_array().cloned().unwrap_or_default();
    jogos.retain(|g| g["name"] != id);
    if !padroes.is_empty() {
        jogos.push(json!({ "name": id, "files": padroes, "registry": [] }));
    }
    c["customGames"] = Value::Array(jogos);
    let texto = serde_yaml_ng::to_string(&c).map_err(|e| e.to_string())?;
    util::gravar_arquivo(&pasta_do_ludusavi().join("config.yaml"), texto.as_bytes()).map_err(|e| e.to_string())
}

/// A pasta escolhida pela pessoa (nada = tirar a escolha).
pub fn escolher(id: &str, pasta: Option<&str>) -> Result<(), String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    guardar(id, &pasta.map(String::from).into_iter().collect::<Vec<_>>())
}

/// Os arquivos, e se há algo no Registro.
type DaLista = (Vec<(PathBuf, u64)>, bool);
type NaLista = HashMap<String, (Instant, DaLista)>;
static NA_LISTA: Mutex<Option<NaLista>> = Mutex::new(None);

/// O que o Ludusavi acha para este título. `lembrado`: antes de abrir o jogo ele não é perguntado duas vezes.
fn da_lista(titulo: &str, prefixo: Option<&Path>, lembrado: bool) -> DaLista {
    let chave = format!("{}|{titulo}", prefixo.map(|p| p.display().to_string()).unwrap_or_default());
    if lembrado {
        if let Some((quando, l)) = NA_LISTA.lock().unwrap().get_or_insert_default().get(&chave) {
            if quando.elapsed() < Duration::from_secs(600) {
                return l.clone();
            }
        }
    }
    let mut c = std::process::Command::new(motor().pastas.ajudante("ludusavi/ludusavi"));
    c.arg("--config").arg(pasta_do_ludusavi()).args(["--no-manifest-update", "backup"]);
    if let Some(p) = prefixo.filter(|p| !p.as_os_str().is_empty()) {
        c.arg("--wine-prefix").arg(p);
    }
    c.args(["--api", "--force", "--preview", "--", titulo]).stdin(Stdio::null()).stderr(Stdio::null());
    sistema::ambiente_original(&mut c);
    let saida: Value = c.output().ok().filter(|r| r.status.success()).and_then(|r| serde_json::from_slice(&r.stdout).ok()).unwrap_or(Value::Null);
    // Com um prefixo, o Ludusavi também leva o Registro inteiro do Wine, que não é save.
    let registro = |a: &Path| {
        let nome = a.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        ["system.reg", "user.reg", "userdef.reg"].contains(&nome.as_str()) && prefixo.is_some_and(|p| a.parent() == Some(p))
    };
    let lista: Vec<(PathBuf, u64)> = saida["games"][titulo]["files"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, i)| i["ignored"] != true)
        .map(|(a, i)| (PathBuf::from(util::juntar(a, "")), i["bytes"].as_u64().unwrap_or(0)))
        .filter(|(a, _)| !registro(a))
        .collect();
    // No Linux, o Registro é o do Wine inteiro, e fica de fora.
    let no_registro = cfg!(windows) && saida["games"][titulo]["registry"].as_object().is_some_and(|r| r.values().any(|i| i["ignored"] != true));
    let lista = (lista, no_registro);
    NA_LISTA.lock().unwrap().get_or_insert_default().insert(chave, (Instant::now(), lista.clone()));
    lista
}

// ---- o que a Medusa decidiu, por jogo ----

/// Uma decisão de cada vez: todas gravam nos mesmos dois arquivos.
static VEZ: Mutex<()> = Mutex::new(());

fn arquivo() -> PathBuf {
    motor().pastas.dados.join("libre/save-locations.json")
}

fn decididos() -> Map<String, Value> {
    std::fs::read(arquivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn gravar_decididos(d: &Map<String, Value>) -> Result<(), String> {
    util::gravar_arquivo(&arquivo(), &serde_json::to_vec_pretty(d).unwrap()).map_err(|e| e.to_string())
}

fn textos(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

fn lugares(v: &Value) -> Vec<Lugar> {
    v.as_array().into_iter().flatten().map(|l| Lugar { pasta: t(l, "dir").into(), padrao: t(l, "pattern").into() }).collect()
}

fn registro_de(l: &Local) -> Value {
    json!({
        "source": l.fonte, "reason": l.motivo, "engine": l.motor,
        "specs": l.lugares.iter().map(|x| json!({ "dir": x.pasta, "pattern": x.padrao })).collect::<Vec<_>>(),
        "globs": l.padroes, "userFolder": l.escolhida, "at": util::agora_ms(),
    })
}

fn guardar_decisao(id: &str, titulo: &str, l: &Local) -> Result<(), String> {
    if guardados(id).unwrap_or_default() != l.padroes {
        guardar(id, &l.padroes)?;
    }
    let mut d = decididos();
    let antes = &d.get(id).cloned().unwrap_or(Value::Null);
    if antes.is_null() || textos(&antes["globs"]) != l.padroes || antes["source"] != l.fonte.as_str() || antes["userFolder"].as_str() != l.escolhida.as_deref() {
        d.insert(id.into(), registro_de(l));
        gravar_decididos(&d)?;
        registrar(&format!("saves de {titulo}: {} ({})", l.motivo, l.fonte));
    }
    Ok(())
}

fn esquecer_decisao(id: &str) -> Result<(), String> {
    guardar(id, &[])?;
    let mut d = decididos();
    d.remove(id);
    gravar_decididos(&d)
}

fn com(r: Resultado, fonte: &str, escolhida: Option<&str>, aviso: Option<&str>) -> Local {
    Local {
        fonte: fonte.into(),
        motivo: r.motivo,
        motor: r.motor,
        padroes: localizar::para_o_ludusavi(&r.lugares),
        lugares: r.lugares,
        arquivos: r.arquivos.into_iter().map(|a| (a.arquivo, a.bytes)).collect(),
        escolhida: escolhida.map(String::from),
        aviso: aviso.map(String::from),
        registro: false,
    }
}

/// A parte do save que fica no Registro, copiada pelo Ludusavi para `pasta`: (arquivo, código).
pub fn do_registro(titulo: &str, pasta: &Path) -> Result<Option<(PathBuf, String)>, String> {
    let mut c = std::process::Command::new(motor().pastas.ajudante("ludusavi/ludusavi"));
    c.arg("--config").arg(pasta_do_ludusavi()).args(["--no-manifest-update", "backup", "--api", "--force", "--no-cloud-sync", "--format", "simple", "--path"]).arg(pasta).arg("--").arg(titulo);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    sistema::ambiente_original(&mut c);
    c.output().map_err(|e| e.to_string())?;
    for dir in std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.path()) {
        let mapa: Value = std::fs::read_to_string(dir.join("mapping.yaml")).ok().and_then(|t| serde_yaml_ng::from_str(&t).ok()).unwrap_or(Value::Null);
        // O nome depende da versão do Ludusavi.
        let arquivo = ["registry.reg", "registry.yaml"].map(|n| dir.join(n)).into_iter().find(|a| a.is_file());
        if let (Some(codigo), Some(arquivo)) = (mapa["backups"][0]["registry"]["hash"].as_str(), arquivo) {
            return Ok(Some((arquivo, codigo.into())));
        }
    }
    Err("O Ludusavi não conseguiu ler todos os saves.".into())
}

/// Decide onde estão os saves. `titulo`: o nome do jogo na lista do Ludusavi, se for um conhecido.
pub fn decidir(jogo: &Value, titulo: Option<&str>, lembrado: bool) -> Result<Local, String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let id = t(jogo, "objectId");
    let nome = t(jogo, "title");
    let (antes, entrada) = (decididos().get(id).cloned(), guardados(id));
    let (j, p) = (para_localizar(jogo), pastas(jogo));
    let so_ajustes = |a: &[(PathBuf, u64)]| !a.is_empty() && a.iter().all(|(a, _)| localizar::so_ajustes(a));

    // 1. A escolha da pessoa: o que está na lista do Ludusavi sem ter sido a Medusa quem escreveu.
    let da_medusa = |e: &Vec<String>| antes.as_ref().is_some_and(|a| textos(&a["globs"]) == *e);
    let escolha = match &entrada {
        Some(e) if !da_medusa(e) => Some(e[0].clone()),
        _ => antes.as_ref().and_then(|a| a["userFolder"].as_str().map(String::from)),
    };
    if let Some(pasta) = escolha {
        let refinada = localizar::refinar(Path::new(&pasta), &j, &p);
        if let Some(r) = refinada.clone().filter(|r| !r.lugares.is_empty() && !r.arquivos.is_empty()) {
            let mut l = com(r, "user", Some(&pasta), Some("Você escolheu a pasta do jogo: entram só os arquivos de save dela."));
            if l.motor.is_some() {
                l.motivo += " (dentro da pasta que você escolheu)";
            }
            guardar_decisao(id, nome, &l)?;
            return Ok(l);
        }
        let inteira = Lugar { pasta: PathBuf::from(&pasta), padrao: "**".into() };
        let dentro: Vec<(PathBuf, u64)> = localizar::arquivos_de(&inteira).into_iter().map(|a| (a.arquivo, a.bytes)).collect();
        let como_escolheu = Local {
            fonte: "user".into(),
            motivo: "Pasta escolhida por você".into(),
            lugares: vec![inteira],
            padroes: entrada.clone().unwrap_or_else(|| vec![pasta.clone()]),
            escolhida: Some(pasta.clone()),
            ..Default::default()
        };
        if !dentro.is_empty() {
            // Fica exatamente como a pessoa escolheu.
            if !antes.as_ref().is_some_and(|a| a["userFolder"] == pasta.as_str() && a["source"] == "user") {
                let mut d = decididos();
                d.insert(id.into(), registro_de(&como_escolheu));
                gravar_decididos(&d)?;
            }
            return Ok(Local { arquivos: dentro, ..como_escolheu });
        }
        // Está vazia: tenta achar os saves de verdade, sem esquecer a escolha.
        if let Some(r) = localizar::detectar(&j, &p).filter(|r| !r.arquivos.is_empty()) {
            let fonte = r.fonte;
            let l = com(r, fonte, Some(&pasta), Some("A pasta que você escolheu está vazia; a Medusa achou os saves em outro lugar."));
            guardar_decisao(id, nome, &l)?;
            return Ok(l);
        }
        return Ok(como_escolheu);
    }

    // 2. A lista do Ludusavi.
    if let Some(titulo) = titulo {
        let (arquivos, registro) = da_lista(titulo, prefixo(jogo).as_deref(), lembrado);
        // Ela só achou os ajustes, mas o progresso está em outro lugar conhecido (o emulador da Steam).
        let melhor = so_ajustes(&arquivos).then(|| localizar::detectar(&j, &p)).flatten();
        let melhor = melhor.is_some_and(|r| !r.arquivos.is_empty() && !r.arquivos.iter().all(|a| localizar::so_ajustes(&a.arquivo)));
        if (!arquivos.is_empty() || registro) && !melhor {
            if entrada.is_some() && antes.is_some() {
                // Um lugar deduzido antes não pode ficar por cima da lista.
                esquecer_decisao(id)?;
            }
            return Ok(Local { fonte: "manifest".into(), motivo: format!("Manifesto do Ludusavi: “{titulo}”"), arquivos, registro, ..Default::default() });
        }
    }

    // 3. O que a Medusa descobre, e o que aprendeu na última partida.
    let achado = localizar::detectar(&j, &p);
    let tem = achado.as_ref().is_some_and(|r| !r.arquivos.is_empty());
    let mut l = None;
    if !(tem && achado.as_ref().is_some_and(|r| r.fonte == "engine" || r.fonte == "emulator")) {
        if let Some(a) = antes.as_ref().filter(|a| a["source"] == "session") {
            let lugares = lugares(&a["specs"]);
            let arquivos: Vec<_> = lugares.iter().flat_map(localizar::arquivos_de).collect();
            if !arquivos.is_empty() && !arquivos.iter().all(|a| localizar::so_ajustes(&a.arquivo)) {
                l = Some(com(Resultado { fonte: "session", motor: a["engine"].as_str().map(String::from), motivo: t(a, "reason").into(), lugares, arquivos }, "session", None, None));
            }
        }
    }
    let l = l.or_else(|| achado.map(|r| { let fonte = if r.arquivos.is_empty() { "engine" } else { r.fonte }; com(r, fonte, None, None) }));
    if let Some(l) = l {
        guardar_decisao(id, nome, &l)?;
        return Ok(l);
    }
    if entrada.is_some() && antes.is_some() {
        esquecer_decisao(id)?;
    }
    let motivo = titulo.map_or("Ainda não encontrado".into(), |t| format!("Manifesto do Ludusavi: “{t}” (nenhum arquivo neste PC)"));
    Ok(Local { fonte: "none".into(), motivo, ..Default::default() })
}

/// Depois de uma partida, para jogos sem save encontrado: procura o que foi gravado enquanto ele estava aberto.
pub fn aprender(jogo: &Value, desde: i64) -> Result<bool, String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let id = t(jogo, "objectId");
    if decididos().get(id).is_some_and(|d| d["source"] == "user") {
        return Ok(false);
    }
    // No Linux, o prefixo do jogo fica dentro da pasta de dados, e é nele que os saves estão.
    let fora: Vec<PathBuf> = if prefixo(jogo).is_some_and(|p| !p.as_os_str().is_empty()) { Vec::new() } else { vec![motor().pastas.dados.clone()] };
    let achado = localizar::da_partida(&para_localizar(jogo), desde, util::agora_ms(), &fora, &pastas(jogo));
    let Some(r) = achado.filter(|r| !r.arquivos.is_empty()) else { return Ok(false) };
    let onde: Vec<String> = r.lugares.iter().map(|l| l.pasta.display().to_string()).collect();
    let mut l = com(r, "session", None, None);
    l.motivo = format!("Aprendido na última partida: {}", onde.join(", "));
    guardar_decisao(id, t(jogo, "title"), &l)?;
    Ok(true)
}

/// "Procurar de novo": esquece o que a Medusa deduziu, nunca a escolha da pessoa.
pub fn procurar_de_novo(jogo: &Value) -> Result<(), String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let id = t(jogo, "objectId");
    let mut d = decididos();
    let Some(antes) = d.get(id).cloned().filter(|a| a["source"] != "user") else { return Ok(()) };
    if guardados(id).is_some_and(|g| g == textos(&antes["globs"])) {
        guardar(id, &antes["userFolder"].as_str().map(String::from).into_iter().collect::<Vec<_>>())?;
    }
    d.remove(id);
    gravar_decididos(&d)
}

/// Duas entradas do mesmo jogo viraram uma: a pasta de saves que a pessoa escolheu para a outra passa para a que ficou.
pub fn herdar_escolha(de: &str, para: &str) -> Result<(), String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = decididos();
    let Some(escolha) = d.get(de).cloned().filter(|e| !t(e, "userFolder").is_empty()) else { return Ok(()) };
    if d.get(para).is_some_and(|e| !t(e, "userFolder").is_empty()) {
        return Ok(());
    }
    let padroes = textos(&escolha["globs"]);
    guardar(para, &if padroes.is_empty() { vec![t(&escolha, "userFolder").to_string()] } else { padroes })?;
    let mut nova = escolha;
    nova["at"] = json!(util::agora_ms());
    d.insert(para.into(), nova);
    gravar_decididos(&d)
}

/// "Usar a detecção automática": desfaz a pasta escolhida.
pub fn sem_escolha(jogo: &Value) -> Result<(), String> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    esquecer_decisao(t(jogo, "objectId"))
}

/// As pastas do jogo como vão no pacote, com a da instalação e a que a Medusa achou.
pub fn raizes(jogo: &Value, p: &Pastas, espaco: &Espaco, l: &Local) -> super::wine::Raizes {
    let mut r = p.para_o_pacote(espaco);
    if let Some(dir) = Path::new(t(jogo, "executablePath")).parent().filter(|d| d.is_absolute()) {
        r.push(("install".into(), espaco.no_windows(dir)));
    }
    if let Some(l) = l.lugares.first().filter(|x| l.fonte != "manifest" && !l.padroes.is_empty() && x.pasta.is_absolute()) {
        r.push(("custom".into(), espaco.no_windows(&l.pasta)));
    }
    r
}
