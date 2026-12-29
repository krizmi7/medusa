//! Downloads: o que baixa agora, a fila, pausar, continuar e semear.

pub mod extrair;
pub mod gofile;
pub mod http;
pub mod sites;
pub mod torrents;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::leituras::{self, DOWNLOADS};
use super::{banco, partidas, util};
use crate::motor::{motor, registrar, Aviso, Motor};
use crate::sistema;
use http::{Baixada, Fase, Parte};

const TORRENT: i64 = 1;
/// Sem torrent baixando nem semeando, o programa deles fecha.
const TORRENTS_PARADOS: Duration = Duration::from_secs(3 * 60);

// ---- o que baixa agora ----

#[derive(Clone)]
enum Como {
    Preparando,
    Torrent,
    Http(Arc<Baixada>),
}

struct Atual {
    chave: String,
    /// Muda a cada início: quem estava preparando percebe que foi trocado.
    vez: u64,
    como: Como,
}

static ATUAL: Mutex<Option<Atual>> = Mutex::new(None);
static VEZ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}
fn chave_de(d: &Value) -> String {
    format!("{}:{}", t(d, "shop"), t(d, "objectId"))
}
fn pegar(chave: &str) -> Value {
    banco::pegar(DOWNLOADS, chave)
}
fn todos() -> Vec<Value> {
    banco::todos(DOWNLOADS).into_iter().map(|(_, d)| d).collect()
}
fn gravar(d: &Value) {
    if let Err(e) = banco::por(DOWNLOADS, &chave_de(d), d) {
        registrar(&format!("download não gravado: {e}"));
    }
}
fn com(mut d: Value, mudancas: Value) -> Value {
    for (c, v) in mudancas.as_object().into_iter().flatten() {
        d[c.as_str()] = v.clone();
    }
    d
}
fn na_tela(canal: &str, args: Value) {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: canal.into(), args });
}
fn lista_mudou() {
    na_tela("on-downloads-updated", json!([]));
}
fn sem_andamento() {
    na_tela("on-download-progress", json!([null]));
}

fn e_torrent(d: &Value) -> bool {
    d["downloader"].as_i64() == Some(TORRENT)
}
fn andando(d: &Value) -> bool {
    matches!(t(d, "status"), "active" | "extracting") || d["extracting"] == true
}
fn escolheu_arquivos(d: &Value) -> bool {
    d["fileIndices"].as_array().is_some_and(|l| !l.is_empty())
}

/// Bytes por segundo, dos Ajustes.
pub fn limite_de_velocidade() -> Option<u64> {
    static LIDO: Mutex<Option<(Instant, Option<u64>)>> = Mutex::new(None);
    let mut lido = LIDO.lock().unwrap();
    if let Some((quando, limite)) = *lido {
        if quando.elapsed() < Duration::from_secs(1) {
            return limite;
        }
    }
    let limite = leituras::preferencias()["maxDownloadSpeedBytesPerSecond"].as_f64().filter(|n| *n >= 1.0).map(|n| n as u64);
    *lido = Some((Instant::now(), limite));
    limite
}

// ---- começar, parar e cancelar ----

fn da_vez(chave: &str, vez: u64) -> bool {
    ATUAL.lock().unwrap().as_ref().is_some_and(|a| a.chave == chave && a.vez == vez)
}

fn tirar(chave: &str) -> Option<Como> {
    let mut atual = ATUAL.lock().unwrap();
    if atual.as_ref().is_some_and(|a| a.chave == chave) { atual.take().map(|a| a.como) } else { None }
}

pub fn links(d: &Value, continuar: &dyn Fn() -> bool) -> Result<Vec<Parte>, String> {
    // Só nos testes: um link pronto.
    if let Some(url) = cfg!(debug_assertions).then(|| std::env::var("MEDUSA_LINK").ok()).flatten() {
        return Ok(vec![Parte { url, ..Default::default() }]);
    }
    let (meio, uri) = (d["downloader"].as_i64().unwrap_or(-1), t(d, "uri"));
    if meio == sites::GOFILE { gofile::achar(uri) } else { sites::achar(meio, uri, continuar) }
}

