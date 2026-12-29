//! O motor: o que a interface pede (`pedir`, `api`) e o que ele conta para ela (`Aviso`). Quem atende cada pedido está em nucleo/.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::{json, Value};

use crate::nucleo::{banco, saves};
use crate::pastas::Pastas;
use crate::sistema;

/// A resposta de um pedido, que chega depois. A tela olha a cada quadro.
#[derive(Clone, Default)]
pub struct Resposta(Arc<OnceLock<Result<Value, String>>>);

impl Resposta {
    pub fn chegou(&self) -> Option<&Result<Value, String>> {
        self.0.get()
    }
    pub fn valor(&self) -> Option<&Value> {
        self.0.get().and_then(|r| r.as_ref().ok())
    }
}

/// O que o motor conta para a interface.
pub enum Aviso {
    /// Mensagem para uma janela: (página da janela, canal, argumentos).
    Canal { pagina: String, canal: String, args: Value },
    /// A janela principal deve aparecer (e, se vier, ir para esta página).
    Mostrar { rota: Option<String> },
    Esconder,
    /// Uma janela auxiliar abriu ou fechou: (nome, página com parâmetros).
    Auxiliar { janela: String, pagina: Option<String> },
    /// Caixa de pergunta. A resposta volta pelo canal.
    Pergunta(Pergunta),
}

pub struct Pergunta {
    pub texto: String,
    pub detalhe: String,
    pub botoes: Vec<String>,
    pub principal: usize,
    pub cancelar: i64,
    pub caixa: Option<String>,
    pub marcada: bool,
    pub resposta: Sender<(i64, bool)>,
}

pub struct Motor {
    pub pastas: Pastas,
    pub saindo: AtomicBool,
    /// Existe uma janela desenhando agora, mesmo que já esteja fechando.
    pub janela_viva: AtomicBool,
    /// O motor atende pedidos.
    pub ligado: AtomicBool,
    tela: Mutex<Option<egui::Context>>,
    avisos: Sender<Aviso>,
    /// A janela principal existe (fechada na bandeja, não).
    pub com_janela: AtomicBool,
}

static MOTOR: OnceLock<Arc<Motor>> = OnceLock::new();

pub fn motor() -> &'static Arc<Motor> {
    MOTOR.get().expect("motor não iniciado")
}

/// O motor, se já estiver no ar.
#[cfg(windows)]
pub fn se_pronto() -> Option<&'static Arc<Motor>> {
    MOTOR.get()
}

pub fn registrar(texto: &str) {
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let linha = format!("[{agora}] {texto}\n");
    if let Some(motor) = MOTOR.get() {
        let _ = std::fs::create_dir_all(motor.pastas.registros());
        if let Ok(mut arquivo) = OpenOptions::new().create(true).append(true).open(motor.pastas.registros().join("medusa.txt")) {
            let _ = arquivo.write_all(linha.as_bytes());
        }
    }
    let _ = std::io::stderr().write_all(linha.as_bytes());
}

impl Motor {
    pub fn ligar_tela(&self, tela: Option<egui::Context>) {
        *self.tela.lock().unwrap() = tela;
    }

    pub fn acordar(&self) {
        if let Some(tela) = self.tela.lock().unwrap().as_ref() {
            tela.request_repaint();
        }
    }

    pub fn avisar(&self, aviso: Aviso) {
        let _ = self.avisos.send(aviso);
        self.acordar();
    }

    /// Pede algo ao motor. `args` é a lista de argumentos do canal.
    pub fn pedir(&self, canal: &str, args: Value) -> Resposta {
        let resposta = Resposta::default();
        let Some(parte) = crate::nucleo::parte(canal, &args) else {
            registrar(&format!("pedido desconhecido: {canal} {}", args[0]["url"].as_str().unwrap_or("")));
            let _ = resposta.0.set(Err("pedido desconhecido".into()));
            return resposta;
        };
        let (quem_pediu, canal) = (resposta.clone(), canal.to_string());
        std::thread::spawn(move || {
            // Um erro de programa num pedido não leva a Medusa junto.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parte(motor(), &args))).unwrap_or_else(|_| Err("Algo deu errado. Tente de novo.".into()));
            if let Err(e) = &r {
                registrar(&format!("pedido {canal} falhou: {e}"));
            }
            let _ = quem_pediu.0.set(r);
            motor().acordar();
        });
        resposta
    }

    /// Pede e espera a resposta. Só fora da thread da interface.
    pub fn esperar(&self, canal: &str, args: Value) -> Result<Value, String> {
        self.esperar_no_maximo(canal, args, Duration::from_secs(30 * 60))
    }

