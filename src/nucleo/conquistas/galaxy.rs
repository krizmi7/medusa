//! Recebe as conquistas dos jogos da GOG direto do jogo, no lugar do programa GOG Galaxy.
//!
//! A DLL da GOG que vem com o jogo procura o Galaxy numa porta do próprio PC (127.0.0.1:9977). Enquanto um jogo desses está
//! aberto, a Medusa atende ali: entrega a lista de conquistas e registra a que o jogo avisar. Nada é trocado na pasta do jogo,
//! não há conta e nada sai do PC. Com o GOG Galaxy aberto a porta é dele, e a Medusa não interfere.
//!
//! As mensagens foram escritas a partir das definições de domínio público (CC0) de Yepoleb/gog_protocols e conferidas com a DLL
//! original da GOG.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use super::instalacao::{self, Instalacao};
use super::{dll, esquema, registro};
use crate::motor::{motor, registrar};
use crate::nucleo::{banco, leituras, util};
use crate::sistema;

const PORTA: u16 = 9977;
const DE_NOVO: Duration = Duration::from_secs(10);
/// O jogo procura o Galaxy ao abrir: aberto por mais tempo sem procurar, não vai procurar.
const BASTA_PARA_LIGAR: Duration = Duration::from_secs(90);
/// Mandado abrir e nunca visto aberto.
const NUNCA_ABRIU: Duration = Duration::from_secs(5 * 60);
/// Jogou mais que isto depois de se ligar: é nesse progresso que a pessoa está, e trocar de novo seria pior.
const ASSENTADO: f64 = 15.0;

// ---- as mensagens --------------------------------------------------------------------------------

/// Uma mensagem de conquistas tem dezenas de bytes; muito acima disso não é a DLL da GOG.
const MAIOR: usize = 1024 * 1024;
const NAO_FEITO: u64 = 501;
const INDISPONIVEL: u64 = 503;
/// Usuário local, sem conta. É sempre o mesmo: alguns jogos usam o número no nome da pasta de saves.
const NUMERO: u64 = 46_899_977_000_000_001;
const USUARIO: u64 = 2 << 56 | NUMERO;
/// Os números das conquistas são só desta conversa.
const PRIMEIRO: u64 = 1000;

/// Cada mensagem: 2 bytes com o tamanho do cabeçalho, o cabeçalho e o conteúdo.
#[derive(Debug, PartialEq, Clone)]
struct Mensagem {
    grupo: u64,
    tipo: u64,
    /// Número do pedido, repetido na resposta.
    pedido: Option<u64>,
    corpo: Vec<u8>,
}

#[derive(Clone)]
enum Campo {
    Numero(u64),
    Texto(Vec<u8>),
}

fn ler_numero(d: &[u8], i: &mut usize) -> Option<u64> {
    let mut valor = 0u64;
    for passo in (0..70).step_by(7) {
        let b = *d.get(*i)?;
        *i += 1;
        if passo < 64 {
            valor |= ((b & 127) as u64) << passo;
        }
        if b < 128 {
            return Some(valor);
        }
    }
    None
}

fn campos(d: &[u8]) -> Option<HashMap<u64, Campo>> {
    let (mut saida, mut i) = (HashMap::new(), 0);
    while i < d.len() {
        let marca = ler_numero(d, &mut i)?;
        let valor = match marca & 7 {
            0 => Campo::Numero(ler_numero(d, &mut i)?),
            1 => {
                i += 8;
                Campo::Numero(u64::from_le_bytes(d.get(i - 8..i)?.try_into().ok()?))
            }
            5 => {
                i += 4;
                Campo::Numero(u32::from_le_bytes(d.get(i - 4..i)?.try_into().ok()?) as u64)
            }
            2 => {
                let tamanho = usize::try_from(ler_numero(d, &mut i)?).ok()?;
                let fim = i.checked_add(tamanho)?;
                let texto = d.get(i..fim)?.to_vec();
                i = fim;
                Campo::Texto(texto)
            }
            _ => return None,
        };
        saida.insert(marca >> 3, valor);
    }
    Some(saida)
}