/// Devolve false se, enquanto preparava, o download foi cancelado ou trocado por outro.
fn iniciar(d: &Value) -> Result<bool, String> {
    let chave = chave_de(d);
    // O que baixava antes deste já foi pausado por quem chamou; se for o mesmo, recomeça.
    if let Some(Como::Http(b)) = tirar(&chave) {
        b.parar();
    }
    let vez = VEZ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    *ATUAL.lock().unwrap() = Some(Atual { chave: chave.clone(), vez, como: Como::Preparando });
    let preparar = || -> Result<Como, String> {
        if e_torrent(d) {
            let escolhidos = escolheu_arquivos(d);
            let mut pedido = json!({ "action": "start", "game_id": chave, "url": d["uri"], "save_path": d["downloadPath"] });
            if escolhidos {
                pedido["file_indices"] = d["fileIndices"].clone();
                pedido["metadata_timeout_ms"] = json!(60_000);
            }
            torrents::pedir("action", pedido, Duration::from_secs(if escolhidos { 65 } else { 20 }))?;
            return Ok(Como::Torrent);
        }
        let mut partes = links(d, &|| da_vez(&chave, vez))?;
        // Continuar: o mesmo arquivo de antes.
        if let ([parte], Some(nome)) = (partes.as_mut_slice(), d["folderName"].as_str().and_then(http::caminho_seguro)) {
            parte.nome = Some(nome);
        }
        if !da_vez(&chave, vez) {
            return Ok(Como::Preparando);
        }
        let (de_novo, pasta) = (d.clone(), t(d, "downloadPath").into());
        let (c1, c2) = (chave.clone(), chave.clone());
        Ok(Como::Http(Baixada::comecar(pasta, partes, move || links(&de_novo, &|| da_vez(&c1, vez)), move |link| sites::liberar(link, &|| da_vez(&c2, vez)))))
    };
    let pronto = preparar();
    let mut atual = ATUAL.lock().unwrap();
    let ainda = atual.as_ref().is_some_and(|a| a.chave == chave && a.vez == vez);
    match pronto {
        Ok(como) if ainda => {
            *atual = Some(Atual { chave, vez, como });
            Ok(true)
        }
        Ok(como) => {
            drop(atual);
            match como {
                Como::Http(b) => b.parar(),
                Como::Torrent => drop(torrents::acao("cancel", &chave)),
                Como::Preparando => {}
            }
            Ok(false)
        }
        Err(e) => {
            if ainda {
                *atual = None;
            }
            Err(e)
        }
    }
}

fn parar(chave: &str) {
    match tirar(chave) {
        Some(Como::Http(b)) => {
            b.parar();
            // Guarda até onde foi, para continuar do mesmo arquivo.
            let (s, d) = (b.situacao(), pegar(chave));
            if d.is_object() && !s.nome.is_empty() {
                gravar(&com(d, json!({ "bytesDownloaded": s.baixados, "folderName": s.nome })));
            }
        }
        Some(Como::Torrent) => drop(torrents::acao("pause", chave)),
        _ => {}
    }
}

pub fn cancelar(chave: &str) {
    match tirar(chave) {
        Some(Como::Http(b)) => {
            b.parar();
            b.apagar_pela_metade();
            sem_andamento();
        }
        Some(_) => {
            let _ = torrents::acao("cancel", chave);
            sem_andamento();
        }
        // Pausado ou semeando.
        None => drop(torrents::acao("cancel", chave)),
    }
}

pub fn semear(d: &Value) -> Result<(), String> {
    let pedido = json!({ "action": "resume_seeding", "game_id": chave_de(d), "url": d["uri"], "save_path": d["downloadPath"] });
    torrents::pedir("action", pedido, Duration::from_secs(20)).map(|_| ())
}

pub fn parar_de_semear(chave: &str) -> Result<(), String> {
    torrents::acao("pause_seeding", chave)
}

// ---- a fila ----

fn ordem() -> (Vec<String>, Vec<String>) {
    let o = leituras::ordem_dos_downloads();
    let lista = |c: &str| o[c].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect();
    (lista("queueOrder"), lista("pausedOrder"))
}

fn por_ordem(fila: Vec<String>, pausados: Vec<String>) {
    let _ = banco::por("downloadLayoutState", "layout", &json!({ "version": 1, "queueOrder": fila, "pausedOrder": pausados }));
    leituras::ordem_dos_downloads();
}

