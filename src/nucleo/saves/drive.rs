//! O Google Drive, pelo Rclone. Um só processo dele atende tudo ("rclone rcd"): guarda o acesso e as pastas na memória, e cada
//! pedido custa menos de 1 s. As mesmas regras de libre/rclone-rc.cjs e drive-errors.ts.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::{Regex, RegexBuilder};
use serde_json::{json, Value};

use super::sincronizar::{Entrada, Nuvem};
use crate::motor::{motor, registrar, Aviso};
use crate::nucleo::{rede, util};
use crate::sistema;

pub const PASTA: &str = "Medusa Launcher";
const PASTA_ANTIGA: &str = "HydraLivre";
pub const RAIZ: &str = "pessoal:Medusa Launcher";
pub const SAVES: &str = "pessoal:Medusa Launcher/Saves/v1/windows";

/// O que não deu certo. `codigo` é o do Rclone: 3 = a pasta não existe, 4 = o arquivo não existe.
#[derive(Clone, Debug)]
pub struct Falha {
    pub codigo: i32,
    pub texto: String,
}

impl Falha {
    fn nova(texto: impl Into<String>) -> Falha {
        Falha { codigo: 1, texto: texto.into() }
    }
    pub fn nao_existe(&self) -> bool {
        self.codigo == 3 || self.codigo == 4
    }
}

impl From<Falha> for String {
    fn from(f: Falha) -> String {
        f.texto
    }
}

pub fn conta() -> PathBuf {
    motor().pastas.dados.join("libre/rclone.conf")
}

pub fn programa() -> PathBuf {
    motor().pastas.ajudante("libre/rclone")
}

// ---- o processo ----

struct Aberto {
    filho: Child,
    porta: u16,
    acesso: String,
}

static ABERTO: Mutex<Option<Aberto>> = Mutex::new(None);
static ABRINDO: Mutex<()> = Mutex::new(());
static USADO: Mutex<Option<Instant>> = Mutex::new(None);
/// O processo não abriu: até esta hora, cada pedido usa um processo só dele.
static SEM_ELE_ATE: Mutex<Option<Instant>> = Mutex::new(None);
const PARADO: Duration = Duration::from_secs(5 * 60);

