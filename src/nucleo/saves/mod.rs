//! Os saves dos jogos e o Google Drive.

pub mod arquivos;
pub mod drive;
pub mod ligar;
pub mod locais;
pub mod localizar;
pub mod sincronizar;
#[cfg(test)]
mod testes;
pub mod wine;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::motor::{motor, registrar, Aviso};
use crate::nucleo::{banco, leituras, partidas, rede, util};
use locais::Local;
use sincronizar::{Fase, Pedido, RECENTE};
use wine::Espaco;

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

fn chave_de(jogo: &Value) -> String {
    format!("{}:{}", t(jogo, "shop"), t(jogo, "objectId"))
}

fn ligado() -> bool {
    leituras::ajustes_da_medusa()["drive"] == true
}

// ---- o que está em andamento ----

/// Mexendo em saves agora: a Medusa não fecha no meio.
static MEXENDO: AtomicUsize = AtomicUsize::new(0);
/// Jogos que acabaram de fechar, com o save ainda sendo enviado.
static ENVIANDO: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub struct Mexendo;
impl Mexendo {
    pub fn novo() -> Mexendo {
        MEXENDO.fetch_add(1, Ordering::SeqCst);
        Mexendo
    }
}
impl Drop for Mexendo {
    fn drop(&mut self) {
        MEXENDO.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn enviando(chave: &str) -> bool {
    ENVIANDO.lock().unwrap().as_ref().is_some_and(|e| e.contains(chave))
}

pub fn esperar_envio(chave: &str) {
    while enviando(chave) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ---- o que ficou para depois ----

const PENDENTES: &str = "libre.pendingSaves";
static NOS_PENDENTES: Mutex<()> = Mutex::new(());

/// `fase`: "before" ou "after".
fn deixar_pendente(chave: &str, fase: &str) {
    let _vez = NOS_PENDENTES.lock().unwrap();
    let mut p = banco::pegar("", PENDENTES);
    // Ter jogado sem internet vale mais que só ter aberto.
    if p[chave]["phase"] == "after" && fase == "before" {
        return;
    }
    if !p.is_object() {
        p = json!({});
    }
    let (loja, objeto) = chave.split_once(':').unwrap_or(("", chave));
    p[chave] = json!({ "shop": loja, "objectId": objeto, "phase": fase, "at": util::agora_ms() });
    let _ = banco::por("", PENDENTES, &p);
}

fn tirar_pendente(chave: &str) -> bool {
    let _vez = NOS_PENDENTES.lock().unwrap();
    let mut p = banco::pegar("", PENDENTES);
    let havia = p.as_object_mut().is_some_and(|m| m.shift_remove(chave).is_some());
    if havia {
        let _ = banco::por("", PENDENTES, &p);
    }
    havia
}

/// Confere com o Drive os jogos que foram abertos ou fechados sem ele. Só envia se a versão do Drive ainda é a última
/// conhecida; se outro PC enviou algo, a junção fica para a próxima abertura do jogo.
pub fn enviar_pendentes() {
    static ANDANDO: AtomicBool = AtomicBool::new(false);
    if ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let lista = banco::pegar("", PENDENTES);
        let mut enviados = 0;
        for chave in lista.as_object().into_iter().flatten().map(|(c, _)| c) {
            if !ligado() || motor().saindo.load(Ordering::SeqCst) || !rede::conferir() {
                break;
            }
            if partidas::aberto(chave) || enviando(chave) {
                continue;
            }
            let jogo = banco::pegar(banco::JOGOS, chave);
            if !jogo.is_object() || jogo["isDeleted"] == true {
                tirar_pendente(chave);
                continue;
            }
            match sincronizar_jogo(&jogo, Fase::Depois, None, true, &|_| ()) {
                Ok(como) => {
                    enviados += (como == "enviado") as u32;
                    registrar(&format!("save pendente de {}: {como}", t(&jogo, "title")));
                }
                Err(e) => registrar(&format!("ERRO: save pendente de {}: {e}", t(&jogo, "title"))),
            }
        }
        // Um aviso só, mesmo com muitos jogos.
        match enviados {
            0 => {}
            1 => drive::notificar("Saves no Drive", "1 save que faltava foi enviado para o Google Drive."),
            n => drive::notificar("Saves no Drive", &format!("{n} saves que faltavam foram enviados para o Google Drive.")),
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

// ---- o nome do jogo nos saves ----

static TITULOS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// O nome do jogo na lista do Ludusavi. É ele que dá o nome da pasta no Drive, igual em qualquer PC.
fn titulo_conhecido(jogo: &Value) -> Option<String> {
    let (id, nome) = (t(jogo, "objectId"), t(jogo, "title"));
    let steam = t(jogo, "libreSteamAppId");
    let marca = format!("{}|{id}|{steam}|{nome}", t(jogo, "shop"));
    if let Some(r) = TITULOS.lock().unwrap().get_or_insert_default().get(&marca) {
        return r.clone();
    }
    let lista: Vec<(String, String)> =
        std::fs::read(motor().pastas.recursos.join("libre/titles.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let por_id = |id: &str| lista.iter().rev().find(|(i, _)| i == id).map(|(_, n)| n.clone());
    let (r, certo) = achar_titulo(&lista, t(jogo, "shop"), id, nome).map_or_else(
        || {
            if !steam.is_empty() {
                return (por_id(steam), true);
            }
            // Último recurso: a loja da Steam, pelo nome.
            match super::vitrine::fichas::pelo_nome(nome, false) {
                Some(ids) => (ids.first().and_then(|id| por_id(id)), true),
                None => (None, false),
            }
        },
        |n| (Some(n), true),
    );
    if certo && rede::conectado() || r.is_some() {
        TITULOS.lock().unwrap().get_or_insert_default().insert(marca, r.clone());
    }
    r
}

fn achar_titulo(lista: &[(String, String)], loja: &str, id: &str, nome: &str) -> Option<String> {
    use medusa_motor::titulo::norma;
    if loja == "steam" {
        if let Some((_, n)) = lista.iter().rev().find(|(i, _)| i == id) {
            return Some(n.clone());
        }
    }
    // "SilentHill_2" também é "Silent Hill 2".
    let mut separado = String::new();
    let mut antes = ' ';
    for c in nome.chars() {
        if c == '_' || c == '.' {
            if !separado.ends_with(' ') {
                separado.push(' ');
            }
        } else {
            if antes.is_ascii_lowercase() && c.is_ascii_uppercase() {
                separado.push(' ');
            }
            separado.push(c);
        }
        antes = c;
    }
    let (inteiro, separado) = (norma(nome, false), norma(&separado, false));
    let junto = inteiro.replace(' ', "");
    let procurados = [&inteiro, &junto, &separado];
    if inteiro.is_empty() {
        return None;
    }
    let mut achados: [Option<&String>; 3] = [None; 3];
    for (_, n) in lista {
        // Só os nomes simples dispensam a conta completa.
        let chave = norma(n, false);
        let sem_espaco = chave.replace(' ', "");
        for (i, p) in procurados.iter().enumerate() {
            if chave == **p || sem_espaco == **p {
                achados[i] = Some(n);
            }
        }
    }
    achados.into_iter().flatten().next().cloned()
}

/// Versões do mesmo jogo: cada uma tem a própria pasta no Drive; a principal usa a de sempre.
fn sufixo_da_versao(chave: &str) -> String {
    let v = banco::pegar("", &format!("medusa.versions:{chave}"));
    let Some(viva) = v["liveId"].as_str().filter(|v| !v.is_empty()) else { return String::new() };
    let versao = v["versions"].as_array().into_iter().flatten().find(|x| x["id"] == viva);
    if versao.is_some_and(|x| x["primary"] == true) {
        return String::new();
    }
    let id = versao.map_or_else(|| viva.trim_start_matches("removida-").split('-').next().unwrap_or(""), |x| t(x, "id"));
    let vale = (1..=20).contains(&id.len()) && id != "principal" && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    if vale { format!("-v-{id}") } else { String::new() }
}

/// O nome do jogo na lista do Ludusavi.
pub fn titulo_no_ludusavi(jogo: &Value) -> Option<String> {
    titulo_conhecido(jogo)
}

struct Identidade {
    conhecido: Option<String>,
    titulo: Option<String>,
    local: Local,
    /// Nome da pasta deste jogo, aqui e no Drive.
    pasta: Option<String>,
}

fn identificar(jogo: &Value, lembrado: bool) -> Result<Identidade, String> {
    let conhecido = titulo_conhecido(jogo);
    let local = locais::decidir(jogo, conhecido.as_deref(), lembrado)?;
    let titulo = conhecido.clone().or_else(|| (local.fonte != "manifest" && !local.padroes.is_empty()).then(|| t(jogo, "title").trim().to_string())).filter(|t| !t.is_empty());
    let pasta = titulo.as_ref().map(|n| format!("jogo-{}{}", drive::pasta_do_jogo(n), sufixo_da_versao(&chave_de(jogo))));
    Ok(Identidade { conhecido, titulo, local, pasta })
}

/// Os saves deste jogo e as pastas em que eles estão.
pub fn onde_estao(jogo: &Value) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let Ok(q) = identificar(jogo, true) else { return Default::default() };
    let arquivos: Vec<PathBuf> = q.local.arquivos.iter().map(|a| a.0.clone()).collect();
    let mut pastas: Vec<PathBuf> = Vec::new();
    for p in q.local.lugares.iter().map(|l| l.pasta.clone()).chain(arquivos.iter().filter_map(|a| a.parent().map(PathBuf::from))) {
        if !pastas.contains(&p) {
            pastas.push(p);
        }
    }
    (arquivos, pastas)
}

fn guardados() -> PathBuf {
    motor().pastas.dados.join("libre/saves")
}

// ---- sincronizar ----

fn texto_da_etapa(etapa: &str) -> &'static str {
    match etapa {
        "local" => "Lendo o save deste PC",
        "drive" => "Consultando o Google Drive",
        "download" => "Baixando o save do Google Drive",
        "compare" => "Comparando o save local com o da nuvem",
        "apply" => "Aplicando o save do Drive no jogo",
        "upload" => "Enviando o save para o Google Drive",
        _ => "Conferindo o envio no Google Drive",
    }
}

/// O resultado em uma frase, para a janela de abertura do jogo.
pub fn texto_do_resultado(como: &str) -> Option<&'static str> {
    Some(match como {
        "enviado" => "Save enviado e conferido no Google Drive",
        "restaurado" => "Save do Google Drive aplicado",
        "restaurado-arquivos" => "Save do Google Drive aplicado (sem Registro)",
        "em-dia" => "Save em dia com o Google Drive",
        "mesclado" => "Save do Drive combinado com o deste PC",
        "remoto-novo" => "O Drive tem uma versão mais nova: será combinada ao abrir o jogo",
        "local" => "Primeira vez: o save será enviado ao fechar o jogo",
        "local-novo" => "O save deste PC é o mais novo — será enviado ao fechar o jogo",
        "sem-save" => "Nenhum save ainda — será enviado ao fechar o jogo",
        "sem-backup" => "O Drive ainda não tem backup deste jogo",
        "conflito" => "Versões diferentes guardadas para você escolher",
        "adiado" => "Escolha adiada — nada foi alterado",
        "offline" => "Sem internet: o save será conferido com o Drive quando a conexão voltar",
        "desligado" => "Google Drive desligado",
        "sem-manifesto" => "Pasta de saves desconhecida",
        _ => return None,
    })
}

/// O que as regras dizem que pode voltar para a pasta do jogo.
/// Onde este jogo pode gravar em cada tipo de pasta.
fn regras_do_jogo(titulo: &str) -> Value {
    let regras: Value = std::fs::read(motor().pastas.recursos.join("libre/save-rules.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    regras[titulo].clone()
}

/// Um padrão de pastas ("saves/**/*.sav") como regra de texto.
fn padrao(texto: &str) -> Option<regex::Regex> {
    let mut r = String::from("^");
    let partes: Vec<&str> = texto.split('/').collect();
    for (i, parte) in partes.iter().enumerate() {
        let ultima = i + 1 == partes.len();
        if *parte == "**" {
            r += if ultima { ".*" } else { "(?:[^/]+/)*" };
            continue;
        }
        let (mut dentro, mut chaves) = (false, 0);
        for c in parte.chars() {
            match c {
                '*' if !dentro => r += "[^/]*",
                '?' if !dentro => r += "[^/]",
                '[' if !dentro => {
                    dentro = true;
                    r.push('[');
                }
                '!' if dentro && r.ends_with('[') => r.push('^'),
                ']' if dentro => {
                    dentro = false;
                    r.push(']');
                }
                '{' if !dentro => {
                    chaves += 1;
                    r += "(?:";
                }
                '}' if !dentro && chaves > 0 => {
                    chaves -= 1;
                    r.push(')');
                }
                ',' if !dentro && chaves > 0 => r.push('|'),
                '-' if dentro => r.push('-'),
                c => r += &regex::escape(&c.to_string()),
            }
        }
        if !ultima {
            r.push('/');
        }
    }
    regex::Regex::new(&(r + "$")).ok()
}

fn com_as_regras(regras: &Value, relativo: &str) -> bool {
    let nome = relativo.replace('\\', "/").to_lowercase();
    regras.as_array().into_iter().flatten().filter_map(Value::as_str).any(|r| [r.to_string(), format!("{r}/**")].iter().filter_map(|p| padrao(p)).any(|p| p.is_match(&nome)))
}

/// Sincroniza o save de um jogo. `quieto`: sem aviso do sistema. `contar`: cada etapa, em uma frase.
pub fn sincronizar_jogo(jogo: &Value, fase: Fase, revisao: Option<&str>, quieto: bool, contar: &dyn Fn(&str)) -> Result<&'static str, String> {
    let _mexendo = Mexendo::novo();
    let (chave, nome) = (chave_de(jogo), t(jogo, "title"));
    if !ligado() {
        // Jogado com o Drive desligado: o save sobe quando a pessoa ligar.
        if fase == Fase::Depois {
            deixar_pendente(&chave, "after");
        }
        return Ok("desligado");
    }
    let da_partida = match fase {
        Fase::Antes => Some("before"),
        Fase::Depois => Some("after"),
        _ => None,
    };
    if !rede::conferir() {
        let Some(f) = da_partida else {
            return Err("Sem internet. A sincronização com o Google Drive volta sozinha quando a conexão retornar.".into());
        };
        deixar_pendente(&chave, f);
        return Ok("offline");
    }
    // O save de um jogo feito para Linux não serve no Windows.
    let Some(prefixo) = locais::prefixo(jogo) else {
        tirar_pendente(&chave);
        return Ok("nativo");
    };
    let quem = identificar(jogo, true)?;
    let (Some(titulo), Some(pasta)) = (&quem.titulo, &quem.pasta) else {
        if fase == Fase::Depois {
            avisar_uma_vez(&chave, &format!("A Medusa ainda não achou os saves de “{nome}”. Ela procura de novo depois de cada partida; você também pode escolher a pasta na aba Saves."));
        }
        // Sem saber onde o jogo salva, não há o que esperar para enviar.
        tirar_pendente(&chave);
        return Ok("sem-manifesto");
    };
    let espaco = Espaco::novo(&prefixo);
    let raizes = locais::raizes(jogo, &locais::pastas(jogo), &espaco, &quem.local);
    let achados: Vec<String> = if quem.local.fonte == "manifest" { Vec::new() } else { quem.local.lugares.iter().map(|l| espaco.no_windows(&l.pasta).to_lowercase()).collect() };
    let emuladores: Vec<String> = locais::dos_emuladores(jogo).iter().map(|p| espaco.no_windows(p).to_lowercase()).collect();
    let regras = std::cell::OnceCell::new();
    let r = drive::preparar_pasta().and_then(|_| {
        sincronizar::sincronizar(&Pedido {
            titulo,
            fase,
            revisao,
            guardados: guardados().join(pasta),
            remoto: format!("{}/{pasta}", drive::SAVES),
            nuvem: Arc::new(drive::Drive),
            raizes: raizes.clone(),
            recente: RECENTE,
            fotografar: &|dir, a_mais| {
                let agora = locais::decidir(jogo, quem.conhecido.as_deref(), false)?;
                let lista: Vec<PathBuf> = agora.arquivos.into_iter().map(|a| a.0).chain(a_mais.iter().cloned()).collect();
                let etapa = std::env::temp_dir().join(format!("medusa-registro-{}", util::codigo_novo()));
                let registro = if agora.registro { locais::do_registro(titulo, &etapa) } else { Ok(None) };
                let r = registro.and_then(|registro| wine::escrever_pacote(dir, titulo, &lista, &espaco, registro));
                let _ = std::fs::remove_dir_all(&etapa);
                r
            },
            neste_pc: &|c| espaco.neste_pc(c),
            permitir: &|tipo, relativo| {
                // O prefixo do Proton é um Windows só deste jogo: nas pastas de usuário dele não há o que estragar. No Windows de
                // verdade, só vai para onde se sabe que este jogo grava.
                if tipo != "install" && !cfg!(windows) {
                    return true;
                }
                let base = raizes.iter().find(|(n, _)| n == tipo).map_or("", |(_, p)| p.as_str());
                let alvo = wine::normal(&format!("{base}\\{relativo}")).to_lowercase();
                emuladores.iter().chain(&achados).any(|d| alvo == *d || alvo.starts_with(&format!("{d}\\"))) || com_as_regras(&regras.get_or_init(|| regras_do_jogo(titulo))[tipo], relativo)
            },
            jogo_fechado: &|| Ok(!partidas::aberto(&chave) && !partidas::rodando(jogo)),
            escolher: &|opcoes| perguntar_qual(jogo, opcoes),
            progresso: &|copias| {
                let lista: Vec<(PathBuf, String)> = copias.iter().map(|(p, o)| (p.into(), o.to_string())).collect();
                super::conquistas::local::progresso_de(jogo, &lista)
            },
            contar: &|etapa| contar(texto_da_etapa(etapa)),
        })
    });
    let como = match r {
        Ok(c) => c,
        Err(e) => {
            // Caiu no meio: o save daqui não foi mexido, e fica pendente para a volta da conexão.
            if let (Some(f), false) = (da_partida, rede::conferir_agora()) {
                registrar(&format!("save de {nome}: sem internet no meio ({e})"));
                deixar_pendente(&chave, f);
                return Ok("offline");
            }
            if fase == Fase::Depois {
                deixar_pendente(&chave, "after");
                drive::avisar_telas();
            }
            return Err(e);
        }
    };
    registrar(&format!("save de {nome} ({titulo}), {fase:?}: {como}"));
    if como.starts_with("restaurado") || como == "mesclado" {
        horas_do_save(jogo, &quem.local);
    }
    if como != "adiado" && como != "conflito" && tirar_pendente(&chave) {
        drive::avisar_telas();
    }
    if !quieto {
        let texto = match como {
            "enviado" => format!("Save de “{nome}” enviado para o Google Drive."),
            "restaurado" => format!("Save de “{nome}” aplicado neste PC."),
            "mesclado" => format!("Save de “{nome}”: mudanças do Drive combinadas com as deste PC."),
            "restaurado-arquivos" => format!("Os arquivos de “{nome}” foram aplicados. Os dados do Registro do Windows ficaram de fora."),
            _ => return Ok(como),
        };
        drive::notificar("Saves no Drive", &texto);
    }
    Ok(como)
}

fn avisar_uma_vez(chave: &str, texto: &str) {
    static AVISADOS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if AVISADOS.lock().unwrap().insert(chave.into()) {
        drive::notificar("Saves no Drive", texto);
    }
}

/// As horas que o próprio jogo gravou no save (RPG Maker) acompanham o progresso.
fn horas_do_save(jogo: &Value, l: &Local) {
    super::tempo::do_save(&chave_de(jogo), l.arquivos.iter().map(|a| a.0.clone()).filter(|a| super::tempo::e_save_do_rpg_maker(&a.to_string_lossy())).collect());
}

// ---- antes e depois de cada partida ----

/// Depois que o jogo fecha: procura os saves, se ainda não foram achados, e envia o que mudou. Sem janela.
pub fn ao_fechar(chave: &str, durou: Duration) {
    let desde = util::agora_ms() - durou.as_millis() as i64;
    ENVIANDO.lock().unwrap().get_or_insert_default().insert(chave.into());
    let chave = chave.to_string();
    std::thread::spawn(move || {
        let _mexendo = Mexendo::novo();
        struct Fim(String);
        impl Drop for Fim {
            fn drop(&mut self) {
                ENVIANDO.lock().unwrap().get_or_insert_default().remove(&self.0);
            }
        }
        let _fim = Fim(chave.clone());
        let jogo = banco::pegar(banco::JOGOS, &chave);
        if !jogo.is_object() {
            return;
        }
        let nome = t(&jogo, "title");
        match identificar(&jogo, false).and_then(|q| if q.local.arquivos.is_empty() { locais::aprender(&jogo, desde) } else { Ok(false) }) {
            Ok(true) => registrar(&format!("saves de {nome}: lugar aprendido na partida")),
            Ok(false) => {}
            Err(e) => registrar(&format!("saves de {nome}: procurar depois da partida: {e}")),
        }
        // Anotado antes de começar: se o PC desligar no meio do envio, ele é retomado na próxima vez.
        deixar_pendente(&chave, "after");
        if let Err(e) = sincronizar_jogo(&jogo, Fase::Depois, None, false, &|_| ()) {
            registrar(&format!("ERRO: save de {nome} ao fechar: {e}"));
            avisar_erro(&e);
        }
        super::tempo::do_save(&chave, Vec::new());
        super::conquistas::local::ativar(&chave, false);
        super::conquistas::registro::mudou_na_tela(&chave);
    });
}

fn avisar_erro(e: &str) {
    // Sem internet não é erro para a pessoa: fica pendente. E o mesmo problema não vira dois avisos.
    if rede::conectado() && !drive::avisado_ha_pouco() {
        drive::notificar("Saves no Drive", &e.lines().next().unwrap_or("").chars().take(240).collect::<String>());
    }
}

// ---- escolher entre dois saves ----

struct Escolha {
    pedido: Value,
    resposta: Sender<Option<String>>,
}

static ESCOLHAS: Mutex<Option<HashMap<String, Escolha>>> = Mutex::new(None);

fn indicadas(opcoes: &[Value]) -> (Value, Value) {
    let mut nova: Option<&Value> = None;
    // As datas do Drive e as daqui vêm no mesmo formato, mas a precisão muda: compara o instante.
    for o in opcoes.iter().filter(|o| o["date"].is_string()) {
        if nova.is_none_or(|n| util::instante(t(o, "date")) > util::instante(t(n, "date"))) {
            nova = Some(o);
        }
    }
    let pontos: Vec<f64> = opcoes.iter().filter_map(|o| o["progress"]["score"].as_f64()).collect();
    let mut mais = Value::Null;
    if pontos.len() == opcoes.len() && opcoes.len() > 1 {
        let maior = pontos.iter().cloned().fold(f64::MIN, f64::max);
        if pontos.iter().filter(|p| **p == maior).count() == 1 {
            mais = opcoes[pontos.iter().position(|p| *p == maior).unwrap()]["id"].clone();
        }
    }
    (nova.map_or(Value::Null, |n| n["id"].clone()), mais)
}

/// Mostra as versões e espera a resposta. Fechar sem escolher é "decidir depois": nada muda.
fn perguntar_qual(jogo: &Value, opcoes: Vec<Value>) -> Option<String> {
    let codigo = util::codigo_novo();
    let ficha = leituras::ficha(t(jogo, "objectId"), t(jogo, "shop")).unwrap_or(Value::Null);
    let primeira = |l: &[&Value]| l.iter().find(|v| v.as_str().is_some_and(|t| !t.is_empty())).map_or(Value::Null, |v| (*v).clone());
    let (nova, mais) = indicadas(&opcoes);
    let pedido = json!({
        "title": jogo["title"],
        "coverUrl": primeira(&[&jogo["customCoverImageUrl"], &ficha["coverImageUrl"]]),
        "heroUrl": primeira(&[&jogo["customHeroImageUrl"], &ficha["libraryHeroImageUrl"], &jogo["libraryHeroImageUrl"]]),
        "options": opcoes, "newest": nova, "mostProgress": mais,
    });
    let (resposta, espera) = channel();
    ESCOLHAS.lock().unwrap().get_or_insert_default().insert(codigo.clone(), Escolha { pedido, resposta });
    let janela = format!("escolha-{codigo}");
    motor().avisar(Aviso::Auxiliar { janela: janela.clone(), pagina: Some(format!("save-choice?token={codigo}")) });
    let r = loop {
        match espera.recv_timeout(Duration::from_millis(500)) {
            Ok(r) => break r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !motor().saindo.load(Ordering::SeqCst) => {}
            Err(_) => break None,
        }
    };
    ESCOLHAS.lock().unwrap().get_or_insert_default().remove(&codigo);
    motor().avisar(Aviso::Auxiliar { janela, pagina: None });
    r
}

pub fn escolha(codigo: &str) -> Value {
    ESCOLHAS.lock().unwrap().as_ref().and_then(|e| e.get(codigo)).map_or(Value::Null, |e| e.pedido.clone())
}

pub fn responder_escolha(codigo: &str, qual: Option<&str>) -> bool {
    let Some(e) = ESCOLHAS.lock().unwrap().get_or_insert_default().remove(codigo) else { return false };
    let vale = qual.filter(|q| e.pedido["options"].as_array().into_iter().flatten().any(|o| o["id"] == *q));
    e.resposta.send(vale.map(String::from)).is_ok()
}

// ---- as telas ----

fn jogo_do_pedido(p: &Value) -> Result<Value, String> {
    let (Some(loja), Some(objeto)) = (p["shop"].as_str(), p["objectId"].as_str()) else { return Err("Jogo inválido.".into()) };
    let jogo = banco::pegar(banco::JOGOS, &format!("{loja}:{objeto}"));
    if !jogo.is_object() || jogo["isDeleted"] == true {
        return Err("Adicione o jogo à biblioteca primeiro.".into());
    }
    Ok(jogo)
}

pub fn estado(p: &Value) -> Value {
    let fase = match (p["shop"].as_str(), p["objectId"].as_str()) {
        (Some(loja), Some(objeto)) => banco::pegar("", PENDENTES)[format!("{loja}:{objeto}")]["phase"].clone(),
        _ => Value::Null,
    };
    let (situacao, mensagem) = drive::situacao();
    json!({ "enabled": ligado(), "online": rede::conectado(), "status": situacao, "message": mensagem, "isPending": ligado() && fase == "after" })
}

/// O id da última versão que este PC e o Drive tiveram em comum.
fn ultima_em_comum(pasta: &Path) -> Value {
    std::fs::read(pasta.join("baseline.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map_or(Value::Null, |v| v["id"].clone())
}

/// Os saves deste jogo neste PC, sem usar a rede.
pub fn info(p: &Value) -> Result<Value, String> {
    Ok(info_do(&jogo_do_pedido(p)?))
}

pub fn info_do(jogo: &Value) -> Value {
    let (quem, erro) = match identificar(jogo, false) {
        Ok(q) => (Some(q), Value::Null),
        Err(e) => (None, json!(e.lines().next().unwrap_or(""))),
    };
    let vazio = Local { fonte: "none".into(), ..Default::default() };
    let l = quem.as_ref().map_or(&vazio, |q| &q.local);
    let mut lista = l.arquivos.clone();
    lista.sort_by(|a, b| a.0.to_string_lossy().to_lowercase().cmp(&b.0.to_string_lossy().to_lowercase()));
    let pasta = quem.as_ref().and_then(|q| q.pasta.as_ref()).map(|p| guardados().join(p));
    let copias = pasta.as_ref().map_or(0, |p| wine::nomes(p).iter().filter(|n| n.starts_with("recovery-")).count());
    let mut pastas: Vec<&PathBuf> = Vec::new();
    for x in &l.lugares {
        if !pastas.contains(&&x.pasta) {
            pastas.push(&x.pasta);
        }
    }
    let programa = t(jogo, "executablePath");
    let i = crate::nucleo::conquistas::instalacao::ver(jogo);
    let e = estado(jogo);
    json!({
        "driveEnabled": e["enabled"], "driveFailed": e["enabled"] == true && e["status"] == "erro", "isPending": e["isPending"],
        "linuxNative": !programa.is_empty() && locais::prefixo(jogo).is_none(),
        "title": quem.as_ref().and_then(|q| q.titulo.as_ref()), "canonical": quem.as_ref().and_then(|q| q.conhecido.as_ref()),
        "customFolder": l.escolhida, "source": l.fonte, "reason": l.motivo, "engine": l.motor, "note": l.aviso,
        "folders": pastas,
        "patterns": l.lugares.iter().map(|x| if x.padrao == "**" { x.pasta.clone() } else { x.pasta.join(&x.padrao) }).collect::<Vec<_>>(),
        "steamOriginal": !programa.is_empty() && i.tem_steam_api && i.emuladores.is_empty() && i.com_goldberg.is_empty(),
        "hasExecutable": !programa.is_empty(),
        "files": lista.iter().map(|(a, b)| json!({ "path": a, "bytes": b })).collect::<Vec<_>>(),
        "totalBytes": lista.iter().map(|a| a.1).sum::<u64>(),
        "storage": pasta, "lastSyncId": pasta.as_deref().map_or(Value::Null, ultima_em_comum), "recoveries": copias, "error": erro,
    })
}

/// "Procurar de novo" (esquece o que foi deduzido) ou "Usar detecção automática" (desfaz a pasta escolhida).
pub fn procurar(p: &Value) -> Result<Value, String> {
    let jogo = jogo_do_pedido(p)?;
    if p["mode"] == "auto" { locais::sem_escolha(&jogo)? } else { locais::procurar_de_novo(&jogo)? }
    Ok(info_do(&jogo))
}

/// As versões guardadas no Drive.
pub fn versoes(p: &Value) -> Result<Value, String> {
    let jogo = jogo_do_pedido(p)?;
    if !ligado() {
        return Ok(json!({ "enabled": false, "total": 0, "conflicts": 0, "versions": [] }));
    }
    let Some(pasta) = identificar(&jogo, true)?.pasta else { return Ok(json!({ "enabled": true, "total": 0, "conflicts": 0, "versions": [] })) };
    use sincronizar::Nuvem;
    drive::preparar_pasta()?;
    let lista = match drive::Drive.listar(&format!("{}/{pasta}/commits", drive::SAVES), false) {
        Ok(l) => l,
        Err(f) if f.codigo == 3 => Vec::new(),
        Err(f) => return Err(f.into()),
    };
    let daqui = ultima_em_comum(&guardados().join(&pasta));
    let mut achadas: Vec<(String, Vec<String>, String)> = Vec::new();
    for e in &lista {
        let partes: Vec<&str> = e.nome.trim_end_matches(".ok").split('_').collect();
        if let ([antes, id, _], true) = (&partes[..], e.nome.ends_with(".ok")) {
            achadas.push((id.to_string(), antes.split('+').map(String::from).collect(), e.quando.clone()));
        }
    }
    let anteriores: HashSet<&String> = achadas.iter().flat_map(|a| &a.1).collect();
    let mut versoes: Vec<Value> = achadas.iter().map(|(id, _, q)| json!({ "id": id, "date": q, "latest": !anteriores.contains(id), "thisPc": daqui == id.as_str() })).collect();
    versoes.sort_by_key(|v| -util::instante(t(v, "date")));
    let (total, pontas) = (versoes.len(), versoes.iter().filter(|v| v["latest"] == true).count());
    versoes.truncate(8);
    Ok(json!({ "enabled": true, "total": total, "conflicts": pontas, "versions": versoes }))
}

/// Os botões "Sincronizar" e "Restaurar".
pub fn pelo_botao(p: &Value, fase: Fase) -> Result<Value, String> {
    let jogo = jogo_do_pedido(p)?;
    let revisao = p["revision"].as_str().filter(|r| r.len() == 32 && r.bytes().all(|b| b.is_ascii_hexdigit()));
    sincronizar_jogo(&jogo, fase, revisao, false, &|_| ()).map(|c| json!(c))
}

/// Conferência do Drive, nos Ajustes.
pub fn testar_drive() -> Value {
    let mut linhas: Vec<String> = [("ludusavi/ludusavi", "Ludusavi"), ("libre/rclone", "Rclone")].map(|(a, n)| format!("{} {n}", if motor().pastas.ajudante(a).exists() { "OK" } else { "FALTA" })).into();
    if !ligado() {
        linhas.push("Drive desativado nas configurações.".into());
        return json!({ "ok": false, "message": linhas.join(" · ") });
    }
    let chave = leituras::chave_do_drive();
    let r = if chave["configured"] == true {
        drive::preparar_pasta().and_then(|_| match drive::da_linha(&["lsf".into(), drive::SAVES.into(), "--dirs-only".into()]) {
            Ok(l) => Ok(l.lines().count()),
            Err(f) if f.codigo == 3 => Ok(0),
            Err(f) => Err(f.into()),
        })
    } else {
        Err("conta do Google não configurada".into())
    };
    let ok = r.is_ok();
    linhas.push(match r {
        Ok(1) => "OK Google Drive conectado · 1 pasta encontrada · leitura verificada".into(),
        Ok(n) => format!("OK Google Drive conectado · {n} pastas encontradas · leitura verificada"),
        Err(e) => format!("ERRO Google Drive: {}", e.lines().next().unwrap_or("")),
    });
    if ok && chave["sharedClient"] == true {
        linhas.push("AVISO: usando a credencial compartilhada do Rclone (limitada e sendo desativada pelo Google). Configure seu próprio Client ID abaixo.".into());
    }
    json!({ "ok": ok, "message": linhas.join(" · ") })
}

// ---- a vida toda ----

pub fn vigiar() {
    let _ = std::thread::Builder::new().name("saves".into()).spawn(|| {
        // Uma hora no futuro, e não "agora menos 15 minutos": no Windows, isso não existe com o PC recém-ligado.
        let mut proxima = Instant::now() + Duration::from_secs(20);
        while !motor().saindo.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(5));
            drive::fechar_se_parado();
            // De tempos em tempos (e logo depois de abrir), o que não subiu tenta de novo.
            if Instant::now() > proxima {
                proxima = Instant::now() + Duration::from_secs(15 * 60);
                enviar_pendentes();
            }
        }
    });
}

/// A Medusa vai fechar: espera terminar o que mexe em saves. Escolhas abertas valem "decidir depois".
pub fn fechar() {
    let codigos: Vec<String> = ESCOLHAS.lock().unwrap().get_or_insert_default().keys().cloned().collect();
    for c in codigos {
        responder_escolha(&c, None);
    }
    let comeco = Instant::now();
    while MEXENDO.load(Ordering::SeqCst) > 0 && comeco.elapsed() < Duration::from_secs(10 * 60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drive::parar();
}
