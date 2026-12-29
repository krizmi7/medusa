//! De tempos em tempos, vê se algum arquivo de conquistas mudou. O jogo aberto é conferido a cada 2 segundos; os outros, a
//! cada 30.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use super::formatos::{self, Lida, Tipo};
use super::{arquivos, dll, local, registro};
use crate::motor::{registrar, Motor};
use crate::nucleo::{banco, leituras, partidas, progresso, rede};

const PARADOS: Duration = Duration::from_secs(30);
/// Muitos jogos gravam ao sair.
const DEPOIS_DE_FECHAR: Duration = Duration::from_secs(60);
/// Quantas vezes um arquivo que não deu para entender é relido sem mudar: o emulador pode estar gravando.
const RELEITURAS: u8 = 5;

struct Arquivo {
    data: SystemTime,
    faltam: u8,
}
static LIDOS: Mutex<Option<HashMap<PathBuf, Arquivo>>> = Mutex::new(None);

/// O conteúdo, se o arquivo é novo ou mudou.
fn ler_se_mudou(tipo: Tipo, arquivo: &PathBuf) -> Option<(SystemTime, Option<Vec<Lida>>)> {
    let data = std::fs::metadata(arquivo).and_then(|m| m.modified()).ok()?;
    let conhecido = LIDOS.lock().unwrap().get_or_insert_default().get(arquivo).is_some_and(|a| a.data == data && a.faltam == 0);
    (!conhecido).then(|| (data, formatos::ler_arquivo(tipo, arquivo)))
}

fn lido(arquivo: PathBuf, data: SystemTime, entendido: bool) {
    let mut lidos = LIDOS.lock().unwrap();
    let lidos = lidos.get_or_insert_default();
    let faltam = match lidos.get(&arquivo) {
        _ if entendido => 0,
        Some(a) if a.data == data && a.faltam > 0 => a.faltam - 1,
        _ => RELEITURAS,
    };
    lidos.insert(arquivo, Arquivo { data, faltam });
}

/// Lê o que mudou num jogo. Devolve quantas conquistas são novas.
fn conferir(chave: &str, jogo: &Value, com_steam: bool, avisar: bool) -> usize {
    let mut novas = 0;
    for (tipo, arquivo) in arquivos::achar(jogo, com_steam) {
        let Some((data, lista)) = ler_se_mudou(tipo, &arquivo) else { continue };
        let entendido = lista.as_ref().is_some_and(|l| !l.is_empty());
        let lista = lista.unwrap_or_default();
        let esquema = if lista.iter().any(|l| l.nome.starts_with("crc:")) { super::esquema::pegar(chave, false) } else { Vec::new() };
        let lista = formatos::com_nomes(lista, esquema.iter().filter_map(|i| i["name"].as_str()));
        match registro::juntar(chave, &registro::ganhas(&lista, tipo.origem()), avisar) {
            Ok(n) => novas += n,
            Err(e) => {
                // Não foi registrada: o arquivo é relido na próxima vez.
                registrar(&format!("conquistas não registradas de {}: {e}", arquivo.display()));
                continue;
            }
        }
        registro::anotar_progresso(chave, lista);
        lido(arquivo, data, entendido);
    }
    novas + local::conferir(chave, jogo, avisar)
}

fn jogos() -> Vec<(String, Value)> {
    banco::todos(banco::JOGOS).into_iter().filter(|(_, j)| j["isDeleted"] != true).collect()
}

fn com_steam() -> bool {
    leituras::preferencias()["enableSteamAchievements"] == true
}

/// Jogos já conferidos desde que a Medusa abriu.
static CONFERIDOS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Na primeira vez que a página do jogo é vista: lê tudo, em silêncio.
pub fn primeira_vez(chave: &str) {
    if CONFERIDOS.lock().unwrap().get_or_insert_default().insert(chave.into()) {
        let jogo = banco::pegar(banco::JOGOS, chave);
        if jogo.is_object() && jogo["isDeleted"] != true {
            conferir(chave, &jogo, com_steam(), false);
        }
    }
}