fn numero_em(c: &HashMap<u64, Campo>, id: u64) -> u64 {
    match c.get(&id) {
        Some(Campo::Numero(n)) => *n,
        _ => 0,
    }
}

fn variavel(mut n: u64, s: &mut Vec<u8>) {
    while n > 127 {
        s.push(n as u8 & 127 | 128);
        n >>= 7;
    }
    s.push(n as u8);
}
fn numero(id: u64, n: u64, s: &mut Vec<u8>) {
    variavel(id << 3, s);
    variavel(n, s);
}
fn texto(id: u64, t: &[u8], s: &mut Vec<u8>) {
    variavel(id << 3 | 2, s);
    variavel(t.len() as u64, s);
    s.extend(t);
}
fn longo(id: u64, n: u64, s: &mut Vec<u8>) {
    variavel(id << 3 | 1, s);
    s.extend(n.to_le_bytes());
}
fn segundos(id: u64, n: u32, s: &mut Vec<u8>) {
    variavel(id << 3 | 5, s);
    s.extend(n.to_le_bytes());
}

/// Junta o que chega e devolve as mensagens completas.
#[derive(Default)]
struct Leitor(Vec<u8>);

impl Leitor {
    fn chegou(&mut self, dados: &[u8]) -> Result<Vec<Mensagem>, ()> {
        self.0.extend(dados);
        let mut saida = Vec::new();
        while self.0.len() >= 2 {
            let comeco = 2 + u16::from_be_bytes([self.0[0], self.0[1]]) as usize;
            let Some(cabeca) = self.0.get(2..comeco) else { break };
            let c = campos(cabeca).ok_or(())?;
            let tamanho = numero_em(&c, 3) as usize;
            if tamanho > MAIOR {
                return Err(());
            }
            let Some(corpo) = self.0.get(comeco..comeco + tamanho) else { break };
            saida.push(Mensagem { grupo: numero_em(&c, 1), tipo: numero_em(&c, 2), pedido: c.contains_key(&4).then(|| numero_em(&c, 4)), corpo: corpo.to_vec() });
            self.0.drain(..comeco + tamanho);
        }
        Ok(saida)
    }
}

fn resposta(a: &Mensagem, corpo: Result<Vec<u8>, u64>) -> Vec<u8> {
    let vazio = Vec::new();
    let conteudo = corpo.as_ref().unwrap_or(&vazio);
    let mut cabeca = Vec::new();
    numero(1, a.grupo, &mut cabeca);
    // A resposta é sempre o número seguinte ao do pedido.
    numero(2, a.tipo + 1, &mut cabeca);
    numero(3, conteudo.len() as u64, &mut cabeca);
    if let Some(p) = a.pedido {
        numero(100, p, &mut cabeca);
    }
    if let Err(codigo) = corpo {
        numero(101, codigo, &mut cabeca);
    }
    let mut s = (cabeca.len() as u16).to_be_bytes().to_vec();
    s.extend(cabeca);
    s.extend(conteudo);
    s
}

#[derive(Clone, Debug)]
struct Conquista {
    nome: String,
    titulo: String,
    texto: String,
    /// Em segundos. Nada: bloqueada.
    ganha: Option<u32>,
}

/// O jogo do outro lado da conversa.
trait Jogo {
    /// Que jogo é, pelo número que ele tem na GOG. false: não é nenhum dos abertos.
    fn entrar(&mut self, cliente: &str) -> bool;
    fn conquistas(&mut self) -> Vec<Conquista>;
    /// O jogo avisou: esta foi liberada agora. Tempo em ms, ou 0.
    fn liberar(&mut self, nome: &str, quando: i64);
}

struct Conversa<J: Jogo> {
    jogo: J,
    dentro: bool,
    nomes: Vec<String>,
}

