//! O que a interface lê o tempo todo: biblioteca, coleções, fontes, perfil e ajustes. Sai direto do banco.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use super::{banco, capas, partidas, util};
use crate::motor::{motor, registrar};

pub const DOWNLOADS: &str = "downloads";
pub const CONQUISTAS: &str = "gameAchievements";
const FICHAS: &str = "gameShopAssets";

fn texto<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

pub fn preferencias() -> Value {
    banco::pegar("", "userPreferences")
}

pub fn mudar_preferencias(novas: &Value) -> Result<(), String> {
    static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _vez = VEZ.lock().unwrap();
    let mut todas = preferencias();
    if !todas.is_object() {
        todas = json!({});
    }
    for (campo, valor) in novas.as_object().into_iter().flatten() {
        todas[campo] = valor.clone();
    }
    banco::por("", "userPreferences", &todas)
}

// ---- jogo instalado ----

/// Não está mais lá (e não: o disco falhou, ou falta permissão).
fn sumiu(arquivo: &str) -> bool {
    std::fs::metadata(arquivo).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn mesmo_arquivo(a: &str, b: &str) -> bool {
    util::juntar("", a).to_lowercase() == util::juntar("", b).to_lowercase()
}

/// O que muda no registro quando os arquivos do jogo são apagados, ou voltam.
fn mudanca(jogo: &Value, outras_versoes: impl FnOnce() -> Vec<String>) -> Option<Value> {
    // Adicionado pelo .exe não tem download para oferecer no lugar.
    if jogo["shop"] == "custom" {
        return None;
    }
    let (atual, antigo) = (texto(jogo, "executablePath"), texto(jogo, "missingExecutablePath"));
    if atual.is_empty() {
        return (!antigo.is_empty() && !sumiu(antigo)).then(|| json!({ "executablePath": antigo, "missingExecutablePath": null }));
    }
    if !sumiu(atual) {
        return None;
    }
    let normal = util::juntar("", atual);
    let outra = outras_versoes().into_iter().find(|o| util::juntar("", o) != normal && !sumiu(o));
    Some(match outra {
        Some(outra) => json!({ "executablePath": outra }),
        None => json!({ "executablePath": null, "missingExecutablePath": atual, "installedSizeInBytes": null }),
    })
}

/// Confere se o jogo ainda está no PC e acerta o registro.
pub fn conferir_instalado(chave: &str, jogo: Value) -> Value {
    let versoes = || banco::pegar("", &format!("medusa.versions:{chave}"));
    let caminhos = || versoes()["versions"].as_array().into_iter().flatten().filter_map(|v| v["executablePath"].as_str().map(String::from)).collect();
    let Some(muda) = mudanca(&jogo, caminhos) else { return jogo };
    if partidas::aberto(chave) {
        return jogo;
    }
    // Sendo levado para outra pasta: por um instante, não está em nenhuma das duas.
    if super::jogos::mudando(chave) {
        return jogo;
    }
    let mut trocou = false;
    partidas::mudar_jogo(chave, |j| {
        if j["executablePath"] == jogo["executablePath"] {
            muda.as_object().into_iter().flatten().for_each(|(campo, valor)| j[campo.as_str()] = valor.clone());
            trocou = true;
        }
    });
    let agora = banco::pegar(banco::JOGOS, chave);
    if !trocou {
        return if agora.is_object() { agora } else { jogo };
    }
    let mut estado = versoes();
    let ativa = estado["versions"].as_array().into_iter().flatten().find(|v| mesmo_arquivo(texto(v, "executablePath"), texto(&agora, "executablePath")));
    if let Some(id) = ativa.map(|v| v["id"].clone()).filter(|id| *id != estado["activeId"]) {
        estado["activeId"] = id;
        let _ = banco::por("", &format!("medusa.versions:{chave}"), &estado);
    }
    registrar(&format!("instalação: {} {} → {}", texto(&jogo, "title"), texto(&jogo, "executablePath"), agora["executablePath"].as_str().unwrap_or("não está mais no PC")));
    agora
}

// ---- biblioteca ----

fn maiusculas(v: &Value) -> String {
    v["name"].as_str().unwrap_or("").to_uppercase()
}

fn lista(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn biblioteca() -> Value {
    let jogos: Vec<(String, Value)> = banco::todos(banco::JOGOS).into_iter().filter(|(_, j)| j["isDeleted"] == false).map(|(c, j)| (c.clone(), conferir_instalado(&c, j))).collect();
    let icones = capas::icones(jogos.iter().filter_map(|(_, j)| capas::appid(j).map(String::from)).collect());
    let mut saida = Vec::with_capacity(jogos.len());
    for (chave, mut jogo) in jogos {
        let download = banco::pegar(DOWNLOADS, &chave);
        let mut ficha = banco::pegar(FICHAS, &chave);
        if let Some(f) = ficha.as_object_mut() {
            capas::sem_icone_na_capa(f, &jogo["iconUrl"]);
        }
        let dele = banco::pegar(CONQUISTAS, &chave);
        let esquema = lista(&dele["achievements"]);
        let validas: HashSet<String> = esquema.iter().map(maiusculas).collect();
        let feitas: HashSet<String> =
            lista(&dele["unlockedAchievements"]).iter().filter(|u| u["unlockTime"].as_f64().is_some_and(|q| q > 0.0)).map(maiusculas).filter(|n| validas.contains(n)).collect();
        let pontos = |so_feitas: bool| esquema.iter().filter(|a| !so_feitas || feitas.contains(&maiusculas(a))).filter_map(|a| a["points"].as_i64()).sum::<i64>();

        // O instalador ou a pasta do jogo apagados por fora.
        let mut mudou = false;
        if jogo["installerSizeInBytes"].as_f64().is_some_and(|t| t > 0.0) && !texto(&download, "folderName").is_empty() {
            let instalador = Path::new(texto(&download, "downloadPath")).join(texto(&download, "folderName"));
            if !instalador.exists() {
                jogo["installerSizeInBytes"] = Value::Null;
                mudou = true;
            }
        }
        if jogo["installedSizeInBytes"].as_f64().is_some_and(|t| t > 0.0) {
            if let Some(pasta) = Path::new(texto(&jogo, "executablePath")).parent().filter(|p| !p.as_os_str().is_empty()) {
                if !pasta.exists() {
                    jogo["installedSizeInBytes"] = Value::Null;
                    mudou = true;
                }
            }
        }
        if mudou {
            let (a, b) = (jogo["installerSizeInBytes"].clone(), jogo["installedSizeInBytes"].clone());
            partidas::mudar_jogo(&chave, |j| {
                j["installerSizeInBytes"] = a;
                j["installedSizeInBytes"] = b;
            });
        }

        let mut item = jogo.as_object().cloned().unwrap_or_default();
        let mut por = |c: &str, v: Value| item.insert(c.into(), v);
        for campo in ["installerSizeInBytes", "installedSizeInBytes"] {
            por(campo, jogo[campo].clone());
        }
        let quantas = if feitas.is_empty() { jogo["unlockedAchievementCount"].as_i64().unwrap_or(0) } else { feitas.len() as i64 };
        por("unlockedAchievementCount", json!(quantas));
        por("achievementCount", if jogo["achievementCount"].is_null() { json!(0) } else { jogo["achievementCount"].clone() });
        por("achievementsPointsEarnedSum", json!(pontos(true)));
        por("achievementsPointsTotal", json!(pontos(false)));
        por("download", download);
        for (c, v) in ficha.as_object().into_iter().flatten() {
            por(c, v.clone());
        }
        // A ficha traz um "id" próprio, só com o número da Steam.
        por("id", json!(chave));
        for campo in ["shop", "objectId", "customIconUrl", "customLogoImageUrl", "customHeroImageUrl", "customCoverImageUrl"] {
            por(campo, jogo[campo].clone());
        }
        por("coverImageUrl", capas::mais_nitida(&ficha["coverImageUrl"]));
        por("iconUrl", capas::icone_do_jogo(&jogo, &ficha["iconUrl"], &icones));
        capas::com_copias(&mut item);
        saida.push(Value::Object(item));
    }
    Value::Array(saida)
}

pub fn jogo(chave: &str) -> Value {
    let guardado = banco::pegar(banco::JOGOS, chave);
    if !guardado.is_object() || guardado["isDeleted"] == true {
        return Value::Null;
    }
    let mut jogo = conferir_instalado(chave, guardado);
    let dele = banco::pegar(CONQUISTAS, chave);
    let validas: HashSet<String> = lista(&dele["achievements"]).iter().map(maiusculas).collect();
    let feitas = dele["unlockedAchievements"].as_array().map(|u| u.iter().filter(|u| u["unlockTime"].as_f64().is_some_and(|q| q > 0.0) && validas.contains(&maiusculas(u))).count() as i64);
    jogo["id"] = json!(chave);
    jogo["download"] = banco::pegar(DOWNLOADS, chave);
    jogo["unlockedAchievementCount"] = json!(feitas.or(jogo["unlockedAchievementCount"].as_i64()).unwrap_or(0));
    jogo
}

/// Capas do jogo. Nada: a ficha está velha ou não existe; quem busca outra é vitrine/fichas.rs.
pub fn ficha(objeto: &str, loja: &str) -> Option<Value> {
    let chave = format!("{loja}:{objeto}");
    let mut ficha = banco::pegar(FICHAS, &chave);
    let jogo = banco::pegar(banco::JOGOS, &chave);
    if loja == "custom" {
        if ficha.is_null() && jogo.is_null() {
            return Some(Value::Null);
        }
        match ficha.as_object_mut() {
            Some(f) => capas::sem_icone_na_capa(f, &jogo["iconUrl"]),
            None => ficha = json!({ "objectId": objeto, "shop": loja, "title": texto(&jogo, "title"), "logoPosition": null, "downloadSources": [] }),
        }
        let primeiro = |opcoes: &[&Value]| opcoes.iter().find(|v| v.as_str().is_some_and(|t| !t.is_empty())).map_or(Value::Null, |v| (*v).clone());
        let novos = [
            ("coverImageUrl", primeiro(&[&jogo["customCoverImageUrl"], &ficha["coverImageUrl"]])),
            ("libraryHeroImageUrl", primeiro(&[&jogo["customHeroImageUrl"], &ficha["libraryHeroImageUrl"], &jogo["libraryHeroImageUrl"]])),
            ("libraryImageUrl", ficha["libraryImageUrl"].clone()),
            ("logoImageUrl", primeiro(&[&jogo["customLogoImageUrl"], &ficha["logoImageUrl"], &jogo["logoImageUrl"]])),
            ("iconUrl", primeiro(&[&jogo["customIconUrl"], &ficha["iconUrl"], &jogo["iconUrl"]])),
        ];
        for (c, v) in novos {
            ficha[c] = v;
        }
        capas::com_copias(ficha.as_object_mut()?);
        return Some(ficha);
    }
    let em_dia = ficha["artV"] == 2 && ficha["updatedAt"].as_i64().is_some_and(|q| q + 8 * 3_600_000 > util::agora_ms());
    let dados = ficha.as_object_mut().filter(|_| em_dia)?;
    if jogo.is_object() && jogo["isDeleted"] != true {
        capas::com_copias(dados);
    } else {
        capas::arrumar_lados(dados);
    }
    Some(ficha)
}

// ---- coleções e fontes ----

pub fn colecoes() -> Value {
    let mut quantos: HashMap<String, usize> = HashMap::new();
    for (_, jogo) in banco::todos(banco::JOGOS).iter().filter(|(_, j)| j["isDeleted"] != true) {
        for id in lista(&jogo["collectionIds"]).iter().filter_map(Value::as_str) {
            *quantos.entry(id.into()).or_default() += 1;
        }
    }
    lista(&banco::pegar("", "collections")).iter().map(|c| json!({ "id": c["id"], "name": c["name"], "gamesCount": quantos.get(texto(c, "id")).copied().unwrap_or(0) })).collect()
}

pub fn fontes() -> Value {
    let mut fontes: Vec<Value> = banco::todos("downloadSources").into_iter().map(|(_, f)| f).collect();
    let ordem = |f: &Value| (f["pinned"] != true, f["order"].as_f64().unwrap_or(f64::MAX));
    // Fixadas, depois a ordem escolhida, depois as mais novas.
    fontes.sort_by(|a, b| ordem(a).partial_cmp(&ordem(b)).unwrap_or(std::cmp::Ordering::Equal).then_with(|| texto(b, "createdAt").cmp(texto(a, "createdAt"))));
    Value::Array(fontes)
}

// ---- downloads ----

pub fn ordem_dos_downloads() -> Value {
    let downloads: Vec<Value> = banco::todos(DOWNLOADS).into_iter().map(|(_, d)| d).collect();
    let guardada = banco::pegar("downloadLayoutState", "layout");
    let id = |d: &Value| format!("{}:{}", texto(d, "shop"), texto(d, "objectId"));
    let andando = |d: &Value| matches!(texto(d, "status"), "active" | "extracting") || d["extracting"] == true;
    let em_ordem = |quais: &dyn Fn(&Value) -> bool, preferida: &Value| -> Value {
        let mut deles: Vec<&Value> = downloads.iter().filter(|d| quais(d) && !andando(d)).collect();
        deles.sort_by(|a, b| a["timestamp"].as_f64().unwrap_or(0.0).total_cmp(&b["timestamp"].as_f64().unwrap_or(0.0)));
        let existem: HashSet<String> = deles.iter().map(|d| id(d)).collect();
        let mut vistos = HashSet::new();
        lista(preferida).iter().filter_map(Value::as_str).filter(|i| existem.contains(*i)).map(String::from).chain(deles.iter().map(|d| id(d))).filter(|i| vistos.insert(i.clone())).collect()
    };
    let na_fila = |d: &Value| d["status"] == "paused" && d["queued"] == true;
    let pausado = |d: &Value| d["status"] == "paused" && d["queued"] != true || d["status"] == "error";
    let nova = json!({ "version": 1, "queueOrder": em_ordem(&na_fila, &guardada["queueOrder"]), "pausedOrder": em_ordem(&pausado, &guardada["pausedOrder"]) });
    if nova != guardada {
        let _ = banco::por("downloadLayoutState", "layout", &nova);
    }
    nova
}

pub fn pasta_padrao() -> String {
    motor().pastas.da_pessoa()["downloads"].as_str().unwrap_or("").to_string()
}

pub fn pasta_de_downloads() -> String {
    Some(texto(&preferencias(), "downloadsPath").to_string()).filter(|p| !p.is_empty()).unwrap_or_else(pasta_padrao)
}

fn arquivos(pasta: &Path) -> Vec<(PathBuf, bool)> {
    let mut lista: Vec<_> = std::fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.file_type().ok()?))).filter(|(_, t)| t.is_file() || t.is_dir()).map(|(p, t)| (p, t.is_dir())).collect();
    lista.sort();
    lista
}