fn com_na_posicao(mut lista: Vec<String>, chave: &str, onde: usize) -> Vec<String> {
    lista.retain(|c| c != chave);
    lista.insert(onde.min(lista.len()), chave.into());
    lista
}

fn parado(d: Value, estado: &str, na_fila: bool) -> Value {
    com(d, json!({ "status": estado, "queued": na_fila, "pinnedToHero": false, "extracting": false, "extractionProgress": 0 }))
}

fn ativar(d: &Value) -> Result<(), String> {
    if iniciar(d)? {
        // Lido de novo: os primeiros bytes já podem ter chegado.
        let agora = Some(pegar(&chave_de(d))).filter(Value::is_object).unwrap_or_else(|| d.clone());
        gravar(&com(parado(agora, "active", true), json!({ "timestamp": util::agora_ms(), "error": null })));
    }
    Ok(())
}

/// Vai para a fila, no começo ou no fim.
fn enfileirar(d: Value, na_frente: bool) {
    let chave = chave_de(&d);
    gravar(&parado(d, "paused", true));
    let (fila, mut pausados) = ordem();
    pausados.retain(|c| *c != chave);
    let onde = if na_frente { 0 } else { usize::MAX };
    por_ordem(com_na_posicao(fila, &chave, onde), pausados);
}

fn pausar(d: Value, estado: &str) {
    let chave = chave_de(&d);
    if andando(&d) {
        parar(&chave);
        sem_andamento();
    }
    let agora = Some(pegar(&chave)).filter(Value::is_object).unwrap_or(d);
    gravar(&parado(agora, estado, false));
    let (mut fila, pausados) = ordem();
    fila.retain(|c| *c != chave);
    por_ordem(fila, com_na_posicao(pausados, &chave, 0));
}

/// Há um na fila, mas a internet caiu: ele começa quando ela voltar.
static ESPERANDO_REDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn comecar_proximo() {
    let proximo = ordem().0.first().map(|c| pegar(c)).filter(Value::is_object);
    let esperar = proximo.is_some() && !super::rede::conferir();
    ESPERANDO_REDE.store(esperar, std::sync::atomic::Ordering::SeqCst);
    if esperar {
        return lista_mudou();
    }
    if let Some(d) = proximo.filter(|_| ATUAL.lock().unwrap().is_none()) {
        if let Err(e) = ativar(&d) {
            // Um que não começa não prende os outros da fila.
            registrar(&format!("download da fila não começou: {e}"));
            falhou(d);
            return;
        }
    }
    lista_mudou();
}

fn avisar(titulo: &str, texto: &str) {
    let aviso = json!({ "title": titulo, "body": texto });
    std::thread::spawn(move || crate::sistema::notificar(motor().clone(), &aviso));
}

fn falhou(d: Value) {
    let titulo = t(&banco::pegar(banco::JOGOS, &chave_de(&d)), "title").to_string();
    pausar(d, "error");
    lista_mudou();
    if avisos_ligados() {
        avisar("O download parou", &format!("{titulo}. Abra os Downloads para tentar de novo."));
    }
    comecar_proximo();
}

fn outro_andando(chave: &str) -> Option<Value> {
    todos().into_iter().find(|d| andando(d) && chave_de(d) != chave)
}

/// Um download novo, já gravado: começa, ou espera a vez se há outro.
pub fn comecar(d: &Value) -> Result<(), String> {
    let chave = chave_de(d);
    if outro_andando(&chave).is_some() {
        enfileirar(d.clone(), false);
    } else {
        ativar(d)?;
        leituras::ordem_dos_downloads();
    }
    lista_mudou();
    Ok(())
}

/// "10,5 GB" → bytes
fn em_bytes(texto: &str) -> Option<u64> {
    let texto = texto.trim();
    let fim = texto.find(|c: char| !(c.is_ascii_digit() || ".,".contains(c)))?;
    let numero = texto[..fim].replace(',', ".");
    // Como o parseFloat(): vale até o segundo ponto.
    let ate = numero.match_indices('.').nth(1).map_or(numero.len(), |(i, _)| i);
    let unidade = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"].iter().position(|u| texto[fim..].trim().eq_ignore_ascii_case(u))?;
    Some((numero[..ate].parse::<f64>().ok()? * 1024f64.powi(unidade as i32)).round() as u64)
}

