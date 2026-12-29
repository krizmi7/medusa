//! Extrai o que foi baixado com o 7-Zip que vem com a Medusa, e liga o jogo que veio pronto ao botão Jogar.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use super::{chave_de, com, gravar, http, lista_mudou, na_tela, pegar, t};
use crate::motor::{motor, registrar};
use crate::nucleo::{banco, instalar, leituras, partidas, versoes};
use crate::sistema;

/// As senhas que os sites conhecidos põem nos arquivos deles.
const SENHAS: [&str; 2] = ["online-fix.me", "steamrip.com"];

/// O 7-Zip aberto para cada jogo (0 enquanto troca de arquivo). Fora daqui, a extração foi cancelada.
static ABERTOS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn abertos<R>(f: impl FnOnce(&mut HashMap<String, u32>) -> R) -> R {
    f(ABERTOS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub fn alguma() -> bool {
    abertos(|a| !a.is_empty())
}

pub fn cancelar(chave: &str) {
    if let Some(pid) = abertos(|a| a.remove(chave)).filter(|p| *p > 0) {
        // Ele não obedece ao SIGTERM.
        crate::so::matar(pid);
    }
}

pub fn cancelar_todas() {
    let chaves: Vec<String> = abertos(|a| a.keys().cloned().collect());
    chaves.iter().for_each(|c| cancelar(c));
}

enum Falha {
    Cancelada,
    Erro(String),
}

// ---- quais arquivos ----

/// Um compactado, ou um pedaço de um.
fn compactado(nome: &str) -> bool {
    static PEDACO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.(rar|zip|7z)(\.\d{3})?$").unwrap());
    PEDACO.is_match(nome)
}

/// O arquivo por onde a extração começa: os outros pedaços o 7-Zip acha sozinho.
pub fn primeiro_pedaco(nome: &str) -> bool {
    static PARTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.part(\d+)\.rar$").unwrap());
    static NUMERADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.(\d{3})$").unwrap());
    let numero = PARTE.captures(nome).or_else(|| NUMERADO.captures(nome)).and_then(|c| c[1].parse::<u32>().ok());
    compactado(nome) && numero.is_none_or(|n| n == 1)
}

/// Os outros pedaços do mesmo compactado, ao lado dele. Ele incluído.
fn pedacos(arquivo: &Path) -> Vec<PathBuf> {
    static FIM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\.part)?\d+(\.rar)?$").unwrap());
    let nome = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meu = nome(arquivo);
    let numerado = meu.to_lowercase().contains(".part") && meu.to_lowercase().ends_with(".rar") || meu.ends_with(|c: char| c.is_ascii_digit());
    let comeco = FIM.replace(&meu, "").into_owned();
    let mut todos: Vec<PathBuf> = Vec::new();
    if numerado {
        let ao_lado = arquivo.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().map(|e| e.path());
        todos.extend(ao_lado.filter(|p| compactado(&nome(p)) && nome(p) != comeco && FIM.replace(&nome(p), "") == comeco));
        todos.sort();
    }
    if todos.is_empty() { vec![arquivo.to_path_buf()] } else { todos }
}

/// O nome sem o final: "Jogo.part01.rar" → "Jogo.part01", como a Medusa sempre fez com um arquivo só.
fn sem_final(nome: &str) -> String {
    let base = Path::new(nome);
    let sem = base.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // "Jogo.7z.001" → "Jogo"
    if base.extension().is_some_and(|e| e.len() == 3 && e.to_string_lossy().bytes().all(|b| b.is_ascii_digit())) { sem_final(&sem) } else { sem }
}

// ---- o 7-Zip ----

/// A última porcentagem no que o 7-Zip escreveu ("\r 45% 12 - pasta/arquivo").
fn porcentagem(texto: &str) -> Option<f64> {
    static QUANTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[\s\x08])(\d{1,3})%").unwrap());
    QUANTO.captures_iter(texto).last().and_then(|c| c[1].parse::<f64>().ok()).filter(|n| *n <= 100.0)
}