/// O instalador do que foi baixado: um .exe/.msi sozinho, ou o "setup" da pasta (até 2 níveis abaixo).
pub fn achar_instalador(baixado: &Path) -> Option<PathBuf> {
    let nome = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let programa = |p: &Path| nome(p).ends_with(".exe") || nome(p).ends_with(".msi");
    if baixado.is_file() {
        return programa(baixado).then(|| baixado.to_path_buf());
    }
    let fora = |n: &str| {
        let sem = n.strip_prefix('_').unwrap_or(n);
        matches!(n, "_commonredist" | "commonredist" | "directx" | "dotnet" | "support" | "md5" | "__installer" | "soundtrack" | "ost") || sem.starts_with("redist") || sem.starts_with("commonredist") || n.starts_with("bonus")
    };
    let comeca = |n: &str| n.starts_with("setup") || n.starts_with("install");
    let mut nivel = vec![baixado.to_path_buf()];
    for fundo in 0..3 {
        let dentro: Vec<(PathBuf, bool)> = nivel.iter().flat_map(|p| arquivos(p)).collect();
        let programas: Vec<&PathBuf> = dentro.iter().filter(|(p, pasta)| !pasta && programa(p)).map(|(p, _)| p).collect();
        let com = |regra: &dyn Fn(&str) -> bool| programas.iter().find(|p| regra(&nome(p))).map(|p| p.to_path_buf());
        let achado = com(&|n| n == "setup.exe").or_else(|| com(&comeca)).or_else(|| com(&|n| ["setup.exe", "setup.msi", "installer.exe", "installer.msi"].iter().any(|f| n.ends_with(f))));
        if achado.is_some() {
            return achado;
        }
        if fundo == 0 && programas.len() == 1 {
            return Some(programas[0].clone());
        }
        if !programas.is_empty() {
            return None;
        }
        nivel = dentro.into_iter().filter(|(p, pasta)| *pasta && !fora(&nome(p))).map(|(p, _)| p).collect();
        if nivel.is_empty() {
            break;
        }
    }
    None
}