/// Cria a pasta escolhida (um disco novo ainda não tem a dela) e diz se dá para gravar nela.
fn pasta_serve(pasta: &str) -> bool {
    let teste = Path::new(pasta).join(format!(".medusa-{}", util::codigo_novo()));
    let r = std::fs::create_dir_all(pasta).and_then(|_| std::fs::create_dir(&teste)).and_then(|_| std::fs::remove_dir(&teste));
    r.inspect_err(|e| registrar(&format!("pasta de download indisponível: {pasta}: {e}"))).is_ok()
}

/// O jogo entra na biblioteca, se ainda não está.
fn jogo_na_biblioteca(chave: &str, p: &Value) -> Result<(), String> {
    let ja = banco::pegar(banco::JOGOS, chave);
    let _ = banco::apagar(DOWNLOADS, chave);
    if ja.is_object() {
        return if ja["isDeleted"] == true { banco::por(banco::JOGOS, chave, &com(ja, json!({ "isDeleted": false }))) } else { Ok(()) };
    }
    let ficha = leituras::ficha(t(p, "objectId"), t(p, "shop")).unwrap_or_default();
    banco::por(banco::JOGOS, chave, &json!({
        "title": p["title"], "iconUrl": ficha["iconUrl"], "libraryHeroImageUrl": ficha["libraryHeroImageUrl"], "logoImageUrl": ficha["logoImageUrl"],
        "objectId": p["objectId"], "shop": p["shop"], "remoteId": null, "playTimeInMilliseconds": 0, "lastTimePlayed": null, "addedToLibraryAt": util::agora_iso(), "isDeleted": false,
    }))
}

/// "Baixar agora" e "Adicionar à fila". O erro volta como a tela de download o espera.
pub fn pedido_novo(p: &Value, para_a_fila: bool) -> Value {
    let erro = |e: &str| json!({ "ok": false, "error": e });
    let chave = chave_de(p);
    if !pasta_serve(t(p, "downloadPath")) {
        return erro("Não foi possível gravar nesta pasta. Escolha outro disco.");
    }
    let escolhidos = &p["selectedFilesSize"];
    let mut d = json!({
        "shop": p["shop"], "objectId": p["objectId"], "status": "paused", "progress": 0, "bytesDownloaded": 0, "downloadPath": p["downloadPath"], "downloader": p["downloader"],
        "uri": p["uri"], "folderName": null, "fileSize": null, "shouldSeed": false, "timestamp": util::agora_ms(), "queued": true, "pinnedToHero": false, "extracting": false,
    });
    for campo in ["automaticallyExtract", "automaticallyDeleteArchiveFiles", "fileIndices", "selectedFilesSize"] {
        if !p[campo].is_null() {
            d[campo] = p[campo].clone();
        }
    }
    if escolhidos.is_number() {
        d["fileSize"] = escolhidos.clone();
    } else if para_a_fila {
        d["fileSize"] = json!(em_bytes(t(p, "fileSize")));
    }
    // Na fila, o link só seria pedido daqui a muito tempo: confere já se ele existe.
    if para_a_fila && !e_torrent(&d) {
        if let Err(e) = links(&d, &|| true) {
            registrar(&format!("não entrou na fila: {e}"));
            return erro(&e);
        }
    }
    let preparar = || {
        jogo_na_biblioteca(&chave, p)?;
        extrair::cancelar(&chave);
        cancelar(&chave);
        banco::por(DOWNLOADS, &chave, &d)
    };
    if let Err(e) = preparar() {
        return erro(&e);
    }
    if para_a_fila {
        por_na_fila(&d);
    } else if let Err(e) = comecar(&d) {
        registrar(&format!("download não começou: {e}"));
        let _ = banco::apagar(DOWNLOADS, &chave);
        leituras::ordem_dos_downloads();
        lista_mudou();
        return erro(if e_torrent(&d) { codigo_do_torrent(&e) } else { &e });
    }
    json!({ "ok": true })
}

/// O que o programa de torrents responde, com o nome que a tela conhece.
fn codigo_do_torrent(e: &str) -> &str {
    match e {
        "empty_selection" => "download_error_torrent_no_files_selected",
        "invalid_file_indices" => "download_error_torrent_invalid_file_selection",
        "invalid_magnet" | "metadata_timeout" | "metadata_busy" | "metadata_incomplete" | "too_many_files" => erro_do_torrent(e),
        _ => e,
    }
}