impl<J: Jogo> Conversa<J> {
    fn nova(jogo: J) -> Self {
        Conversa { jogo, dentro: false, nomes: Vec::new() }
    }

    fn responder(&mut self, m: &Mensagem) -> Vec<u8> {
        let corpo = match (m.grupo, m.tipo) {
            // Avisos: assinar e estar vivo.
            (2, 1) => Ok(Vec::new()),
            (2, 3) => Ok(m.corpo.clone()),
            (1, 3) => self.entrar(m),
            // Contadores do jogo: a Medusa não sabe os nomes deles, então a lista vai vazia. Tirar conquistas: o jogo pode pedir,
            // mas a Medusa guarda o que já foi ganho.
            (1, 15 | 17 | 19 | 27 | 29 | 49) => Ok(Vec::new()),
            (1, 23) => Ok(self.lista()),
            (1, 25) => self.liberar(m),
            (1, 43) => {
                let mut s = Vec::new();
                numero(1, 0, &mut s);
                Ok(s)
            }
            _ => Err(NAO_FEITO),
        };
        resposta(m, corpo)
    }

    fn entrar(&mut self, m: &Mensagem) -> Result<Vec<u8>, u64> {
        let cliente = match campos(&m.corpo).and_then(|mut c| c.remove(&1)) {
            Some(Campo::Texto(t)) => String::from_utf8_lossy(&t).into_owned(),
            Some(Campo::Numero(n)) => n.to_string(),
            None => String::new(),
        };
        self.dentro = self.dentro || self.jogo.entrar(&cliente);
        if !self.dentro {
            return Err(INDISPONIVEL);
        }
        // Sem o código de uma conta (campo 1), a DLL segue no modo sem internet e nem procura a GOG.
        let mut s = Vec::new();
        numero(2, 0, &mut s);
        longo(3, USUARIO, &mut s);
        texto(4, b"Medusa", &mut s);
        numero(5, 0, &mut s);
        Ok(s)
    }

    fn lista(&mut self) -> Vec<u8> {
        let lista = if self.dentro { self.jogo.conquistas() } else { Vec::new() };
        let mut s = Vec::new();
        for (i, c) in lista.iter().enumerate() {
            let mut item = Vec::new();
            longo(1, PRIMEIRO + i as u64, &mut item);
            for (id, t) in [(2, c.nome.as_str()), (3, &c.titulo), (4, &c.texto), (5, ""), (6, "")] {
                texto(id, t.as_bytes(), &mut item);
            }
            numero(7, 1, &mut item);
            if let Some(q) = c.ganha {
                segundos(8, q.max(1), &mut item);
            }
            texto(1, &item, &mut s);
        }
        texto(2, b"en-US", &mut s);
        texto(3, b"all_visible", &mut s);
        self.nomes = lista.into_iter().map(|c| c.nome).collect();
        s
    }

    fn liberar(&mut self, m: &Mensagem) -> Result<Vec<u8>, u64> {
        let c = campos(&m.corpo).unwrap_or_default();
        let nome = numero_em(&c, 1).checked_sub(PRIMEIRO).and_then(|n| self.nomes.get(n as usize)).filter(|_| self.dentro).ok_or(NAO_FEITO)?.clone();
        self.jogo.liberar(&nome, numero_em(&c, 2) as i64 * 1000);
        Ok(Vec::new())
    }
}

// ---- o que já se viu de cada jogo ----------------------------------------------------------------

fn arquivo() -> PathBuf {
    motor().pastas.dados.join("libre").join("conquistas-gog.json")
}

static GUARDADO: Mutex<Option<Value>> = Mutex::new(None);