/// O botão do download terminado: instalar, ou só abrir a pasta.
pub fn o_que_fazer(chave: &str) -> Value {
    let d = banco::pegar(DOWNLOADS, chave);
    if texto(&d, "folderName").is_empty() {
        return json!("open-folder");
    }
    let pasta = d["downloadPath"].as_str().map_or_else(pasta_de_downloads, String::from);
    json!(if achar_instalador(&Path::new(&pasta).join(texto(&d, "folderName"))).is_some() { "install" } else { "open-folder" })
}

// ---- o PC ----

fn espaco(pasta: &str) -> Option<(u64, u64)> {
    crate::so::espaco(Path::new(pasta))
}

pub fn espaco_livre(pasta: &str) -> Result<Value, String> {
    // A pasta escolhida pode ainda não existir: vale o disco em que ela vai ficar.
    let achado = Path::new(pasta).ancestors().find(|p| p.exists()).and_then(|p| espaco(&p.to_string_lossy()));
    achado.map(|(livre, total)| json!({ "free": livre, "total": total })).ok_or_else(|| format!("disco não encontrado: {pasta}"))
}

#[cfg(windows)]
pub fn discos() -> Value {
    crate::so::letras_dos_discos().iter().filter_map(|p| espaco(p).filter(|e| e.1 > 0).map(|(livre, total)| json!({ "root": p, "label": p.trim_end_matches('\\'), "free": livre, "total": total }))).collect()
}