pub fn por_na_fila(d: &Value) {
    enfileirar(d.clone(), false);
    lista_mudou();
    // Se nada baixa agora, não há o que esperar.
    if outro_andando(&chave_de(d)).is_none() {
        std::thread::spawn(comecar_proximo);
    }
}

pub fn continuar(chave: &str, esperar_a_vez: bool) -> Result<bool, String> {
    let d = pegar(chave);
    if !matches!(t(&d, "status"), "paused" | "active" | "error") || d["progress"].as_f64() == Some(1.0) {
        return Ok(false);
    }
    if let Some(outro) = outro_andando(chave) {
        if esperar_a_vez {
            enfileirar(d, true);
            lista_mudou();
            return Ok(true);
        }
        pausar(outro, "paused");
    }
    if let Err(e) = ativar(&d) {
        lista_mudou();
        return Err(e);
    }
    leituras::ordem_dos_downloads();
    lista_mudou();
    Ok(true)
}

pub fn pausar_este(chave: &str) -> bool {
    let d = pegar(chave);
    if !d.is_object() || d["progress"].as_f64() == Some(1.0) {
        return false;
    }
    pausar(d, "paused");
    comecar_proximo();
    true
}

pub fn cancelar_este(chave: &str) -> bool {
    let d = pegar(chave);
    if !d.is_object() {
        return false;
    }
    let era_o_atual = andando(&d);
    extrair::cancelar(chave);
    cancelar(chave);
    gravar(&com(d, json!({ "status": "removed", "queued": false, "pinnedToHero": false, "shouldSeed": false, "extracting": false })));
    leituras::ordem_dos_downloads();
    lista_mudou();
    if era_o_atual {
        comecar_proximo();
    }
    true
}

pub fn mudar_na_fila(chave: &str, para_cima: bool) -> bool {
    let (fila, pausados) = ordem();
    let Some(i) = fila.iter().position(|c| c == chave) else { return false };
    let onde = if para_cima { i.saturating_sub(1) } else { i + 1 };
    por_ordem(com_na_posicao(fila, chave, onde), pausados);
    lista_mudou();
    true
}

/// Terminado e fora da lista. Nada é apagado do disco.
pub fn dispensar(chave: &str) {
    let d = pegar(chave);
    let semeando = d["status"] == "seeding";
    if semeando || d["status"] == "complete" {
        gravar(&com(d, json!({ "status": "complete", "shouldSeed": false, "dismissed": true })));
        lista_mudou();
        if semeando {
            let _ = parar_de_semear(chave);
        }
    }
}

pub fn mudar_semeadura(chave: &str, sim: bool) -> Result<(), String> {
    let d = pegar(chave);
    if d["progress"].as_f64() != Some(1.0) {
        return Ok(());
    }
    gravar(&com(d.clone(), json!({ "status": if sim { "seeding" } else { "complete" }, "shouldSeed": sim })));
    lista_mudou();
    if sim { semear(&d) } else { parar_de_semear(chave) }
}

/// Os arquivos de um torrent, para escolher quais baixar.
pub fn arquivos_do_torrent(magnet: &str) -> Value {
    if !magnet.starts_with("magnet:") {
        return json!({ "ok": false, "error": "download_error_invalid_magnet" });
    }
    match torrents::pedir("torrent_files", json!({ "magnet": magnet, "timeout_ms": 45_000 }), Duration::from_secs(50)) {
        Ok(v) => json!({ "ok": true, "data": v }),
        Err(e) => json!({ "ok": false, "error": erro_do_torrent(&e) }),
    }
}

fn erro_do_torrent(codigo: &str) -> &'static str {
    match codigo {
        "invalid_magnet" => "download_error_invalid_magnet",
        "metadata_timeout" | "metadata_busy" => "download_error_torrent_metadata_timeout",
        "metadata_incomplete" => "download_error_torrent_metadata_incomplete",
        "too_many_files" => "download_error_torrent_too_many_files",
        _ => "download_error_torrent_files_unavailable",
    }
}

// ---- acompanhar ----

fn avisos_ligados() -> bool {
    leituras::preferencias()["downloadNotificationsEnabled"] == true
}