fn com_senha(chave: &str, arquivo: &Path, destino: &Path, senha: &str, contar: &mut dyn FnMut(f64)) -> Result<(), Falha> {
    let mut comando = Command::new(motor().pastas.ajudante("7zzs"));
    sistema::ambiente_original(&mut comando);
    let mut saida = std::ffi::OsString::from("-o");
    saida.push(destino);
    comando.arg("x").arg("-y").arg("-bsp1").arg("-bb0").arg(format!("-p{senha}")).arg(saida).arg("--").arg(arquivo);
    comando.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut filho = sistema::abrir_junto_com(comando, sistema::FORA).map_err(|e| Falha::Erro(format!("o 7-Zip não abriu: {e}")))?;
    let continua = abertos(|a| a.get_mut(chave).map(|p| *p = filho.id()).is_some());
    if !continua {
        let _ = filho.kill();
    }
    let mut erros = filho.stderr.take();
    let quem_le = std::thread::spawn(move || {
        let mut texto = Vec::new();
        if let Some(e) = erros.as_mut() {
            let _ = e.take(64 * 1024).read_to_end(&mut texto);
            // O que passar disso é jogado fora, para o 7-Zip não ficar preso.
            let _ = std::io::copy(e, &mut std::io::sink());
        }
        String::from_utf8_lossy(&texto).into_owned()
    });
    if let Some(mut s) = filho.stdout.take() {
        let mut bytes = [0u8; 4096];
        while let Ok(n @ 1..) = s.read(&mut bytes) {
            if let Some(p) = porcentagem(&String::from_utf8_lossy(&bytes[..n])) {
                contar(p / 100.0);
            }
        }
    }
    let fim = filho.wait();
    let continua = abertos(|a| a.get_mut(chave).map(|p| *p = 0).is_some());
    let erros = quem_le.join().unwrap_or_default();
    if !continua {
        return Err(Falha::Cancelada);
    }
    match fim.ok().and_then(|f| f.code()) {
        Some(0) => Ok(()),
        // Só um aviso (sobras no fim do arquivo, por exemplo): tudo saiu.
        Some(1) => {
            registrar(&format!("7-Zip, {}: {}", arquivo.display(), erros.trim()));
            Ok(())
        }
        codigo => Err(Falha::Erro(format!("código {codigo:?}: {}", erros.trim()))),
    }
}

fn um_arquivo(chave: &str, arquivo: &Path, destino: &Path, contar: &mut dyn FnMut(f64)) -> Result<(), Falha> {
    let mut ultimo = String::new();
    for senha in SENHAS {
        match com_senha(chave, arquivo, destino, senha, contar) {
            Err(Falha::Erro(e)) => ultimo = e,
            r => return r,
        }
        let e = ultimo.to_lowercase();
        if !["wrong password", "encrypted"].iter().any(|p| e.contains(p)) {
            break;
        }
    }
    Err(Falha::Erro(format!("{}: {ultimo}", arquivo.display())))
}

/// Os compactados que estão na pasta.
fn na_pasta(pasta: &Path) -> std::io::Result<Vec<String>> {
    let mut nomes: Vec<String> = std::fs::read_dir(pasta)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| compactado(n)).collect();
    nomes.sort();
    Ok(nomes)
}

/// Extrai, ali mesmo, os compactados da pasta. Devolve os que já não são necessários.
fn a_pasta(chave: &str, pasta: &Path, contar: &mut dyn FnMut(f64)) -> Result<Vec<PathBuf>, Falha> {
    let todos = na_pasta(pasta).map_err(|e| Falha::Erro(format!("{}: {e}", pasta.display())))?;
    let comeco: Vec<&String> = todos.iter().filter(|n| primeiro_pedaco(n)).collect();
    if comeco.is_empty() {
        return Ok(Vec::new());
    }
    contar(0.0);
    for (i, nome) in comeco.iter().enumerate() {
        um_arquivo(chave, &pasta.join(nome), pasta, &mut |p| contar((i as f64 + p) / comeco.len() as f64))?;
    }
    Ok(todos.iter().map(|n| pasta.join(n)).filter(|p| p.exists()).collect())
}

// ---- um download ----

/// Mostra quanto falta, no máximo uma vez por segundo, e sem voltar atrás.
struct Andamento {
    chave: String,
    quando: Option<Instant>,
    ultimo: f64,
}

impl Andamento {
    fn contar(&mut self, quanto: f64) {
        if quanto > 0.0 && (quanto < self.ultimo || self.quando.is_some_and(|q| q.elapsed() < Duration::from_secs(1))) {
            return;
        }
        (self.ultimo, self.quando) = (quanto, Some(Instant::now()));
        let d = pegar(&self.chave);
        if d["extracting"] == true {
            na_tela("on-extraction-progress", json!([d["shop"], d["objectId"], quanto]));
            gravar(&com(d, json!({ "extractionProgress": quanto })));
        }
    }
}

fn falhou(chave: &str, motivo: &str) {
    registrar(&format!("ERRO: extração de {chave}: {motivo}"));
    let d = pegar(chave);
    if d.is_object() && d["status"] != "removed" {
        let mut novo = com(d.clone(), json!({ "queued": false, "extracting": false, "extractionProgress": 0 }));
        if d["progress"].as_f64() == Some(1.0) {
            novo["status"] = json!(if d["shouldSeed"] == true && super::e_torrent(&d) { "seeding" } else { "complete" });
        }
        gravar(&novo);
        lista_mudou();
    }
    let (loja, objeto) = chave.split_once(':').unwrap_or((chave, ""));
    na_tela("on-extraction-failed", json!([loja, objeto]));
}