#[cfg(not(windows))]
pub fn discos() -> Value {
    const DO_SISTEMA: &[&str] = &[
        "proc", "sysfs", "tmpfs", "devtmpfs", "devpts", "overlay", "squashfs", "nsfs", "cgroup", "cgroup2", "pstore", "bpf", "tracefs", "securityfs", "configfs", "debugfs", "mqueue",
        "hugetlbfs", "fusectl", "ramfs", "autofs", "binfmt_misc",
    ];
    let mut pontos: Vec<String> = Vec::new();
    for linha in std::fs::read_to_string("/proc/mounts").unwrap_or_default().lines() {
        let mut p = linha.split(' ');
        let (de, em, tipo) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
        if em.is_empty() || DO_SISTEMA.contains(&tipo) || !(de.starts_with("/dev/") || tipo.starts_with("fuse.")) {
            continue;
        }
        let em = em.replace("\\040", " ").replace("\\011", "\t").replace("\\012", "\n").replace("\\134", "\\");
        if !pontos.contains(&em) {
            pontos.push(em);
        }
    }
    if pontos.is_empty() {
        pontos.push("/".into());
    }
    pontos.iter().filter_map(|p| espaco(p).filter(|e| e.1 > 0).map(|(livre, total)| json!({ "root": p, "label": p, "free": livre, "total": total }))).collect()
}