fn falta(total: f64, feitos: f64, velocidade: f64) -> f64 {
    if total >= feitos && velocidade > 0.0 { (total - feitos) / velocidade * 1000.0 } else { -1.0 }
}

fn contar(chave: &str, d: &Value, dados: Value) {
    let mut andamento = json!({ "numPeers": 0, "numSeeds": 0, "downloadSpeed": 0, "timeRemaining": -1, "isDownloadingMetadata": false, "isCheckingFiles": false, "progress": 0, "gameId": chave, "download": d });
    andamento = com(andamento, dados);
    andamento["game"] = banco::pegar(banco::JOGOS, chave);
    na_tela("on-download-progress", json!([andamento]));
}

fn uma_vez() {
    let Some((chave, vez, como)) = ATUAL.lock().unwrap().as_ref().map(|a| (a.chave.clone(), a.vez, a.como.clone())) else { return };
    let d = pegar(&chave);
    if !d.is_object() {
        return;
    }
    let novo = match como {
        Como::Preparando => return contar(&chave, &d, json!({ "isDownloadingMetadata": true })),
        Como::Http(b) => {
            let s = b.situacao();
            if s.fase == Fase::Falhou {
                registrar(&format!("download de {chave} falhou: {}", s.erro.as_deref().unwrap_or("")));
                tirar(&chave);
                sem_andamento();
                return falhou(d);
            }
            let pronto = s.fase == Fase::Pronto;
            let total = if s.total > 0 { s.total as f64 } else { d["fileSize"].as_f64().unwrap_or(0.0) };
            let progresso = match () {
                _ if pronto => 1.0,
                // 1 quer dizer terminado: só quando terminou mesmo.
                _ if total > 0.0 => (s.baixados as f64 / total).min(0.9999),
                _ => 0.0,
            };
            let novo = com(d, json!({ "bytesDownloaded": s.baixados, "fileSize": if total > 0.0 { json!(total as u64) } else { Value::Null }, "progress": progresso, "folderName": s.nome, "status": "active" }));
            let mut dados = json!({ "downloadSpeed": s.velocidade, "timeRemaining": falta(total, s.baixados as f64, s.velocidade), "progress": progresso });
            if let Some((feitos, todos)) = s.arquivos {
                (dados["batchFilesDownloaded"], dados["batchFilesTotal"]) = (json!(feitos), json!(todos));
            }
            (novo, dados, pronto)
        }
        Como::Torrent => {
            let s = match torrents::pedir("status", json!({}), Duration::from_secs(10)) {
                Ok(s) if s.is_object() => s,
                Ok(_) => return,
                Err(e) => {
                    registrar(&format!("torrent: {e}"));
                    // Caiu e abriu de novo: o torrent precisa ser posto outra vez.
                    if da_vez(&chave, vez) && !torrents::aberto() {
                        let _ = iniciar(&d);
                    }
                    return;
                }
            };
            let n = |c: &str| s[c].as_f64().unwrap_or(0.0);
            let (conferindo, buscando) = (s["status"] == 1, s["status"] == 2);
            let total = if n("fileSize") > 0.0 { n("fileSize") } else { d["selectedFilesSize"].as_f64().or(d["fileSize"].as_f64()).unwrap_or(0.0) };
            let dados = json!({
                "numPeers": s["numPeers"], "numSeeds": s["numSeeds"], "downloadSpeed": s["downloadSpeed"], "timeRemaining": falta(total, n("bytesDownloaded"), n("downloadSpeed")),
                "isDownloadingMetadata": buscando, "isCheckingFiles": conferindo, "progress": s["progress"],
            });
            if conferindo || buscando {
                return contar(&chave, &d, dados);
            }
            let novo = com(d, json!({ "bytesDownloaded": s["bytesDownloaded"], "fileSize": total as u64, "progress": s["progress"], "folderName": s["folderName"], "status": "active" }));
            (novo, dados, n("progress") == 1.0)
        }
    };
    let (d, dados, pronto) = novo;
    // Pausado ou cancelado enquanto isto era lido: não volta a ficar ativo.
    if !da_vez(&chave, vez) {
        return;
    }
    gravar(&d);
    contar(&chave, &d, dados);
    if pronto {
        concluir(&chave, d);
    }
}