/// O programa ou o número do jogo mudou: lê tudo outra vez, em silêncio.
pub fn ler_de_novo(chave: &str) {
    CONFERIDOS.lock().unwrap().get_or_insert_default().remove(chave);
    primeira_vez(chave);
    registro::mudou_na_tela(chave);
}

/// Zeradas pela pessoa: os arquivos são lidos de novo só quando mudarem.
pub fn resumo_das_novas(novas: usize, jogos: usize) {
    if novas == 0 || leituras::preferencias()["achievementNotificationsEnabled"] == false {
        return;
    }
    let plural = |n: usize, um: &str, varios: &str| format!("{n} {}", if n == 1 { um } else { varios });
    let texto = format!("{} em {}", plural(novas, "conquista nova", "conquistas novas"), plural(jogos, "jogo", "jogos"));
    crate::avisos::mostrar(vec![crate::avisos::Cartao::novo(crate::avisos::Tipo::Conquista, texto, "Enquanto a Medusa estava fechada")]);
}

static PERFIL: AtomicBool = AtomicBool::new(false);

/// O XP mudou: o perfil vai para o Google Drive quando não houver jogo aberto.
pub fn enviar_perfil() {
    PERFIL.store(true, Ordering::SeqCst);
}

pub fn vigiar(motor: Arc<Motor>) {
    let _ = std::thread::Builder::new().name("conquistas".into()).spawn(move || {
        // A janela abre primeiro.
        std::thread::sleep(Duration::from_secs(3));
        let (mut novas, mut quantos) = (0, 0);
        for (chave, jogo) in jogos() {
            CONFERIDOS.lock().unwrap().get_or_insert_default().insert(chave.clone());
            let n = conferir(&chave, &jogo, com_steam(), false);
            novas += n;
            quantos += (n > 0) as usize;
            if motor.saindo.load(Ordering::SeqCst) {
                return;
            }
        }
        // Conquistas de antes de existir o nível também valem.
        progresso::sincronizar_tudo();
        resumo_das_novas(novas, quantos);
        // As conquistas que o save comprova, ou que o próprio jogo grava.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(15));
            if rede::conectado() {
                local::ativar_todos();
            }
        });

        let mut programas: HashMap<String, String> = programas_de(&jogos());
        let mut vistos_abertos: HashMap<String, Instant> = HashMap::new();
        let mut ultima = Instant::now();
        while !motor.saindo.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(2));
            let todos = ultima.elapsed() >= PARADOS;
            for chave in partidas::abertos() {
                vistos_abertos.insert(chave, Instant::now());
            }
            vistos_abertos.retain(|_, quando| quando.elapsed() < DEPOIS_DE_FECHAR);
            if !partidas::algum_aberto() && PERFIL.swap(false, Ordering::SeqCst) {
                crate::nucleo::perfil::mudou();
            }
            if !todos && vistos_abertos.is_empty() {
                continue;
            }
            let jogos = jogos();
            if todos {
                ultima = Instant::now();
                let agora = programas_de(&jogos);
                for (chave, jogo) in jogos.iter().filter(|(c, _)| agora.get(c).is_some_and(|p| !p.is_empty() && programas.get(c) != Some(p))) {
                    // Programa novo ou trocado: o progresso antigo entra sem avisos.
                    dll::preparar(chave, jogo);
                    conferir(chave, jogo, com_steam(), false);
                    let dele = chave.clone();
                    std::thread::spawn(move || local::ativar(&dele, false));
                    registro::mudou_na_tela(chave);
                }
                programas = agora;
            }
            let com_steam = com_steam();
            for (chave, jogo) in jogos.iter().filter(|(c, _)| todos || vistos_abertos.contains_key(c)) {
                conferir(chave, jogo, com_steam, true);
            }
        }
    });
}

fn programas_de(jogos: &[(String, Value)]) -> HashMap<String, String> {
    jogos.iter().map(|(c, j)| (c.clone(), j["executablePath"].as_str().unwrap_or("").to_string())).collect()
}