pub fn tem_winetricks() -> bool {
    if cfg!(windows) {
        return false;
    }
    let mut comando = Command::new("winetricks");
    comando.arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::sistema::ambiente_original(&mut comando);
    comando.status().is_ok_and(|s| s.success())
}

// ---- atalhos na Steam ----

#[cfg(windows)]
pub fn pasta_da_steam() -> PathBuf {
    let anotada = crate::sistema::registro::ler(crate::sistema::registro::PESSOA, "Software\\Valve\\Steam", "SteamPath").filter(|p| !p.is_empty());
    anotada.map_or_else(|| PathBuf::from("C:\\Program Files (x86)\\Steam"), |p| PathBuf::from(p.replace('/', "\\")))
}

/// O jogo que a Steam está atendendo agora ("0": nenhum).
#[cfg(windows)]
pub fn jogo_da_steam() -> Option<String> {
    crate::sistema::registro::ler_numero(crate::sistema::registro::PESSOA, "Software\\Valve\\Steam", "RunningAppID").map(|n| n.to_string())
}

#[cfg(not(windows))]
pub fn pasta_da_steam() -> PathBuf {
    let casa = &motor().pastas.casa;
    let opcoes = [casa.join(".steam/steam"), casa.join(".local/share/Steam")];
    opcoes.iter().find(|p| p.join("userdata").exists()).or_else(|| opcoes.iter().find(|p| p.exists())).unwrap_or(&opcoes[0]).clone()
}