fn concluir(chave: &str, d: Value) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    registrar(&format!("download terminado: {}", t(&jogo, "title")));
    if avisos_ligados() {
        avisar("Download concluído", &format!("{} está pronto para ser instalado", t(&jogo, "title")));
    }
    let extrair_agora = d["automaticallyExtract"] == true;
    let semear_depois = leituras::preferencias()["seedAfterDownloadComplete"] == true && e_torrent(&d) && !escolheu_arquivos(&d);
    let d = com(d, json!({
        "status": if semear_depois { "seeding" } else { "complete" }, "finishedAt": util::agora_ms(), "shouldSeed": semear_depois, "queued": false, "pinnedToHero": false, "extracting": extrair_agora,
    }));
    gravar(&d);
    // Semeando, o torrent continua no programa; durante a extração, não.
    let como = tirar(chave);
    if matches!(como, Some(Como::Torrent)) && (!semear_depois || extrair_agora) {
        let _ = torrents::acao("cancel", chave);
    }
    sem_andamento();
    lista_mudou();
    let baixado = Path::new(t(&d, "downloadPath")).join(t(&d, "folderName"));
    if !t(&d, "folderName").is_empty() {
        let chave = chave.to_string();
        std::thread::spawn(move || {
            let tamanho = http::tamanho_da_pasta(&baixado);
            partidas::mudar_jogo(&chave, |j| j["installerSizeInBytes"] = json!(tamanho));
        });
    }
    extrair::depois_de_baixar(chave, extrair_agora, semear_depois);
    comecar_proximo();
}

/// Quem semeia, e se os arquivos continuam lá.
fn conferir_semeadura(contagem: u64) {
    static AVISOU_VAZIO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    let semeando = if torrents::aberto() { torrents::pedir("seed_status", json!({}), Duration::from_secs(10)).ok().filter(|v| v.as_array().is_some_and(|l| !l.is_empty())) } else { None };
    let Some(lista) = semeando else {
        if !AVISOU_VAZIO.swap(true, std::sync::atomic::Ordering::SeqCst) {
            na_tela("on-seeding-status", json!([[]]));
        }
        // Um torrent ainda conferindo os arquivos não aparece na lista, mas vai semear.
        let baixando = matches!(ATUAL.lock().unwrap().as_ref().map(|a| &a.como), Some(Como::Torrent | Como::Preparando));
        if torrents::aberto() && !baixando && !todos().iter().any(|d| d["status"] == "seeding") {
            torrents::fechar_se_parado(TORRENTS_PARADOS);
        }
        return;
    };
    AVISOU_VAZIO.store(false, std::sync::atomic::Ordering::SeqCst);
    // Medir a pasta inteira custa: uma vez por minuto basta.
    if contagem % 30 == 0 {
        for s in lista.as_array().into_iter().flatten() {
            let (chave, total) = (t(s, "gameId"), s["fileSize"].as_f64().unwrap_or(0.0));
            let d = pegar(chave);
            let tem = http::tamanho_da_pasta(&Path::new(t(&d, "downloadPath")).join(t(s, "folderName"))) as f64;
            if d.is_object() && tem < total {
                registrar(&format!("faltam arquivos de {chave}: parou de semear"));
                let _ = parar_de_semear(chave);
                gravar(&com(d, json!({ "status": "paused", "shouldSeed": false, "pinnedToHero": false, "progress": (tem / total).min(1.0) })));
                lista_mudou();
            }
        }
    }
    na_tela("on-seeding-status", json!([lista]));
}

// ---- abrir e fechar a Medusa ----