    pub fn esperar_no_maximo(&self, canal: &str, args: Value, limite: Duration) -> Result<Value, String> {
        let (resposta, inicio) = (self.pedir(canal, args), Instant::now());
        while inicio.elapsed() < limite {
            if let Some(r) = resposta.chegou() {
                return r.clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(format!("{canal}: demorou demais"))
    }

    pub fn mostrar_erro(self: &Arc<Self>, titulo: &str, texto: &str) {
        perguntar(self, &json!({ "message": titulo, "detail": texto, "buttons": ["OK"] }));
    }

    /// Rotas internas do motor (/catalogue, /games…).
    pub fn api(&self, metodo: &str, rota: &str, dados: Value) -> Resposta {
        let campo = if metodo == "get" { "params" } else { "data" };
        self.pedir("hydraApiCall", json!([{ "method": metodo, "url": rota, campo: dados, "options": { "needsAuth": false } }]))
    }

    /// O X da janela: fecha a Medusa, ou só a janela para quem prefere que ela continue perto do relógio.
    pub fn pedir_para_fechar(&self) {
        let fecha = banco::pegar("", "userPreferences")["preferQuitInsteadOfHiding"] != false;
        if fecha || !self.com_janela.load(Ordering::SeqCst) {
            return self.sair();
        }
        self.esconder();
    }

    /// Fecha só a janela: a Medusa continua perto do relógio.
    pub fn esconder(&self) {
        self.com_janela.store(false, Ordering::SeqCst);
        self.avisar(Aviso::Esconder);
    }

    /// Fecha a Medusa.
    pub fn sair(&self) {
        encerrar(false);
    }

    /// Mostra a janela, abrindo outra se ela estava fechada.
    pub fn mostrar(&self) {
        self.avisar(Aviso::Mostrar { rota: None });
    }
}

/// Reabrir logo depois de fechar: o programa de downloads da vez anterior ainda está saindo. Espera um pouco e, se ele sobrou,
/// encerra.
fn esperar_downloads_antigos() {
    let sobras = || -> Vec<u32> {
        let nosso = |p: &crate::nucleo::processos::Processo| matches!(p.nome.as_str(), "medusa-download" | "medusa-downloads.exe");
        crate::nucleo::processos::abertos().iter().filter(|p| p.principal && nosso(p)).map(|p| p.pid).collect()
    };
    for vez in 0..60 {
        let sobras = sobras();
        if sobras.is_empty() {
            return;
        }
        if vez == 40 {
            registrar("o programa de downloads da vez anterior não saiu: encerrando");
            for pid in sobras {
                crate::so::matar(pid);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Antes de o motor em Rust gravar pela primeira vez, guarda os dados como estavam. Só o registro do banco: capas e saves
/// não mudam.
fn guardar_como_estava(banco: &std::path::Path) {
    let copia = banco.with_file_name("hydra-db-antes-do-rust");
    if copia.exists() || !banco.is_dir() {
        return;
    }
    let parcial = banco.with_file_name("hydra-db-antes-do-rust.parcial");
    let copiar = || -> std::io::Result<()> {
        // Sobra de uma cópia que não terminou.
        let _ = std::fs::remove_dir_all(&parcial);
        std::fs::create_dir_all(&parcial)?;
        for item in std::fs::read_dir(banco)?.flatten().filter(|i| i.path().is_file() && i.file_name() != "LOCK") {
            std::fs::copy(item.path(), parcial.join(item.file_name()))?;
        }
        crate::so::renomear(&parcial, &copia)
    };
    match copiar() {
        Ok(()) => registrar("cópia dos dados guardada em hydra-db-antes-do-rust"),
        Err(e) => registrar(&format!("cópia dos dados não feita: {e}")),
    }
}

/// O banco só pode estar aberto num programa por vez. Reabrindo logo depois de fechar, o anterior pode levar um instante.
fn abrir_banco(pasta: &std::path::Path) -> Result<(), String> {
    let inicio = Instant::now();
    loop {
        match banco::abrir(pasta) {
            Err(e) if e.contains("lock") => {
                if inicio.elapsed() > Duration::from_secs(5) {
                    return Err("os dados estão em uso por outra Medusa. Feche a outra e abra esta de novo.".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            r => return r.map_err(|e| format!("banco de dados: {e}")),
        }
    }
}

/// Inicia o motor. Os avisos dele saem pelo canal devolvido.
pub fn iniciar(pastas: Pastas) -> Result<Receiver<Aviso>, String> {
    let (avisos, saida) = mpsc::channel();
    let motor = Arc::new(Motor {
        pastas,
        saindo: AtomicBool::new(false),
        janela_viva: AtomicBool::new(false),
        ligado: AtomicBool::new(false),
        tela: Mutex::new(None),
        avisos,
        com_janela: AtomicBool::new(false),
    });
    let _ = MOTOR.set(motor.clone());
    let padrao = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |erro| {
        registrar(&format!("ERRO DE PROGRAMA: {erro}"));
        padrao(erro);
    }));
    registrar(&format!("Medusa {}, dados em {}", env!("CARGO_PKG_VERSION"), motor.pastas.dados.display()));

    // No passeio ao lado de outra Medusa, o programa de downloads é o dela.
    if !crate::teste::separado() && !crate::teste::copia() {
        esperar_downloads_antigos();
    }
    let banco = motor.pastas.dados.join("hydra-db");
    crate::nucleo::copias::trocar_banco(&motor.pastas.dados);
    // O Windows não deixa copiar um arquivo aberto para gravação. Esta já é a única Medusa: ninguém mais grava no banco.
    if cfg!(windows) {
        guardar_como_estava(&banco);
    }
    abrir_banco(&banco)?;
    // No Linux, já com o banco aberto: nenhum outro programa grava nele durante a cópia.
    if !cfg!(windows) {
        guardar_como_estava(&banco);
    }
    crate::ingles::escolher();
    motor.ligado.store(true, Ordering::SeqCst);
    crate::bandeja::criar();
    crate::nucleo::partidas::vigiar(motor.clone());
    crate::nucleo::rede::vigiar(motor.clone());
    // Numa cópia de teste, os downloads são da Medusa de verdade.
    if !crate::teste::copia() {
        crate::nucleo::downloads::vigiar(motor.clone());
    }
    saves::vigiar();
    crate::nucleo::conta::vigiar();
    crate::nucleo::conquistas::vigia::vigiar(motor.clone());
    crate::nucleo::vitrine::iniciar();
    let args: Vec<String> = std::env::args().collect();
    if let Some(chave) = crate::nucleo::abrir::link_de_jogo(&args) {
        let motor = motor.clone();
        std::thread::spawn(move || crate::nucleo::abrir::pelo_atalho(&motor, &chave));
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(5));
        if !crate::teste::separado() {
            crate::nucleo::atalhos::integrar();
        }
        crate::nucleo::identificar::todos();
    });
    if cfg!(debug_assertions) {
        std::thread::spawn(crate::teste::roteiro);
    }
    Ok(saida)
}

/// Fecha tudo. O banco é fechado por último.
pub fn encerrar(reabrir: bool) {
    let motor = motor().clone();
    if motor.saindo.swap(true, Ordering::SeqCst) {
        return;
    }
    sistema::manter_acordado("jogo", false);
    sistema::manter_acordado("download", false);
    registrar(if reabrir { "encerrando e reabrindo" } else { "encerrando" });
    crate::nucleo::saves::ligar::desistir();
    std::thread::spawn(move || {
        crate::nucleo::saves::fechar();
        crate::nucleo::downloads::fechar();
        crate::nucleo::vitrine::fechar();
        banco::fechar();
        crate::teste::arrumar();
        if reabrir {
            sistema::reabrir(&motor.pastas.programa);
        }
        // A janela sai antes do programa. O driver de vídeo se desmonta no fim do programa, e quebrava se a tela ainda
        // estivesse desenhando. Se ela não responder, o programa termina assim mesmo.
        motor.avisar(Aviso::Esconder);
        let desde = std::time::Instant::now();
        while motor.janela_viva.load(Ordering::SeqCst) && desde.elapsed() < Duration::from_millis(1500) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Tudo já foi gravado. Termina sem desmontar bibliotecas que outras partes ainda podem estar usando.
        crate::bandeja::tirar();
        crate::so::terminar()
    });
}

pub fn perguntar(motor: &Arc<Motor>, args: &Value) -> Value {
    let texto = |chave: &str| args[chave].as_str().unwrap_or("").to_string();
    let botoes: Vec<String> = args["buttons"].as_array().map(|l| l.iter().filter_map(|b| b.as_str().map(String::from)).collect()).unwrap_or_default();
    let botoes = if botoes.is_empty() { vec!["OK".to_string()] } else { botoes };
    let principal = args["defaultId"].as_u64().unwrap_or(0) as usize;
    let cancelar = args["cancelId"].as_i64().unwrap_or(botoes.len() as i64 - 1);
    let (resposta, espera) = mpsc::channel();
    motor.avisar(Aviso::Pergunta(Pergunta {
        texto: texto("message"),
        detalhe: texto("detail"),
        botoes,
        principal,
        cancelar,
        caixa: args["checkboxLabel"].as_str().filter(|t| !t.is_empty()).map(String::from),
        marcada: args["checkboxChecked"].as_bool().unwrap_or(false),
        resposta,
    }));
    let (escolha, marcada) = espera.recv().unwrap_or((cancelar, false));
    json!({ "response": escolha, "checkboxChecked": marcada })
}

// ---- janela de abertura de um jogo ---------------------------------------------------------------
// O motor espera que a janelinha "abrindo o jogo" se feche sozinha. Aqui ela é um aviso na tela principal, que pode
// nem estar aberta: quem cuida do prazo é esta parte.

/// O som das conquistas, no volume escolhido nos Ajustes.
pub fn som_da_conquista(motor: &Arc<Motor>) {
    let volume = crate::nucleo::leituras::preferencias()["achievementSoundVolume"].as_f64().unwrap_or(0.15) as f32;
    let arquivo = motor.pastas.recursos.join("achievement.wav");
    if volume > 0.0 {
        std::thread::spawn(move || crate::video::tocar_wav(&arquivo, volume));
    }
}