/// O arquivo de atalhos: 0 abre um grupo, 1 é texto, 2 é número e 8 fecha o grupo.
fn ler_atalhos(dados: &[u8]) -> Vec<HashMap<String, Value>> {
    let mut i = 0;
    let texto = |i: &mut usize| {
        let fim = dados[*i..].iter().position(|b| *b == 0).map_or(dados.len(), |n| *i + n);
        let t = String::from_utf8_lossy(&dados[*i..fim]).into_owned();
        *i = (fim + 1).min(dados.len());
        t
    };
    let mut atalhos = Vec::new();
    let mut fundo = 0;
    while i < dados.len() {
        let tipo = dados[i];
        i += 1;
        if tipo == 8 {
            fundo -= 1;
            if fundo < 0 {
                break;
            }
            continue;
        }
        let nome = texto(&mut i);
        let valor = match tipo {
            0 => {
                fundo += 1;
                if fundo == 2 {
                    atalhos.push(HashMap::new());
                }
                continue;
            }
            1 => json!(texto(&mut i)),
            2 if i + 4 <= dados.len() => {
                i += 4;
                json!(u32::from_le_bytes(dados[i - 4..i].try_into().unwrap()))
            }
            _ => break,
        };
        // Só os campos do próprio atalho, e não os das etiquetas dele.
        if let (2, Some(atalho)) = (fundo, atalhos.last_mut()) {
            atalho.insert(nome.to_lowercase(), valor);
        }
    }
    atalhos
}