/// O que estava baixando quando a Medusa fechou vai para a frente da fila e continua.
fn ao_abrir() {
    let mut interrompido = None;
    for d in todos() {
        let mut novo = d.clone();
        for campo in ["extracting", "pinnedToHero"] {
            if novo[campo] == true {
                novo[campo] = json!(false);
            }
        }
        if novo["status"] == "active" {
            novo["status"] = json!("paused");
            novo["queued"] = json!(interrompido.is_none());
            interrompido.get_or_insert_with(|| chave_de(&d));
        }
        if matches!(t(&novo, "status"), "removed" | "complete" | "seeding" | "error") && novo["queued"] == true {
            novo["queued"] = json!(false);
        }
        if novo["status"] == "seeding" && novo["shouldSeed"] == true && e_torrent(&novo) && novo["progress"].as_f64() == Some(1.0) && novo["uri"].is_string() {
            let nome = t(&novo, "folderName");
            let esperado = novo["selectedFilesSize"].as_f64().or(novo["fileSize"].as_f64()).unwrap_or(0.0);
            let caminho = Path::new(t(&novo, "downloadPath")).join(nome);
            let tem = if nome.is_empty() { esperado } else { http::tamanho_da_pasta(&caminho) as f64 };
            if !nome.is_empty() && (!caminho.exists() || esperado > 0.0 && tem < esperado) {
                novo = com(novo, json!({ "status": "paused", "shouldSeed": false, "queued": false, "progress": if esperado > 0.0 { (tem / esperado).min(1.0) } else { 0.0 } }));
            } else if let Err(e) = semear(&novo) {
                registrar(&format!("não voltou a semear: {e}"));
            }
        }
        if novo != d {
            gravar(&novo);
        }
    }
    if let Some(chave) = interrompido {
        let (fila, pausados) = ordem();
        por_ordem(com_na_posicao(fila, &chave, 0), pausados);
    }
    comecar_proximo();
}

pub fn vigiar(motor: Arc<Motor>) {
    let _ = std::thread::Builder::new().name("downloads".into()).spawn(move || {
        ao_abrir();
        let mut n = 0u64;
        while !motor.saindo.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
            uma_vez();
            if ESPERANDO_REDE.load(std::sync::atomic::Ordering::SeqCst) && super::rede::conectado() {
                comecar_proximo();
            }
            n += 1;
            if n % 2 == 0 {
                conferir_semeadura(n / 2);
                sistema::manter_acordado("download", ATUAL.lock().unwrap().is_some() || extrair::alguma());
            }
        }
    });
}

/// A Medusa vai fechar. O download continua marcado como ativo, e volta sozinho na próxima vez.
pub fn fechar() {
    extrair::cancelar_todas();
    let atual = ATUAL.lock().unwrap().take();
    if let Some(Atual { chave, como: Como::Http(b), .. }) = atual {
        b.parar();
        let (s, d) = (b.situacao(), pegar(&chave));
        if d.is_object() && !s.nome.is_empty() {
            gravar(&com(d, json!({ "bytesDownloaded": s.baixados, "folderName": s.nome })));
        }
    }
    torrents::fechar();
}

#[cfg(test)]
mod testes {
    use super::*;

    fn download(id: &str, estado: &str, na_fila: bool) -> Value {
        json!({ "shop": "steam", "objectId": id, "status": estado, "queued": na_fila, "progress": 0.5, "downloader": 3, "timestamp": 1 })
    }

    #[test]
    fn fila_de_downloads() {
        let _vez = banco::testes::banco_de_teste("downloads");
        for id in ["1", "2", "3"] {
            gravar(&download(id, "paused", true));
        }
        assert_eq!(ordem().0, ["steam:1", "steam:2", "steam:3"]);
        assert_eq!(com_na_posicao(ordem().0, "steam:3", 0), ["steam:3", "steam:1", "steam:2"]);
        por_ordem(vec!["steam:3".into()], vec![]);
        assert_eq!(ordem().0, ["steam:3", "steam:1", "steam:2"]);
        let d = parado(com(pegar("steam:1"), json!({ "extracting": true })), "paused", false);
        gravar(&d);
        assert_eq!(ordem(), (vec!["steam:3".into(), "steam:2".into()], vec!["steam:1".into()]));
        assert_eq!(d["extracting"], false);
        gravar(&download("2", "active", true));
        assert_eq!(chave_de(&outro_andando("steam:3").unwrap()), "steam:2");
        assert!(outro_andando("steam:2").is_none());
    }

    #[test]
    fn tamanhos_das_fontes() {
        assert_eq!(em_bytes("1.5 GB"), Some(1_610_612_736));
        assert_eq!(em_bytes("1,5GB"), Some(1_610_612_736));
        assert_eq!(em_bytes("700 mb"), Some(734_003_200));
        assert_eq!(em_bytes("N/A"), None);
        assert_eq!(em_bytes("10"), None);
    }

    #[test]
    fn tempo_que_falta() {
        assert_eq!(falta(100.0, 50.0, 10.0), 5000.0);
        assert_eq!(falta(100.0, 50.0, 0.0), -1.0);
    }
}