/// Apaga os compactados que já foram extraídos, ou pergunta, conforme a pessoa escolheu.
fn sobraram(d: &Value, arquivos: Vec<PathBuf>) {
    let apagar = d["automaticallyDeleteArchiveFiles"].as_bool().or(leituras::preferencias()["deleteArchiveFilesAfterExtractionByDefault"].as_bool()).unwrap_or(false);
    if arquivos.is_empty() {
    } else if apagar {
        for a in &arquivos {
            apagar_arquivo(a);
        }
    } else {
        na_tela("on-archive-deletion-prompt", json!([arquivos.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>()]));
    }
}

/// O compactado não é mais necessário.
pub fn apagar_arquivo(arquivo: &Path) -> bool {
    // Só o que é mesmo um compactado baixado: um pedido errado não apaga outra coisa.
    if !arquivo.file_name().is_some_and(|n| compactado(&n.to_string_lossy())) {
        return false;
    }
    match std::fs::remove_file(arquivo) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            registrar(&format!("{} não foi apagado: {e}", arquivo.display()));
            return false;
        }
        _ => registrar(&format!("apagado depois de extrair: {}", arquivo.display())),
    }
    if let Some(d) = super::todos().iter().find(|d| !t(d, "folderName").is_empty() && Path::new(t(d, "downloadPath")).join(t(d, "folderName")) == arquivo) {
        partidas::mudar_jogo(&chave_de(d), |j| j["installerSizeInBytes"] = Value::Null);
    }
    true
}

fn fazer(chave: &str, d: &Value) -> Result<Vec<PathBuf>, Falha> {
    let nome = t(d, "folderName");
    let baixado = Path::new(t(d, "downloadPath")).join(nome);
    if nome.is_empty() || !baixado.exists() {
        return Err(Falha::Erro("os arquivos baixados não foram achados".into()));
    }
    let mut andamento = Andamento { chave: chave.into(), quando: None, ultimo: 0.0 };
    if baixado.is_dir() {
        return a_pasta(chave, &baixado, &mut |p| andamento.contar(p));
    }
    if !compactado(nome) {
        return Err(Falha::Erro(format!("{nome} não é um arquivo compactado")));
    }
    // Vai para uma pasta com o nome do arquivo.
    let destino = Path::new(t(d, "downloadPath")).join(sem_final(nome));
    let nova = !destino.exists();
    andamento.contar(0.0);
    let r = um_arquivo(chave, &baixado, &destino, &mut |p| andamento.contar(p)).and_then(|_| {
        (andamento.ultimo, andamento.quando) = (0.0, None);
        a_pasta(chave, &destino, &mut |p| andamento.contar(p))
    });
    if r.is_err() && nova {
        // Pela metade, a pasta só ocuparia o disco.
        let _ = std::fs::remove_dir_all(&destino);
    }
    let mut sobras = r?;
    sobras.extend(pedacos(&baixado));
    gravar(&com(pegar(chave), json!({ "folderName": sem_final(nome) })));
    Ok(sobras)
}

/// Extrai o que foi baixado. `pela_pessoa`: ela pediu pelo menu e está olhando, então não precisa do aviso.
fn extrair(chave: &str, pela_pessoa: bool) {
    let d = pegar(chave);
    let ja = abertos(|a| a.contains_key(chave) || a.insert(chave.into(), 0).is_some());
    if ja {
        return;
    }
    gravar(&com(d.clone(), json!({ "extracting": true, "extractionProgress": 0 })));
    lista_mudou();
    let r = fazer(chave, &d);
    abertos(|a| a.remove(chave));
    let sobras = match r {
        Ok(s) => s,
        Err(Falha::Cancelada) => return,
        Err(Falha::Erro(e)) => return falhou(chave, &e),
    };
    let d = com(pegar(chave), json!({ "extracting": false, "extractionProgress": 0 }));
    gravar(&d);
    sobraram(&d, sobras);
    lista_mudou();
    let pasta = Path::new(t(&d, "downloadPath")).join(t(&d, "folderName"));
    let tamanho = http::tamanho_da_pasta(&pasta);
    partidas::mudar_jogo(chave, |j| j["installedSizeInBytes"] = json!(tamanho));
    na_tela("on-extraction-complete", json!([d["shop"], d["objectId"]]));
    if !pela_pessoa {
        super::avisar("Extração concluída", &format!("{} extraído com sucesso", t(&banco::pegar(banco::JOGOS, chave), "title")));
    }
}

/// O download terminou: extrai, se for para extrair, e acha o programa do jogo.
pub fn depois_de_baixar(chave: &str, extrair_agora: bool, semear: bool) {
    let chave = chave.to_string();
    std::thread::spawn(move || {
        if extrair_agora {
            extrair(&chave, false);
        }
        ligar_programa(&chave);
        if semear && extrair_agora {
            voltar_a_semear(&chave);
        }
    });
}