pub fn tem_atalho_na_steam(chave: &str) -> bool {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if texto(&jogo, "executablePath").is_empty() {
        return false;
    }
    let contas = std::fs::read_dir(pasta_da_steam().join("userdata")).into_iter().flatten().flatten().map(|e| e.path().join("config/shortcuts.vdf"));
    let atalhos: Vec<_> = contas.filter_map(|a| std::fs::read(a).ok()).flat_map(|d| ler_atalhos(&d)).collect();
    let igual = |a: &HashMap<String, Value>, campo: &str, v: &Value| !v.is_null() && a.get(campo) == Some(v);
    if atalhos.iter().any(|a| igual(a, "appid", &jogo["steamShortcutAppId"])) {
        return true;
    }
    let Some(achado) = atalhos.iter().find(|a| igual(a, "exe", &jogo["executablePath"]) || igual(a, "appname", &jogo["title"])) else { return false };
    if let (true, Some(id)) = (jogo["steamShortcutAppId"].as_u64().unwrap_or(0) == 0, achado.get("appid")) {
        partidas::mudar_jogo(chave, |j| j["steamShortcutAppId"] = id.clone());
    }
    true
}

// ---- perfil ----

/// Quem usa este PC. Na primeira vez, o nome é o da conta do sistema.
pub fn pessoa() -> Value {
    let guardada = banco::pegar("", "user");
    if !texto(&guardada, "id").is_empty() {
        return guardada;
    }
    let nome = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Player".into());
    let nova = json!({ "id": util::codigo_novo(), "displayName": nome, "profileImageUrl": null, "backgroundImageUrl": null, "username": "", "bio": "", "profileVisibility": "PUBLIC" });
    let _ = banco::por("", "user", &nova);
    nova
}

pub fn perfil() -> Value {
    let (pessoa, extra) = (pessoa(), banco::pegar("", "libre.profile"));
    let ou = |v: &Value, padrao: Value| if v.is_null() { padrao } else { v.clone() };
    json!({
        "nickname": pessoa["displayName"],
        "avatar": pessoa["profileImageUrl"],
        "banner": pessoa["backgroundImageUrl"],
        "background": extra["background"],
        "bannerStyle": ou(&extra["bannerStyle"], json!("original")),
        "featured": ou(&extra["featured"], json!([])),
        "bio": ou(&extra["bio"], json!("")),
        "favoriteGame": extra["favoriteGame"],
        "updatedAt": extra["updatedAt"],
        "syncedAt": extra["syncedAt"],
    })
}

/// Tudo que já foi desbloqueado, do mais novo ao mais antigo, para escolher a vitrine.
pub fn conquistas_feitas() -> Value {
    let mut saida = Vec::new();
    for (chave, dele) in banco::todos(CONQUISTAS) {
        let feitas = lista(&dele["unlockedAchievements"]);
        if feitas.is_empty() {
            continue;
        }
        let jogo = banco::pegar(banco::JOGOS, &chave);
        if jogo["isDeleted"] == true {
            continue;
        }
        let mut definicoes: HashMap<String, &Value> = HashMap::new();
        for d in lista(&dele["achievements"]) {
            definicoes.entry(maiusculas(d)).or_insert(d);
        }
        for feita in feitas {
            let d = definicoes.get(&maiusculas(feita)).copied().unwrap_or(&Value::Null);
            let nome = texto(feita, "name");
            saida.push(json!({
                "id": format!("{chave}:{nome}"),
                "name": nome,
                "displayName": d["displayName"].as_str().unwrap_or(nome),
                "description": d["description"],
                "icon": texto(d, "icon"),
                "gameTitle": jogo["title"].as_str().unwrap_or(&chave),
                "unlockTime": feita["unlockTime"],
            }));
        }
    }
    let quando = |v: &Value| v["unlockTime"].as_f64().unwrap_or(0.0);
    saida.sort_by(|a, b| quando(b).total_cmp(&quando(a)));
    saida.truncate(1000);
    Value::Array(saida)
}

pub fn totais_de_conquistas() -> Value {
    Value::Object(banco::todos(CONQUISTAS).into_iter().map(|(c, d)| (c, json!(lista(&d["achievements"]).len()))).collect())
}

// ---- Google Drive ----

pub fn ajustes_da_medusa() -> Value {
    let p = banco::pegar("", "libre.preferences");
    if p.is_null() { json!({ "drive": false, "catalogue": false }) } else { p }
}