/// { marca do programa, "linked" ou "silent", quando se ligou, minutos jogados desde então, "kept" ou "moved" }
fn visto(chave: &str) -> Value {
    let mut g = GUARDADO.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(|| std::fs::read(arquivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or(json!({})))[chave].clone()
}

fn anotar(chave: &str, muda: Value) {
    let antes = visto(chave);
    let mut agora = if antes.is_object() { antes.clone() } else { json!({}) };
    for (n, v) in muda.as_object().into_iter().flatten() {
        if v.is_null() {
            agora.as_object_mut().map(|o| o.shift_remove(n));
        } else {
            agora[n] = v.clone();
        }
    }
    if agora == antes {
        return;
    }
    let mut g = GUARDADO.lock().unwrap_or_else(|e| e.into_inner());
    let Some(tudo) = g.as_mut() else { return };
    tudo[chave] = agora;
    if let Err(e) = util::gravar_arquivo(&arquivo(), &serde_json::to_vec_pretty(tudo).unwrap_or_default()) {
        registrar(&format!("GOG: não gravou {}: {e}", arquivo().display()));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Estado {
    /// O jogo já procurou a Medusa.
    Ligado,
    /// Ficou aberto e não procurou.
    Calado,
    /// Ainda não se viu.
    Esperando,
    /// O GOG Galaxy está com a porta.
    Ocupado,
    /// A Medusa parou de atender, porque o jogo trocava de pasta de saves.
    Protegido,
}

/// Nada: o jogo não entrega à GOG.
pub fn estado(chave: &str, i: &Instalacao) -> Option<Estado> {
    if !super::pela_gog(i) {
        return None;
    }
    let v = visto(chave);
    if v["saves"] == "moved" {
        return Some(Estado::Protegido);
    }
    let atendendo = ESPERANDO.lock().unwrap().as_ref().and_then(|l| l.get(chave).map(|e| e.ligado));
    if atendendo.is_some() && OCUPADA.load(Ordering::SeqCst) {
        return Some(Estado::Ocupado);
    }
    if v["result"] == "linked" || atendendo == Some(true) {
        return Some(Estado::Ligado);
    }
    // Da GOG, mas sem a DLL à vista: só conta depois de o jogo procurar a Medusa.
    if !i.tem_galaxy {
        return None;
    }
    let mesmo = i.programa.as_deref().and_then(dll::marca).is_some_and(|m| v["stamp"] == m.as_str());
    Some(if mesmo && v["result"] == "silent" { Estado::Calado } else { Estado::Esperando })
}

/// Percebe quando o jogo deixou de abrir o progresso que já existia. Alguns usam o número do usuário no nome da pasta de saves:
/// quem já jogava sem usuário nenhum veria o progresso sumir (ele continua no PC, em outra pasta). O sinal é exato: algo novo com
/// esse número no nome, ao lado de saves mais antigos. `desde`: quando a Medusa começou a atender este jogo (ms).
fn saves_mudaram(arquivos: &[PathBuf], desde: i64) -> bool {
    let nossos = [NUMERO, USUARIO].map(|n| [n.to_string(), format!("{n:x}")]).concat();
    let e_nosso = |t: &str| nossos.iter().any(|n| t.to_lowercase().contains(n));
    let ms = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
    let antigo = |a: &PathBuf| !e_nosso(&a.to_string_lossy()) && std::fs::metadata(a).is_ok_and(|m| ms(m.modified()) < desde);
    if !arquivos.iter().any(antigo) {
        return false;
    }
    // Ao lado dos saves, e uma pasta acima: é onde nasceria a pasta do novo usuário.
    let mut pastas: Vec<&Path> = arquivos.iter().flat_map(|a| a.ancestors().skip(1).take(2)).collect();
    pastas.sort();
    pastas.dedup();
    // Os relógios do disco e da Medusa podem diferir um pouco.
    let novo = |e: std::fs::DirEntry| e_nosso(&e.file_name().to_string_lossy()) && e.metadata().is_ok_and(|m| ms(m.created().or_else(|_| m.modified())) >= desde - 5000);
    pastas.iter().flat_map(std::fs::read_dir).flatten().flatten().any(novo)
}

// ---- o atendimento -------------------------------------------------------------------------------

struct Espera {
    /// O número do jogo na GOG, quando ele se declara.
    cliente: Option<String>,
    /// Quando foi visto aberto pela primeira vez, com a Medusa atendendo.
    desde: Option<Instant>,
    ligado: bool,
    ligacoes: Vec<TcpStream>,
}

static ESPERANDO: Mutex<Option<HashMap<String, Espera>>> = Mutex::new(None);
static OCUPADA: AtomicBool = AtomicBool::new(false);
/// O atendimento em andamento, para encerrar.
static ATENDENDO: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static TENTAR: Mutex<Option<Instant>> = Mutex::new(None);

/// Só um jogo pode ser o dono do número: o que o declara ou, sem declaração, o único que está aberto.
fn dono(lista: &[(String, Option<String>)], cliente: &str) -> Option<String> {
    if let Some((chave, _)) = lista.iter().find(|(_, c)| c.as_deref() == Some(cliente)) {
        return Some(chave.clone());
    }
    let mut sem = lista.iter().filter(|(_, c)| c.is_none());
    match (sem.next(), sem.next()) {
        (Some((chave, _)), None) => Some(chave.clone()),
        _ => None,
    }
}

/// O jogo de verdade, na biblioteca.
struct Daqui {
    ligacao: TcpStream,
    chave: Option<String>,
}

impl Jogo for Daqui {
    fn entrar(&mut self, cliente: &str) -> bool {
        let mut lista = ESPERANDO.lock().unwrap();
        let lista = lista.get_or_insert_default();
        let abertos: Vec<_> = lista.iter().map(|(c, e)| (c.clone(), e.cliente.clone())).collect();
        let Some(chave) = dono(&abertos, cliente) else {
            registrar(&format!("GOG: jogo não reconhecido ({cliente})"));
            return false;
        };
        if let Some(e) = lista.get_mut(&chave) {
            e.ligado = true;
            e.ligacoes.extend(self.ligacao.try_clone());
        }
        let jogo = banco::pegar(banco::JOGOS, &chave);
        let marca = instalacao::ver(&jogo).programa.as_deref().and_then(dll::marca);
        let desde = visto(&chave)["linkedAt"].as_i64().unwrap_or_else(util::agora_ms);
        anotar(&chave, json!({ "result": "linked", "linkedAt": desde, "stamp": marca }));
        registrar(&format!("GOG: {} se ligou à Medusa", jogo["title"].as_str().unwrap_or(&chave)));
        self.chave = Some(chave);
        true
    }

    fn conquistas(&mut self) -> Vec<Conquista> {
        let Some(chave) = &self.chave else { return Vec::new() };
        let feitas: HashMap<String, i64> = banco::pegar(leituras::CONQUISTAS, chave)["unlockedAchievements"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| (c["name"].as_str().unwrap_or("").to_uppercase(), c["unlockTime"].as_f64().unwrap_or(0.0) as i64))
            .collect();
        esquema::pegar(chave, false)
            .iter()
            .map(|c| {
                let t = |campo: &str| c[campo].as_str().unwrap_or("").to_string();
                let nome = t("name");
                Conquista { titulo: Some(t("displayName")).filter(|x| !x.is_empty()).unwrap_or_else(|| nome.clone()), texto: t("description"), ganha: feitas.get(&nome.to_uppercase()).map(|q| (q / 1000) as u32), nome }
            })
            .collect()
    }

    fn liberar(&mut self, nome: &str, quando: i64) {
        let Some(chave) = self.chave.clone() else { return };
        registrar(&format!("GOG: {chave} avisou {nome}"));
        let nova = json!({ "name": nome, "unlockTime": if quando > 0 { quando } else { util::agora_ms() }, "origin": "medusa-local" });
        for _ in 0..3 {
            match registro::juntar(&chave, std::slice::from_ref(&nova), true) {
                Ok(_) => return registro::mudou_na_tela(&chave),
                Err(e) => registrar(&format!("GOG: {nome} não registrada: {e}")),
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

fn conversar(mut ligacao: TcpStream) {
    let Ok(copia) = ligacao.try_clone() else { return };
    let mut conversa = Conversa::nova(Daqui { ligacao: copia, chave: None });
    let (mut leitor, mut b) = (Leitor::default(), [0u8; 4096]);
    while let Ok(n @ 1..) = ligacao.read(&mut b) {
        let Ok(chegaram) = leitor.chegou(&b[..n]) else {
            registrar("GOG: mensagem não entendida");
            break;
        };
        for m in chegaram {
            if ligacao.write_all(&conversa.responder(&m)).is_err() {
                return;
            }
        }
    }
    let _ = ligacao.shutdown(Shutdown::Both);
}

fn atender() {
    let mut atendendo = ATENDENDO.lock().unwrap();
    if atendendo.is_some() || TENTAR.lock().unwrap().is_some_and(|q| q.elapsed() < DE_NOVO) {
        return;
    }
    *TENTAR.lock().unwrap() = Some(Instant::now());
    // Só este PC alcança: nenhum outro da rede consegue se ligar aqui.
    let porta = match TcpListener::bind(("127.0.0.1", PORTA)) {
        Ok(p) => p,
        Err(e) => {
            OCUPADA.store(e.kind() == ErrorKind::AddrInUse || e.kind() == ErrorKind::PermissionDenied, Ordering::SeqCst);
            return registrar(&format!("GOG: a porta não está livre: {e}"));
        }
    };
    OCUPADA.store(false, Ordering::SeqCst);
    let chega = Arc::new(AtomicBool::new(false));
    *atendendo = Some(chega.clone());
    let _ = std::thread::Builder::new().name("gog".into()).spawn(move || {
        for ligacao in porta.incoming() {
            if chega.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(l) = ligacao {
                std::thread::spawn(move || conversar(l));
            }
        }
    });
}

fn esquecer(chave: &str) -> Option<Espera> {
    let (e, vazia) = {
        let mut lista = ESPERANDO.lock().unwrap();
        let lista = lista.get_or_insert_default();
        (lista.remove(chave), lista.is_empty())
    };
    for l in e.iter().flat_map(|e| &e.ligacoes) {
        let _ = l.shutdown(Shutdown::Both);
    }
    if vazia {
        if let Some(chega) = ATENDENDO.lock().unwrap().take() {
            chega.store(true, Ordering::SeqCst);
            // Acorda quem espera a próxima ligação.
            let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], PORTA).into(), Duration::from_millis(300));
        }
        OCUPADA.store(false, Ordering::SeqCst);
        *TENTAR.lock().unwrap() = None;
    }
    e
}

/// O jogo vai abrir, ou foi visto aberto: a Medusa passa a atender. Nunca impede o jogo de abrir.
pub fn esperar(chave: &str, jogo: &Value, aberto: bool) {
    let ja = ESPERANDO.lock().unwrap().get_or_insert_default().contains_key(chave);
    if !ja {
        let i = instalacao::ver(jogo);
        if !super::pela_gog(&i) || visto(chave)["saves"] == "moved" {
            return;
        }
        ESPERANDO.lock().unwrap().get_or_insert_default().insert(chave.into(), Espera { cliente: i.cliente_da_gog.clone(), desde: None, ligado: false, ligacoes: Vec::new() });
        let chave = chave.to_string();
        std::thread::spawn(move || {
            // Já deixa a lista pronta: baixada na hora, ela poderia chegar tarde para o jogo.
            esquema::pegar(&chave, false);
            while !aberto {
                std::thread::sleep(NUNCA_ABRIU);
                let parado = ESPERANDO.lock().unwrap().as_ref().and_then(|l| l.get(&chave).map(|e| (e.desde.is_some(), e.ligado)));
                match parado {
                    Some((false, false)) => return drop(esquecer(&chave)),
                    Some((false, true)) => {}
                    _ => return,
                }
            }
        });
    }
    atender();
    if aberto && !OCUPADA.load(Ordering::SeqCst) {
        if let Some(e) = ESPERANDO.lock().unwrap().get_or_insert_default().get_mut(chave) {
            e.desde.get_or_insert_with(Instant::now);
        }
    }
}

/// O jogo fechou. Se ele passou a abrir outra pasta de saves por causa da Medusa, ela para de atendê-lo.
pub fn fechou(chave: &str, jogo: &Value) {
    let ocupada = OCUPADA.load(Ordering::SeqCst);
    let Some(e) = esquecer(chave) else { return };
    let durou = e.desde.map_or(Duration::ZERO, |d| d.elapsed());
    if !e.ligado {
        if durou > BASTA_PARA_LIGAR && !ocupada {
            let marca = instalacao::ver(jogo).programa.as_deref().and_then(dll::marca);
            anotar(chave, json!({ "result": "silent", "stamp": marca }));
        }
        return;
    }
    let v = visto(chave);
    let Some(desde) = v["linkedAt"].as_i64().filter(|_| v["saves"].is_null()) else { return };
    let total = v["minutes"].as_f64().unwrap_or(0.0) + durou.as_secs_f64() / 60.0;
    if total >= ASSENTADO {
        return anotar(chave, json!({ "saves": "kept", "minutes": null }));
    }
    let (chave, jogo) = (chave.to_string(), jogo.clone());
    std::thread::spawn(move || {
        let saves: Vec<PathBuf> = crate::nucleo::saves::onde_estao(&jogo).0;
        if !saves_mudaram(&saves, desde) {
            return anotar(&chave, json!({ "minutes": total }));
        }
        anotar(&chave, json!({ "saves": "moved" }));
        let titulo = jogo["title"].as_str().unwrap_or("").to_string();
        registrar(&format!("GOG: {titulo} trocou de pasta de saves"));
        sistema::notificar(motor().clone(), &json!({ "title": format!("Seu progresso em {titulo} está seguro"), "body": "Com as conquistas ligadas, ele abria outra pasta de saves. A Medusa as desligou neste jogo: abra de novo e continue de onde parou." }));
        registro::mudou_na_tela(&chave);
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Default)]
    struct Falso(Vec<(String, i64)>);

    impl Jogo for Falso {
        fn entrar(&mut self, cliente: &str) -> bool {
            cliente == "123"
        }
        fn conquistas(&mut self) -> Vec<Conquista> {
            let c = |n: &str, ganha| Conquista { nome: n.into(), titulo: format!("Título {n}"), texto: "ç".into(), ganha };
            vec![c("A", Some(5)), c("B", None)]
        }
        fn liberar(&mut self, nome: &str, quando: i64) {
            self.0.push((nome.into(), quando));
        }
    }

    fn pedir(tipo: u64, pedido: u64, corpo: Vec<u8>) -> Vec<u8> {
        let mut c = Vec::new();
        numero(1, 1, &mut c);
        numero(2, tipo, &mut c);
        numero(3, corpo.len() as u64, &mut c);
        numero(4, pedido, &mut c);
        [&(c.len() as u16).to_be_bytes()[..], &c, &corpo].concat()
    }

    fn ler(b: &[u8]) -> (HashMap<u64, Campo>, Vec<u8>) {
        let fim = 2 + u16::from_be_bytes([b[0], b[1]]) as usize;
        (campos(&b[2..fim]).unwrap(), b[fim..].to_vec())
    }

    #[test]
    fn o_jogo_entra_recebe_a_lista_e_avisa() {
        let mut c = Conversa::nova(Falso::default());
        let mut leitor = Leitor::default();
        let mut entrada = Vec::new();
        texto(1, b"123", &mut entrada);
        let bytes = pedir(3, 7, entrada);
        // Chegando em pedaços.
        assert!(leitor.chegou(&bytes[..5]).unwrap().is_empty());
        let m = leitor.chegou(&bytes[5..]).unwrap();
        // Antes de entrar, nada é entregue nem aceito.
        assert_eq!(numero_em(&ler(&c.responder(&Mensagem { tipo: 25, ..m[0].clone() })).0, 101), NAO_FEITO);
        let (cabeca, corpo) = ler(&c.responder(&m[0]));
        assert_eq!((numero_em(&cabeca, 2), numero_em(&cabeca, 100), numero_em(&cabeca, 101)), (4, 7, 0));
        assert_eq!(numero_em(&campos(&corpo).unwrap(), 3), USUARIO);

        let lista = leitor.chegou(&pedir(23, 8, Vec::new())).unwrap();
        let (_, corpo) = ler(&c.responder(&lista[0]));
        assert!(corpo.windows(9).any(|j| j == "Título B".as_bytes()));
        let mut avisa = Vec::new();
        longo(1, PRIMEIRO + 1, &mut avisa);
        segundos(2, 100, &mut avisa);
        let aviso = leitor.chegou(&pedir(25, 9, avisa)).unwrap();
        assert_eq!(numero_em(&ler(&c.responder(&aviso[0])).0, 101), 0);
        assert_eq!(c.jogo.0, [("B".to_string(), 100_000)]);
    }

    #[test]
    fn mensagem_estranha_nao_trava() {
        let mut c = Conversa::nova(Falso::default());
        assert!(Leitor::default().chegou(&[0, 2, 0x18, 0xff]).is_err() || Leitor::default().chegou(&[0, 2, 0x18, 0xff]).unwrap().is_empty());
        let mut grande = Vec::new();
        numero(3, 9_000_000, &mut grande);
        assert!(Leitor::default().chegou(&[&(grande.len() as u16).to_be_bytes()[..], &grande].concat()).is_err());
        let m = Mensagem { grupo: 1, tipo: 999, pedido: None, corpo: vec![] };
        assert_eq!(numero_em(&ler(&c.responder(&m)).0, 101), NAO_FEITO);
        let mut outro = Vec::new();
        texto(1, b"999", &mut outro);
        assert_eq!(numero_em(&ler(&c.responder(&Mensagem { grupo: 1, tipo: 3, pedido: None, corpo: outro })).0, 101), INDISPONIVEL);
    }

    #[test]
    fn o_numero_diz_de_que_jogo_e() {
        let l = |v: &[(&str, Option<&str>)]| v.iter().map(|(a, b)| (a.to_string(), b.map(String::from))).collect::<Vec<_>>();
        assert_eq!(dono(&l(&[("a", Some("1")), ("b", None)]), "1").as_deref(), Some("a"));
        assert_eq!(dono(&l(&[("a", Some("1")), ("b", None)]), "2").as_deref(), Some("b"));
        // Na dúvida entre dois, nenhum.
        assert_eq!(dono(&l(&[("a", None), ("b", None)]), "2"), None);
        assert_eq!(dono(&l(&[("a", Some("1"))]), "2"), None);
    }

    #[test]
    fn percebe_a_pasta_de_saves_trocada() {
        let p = std::env::temp_dir().join(format!("medusa-gog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("Saves/0")).unwrap();
        let antigo = p.join("Saves/0/a.sav");
        std::fs::write(&antigo, "x").unwrap();
        std::thread::sleep(Duration::from_millis(30));
        let desde = util::agora_ms();
        assert!(!saves_mudaram(&[antigo.clone()], desde));
        let novo = p.join(format!("Saves/{NUMERO}"));
        std::fs::create_dir_all(&novo).unwrap();
        assert!(saves_mudaram(&[antigo], desde));
        // Sem nada de antes, não há o que proteger.
        std::fs::write(novo.join("a.sav"), "x").unwrap();
        assert!(!saves_mudaram(&[novo.join("a.sav")], desde));
        std::fs::remove_dir_all(p).unwrap();
    }
}