fn voltar_a_semear(chave: &str) {
    let d = pegar(chave);
    if d["status"] == "seeding" {
        if let Err(e) = super::semear(&d) {
            registrar(&format!("não voltou a semear: {e}"));
        }
    }
}

/// "Extrair arquivos", pelo menu.
pub fn pedir(chave: &str) -> bool {
    let (d, jogo) = (pegar(chave), banco::pegar(banco::JOGOS, chave));
    if !d.is_object() || d["status"] == "removed" || !jogo.is_object() || t(&d, "folderName").is_empty() {
        falhou(chave, "não há nada baixado");
        return false;
    }
    let semeando = super::e_torrent(&d) && d["shouldSeed"] == true && d["status"] == "seeding";
    if semeando {
        let _ = super::parar_de_semear(chave);
    }
    let chave = chave.to_string();
    std::thread::spawn(move || {
        extrair(&chave, true);
        ligar_programa(&chave);
        if semeando {
            voltar_a_semear(&chave);
        }
    });
    true
}

/// O jogo que veio pronto para jogar passa a abrir pelo botão Jogar. Só quando o programa tem o nome do jogo: na dúvida, quem
/// escolhe é a pessoa.
fn ligar_programa(chave: &str) {
    let (d, jogo) = (pegar(chave), banco::pegar(banco::JOGOS, chave));
    if !d.is_object() || d["status"] == "removed" || !jogo.is_object() {
        return;
    }
    // Uma versão nova do jogo, baixada pelo menu de versões.
    if banco::pegar("", &format!("medusa.versions:{chave}"))["downloads"].as_array().is_some_and(|l| l.iter().any(|v| v["uri"] == d["uri"])) {
        return versoes::conferir_downloads(chave);
    }
    let pasta = Path::new(t(&d, "downloadPath")).join(t(&d, "folderName"));
    if !t(&jogo, "executablePath").is_empty() || t(&d, "folderName").is_empty() || !pasta.is_dir() || leituras::achar_instalador(&pasta).is_some_and(|i| instalar::parece_instalador(&i)) {
        return;
    }
    if let Some(programa) = instalar::programa_com_o_nome(&pasta, t(&jogo, "title")) {
        registrar(&format!("programa de {chave} achado: {}", programa.display()));
        partidas::mudar_jogo(chave, |j| {
            j["executablePath"] = json!(programa.to_string_lossy());
            j["missingExecutablePath"] = Value::Null;
        });
        #[cfg(windows)]
        crate::nucleo::atalhos::depois_de_baixar(chave);
        na_tela("on-library-batch-complete", json!([]));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn por_onde_comecar() {
        for sim in ["Jogo.rar", "Jogo.part1.rar", "Jogo.part01.rar", "Jogo.part001.RAR", "Jogo.7z.001", "a.zip"] {
            assert!(primeiro_pedaco(sim), "{sim}");
        }
        for nao in ["Jogo.part2.rar", "Jogo.part10.rar", "Jogo.7z.002", "setup.exe", "Jogo.bin", "Jogo.001"] {
            assert!(!primeiro_pedaco(nao), "{nao}");
        }
        assert!(compactado("Jogo.part02.rar") && !compactado("save.zip.bak"));
        assert_eq!(sem_final("Jogo v1.2.rar"), "Jogo v1.2");
        assert_eq!(sem_final("Jogo.7z.001"), "Jogo");
        assert_eq!(sem_final("pasta/Jogo.zip"), "Jogo");
    }

    #[test]
    fn pedacos_do_mesmo_arquivo() {
        let p = std::env::temp_dir().join(format!("medusa-pedacos-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        for n in ["J.part1.rar", "J.part2.rar", "Outro.part1.rar", "J.rar", "K.7z.001", "K.7z.002", "K.7z", "Jogo 2.zip", "Jogo 3.zip"] {
            std::fs::write(p.join(n), "").unwrap();
        }
        let nomes = |n: &str| pedacos(&p.join(n)).iter().map(|x| x.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(nomes("J.part1.rar"), ["J.part1.rar", "J.part2.rar"]);
        assert_eq!(nomes("K.7z.001"), ["K.7z.001", "K.7z.002"]);
        assert_eq!(nomes("J.rar"), ["J.rar"]);
        assert_eq!(nomes("Jogo 2.zip"), ["Jogo 2.zip"]);
        let _ = std::fs::remove_dir_all(p);
    }

    #[test]
    fn le_a_porcentagem() {
        assert_eq!(porcentagem("  0%\x08\x08\x08\x08    \x08\x08 45% 12 - Pasta/100% bom.txt"), Some(45.0));
        assert_eq!(porcentagem("\r 7% - a"), Some(7.0));
        assert_eq!(porcentagem("Everything is Ok"), None);
    }
}