/// Se a conta está configurada e de quem é a chave, sem ler o segredo.
pub fn chave_do_drive() -> Value {
    let arquivo = std::fs::read_to_string(motor().pastas.dados.join("libre/rclone.conf")).unwrap_or_default();
    let mut na_conta = false;
    let (mut existe, mut id) = (false, None);
    for linha in arquivo.lines().map(str::trim) {
        if linha.starts_with('[') {
            na_conta = linha == "[pessoal]" && !existe;
            existe |= na_conta;
        } else if let (true, None, Some((nome, valor))) = (na_conta, &id, linha.split_once('=')) {
            if nome.trim() == "client_id" {
                id = valor.split_whitespace().next().map(String::from);
            }
        }
    }
    let curto = id.as_ref().map(|id| if id.len() > 40 { format!("{}…{}", &id[..15], &id[id.find(".apps.").map_or(0, |i| i + 1)..]) } else { id.clone() });
    json!({ "configured": existe, "sharedClient": existe && id.is_none(), "clientId": curto })
}

/// O e-mail (com parte escondida) da conta, se já foi visto.
pub fn conta_do_drive() -> Option<Value> {
    if ajustes_da_medusa()["drive"] != true {
        return Some(json!({ "email": null, "cached": false }));
    }
    let email = banco::pegar("", "libre.drive.account")["email"].as_str().filter(|e| !e.is_empty())?.to_string();
    Some(json!({ "email": email, "cached": true }))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instalador_do_download() {
        let raiz = std::env::temp_dir().join(format!("medusa-inst-{}", std::process::id()));
        let criar = |nome: &str| {
            let a = raiz.join(nome);
            std::fs::create_dir_all(a.parent().unwrap()).unwrap();
            std::fs::write(&a, "x").unwrap();
            a
        };
        let setup = criar("repack/Jogo/Setup.exe");
        criar("repack/_Redist/vcredist.exe");
        assert_eq!(achar_instalador(&raiz.join("repack")), Some(setup));
        criar("pronto/jogo.exe");
        criar("pronto/outro.exe");
        assert_eq!(achar_instalador(&raiz.join("pronto")), None);
        let so = criar("um/qualquer.exe");
        assert_eq!(achar_instalador(&raiz.join("um")), Some(so));
        let com_nome = criar("dodi/setup_jogo_1.0.exe");
        criar("dodi/lang.exe");
        assert_eq!(achar_instalador(&raiz.join("dodi")), Some(com_nome));
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn atalhos_da_steam() {
        let mut d = b"\0shortcuts\0\x000\0\x02appid\0".to_vec();
        d.extend(0x8000_0001u32.to_le_bytes());
        d.extend(b"\x01AppName\0Jogo\0\x01Exe\0/a/b\0\0tags\0\x010\0favorito\0\x08\x08\x001\0\x01AppName\0Dois\0\x08\x08\x08");
        let a = ler_atalhos(&d);
        assert_eq!(a.len(), 2);
        assert_eq!((&a[0]["appid"], &a[0]["exe"], &a[1]["appname"]), (&json!(0x8000_0001u32), &json!("/a/b"), &json!("Dois")));
        assert!(!a[0].contains_key("0"));
    }

    #[test]
    fn jogo_apagado_e_devolvido() {
        let jogo = json!({ "shop": "steam", "executablePath": "/nao/existe.exe" });
        assert_eq!(mudanca(&jogo, Vec::new).unwrap()["missingExecutablePath"], "/nao/existe.exe");
        assert_eq!(mudanca(&jogo, || vec!["/bin/sh".into()]), Some(json!({ "executablePath": "/bin/sh" })));
        let voltou = json!({ "shop": "steam", "executablePath": null, "missingExecutablePath": "/bin/sh" });
        assert_eq!(mudanca(&voltou, Vec::new).unwrap()["executablePath"], "/bin/sh");
        assert_eq!(mudanca(&json!({ "shop": "custom", "executablePath": "/nao" }), Vec::new), None);
    }
}