pub fn base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for p in b.chunks(3) {
        let n = (p[0] as u32) << 16 | (*p.get(1).unwrap_or(&0) as u32) << 8 | *p.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= p.len() { L[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

enum Resposta {
    Certa(Value),
    /// O Rclone respondeu que não deu.
    Negada(Falha),
    /// O próprio Rclone não respondeu.
    SemEle(String),
}

fn mandar(porta: u16, acesso: &str, comando: &str, corpo: &Value, limite: Duration) -> Resposta {
    let pedido = ureq::post(format!("http://127.0.0.1:{porta}/{comando}"))
        .config()
        .proxy(None)
        .timeout_global(Some(limite))
        .http_status_as_error(false)
        .build()
        .header("Authorization", acesso)
        .header("Content-Type", "application/json")
        .send(corpo.to_string());
    let mut resposta = match pedido {
        Ok(r) => r,
        Err(e) => return Resposta::SemEle(e.to_string()),
    };
    let certa = resposta.status().is_success();
    let texto = match resposta.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string() {
        Ok(t) => t,
        Err(e) => return Resposta::SemEle(e.to_string()),
    };
    let v: Value = serde_json::from_str(&texto).unwrap_or(json!({}));
    if certa {
        return Resposta::Certa(v);
    }
    let texto = v["error"].as_str().map_or_else(|| format!("rclone rc HTTP {}", resposta.status().as_u16()), String::from);
    let baixo = texto.to_lowercase();
    let codigo = if baixo.contains("directory not found") { 3 } else if baixo.contains("not found") { 4 } else { 1 };
    Resposta::Negada(Falha { codigo, texto })
}

fn abrir() -> Result<(u16, String), String> {
    if let Some(a) = ABERTO.lock().unwrap().as_mut() {
        if matches!(a.filho.try_wait(), Ok(None)) {
            return Ok((a.porta, a.acesso.clone()));
        }
    }
    let _vez = ABRINDO.lock().unwrap();
    if let Some(a) = ABERTO.lock().unwrap().as_mut() {
        if matches!(a.filho.try_wait(), Ok(None)) {
            return Ok((a.porta, a.acesso.clone()));
        }
    }
    let senha = util::codigo_novo().replace('-', "");
    let acesso = format!("Basic {}", base64(format!("hl:{senha}").as_bytes()));
    for _ in 0..3 {
        let sorte = util::codigo_novo();
        let porta = 20_000 + u16::from_str_radix(&sorte[..4], 16).unwrap_or(7) % 30_000;
        let mut c = Command::new(programa());
        c.arg("rcd").arg("--rc-addr").arg(format!("127.0.0.1:{porta}")).arg("--config").arg(conta());
        c.args(["--tpslimit", "8", "--low-level-retries", "5", "--contimeout", "15s", "--timeout", "60s"]);
        // Pelo ambiente: a linha de comando aparece para qualquer programa da pessoa.
        c.env("RCLONE_RC_USER", "hl").env("RCLONE_RC_PASS", &senha).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        sistema::ambiente_original(&mut c);
        let mut filho = sistema::abrir_junto(c).map_err(|e| e.to_string())?;
        for _ in 0..150 {
            if !matches!(filho.try_wait(), Ok(None)) {
                break;
            }
            if let Resposta::Certa(_) = mandar(porta, &acesso, "core/version", &json!({}), Duration::from_secs(2)) {
                registrar(&format!("Rclone aberto na porta {porta}"));
                *ABERTO.lock().unwrap() = Some(Aberto { filho, porta, acesso: acesso.clone() });
                return Ok((porta, acesso));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = filho.kill();
        let _ = filho.wait();
    }
    Err("O Rclone em segundo plano não iniciou.".into())
}

pub fn parar() {
    if let Some(mut a) = ABERTO.lock().unwrap().take() {
        crate::so::pedir_para_fechar(a.filho.id());
        std::thread::sleep(Duration::from_millis(150));
        if matches!(a.filho.try_wait(), Ok(None)) {
            let _ = a.filho.kill();
        }
        let _ = a.filho.wait();
        registrar("Rclone fechado");
    }
}

/// Fecha se ninguém o usa há algum tempo.
pub fn fechar_se_parado() {
    if ABERTO.lock().unwrap().is_some() && EM_USO.load(std::sync::atomic::Ordering::SeqCst) == 0 && USADO.lock().unwrap().is_none_or(|u| u.elapsed() > PARADO) {
        parar();
    }
}

static EM_USO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn chamar(comando: &str, corpo: &Value) -> Resposta {
    use std::sync::atomic::Ordering::SeqCst;
    EM_USO.fetch_add(1, SeqCst);
    let r = match abrir() {
        Err(e) => Resposta::SemEle(e),
        Ok((porta, acesso)) => {
            let r = mandar(porta, &acesso, comando, corpo, Duration::from_secs(300));
            // Depois de gravar, o que ele lembra das pastas é descartado: a próxima lista mostra o que acabou de chegar.
            if ["sync/copy", "sync/move", "operations/copyfile", "operations/movefile", "operations/mkdir", "operations/rmdirs"].contains(&comando) {
                mandar(porta, &acesso, "fscache/clear", &json!({}), Duration::from_secs(10));
            }
            r
        }
    };
    *USADO.lock().unwrap() = Some(Instant::now());
    EM_USO.fetch_sub(1, SeqCst);
    r
}

/// O pedido, com novas tentativas. `sozinho`: o mesmo pedido como linha de comando, se o processo não abrir.
fn pedir(comando: &str, corpo: Value, sozinho: &[String]) -> Result<Value, Falha> {
    so_o_teste(sozinho)?;
    if SEM_ELE_ATE.lock().unwrap().is_none_or(|ate| Instant::now() > ate) {
        let mut vez = 1;
        loop {
            let falha = match chamar(comando, &corpo) {
                Resposta::Certa(v) => return Ok(v),
                Resposta::Negada(f) if f.nao_existe() || vez >= 3 => return Err(f),
                Resposta::SemEle(e) if vez >= 3 => {
                    registrar(&format!("Rclone em segundo plano indisponível, usando um processo por pedido: {e}"));
                    *SEM_ELE_ATE.lock().unwrap() = Some(Instant::now() + Duration::from_secs(600));
                    parar();
                    break;
                }
                Resposta::Negada(f) => f.texto,
                Resposta::SemEle(e) => e,
            };
            // Um acesso recusado não melhora esperando.
            if problema(&falha) == Problema::Acesso || problema(&falha) == Problema::Reconectar {
                return Err(Falha::nova(falha));
            }
            std::thread::sleep(Duration::from_millis(1500 * vez));
            vez += 1;
        }
    }
    linha(sozinho).map(Value::String)
}

/// `rclone <args>` num processo só dele.
pub fn linha(args: &[String]) -> Result<String, Falha> {
    linha_com(&conta(), args)
}

/// Com uma cópia dos dados (só no desenvolvimento), o Drive da pessoa é só lido: nada é gravado fora da pasta do jogo de teste.
fn so_o_teste(args: &[String]) -> Result<(), Falha> {
    let le = match args.first().map(String::as_str) {
        Some("lsjson" | "lsf" | "cat" | "version") => true,
        Some("copy" | "copyto") => args.get(2).is_some_and(|p| !e_envio(p) || p.contains("/jogo-medusa-conferencia-teste-")),
        _ => false,
    };
    if le || !crate::teste::copia() { Ok(()) } else { Err(Falha::nova("cópia de teste: nada é gravado no Drive")) }
}

pub fn linha_com(conta: &Path, args: &[String]) -> Result<String, Falha> {
    so_o_teste(args)?;
    let mut c = Command::new(programa());
    c.args(args).arg("--config").arg(conta);
    c.args(["--retries", "3", "--retries-sleep", "3s", "--low-level-retries", "5", "--contimeout", "15s", "--timeout", "60s"]).stdin(Stdio::null());
    sistema::ambiente_original(&mut c);
    let r = c.output().map_err(|e| Falha::nova(e.to_string()))?;
    if r.status.success() {
        return Ok(String::from_utf8_lossy(&r.stdout).into_owned());
    }
    Err(Falha { codigo: r.status.code().unwrap_or(1), texto: String::from_utf8_lossy(&r.stderr).trim().to_string() })
}

// ---- o que deu errado, em palavras ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problema {
    /// O Google encerrou a autorização: só a pessoa pode conectar de novo.
    Reconectar,
    /// O acesso em uso não vale mais, mas dá para pedir outro.
    Acesso,
    Cheio,
    Limite,
    Rede,
    Outro,
}

impl Problema {
    fn mensagem(self) -> &'static str {
        match self {
            Problema::Reconectar => "O Google encerrou o acesso da Medusa. Conecte a conta de novo em Ajustes → Salvar no Drive. Seus saves continuam neste PC.",
            Problema::Acesso => "O Google recusou o acesso da Medusa. Confira se a data e a hora do computador estão certas. Se estiverem, conecte a conta de novo em Ajustes → Salvar no Drive. Seus saves continuam neste PC.",
            Problema::Cheio => "Seu Google Drive está cheio. Libere espaço nele para os saves voltarem a ser enviados. Por enquanto, eles ficam neste PC.",
            Problema::Limite => "O Google pediu para esperar um pouco. A Medusa tenta de novo sozinha, e seus saves continuam neste PC.",
            Problema::Rede => "O Google Drive não respondeu. A Medusa tenta de novo sozinha, e seus saves continuam neste PC.",
            Problema::Outro => "O Google Drive falhou. A Medusa tenta de novo sozinha, e seus saves continuam neste PC.",
        }
    }
}

static SINAIS: LazyLock<Vec<(Problema, Regex)>> = LazyLock::new(|| {
    [
        // Antes do 401: a renovação recusada também costuma citar o código.
        (Problema::Reconectar, r"invalid_grant|unauthorized_client|invalid_client|deleted_client|empty token found|expired or revoked|couldn't fetch token|maybe token expired|didn't find section in config"),
        (Problema::Cheio, r"storageQuotaExceeded|storage quota has been exceeded"),
        (Problema::Limite, r"rateLimitExceeded|userRateLimitExceeded|quotaExceeded|Error 429|too many requests"),
        (Problema::Acesso, r"Error 401|authError|invalid authentication credentials|invalid credentials"),
        (Problema::Rede, r"no such host|dial tcp|i/o timeout|context deadline exceeded|connection (?:refused|reset|was forcibly)|connectex|wsarecv|TLS handshake|Error 5[0-9][0-9]|unexpected EOF|ETIMEDOUT|network is unreachable"),
    ]
    .map(|(p, t)| (p, RegexBuilder::new(t).case_insensitive(true).build().unwrap()))
    .into()
});

pub fn problema(texto: &str) -> Problema {
    SINAIS.iter().find(|(_, r)| r.is_match(texto)).map_or(Problema::Outro, |(p, _)| *p)
}

// ---- a situação, para as telas ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Situacao {
    Desconhecida,
    Ok,
    Erro(Problema),
}

static SITUACAO: Mutex<Situacao> = Mutex::new(Situacao::Desconhecida);
static AVISADO: Mutex<Option<Instant>> = Mutex::new(None);

pub fn avisar_telas() {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-drive-state".into(), args: json!([]) });
}

pub fn notificar(titulo: &str, texto: &str) {
    let args = json!({ "title": titulo, "body": texto });
    std::thread::spawn(move || sistema::notificar(motor().clone(), &args));
}

fn mudar(nova: Situacao) {
    let antes = std::mem::replace(&mut *SITUACAO.lock().unwrap(), nova);
    if antes == nova {
        return;
    }
    avisar_telas();
    match nova {
        // Falhas que passam sozinhas aparecem na tela; as que precisam da pessoa também avisam.
        Situacao::Erro(p) if p != Problema::Rede && p != Problema::Limite && rede::conectado() => {
            *AVISADO.lock().unwrap() = Some(Instant::now());
            notificar("Google Drive", p.mensagem());
        }
        // Voltou a funcionar: envia o que ficou para trás.
        Situacao::Ok if matches!(antes, Situacao::Erro(_)) => super::enviar_pendentes(),
        _ => {}
    }
}

/// Já avisado há pouco: o mesmo problema não vira dois avisos.
pub fn avisado_ha_pouco() -> bool {
    AVISADO.lock().unwrap().is_some_and(|a| a.elapsed() < Duration::from_secs(60))
}

/// (situação, mensagem)
pub fn situacao() -> (&'static str, Option<&'static str>) {
    match *SITUACAO.lock().unwrap() {
        Situacao::Desconhecida => ("desconhecido", None),
        Situacao::Ok => ("ok", None),
        Situacao::Erro(p) => ("erro", Some(p.mensagem())),
    }
}

/// Conta trocada ou Drive desligado.
pub fn esquecer() {
    mudar(Situacao::Desconhecida);
}

pub fn conta_mudou() {
    parar();
    *PRONTA.lock().unwrap() = false;
    *RENOVADO.lock().unwrap() = None;
    esquecer();
}

fn deu_certo(envio: bool) {
    // Com o Drive cheio, ler funciona; só um envio prova que há espaço.
    if envio || *SITUACAO.lock().unwrap() != Situacao::Erro(Problema::Cheio) {
        mudar(Situacao::Ok);
    }
}

/// Faz o pedido, renova o acesso recusado, anota o resultado e explica o erro.
fn guardado<T>(envio: bool, fazer: impl Fn() -> Result<T, Falha>) -> Result<T, Falha> {
    let mut renovar = true;
    loop {
        match fazer() {
            Ok(v) => {
                deu_certo(envio);
                return Ok(v);
            }
            // Pasta ou arquivo que não existe: o Google respondeu, e quem pediu sabe o que fazer.
            Err(f) if f.nao_existe() => {
                deu_certo(false);
                return Err(f);
            }
            Err(f) => {
                let p = problema(&f.texto);
                if p == Problema::Acesso && std::mem::take(&mut renovar) && renovar_acesso() {
                    continue;
                }
                registrar(&format!("ERRO: Google Drive ({p:?}): {}", f.texto.lines().next().unwrap_or("")));
                mudar(Situacao::Erro(p));
                return Err(Falha { codigo: 1, texto: p.mensagem().into() });
            }
        }
    }
}

// ---- pedir outro acesso ----

static RENOVADO: Mutex<Option<Instant>> = Mutex::new(None);

/// Marca o acesso guardado como vencido, para o Rclone pedir outro com a autorização que a pessoa já deu. Ele confia na
/// validade anotada, que fica errada quando o relógio muda. Nada mais é alterado.
fn vencer_acesso(conta: &str) -> Option<String> {
    let mut na_conta = false;
    let mut mudou = false;
    let saida: Vec<String> = conta
        .split('\n')
        .map(|l| {
            let limpa = l.trim();
            if limpa.starts_with('[') {
                na_conta = limpa == "[pessoal]" && !mudou;
            } else if na_conta && !mudou {
                if let Some((nome, valor)) = l.split_once('=').filter(|(n, _)| n.trim() == "token") {
                    // Sem a parte que renova, vencer o acesso só pioraria.
                    if let Some(mut t) = serde_json::from_str::<Value>(valor.trim()).ok().filter(|t| t["refresh_token"].as_str().is_some_and(|r| !r.is_empty())) {
                        t["expiry"] = json!("2001-01-01T00:00:00Z");
                        mudou = true;
                        return format!("{nome}= {t}{}", if l.ends_with('\r') { "\r" } else { "" });
                    }
                }
            }
            l.to_string()
        })
        .collect();
    mudou.then(|| saida.join("\n"))
}

fn renovar_acesso() -> bool {
    let mut ultima = RENOVADO.lock().unwrap();
    if ultima.is_some_and(|u| u.elapsed() < Duration::from_secs(300)) {
        // Outro pedido acabou de renovar: vale tentar com o acesso novo.
        return ultima.is_some_and(|u| u.elapsed() < Duration::from_secs(10));
    }
    *ultima = Some(Instant::now());
    // O processo aberto guarda o acesso antigo na memória e regravaria o arquivo.
    parar();
    let arquivo = conta();
    let Some(novo) = std::fs::read_to_string(&arquivo).ok().and_then(|c| vencer_acesso(&c)) else { return false };
    if let Err(e) = gravar_so_minha(&arquivo, novo.as_bytes()) {
        registrar(&format!("Drive: acesso não renovado: {e}"));
        return false;
    }
    registrar("Drive: acesso recusado pelo Google; pedindo outro");
    true
}

/// Grava com leitura só para a própria pessoa.
pub fn gravar_so_minha(arquivo: &Path, dados: &[u8]) -> std::io::Result<()> {
    let parcial = arquivo.with_extension(format!("conf.{}.tmp", util::codigo_novo()));
    let r = crate::so::gravar_so_minha(&parcial, dados)
        .and_then(|_| crate::so::renomear(&parcial, arquivo));
    let _ = std::fs::remove_file(&parcial);
    r
}

// ---- a pasta da Medusa ----

static PRONTA: Mutex<bool> = Mutex::new(false);

/// Versões de teste usavam outro nome de pasta. Na primeira vez de cada sessão ela é renomeada (ou juntada à nova, sem trocar
/// nada). Se falhar, o pedido falha também: os saves nunca vão para uma pasta nova e vazia enquanto a antiga tem o histórico.
pub fn preparar_pasta() -> Result<(), String> {
    let mut pronta = PRONTA.lock().unwrap();
    if *pronta {
        return Ok(());
    }
    let pastas = guardado(false, || listar("pessoal:", &["dirsOnly"]))?;
    let tem = |n: &str| pastas.iter().any(|p| p.caminho == n);
    if tem(PASTA_ANTIGA) {
        let antiga = format!("pessoal:{PASTA_ANTIGA}");
        let como: &[&str] = if tem(PASTA) { &["move", &antiga, RAIZ, "--ignore-existing"] } else { &["moveto", &antiga, RAIZ] };
        registrar(&format!("Drive: a pasta {PASTA_ANTIGA} passa para {PASTA}"));
        let args: Vec<String> = como.iter().map(|a| a.to_string()).collect();
        guardado(true, || linha(&args))?;
        if tem(PASTA) {
            // Só as pastas que ficaram vazias.
            let _ = linha(&["rmdirs".into(), antiga]);
        }
        chamar("fscache/clear", &json!({}));
    }
    *pronta = true;
    Ok(())
}

// ---- os pedidos ----

/// "pessoal:Pasta/a/b" vira ("pessoal:Pasta/a", "b"); um caminho deste PC, a pasta e o arquivo.
fn separar(alvo: &str) -> (String, String) {
    // C:\Pasta\arquivo
    if let Some((pasta, nome)) = alvo.rsplit_once('\\').filter(|_| cfg!(windows) && !e_envio(alvo)) {
        return (format!("{pasta}\\"), nome.into());
    }
    match alvo.rsplit_once('/') {
        Some((pasta, nome)) => (if pasta.is_empty() { "/".into() } else { pasta.into() }, nome.into()),
        None => alvo.split_once(':').map_or((".".into(), alvo.into()), |(c, nome)| (format!("{c}:"), nome.into())),
    }
}

fn entrada(v: &Value) -> Entrada {
    let t = |c: &str| v[c].as_str().unwrap_or("").to_string();
    Entrada { caminho: t("Path"), nome: t("Name"), bytes: v["Size"].as_i64().unwrap_or(-1), quando: t("ModTime") }
}

fn listar(pasta: &str, como: &[&str]) -> Result<Vec<Entrada>, Falha> {
    Ok(lista_crua(pasta, como)?.iter().map(entrada).collect())
}

fn lista_crua(pasta: &str, como: &[&str]) -> Result<Vec<Value>, Falha> {
    let mut opcoes = json!({});
    let mut sozinho = vec!["lsjson".to_string(), pasta.into()];
    for (nome, bandeira) in [("recurse", "-R"), ("filesOnly", "--files-only"), ("dirsOnly", "--dirs-only"), ("metadata", "--metadata"), ("showHash", "--hash")] {
        if como.contains(&nome) {
            opcoes[nome] = json!(true);
            sozinho.push(bandeira.into());
        }
    }
    if como.contains(&"showHash") {
        opcoes["hashTypes"] = json!(["md5"]);
    }
    let v = pedir("operations/list", json!({ "fs": pasta, "remote": "", "opt": opcoes }), &sozinho)?;
    let lista = match v {
        Value::String(t) => serde_json::from_str(&t).unwrap_or(Value::Null),
        mut v => v["list"].take(),
    };
    Ok(match lista {
        Value::Array(l) => l,
        _ => Vec::new(),
    })
}

fn copiar_pasta(de: &str, para: &str) -> Result<(), Falha> {
    pedir("sync/copy", json!({ "srcFs": de, "dstFs": para, "createEmptySrcDirs": false }), &["copy".into(), de.into(), para.into()]).map(|_| ())
}

fn copiar_arquivo(de: &str, para: &str) -> Result<(), Falha> {
    let ((pasta, nome), (pasta2, nome2)) = (separar(de), separar(para));
    pedir("operations/copyfile", json!({ "srcFs": pasta, "srcRemote": nome, "dstFs": pasta2, "dstRemote": nome2 }), &["copyto".into(), de.into(), para.into()]).map(|_| ())
}

fn e_envio(para: &str) -> bool {
    para.starts_with("pessoal:")
}

/// O Drive da pessoa, para a sincronização dos saves.
pub struct Drive;

impl Nuvem for Drive {
    fn listar(&self, pasta: &str, com_subpastas: bool) -> Result<Vec<Entrada>, Falha> {
        guardado(false, || listar(pasta, if com_subpastas { &["recurse", "filesOnly"] } else { &["filesOnly"] }))
    }
    fn copiar_pasta(&self, de: &str, para: &str) -> Result<(), Falha> {
        guardado(e_envio(para), || copiar_pasta(de, para))
    }
    fn copiar_arquivo(&self, de: &str, para: &str) -> Result<(), Falha> {
        guardado(e_envio(para), || copiar_arquivo(de, para))
    }
}

/// Pedidos escritos como a linha de comando do Rclone.
pub fn da_linha(args: &[String]) -> Result<String, Falha> {
    let (mut soltos, mut opcoes, mut incluir) = (Vec::new(), Vec::new(), None);
    let mut i = args.iter().skip(1);
    while let Some(a) = i.next() {
        match a.as_str() {
            "--include" => incluir = i.next().cloned(),
            "--max-depth" => drop(i.next()),
            a if a.starts_with('-') => opcoes.push(a),
            _ => soltos.push(a.clone()),
        }
    }
    let nomes: Vec<&str> = [("recurse", "-R"), ("recurse", "--recursive"), ("filesOnly", "--files-only"), ("dirsOnly", "--dirs-only"), ("metadata", "--metadata"), ("metadata", "-M"), ("showHash", "--hash")]
        .iter()
        .filter(|(_, b)| opcoes.contains(b))
        .map(|(n, _)| *n)
        .collect();
    let s: Vec<&str> = soltos.iter().map(String::as_str).collect();
    match (args.first().map(String::as_str).unwrap_or(""), &s[..]) {
        (como @ ("lsjson" | "lsf"), [pasta]) => {
            let mut lista = guardado(false, || lista_crua(pasta, &nomes))?;
            if let Some(nome) = incluir {
                lista.retain(|e| e["Name"] == nome);
            }
            if como == "lsjson" {
                return Ok(Value::Array(lista).to_string());
            }
            Ok(lista.iter().map(|e| format!("{}{}\n", e["Path"].as_str().unwrap_or(""), if e["IsDir"] == true { "/" } else { "" })).collect())
        }
        ("copy", [de, para]) => guardado(e_envio(para), || copiar_pasta(de, para)).map(|_| String::new()),
        ("copyto", [de, para]) => guardado(e_envio(para), || copiar_arquivo(de, para)).map(|_| String::new()),
        ("cat", [de]) => {
            let pasta = std::env::temp_dir().join(format!("medusa-ler-{}", util::codigo_novo()));
            std::fs::create_dir_all(&pasta).map_err(|e| Falha::nova(e.to_string()))?;
            let arquivo = pasta.join("arquivo");
            let r = guardado(false, || copiar_arquivo(de, &arquivo.to_string_lossy())).and_then(|_| std::fs::read_to_string(&arquivo).map_err(|e| Falha::nova(e.to_string())));
            let _ = std::fs::remove_dir_all(&pasta);
            r
        }
        _ => guardado(false, || linha(args)),
    }
}

/// Nome estável da pasta de um jogo no Drive: o mesmo em qualquer PC e loja.
pub fn pasta_do_jogo(titulo: &str) -> String {
    let inteiro: Vec<u16> = medusa_motor::titulo::norma(titulo, false).replace(' ', "-").encode_utf16().take(60).collect();
    let slug = String::from_utf16_lossy(&inteiro);
    let codigo = sha1_smol::Sha1::from(titulo).digest().to_string();
    format!("{}-{}", if slug.is_empty() { "jogo" } else { &slug }, &codigo[..8])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn explica_os_erros() {
        assert_eq!(problema("couldn't fetch token: invalid_grant: 401 Unauthorized"), Problema::Reconectar);
        assert_eq!(problema("googleapi: Error 401: Invalid Credentials, authError"), Problema::Acesso);
        assert_eq!(problema("googleapi: Error 403: The user's Drive storage quota has been exceeded., storageQuotaExceeded"), Problema::Cheio);
        assert_eq!(problema("Error 403: User Rate Limit Exceeded, userRateLimitExceeded"), Problema::Limite);
        assert_eq!(problema("dial tcp: lookup www.googleapis.com: no such host"), Problema::Rede);
        assert_eq!(problema("algo novo"), Problema::Outro);
    }

    #[test]
    fn vence_so_o_acesso_da_conta() {
        let c = "[outra]\ntoken = {\"access_token\":\"x\",\"refresh_token\":\"r\",\"expiry\":\"2030\"}\n\n[pessoal]\ntype = drive\ntoken = {\"access_token\":\"a\",\"refresh_token\":\"b\",\"expiry\":\"2030\"}\nteam_drive = \n";
        let n = vencer_acesso(c).unwrap();
        assert_eq!(n, c.replacen("\"b\",\"expiry\":\"2030\"", "\"b\",\"expiry\":\"2001-01-01T00:00:00Z\"", 1));
        assert!(vencer_acesso("[pessoal]\ntoken = {\"access_token\":\"a\"}\n").is_none());
        assert!(vencer_acesso("[outra]\ntoken = {\"refresh_token\":\"a\"}\n").is_none());
    }

    #[test]
    fn miudezas() {
        assert_eq!((base64(b"hl:a"), base64(b"hl:ab"), base64(b"hl:abc")), ("aGw6YQ==".into(), "aGw6YWI=".into(), "aGw6YWJj".into()));
        #[cfg(windows)]
        assert_eq!(separar("C:\\Pasta ç\\a.json"), ("C:\\Pasta ç\\".into(), "a.json".into()));
        assert_eq!(separar("pessoal:Medusa Launcher/PERFIL.json"), ("pessoal:Medusa Launcher".into(), "PERFIL.json".into()));
        assert_eq!(separar("pessoal:x"), ("pessoal:".into(), "x".into()));
        assert_eq!(separar("/tmp/a"), ("/tmp".into(), "a".into()));
        assert_eq!(pasta_do_jogo("Pokémon: Edição & Cia"), format!("pokemon-edicao-cia-{}", &sha1_smol::Sha1::from("Pokémon: Edição & Cia").digest().to_string()[..8]));
    }
}
