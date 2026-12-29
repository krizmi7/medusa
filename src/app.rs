//! A janela: barra de cima, navegação, avisos e perguntas. Cada tela fica num arquivo de `telas`.

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand};
use serde_json::{json, Value};

use crate::dados::{Andamento, Jogo};
use crate::guardado::Guardado;
use crate::icones::Icone;
use crate::motor::{motor, Aviso, Pergunta, Resposta};
use crate::telas;
use crate::tema::{self, *};

pub const BARRA: f32 = 52.0;
pub const MARGEM: f32 = 24.0;
pub const LARGURA_MAXIMA: f32 = 1680.0;

/// Os avisos do motor. Continua existindo com a janela fechada na bandeja.
#[derive(Clone)]
pub struct Caixa(Arc<Mutex<(Receiver<Aviso>, VecDeque<Aviso>)>>, Arc<Mutex<Option<Rota>>>);

impl Caixa {
    pub fn nova(avisos: Receiver<Aviso>) -> Caixa {
        Caixa(Arc::new(Mutex::new((avisos, VecDeque::new()))), Arc::default())
    }

    /// A janela fechou só para abrir de novo na frente, nesta tela.
    pub fn reabrindo(&self) -> bool {
        self.1.lock().unwrap().is_some()
    }

    /// Sem janela: espera até algo precisar dela.
    pub fn esperar_janela(&self) -> Option<Rota> {
        if let Some(rota) = self.1.lock().unwrap().take() {
            return Some(rota);
        }
        let mut caixa = self.0.lock().unwrap();
        loop {
            match caixa.0.recv() {
                Ok(Aviso::Mostrar { rota }) => return rota.map(|r| Rota::ler(&r)),
                // Perguntas não podem ficar sem resposta: a janela abre para elas.
                Ok(aviso @ Aviso::Pergunta(_)) => {
                    caixa.1.push_back(aviso);
                    return None;
                }
                Ok(aviso @ Aviso::Auxiliar { .. }) => {
                    let abre = matches!(&aviso, Aviso::Auxiliar { pagina: Some(p), .. } if p.starts_with("save-choice") || p.starts_with("big-picture"));
                    if abre {
                        caixa.1.push_back(aviso);
                        return None;
                    }
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    }

    fn proximo(&self) -> Option<Aviso> {
        let mut caixa = self.0.lock().unwrap();
        caixa.1.pop_front().or_else(|| caixa.0.try_recv().ok())
    }
}

/// Tamanho da janela na última vez.
pub struct JanelaGuardada {
    pub largura: f32,
    pub altura: f32,
    pub maximizada: bool,
}

impl JanelaGuardada {
    pub fn ler() -> JanelaGuardada {
        let v: Value = std::fs::read(motor().pastas.cache.join("janela.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        JanelaGuardada {
            largura: v["largura"].as_f64().unwrap_or(1280.0).clamp(960.0, 8000.0) as f32,
            altura: v["altura"].as_f64().unwrap_or(840.0).clamp(600.0, 5000.0) as f32,
            maximizada: v["maximizada"].as_bool().unwrap_or(false),
        }
    }
    fn gravar(&self) {
        let _ = std::fs::write(
            motor().pastas.cache.join("janela.json"),
            json!({ "largura": self.largura, "altura": self.altura, "maximizada": self.maximizada }).to_string(),
        );
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Rota {
    Inicio,
    Biblioteca,
    /// Uma coleção da biblioteca (o código dela).
    Colecao(String),
    Catalogo,
    Downloads,
    Ajustes,
    /// Conquistas de todos os jogos.
    Conquistas,
    /// Todas as conquistas de um jogo.
    ConquistasDoJogo { loja: String, objeto: String, titulo: String },
    Perfil,
    Jogo { loja: String, objeto: String, titulo: String },
}

impl Rota {
    /// A posição na barra de cima: diz para que lado as páginas andam.
    fn ordem(&self) -> u8 {
        match self {
            Rota::Inicio => 0,
            Rota::Biblioteca | Rota::Colecao(_) => 1,
            Rota::Catalogo => 2,
            Rota::Conquistas => 3,
            Rota::Downloads => 4,
            Rota::Ajustes => 5,
            Rota::Perfil => 6,
            Rota::ConquistasDoJogo { .. } => 8,
            Rota::Jogo { .. } => 9,
        }
    }

    /// Endereços do motor: "library", "game/steam/730?title=…".
    fn ler(texto: &str) -> Rota {
        let (caminho, busca) = texto.trim_matches('/').split_once('?').unwrap_or((texto.trim_matches('/'), ""));
        let partes: Vec<&str> = caminho.split('/').collect();
        match partes.as_slice() {
            ["library", ..] => Rota::Biblioteca,
            ["catalogue", ..] => Rota::Catalogo,
            ["downloads", ..] => Rota::Downloads,
            ["settings", ..] => Rota::Ajustes,
            ["achievements-stats", ..] => Rota::Conquistas,
            ["profile", ..] => Rota::Perfil,
            ["game", loja, objeto] => {
                let titulo = busca.split('&').find_map(|p| p.strip_prefix("title=")).unwrap_or("").replace('+', " ");
                let titulo = percent_encoding::percent_decode_str(&titulo).decode_utf8_lossy().into_owned();
                Rota::Jogo { loja: loja.to_string(), objeto: objeto.to_string(), titulo }
            }
            _ => Rota::Inicio,
        }
    }
}

/// Começo e fim de uma página na lista de desenhos.
type Trecho = (egui::layers::ShapeIdx, egui::layers::ShapeIdx);

/// Uma página dando lugar a outra: as duas andam juntas, lado a lado.
struct Troca {
    comecou: Instant,
    frente: std::cmp::Ordering,
    antiga: Vec<egui::epaint::ClippedShape>,
}

impl Troca {
    /// Fica com o último desenho da página antiga, que sai da tela a partir de agora.
    fn nova(ui: &Ui, (de, ate): Trecho, frente: std::cmp::Ordering) -> Troca {
        let camada = ui.layer_id();
        let antiga = ui.ctx().graphics_mut(|g| {
            let lista = g.entry(camada);
            let antiga = lista.all_entries().skip(de.0).take(ate.0 - de.0).cloned().collect();
            (de.0..ate.0).for_each(|i| lista.reset_shape(egui::layers::ShapeIdx(i)));
            antiga
        });
        Troca { comecou: Instant::now(), frente, antiga }
    }

    /// Mais um passo. None quando terminou.
    fn andar(self, ui: &Ui, lugar: Rect, nova: Trecho) -> Option<Troca> {
        const DURACAO: f32 = 0.28;
        let t = self.comecou.elapsed().as_secs_f32() / DURACAO;
        if t >= 1.0 {
            return None;
        }
        let andou = curva(t);
        let lado = match self.frente {
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Less => -1.0,
            // Mesma posição (de um jogo para outro): a nova só aparece aos poucos.
            std::cmp::Ordering::Equal => {
                ui.painter().rect_filled(lugar, 0, com(FUNDO, 1.0 - andou));
                ui.ctx().request_repaint();
                return Some(self);
            }
        };
        let mover = |x: f32| egui::emath::TSTransform::from_translation(vec2((x * lugar.width()).round(), 0.0));
        ui.ctx().graphics_mut(|g| {
            let lista = g.entry(ui.layer_id());
            lista.transform_range(nova.0, nova.1, mover(lado * (1.0 - andou)));
            for parte in &self.antiga {
                let mut parte = parte.clone();
                parte.transform(mover(-lado * andou));
                lista.add(parte.clip_rect, parte.shape);
            }
        });
        ui.ctx().request_repaint();
        Some(self)
    }
}

/// cubic-bezier(0.32, 0.72, 0, 1): sai depressa e chega devagar.
fn curva(t: f32) -> f32 {
    let bezier = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut de, mut ate) = (0.0, 1.0);
    for _ in 0..18 {
        let meio = (de + ate) / 2.0;
        if bezier(0.32, 0.0, meio) < t { de = meio } else { ate = meio }
    }
    bezier(0.72, 1.0, (de + ate) / 2.0)
}

struct Recado {
    texto: String,
    erro: bool,
    ate: Instant,
}

pub struct Abrindo {
    janela: String,
    jogo: String,
    texto: String,
}

struct EscolhaDeSave {
    janela: String,
    codigo: String,
    pedido: Resposta,
    respondida: Option<Resposta>,
    /// Opção marcada pelo teclado ou pelo controle.
    foco: Option<usize>,
}

pub struct App {
    pub kit: Kit,
    caixa: Caixa,
    pub rota: Rota,
    historico: Vec<Rota>,
    fechando: bool,
    /// Pediram para mostrar a janela.
    mostrar: bool,
    /// Quantas vezes seguidas o sistema não desenhou a janela.
    sem_quadro: u32,
    aberta: Instant,
    /// O motor já respondeu e os primeiros pedidos foram feitos.
    ligou: bool,
    /// Tamanho e posição, para abrir igual da próxima vez.
    estado_da_janela: Value,

    pub jogos: Arc<Vec<Jogo>>,
    pub jogos_prontos: bool,
    pedido_jogos: Option<Resposta>,
    jogos_mudaram: bool,
    pub rodando: HashSet<String>,
    pub andamento: Option<Andamento>,
    pub semeando: Vec<(String, f64)>,
    pub conectado: bool,
    pub preferencias: Value,
    pedido_preferencias: Option<Resposta>,
    pub guardado: Guardado,
    pub focar_busca: bool,
    /// O idioma das telas de agora.
    ingles: bool,
    /// Ação que espera um "tem certeza?" (o que fazer, com que jogo).
    pub confirmacao: Option<(&'static str, Jogo)>,

    recados: Vec<Recado>,
    pub abrindo: Option<Abrindo>,
    pergunta: Option<Pergunta>,
    save: Option<EscolhaDeSave>,
    /// Pedidos feitos: (o que dizer se der certo, se der errado, resposta).
    vigiados: Vec<(&'static str, String, Resposta)>,

    pub cabecalho: telas::cabecalho::Estado,
    pub lateral: telas::lateral::Estado,
    pub perfil: telas::perfil::Estado,
    pub geral: telas::conquistas::Geral,
    /// A janela acabou de voltar para a frente.
    pub voltou_ao_foco: bool,
    focada: bool,
    /// A tela acabou de ser aberta (vale por um quadro).
    pub entrou: bool,
    troca: Option<Troca>,
    rota_desenhada: Option<Rota>,
    pub inicio: telas::inicio::Estado,
    pub biblioteca: telas::biblioteca::Estado,
    pub catalogo: telas::catalogo::Estado,
    pub jogo: telas::jogo::Estado,
    pub downloads: telas::downloads::Estado,
    pub ajustes: telas::ajustes::Estado,
    /// Tela cheia para usar com o controle.
    pub tv: Option<telas::tv::Tv>,
    pub pedir_tv: bool,
    /// Janelas e menus que estavam na tela no quadro anterior.
    janelas_abertas: Vec<egui::LayerId>,
    pub teste: Option<crate::teste::Passeio>,
}

impl App {
    pub fn novo(cc: &eframe::CreationContext<'_>, caixa: Caixa, rota: Option<Rota>) -> App {
        let tela = cc.egui_ctx.clone();
        tema::preparar(&tela);
        motor().ligar_tela(Some(tela.clone()));
        App {
            kit: Kit::novo(&tela, motor().pastas.cache.join("imagens")),
            caixa,
            rota: rota.unwrap_or(Rota::Inicio),
            historico: Vec::new(),
            fechando: false,
            mostrar: false,
            sem_quadro: 0,
            aberta: Instant::now(),
            ligou: false,
            estado_da_janela: Value::Null,
            jogos: Arc::default(),
            jogos_prontos: false,
            pedido_jogos: None,
            jogos_mudaram: true,
            rodando: HashSet::new(),
            andamento: None,
            semeando: Vec::new(),
            conectado: true,
            preferencias: Value::Null,
            pedido_preferencias: None,
            guardado: Guardado::ler(motor().pastas.guardado()),
            focar_busca: false,
            ingles: crate::ingles::ligado(),
            confirmacao: None,
            recados: Vec::new(),
            abrindo: None,
            pergunta: None,
            save: None,
            vigiados: Vec::new(),
            cabecalho: Default::default(),
            lateral: Default::default(),
            perfil: Default::default(),
            geral: Default::default(),
            voltou_ao_foco: false,
            focada: true,
            entrou: true,
            troca: None,
            rota_desenhada: None,
            inicio: Default::default(),
            biblioteca: Default::default(),
            catalogo: Default::default(),
            jogo: Default::default(),
            downloads: Default::default(),
            ajustes: Default::default(),
            tv: None,
            pedir_tv: false,
            janelas_abertas: Vec::new(),
            teste: crate::teste::Passeio::novo(),
        }
    }

    // ---- o que as telas usam ----

    pub fn ir(&mut self, rota: Rota) {
        if self.rota != rota {
            self.historico.push(std::mem::replace(&mut self.rota, rota));
            if self.historico.len() > 60 {
                self.historico.remove(0);
            }
        }
    }

    pub fn voltar(&mut self) {
        if let Some(rota) = self.historico.pop() {
            self.rota = rota;
        }
    }

    pub fn da_para_voltar(&self) -> bool {
        !self.historico.is_empty()
    }

    pub fn abrir_jogo(&mut self, loja: &str, objeto: &str, titulo: &str) {
        self.ir(Rota::Jogo { loja: loja.into(), objeto: objeto.into(), titulo: titulo.into() });
    }

    pub fn achar(&self, loja: &str, objeto: &str) -> Option<Jogo> {
        self.jogos.iter().find(|j| j.objeto == objeto && j.loja == loja).cloned()
    }

    pub fn recado(&mut self, texto: impl Into<String>, erro: bool) {
        self.recados.push(Recado { texto: texto.into(), erro, ate: Instant::now() + Duration::from_secs(if erro { 7 } else { 4 }) });
    }

    /// Pedido que muda alguma coisa na biblioteca. Se falhar, a pessoa fica sabendo.
    pub fn mandar(&mut self, canal: &str, args: Value, se_falhar: &str) -> Resposta {
        let resposta = motor().pedir(canal, args);
        self.vigiados.push(("", se_falhar.to_string(), resposta.clone()));
        resposta
    }

    pub fn mandar_e_avisar(&mut self, canal: &str, args: Value, se_der_certo: &'static str, se_falhar: &str) {
        self.vigiados.push((se_der_certo, se_falhar.to_string(), motor().pedir(canal, args)));
    }

    pub fn vigiar(&mut self, resposta: &Resposta, se_falhar: &str) {
        self.vigiados.push(("", se_falhar.to_string(), resposta.clone()));
    }

    pub fn ocupada_com_pergunta(&self) -> bool {
        self.pergunta.is_some() || self.save.is_some()
    }

    pub fn atualizar_jogos(&mut self) {
        self.jogos_mudaram = true;
    }

    pub fn atualizar_preferencias(&mut self) {
        self.pedido_preferencias = Some(motor().pedir("getUserPreferences", json!([])));
    }

    pub fn jogar(&mut self, jogo: &Jogo) {
        let opcoes = if jogo.opcoes.is_empty() { Value::Null } else { json!(jogo.opcoes) };
        self.mandar("openGame", json!([jogo.loja, jogo.objeto, jogo.programa, opcoes]), "O jogo não abriu");
    }

    // ---- a cada quadro ----

    fn receber(&mut self, tela: &Context) {
        while let Some(aviso) = self.caixa.proximo() {
            match aviso {
                Aviso::Canal { canal, args, .. } if canal == "on-game-transfer-progress" => self.jogo.opcoes_do_jogo.andou(&args),
                Aviso::Canal { pagina, canal, mut args } => {
                    let arg = args.get_mut(0).map(Value::take).unwrap_or(Value::Null);
                    self.canal(&pagina, &canal, arg);
                }
                Aviso::Mostrar { rota } => {
                    if let Some(rota) = rota {
                        self.ir(Rota::ler(&rota));
                    }
                    self.mostrar = std::env::var_os("WAYLAND_DISPLAY").is_some();
                    tela.request_repaint();
                    tela.send_viewport_cmd(ViewportCommand::Minimized(false));
                    tela.send_viewport_cmd(ViewportCommand::Focus);
                }
                Aviso::Esconder => {
                    self.fechando = true;
                    tela.send_viewport_cmd(ViewportCommand::Close);
                    // Os próximos avisos ficam para quando ela voltar.
                    return;
                }
                Aviso::Auxiliar { janela, pagina: Some(pagina) } => self.auxiliar(janela, &pagina),
                Aviso::Auxiliar { janela, pagina: None } => {
                    if self.abrindo.as_ref().is_some_and(|a| a.janela == janela) {
                        self.abrindo = None;
                    }
                    if self.save.as_ref().is_some_and(|s| s.janela == janela) {
                        self.save = None;
                    }
                }
                Aviso::Pergunta(pergunta) => {
                    tela.send_viewport_cmd(ViewportCommand::Focus);
                    self.pergunta = Some(pergunta);
                }
            }
        }

        if !motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            tela.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if !self.ligou {
            self.ligou = true;
            self.atualizar_preferencias();
        }
        self.cabecalho.receber(tela.input(|i| i.time));
        if let Some(p) = self.pedido_preferencias.as_ref().and_then(Resposta::valor) {
            self.preferencias = p.clone();
            self.pedido_preferencias = None;
        }
        if let Some(resposta) = &self.pedido_jogos {
            if let Some(resultado) = resposta.chegou() {
                if let Ok(lista) = resultado {
                    let novos: Vec<Jogo> = lista.as_array().map(|l| l.iter().map(Jogo::ler).collect()).unwrap_or_default();
                    if *self.jogos != novos {
                        self.jogos = Arc::new(novos);
                    }
                    self.jogos_prontos = true;
                } else if !self.jogos_prontos {
                    // Sem a lista não há o que mostrar: pede de novo.
                    self.jogos_mudaram = true;
                    tela.request_repaint_after(Duration::from_millis(500));
                }
                self.pedido_jogos = None;
            }
        }
        if self.jogos_mudaram && self.pedido_jogos.is_none() {
            self.jogos_mudaram = false;
            self.pedido_jogos = Some(motor().pedir("getLibrary", json!([])));
            self.lateral.envelheceu();
        }
        let mut falhas = Vec::new();
        let mut certos = Vec::new();
        let mut terminou = false;
        self.vigiados.retain(|(certo, texto, resposta)| match resposta.chegou() {
            None => true,
            Some(resultado) => {
                terminou = true;
                match resultado {
                    // Alguns pedidos respondem "não" em vez de falhar.
                    Ok(Value::Bool(false)) if !certo.is_empty() => falhas.push(texto.clone()),
                    Ok(_) if !certo.is_empty() => certos.push(*certo),
                    Ok(_) => {}
                    Err(erro) => falhas.push(format!("{texto}: {}", erro.trim_start_matches("Error: "))),
                }
                false
            }
        });
        if terminou {
            self.jogos_mudaram = true;
            tela.request_repaint();
        }
        for certo in certos {
            self.recado(certo, false);
        }
        for falha in falhas {
            self.recado(falha, true);
        }
    }

    fn canal(&mut self, pagina: &str, canal: &str, arg: Value) {
        match canal {
            "preflight-progress" if pagina.starts_with("game-launcher") => {
                if let Some(abrindo) = self.abrindo.as_mut() {
                    let detalhe = arg["detail"].as_str().unwrap_or("");
                    abrindo.texto = match arg["status"].as_str().unwrap_or("") {
                        "saves-step" => "Sincronizando saves".into(),
                        "saves-ready" => detalhe.into(),
                        "proton" if !detalhe.is_empty() => detalhe.into(),
                        "installing" => "Instalando componentes".into(),
                        _ => "Iniciando".into(),
                    };
                }
            }
            _ if !pagina.is_empty() => {}
            "on-games-running" => {
                self.rodando = arg.as_array().map(|l| l.iter().filter_map(|j| j["id"].as_str().map(String::from)).collect()).unwrap_or_default();
                self.jogos_mudaram = true;
            }
            "on-download-progress" => {
                let novo = Andamento::ler(&arg);
                // Terminou (ou trocou de jogo): a lista precisa ser lida de novo.
                let trocou = novo.as_ref().map(|a| &a.jogo) != self.andamento.as_ref().map(|a| &a.jogo);
                if trocou || novo.as_ref().is_some_and(|a| a.progresso >= 1.0) {
                    self.jogos_mudaram = true;
                }
                self.downloads.anotar(novo.as_ref());
                self.andamento = novo;
            }
            "on-seeding-status" => {
                self.semeando = arg
                    .as_array()
                    .map(|l| l.iter().filter_map(|s| Some((s["gameId"].as_str()?.to_string(), s["uploadSpeed"].as_f64().unwrap_or(0.0)))).collect())
                    .unwrap_or_default();
            }
            "on-drive-state" => {
                self.jogo.ler_drive();
                self.ajustes.ler_drive();
            }
            "on-connectivity-change" => {
                self.conectado = arg.as_bool().unwrap_or(true);
                self.ajustes.ler_drive();
            }
            "on-update-achievements" => {
                if arg.as_str() == Some(self.jogo.chave()) {
                    self.jogo.reler_conquistas();
                }
                self.jogos_mudaram = true;
            }
            "perfil-baixado" => self.cabecalho.ler_perfil(),
            "on-user-preferences-updated" => self.atualizar_preferencias(),
            "on-catalogue-updated" => {
                self.inicio.envelheceu();
                self.catalogo.envelheceu();
                self.jogo.envelheceu();
                self.jogos_mudaram = true;
                self.ajustes.pedir("fontes", motor().pedir("getDownloadSources", json!([])));
            }
            "on-archive-deletion-prompt" => self.downloads.perguntar_dos_extraidos(&arg),
            "on-extraction-failed" => {
                self.jogos_mudaram = true;
                self.recado("Falha na extração. Confira se o arquivo está íntegro e se há espaço em disco, e tente de novo.", true);
            }
            "on-extraction-progress" => self.jogos_mudaram = true,
            "on-downloads-updated" | "on-library-batch-complete" | "on-extraction-complete" | "on-new-download-options" => {
                self.downloads.envelheceu();
                self.jogos_mudaram = true;
            }
            _ => {}
        }
    }

    fn auxiliar(&mut self, janela: String, pagina: &str) {
        let (nome, busca) = pagina.split_once('?').unwrap_or((pagina, ""));
        let campo = |chave: &str| {
            let valor = busca.split('&').find_map(|p| p.strip_prefix(chave).and_then(|r| r.strip_prefix('='))).unwrap_or("");
            percent_encoding::percent_decode_str(valor).decode_utf8_lossy().into_owned()
        };
        match nome {
            "game-launcher" => {
                let titulo = self.achar(&campo("shop"), &campo("objectId")).map(|j| j.titulo).unwrap_or_default();
                let texto = if campo("checkSaves") == "true" { "Sincronizando saves" } else { "Iniciando" };
                self.abrindo = Some(Abrindo { janela, jogo: titulo, texto: texto.into() });
            }
            "save-choice" => {
                let codigo = campo("token");
                let pedido = motor().api("post", "/local/saves/choice", json!({ "token": codigo }));
                self.save = Some(EscolhaDeSave { janela, codigo, pedido, respondida: None, foco: None });
            }
            _ if nome.starts_with("big-picture") => self.pedir_tv = true,
            // As outras janelas ainda não existem aqui.
            _ => {}
        }
    }

    fn ver_estado(&mut self, tela: &Context) {
        let estado = tela.input(|i| {
            let v = i.viewport();
            let medida = v.inner_rect.map(|r| r.size()).unwrap_or(i.content_rect().size());
            let canto = v.outer_rect.map(|r| r.min).unwrap_or_default();
            json!({
                "maximized": v.maximized.unwrap_or(false), "minimized": v.minimized.unwrap_or(false), "visible": true,
                "focused": v.focused.unwrap_or(true), "fullscreen": v.fullscreen.unwrap_or(false),
                "x": canto.x as i64, "y": canto.y as i64, "width": medida.x as i64, "height": medida.y as i64,
            })
        });
        self.estado_da_janela = estado;
    }

    // ---- desenho ----

    /// Sem moldura do sistema, as bordas da janela são nossas.
    fn bordas(&self, ui: &Ui, tudo: Rect) {
        use egui::viewport::ResizeDirection as D;
        if ui.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
            return;
        }
        let Some(mouse) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let b = 5.0;
        let (e, d, c, f) = (mouse.x < tudo.left() + b, mouse.x > tudo.right() - b, mouse.y < tudo.top() + b, mouse.y > tudo.bottom() - b);
        let (sentido, seta) = match (e, d, c, f) {
            (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNorthWest),
            (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNorthEast),
            (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeSouthEast),
            (true, ..) => (D::West, egui::CursorIcon::ResizeWest),
            (_, true, ..) => (D::East, egui::CursorIcon::ResizeEast),
            (_, _, true, _) => (D::North, egui::CursorIcon::ResizeNorth),
            (_, _, _, true) => (D::South, egui::CursorIcon::ResizeSouth),
            _ => return,
        };
        ui.ctx().set_cursor_icon(seta);
        if ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(sentido));
        }
    }

    fn desenhar_recados(&mut self, ui: &mut Ui, tudo: Rect) {
        self.recados.retain(|r| r.ate > Instant::now());
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("recados")));
        let mut y = tudo.bottom() - 24.0;
        if let Some(abrindo) = &self.abrindo {
            let (jogo, texto) = (abrindo.jogo.clone(), abrindo.texto.clone());
            let caixa = Rect::from_min_size(pos2(tudo.right() - 344.0, y - 72.0), vec2(320.0, 72.0));
            tema::brilho(&p, caixa, 14, Color32::from_black_alpha(150), 24);
            p.rect(caixa, 14, SUPERFICIE_2, Stroke::new(1.0, com(VERDE, 0.4)), StrokeKind::Inside);
            girar(ui.ctx(), &p, caixa.left_center() + vec2(32.0, 0.0), 11.0);
            caber(&p, caixa.min + vec2(60.0, 15.0), &jogo, titulo(15.0), TEXTO, 245.0, 1);
            caber(&p, caixa.min + vec2(60.0, 39.0), &texto, corpo(13.0), TEXTO_FRACO, 245.0, 1);
            y -= 84.0;
        }
        for recado in self.recados.iter().rev() {
            let escrito = compor(&p, &recado.texto, corpo(13.5), TEXTO, 360.0, 4);
            let medida = escrito.size() + vec2(56.0, 24.0);
            let caixa = Rect::from_min_size(pos2(tudo.right() - 24.0 - medida.x, y - medida.y), medida);
            let cor = if recado.erro { PERIGO } else { VERDE };
            tema::brilho(&p, caixa, 12, Color32::from_black_alpha(150), 20);
            p.rect(caixa, 12, SUPERFICIE_2, Stroke::new(1.0, com(cor, 0.45)), StrokeKind::Inside);
            self.kit.icone(&p, if recado.erro { Icone::Alerta } else { Icone::VistoCirculo }, caixa.left_center() + vec2(22.0, 0.0), 16.0, cor);
            p.galley(caixa.min + vec2(42.0, 12.0), escrito, TEXTO);
            y -= medida.y + 10.0;
        }
        if !self.recados.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }

    fn desenhar_pergunta(&mut self, tela: &Context) {
        let Some(mut pergunta) = self.pergunta.take() else { return };
        let mut resposta = None;
        let fechou = janela(tela, "pergunta", 460.0, |ui, largura| {
            let p = ui.painter().clone();
            let inicio = ui.cursor().min;
            let t = caber(&p, inicio, &pergunta.texto, titulo(17.0), TEXTO, largura, 6);
            let mut y = t.bottom() + 8.0;
            if !pergunta.detalhe.is_empty() {
                y = caber(&p, pos2(inicio.x, y), &pergunta.detalhe, corpo(14.0), TEXTO_SUAVE, largura, 16).bottom() + 8.0;
            }
            if let Some(texto) = pergunta.caixa.clone() {
                let marca = Rect::from_min_size(pos2(inicio.x, y + 6.0), vec2(18.0, 18.0));
                let r = ui.interact(marca.with_max_x(inicio.x + largura), ui.scope_id().with("caixa"), Sense::click());
                p.rect(marca, 5, if pergunta.marcada { VERDE } else { NADA }, Stroke::new(1.0, LINHA_FORTE), StrokeKind::Inside);
                if pergunta.marcada {
                    self.kit.icone(&p, Icone::Visto, marca.center(), 13.0, VERDE_TINTA);
                }
                escrever(&p, marca.right_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &texto, corpo(13.5), TEXTO_SUAVE);
                if r.clicked() {
                    pergunta.marcada = !pergunta.marcada;
                }
                y += 34.0;
            }
            y += 14.0;
            // Botões da direita para a esquerda; se não couberem numa linha, um embaixo do outro.
            let larguras: Vec<f32> = pergunta.botoes.iter().map(|b| self.kit.largura_do_botao(&p, b, false, 13.0)).collect();
            let em_linha = larguras.iter().sum::<f32>() + 8.0 * larguras.len() as f32 <= largura;
            let mut x = inicio.x + largura;
            for (i, texto) in pergunta.botoes.iter().enumerate() {
                let lugar = if em_linha {
                    x -= larguras[i];
                    let lugar = Rect::from_min_size(pos2(x, y), vec2(larguras[i], 38.0));
                    x -= 8.0;
                    lugar
                } else {
                    let lugar = Rect::from_min_size(pos2(inicio.x, y), vec2(largura, 38.0));
                    y += 46.0;
                    lugar
                };
                let estilo = if i == pergunta.principal { Estilo::Principal } else { Estilo::Contorno };
                if self.kit.botao(ui, lugar, ("botao", i), texto, None, estilo, true).clicked() {
                    resposta = Some(i as i64);
                }
            }
            if em_linha {
                y += 38.0;
            }
            ui.allocate_rect(Rect::from_min_max(inicio, pos2(inicio.x + largura, y)), Sense::hover());
        });
        if resposta.is_none() && tela.input(|i| i.key_pressed(egui::Key::Enter)) {
            resposta = Some(pergunta.principal as i64);
        }
        if fechou && resposta.is_none() {
            resposta = Some(pergunta.cancelar);
        }
        match resposta {
            Some(escolha) => {
                let _ = pergunta.resposta.send((escolha, pergunta.marcada));
            }
            None => self.pergunta = Some(pergunta),
        }
    }

    /// "Qual save vale?": o save deste PC e o do Drive mudaram de formas diferentes.
    fn desenhar_save(&mut self, tela: &Context) {
        let Some(mut save) = self.save.take() else { return };
        if save.respondida.as_ref().is_some_and(|r| r.chegou().is_some()) {
            return;
        }
        let Some(resultado) = save.pedido.chegou().cloned() else {
            self.save = Some(save);
            return;
        };
        let dados = resultado.unwrap_or(Value::Null);
        if dados.is_null() {
            return;
        }
        let opcoes = dados["options"].as_array().cloned().unwrap_or_default();
        let andar = tela.input(|i| i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32);
        if andar != 0 && !opcoes.is_empty() {
            save.foco = Some(save.foco.map_or(0, |f| (f as i32 + andar).clamp(0, opcoes.len() as i32 - 1) as usize));
        }
        let confirmar = save.foco.filter(|_| tela.input(|i| i.key_pressed(egui::Key::Enter)));
        let do_drive = opcoes.iter().filter(|o| o["id"] != "local").count();
        let mut escolha: Option<Value> = None;
        let fechou = janela(tela, "save", 660.0, |ui, largura| {
            let p = ui.painter().clone();
            let inicio = ui.cursor().min;
            espacado(&p, inicio, "Conflito de saves", forte(11.0), VERDE, 0.8);
            let t = caber(&p, inicio + vec2(0.0, 20.0), dados["title"].as_str().unwrap_or(""), titulo(20.0), TEXTO, largura, 1);
            let texto = "O save deste PC e o do Google Drive mudaram de formas diferentes. Escolha qual deve valer. O outro continua guardado.";
            let t = caber(&p, pos2(inicio.x, t.bottom() + 6.0), texto, corpo(14.0), TEXTO_SUAVE, largura, 4);
            let colunas = opcoes.len().clamp(1, 3);
            let l = (largura - 12.0 * (colunas - 1) as f32) / colunas as f32;
            let mut y = t.bottom() + 16.0;
            for (i, opcao) in opcoes.iter().enumerate() {
                if i > 0 && i % colunas == 0 {
                    y += 188.0;
                }
                let caixa = Rect::from_min_size(pos2(inicio.x + (i % colunas) as f32 * (l + 12.0), y), vec2(l, 176.0));
                let id = opcao["id"].as_str().unwrap_or("");
                let (recente, avancado) = (dados["newest"] == opcao["id"], dados["mostProgress"] == opcao["id"]);
                let indicado = if dados["mostProgress"].is_null() { recente } else { avancado };
                p.rect(caixa, 12, SUPERFICIE_2, Stroke::new(1.0, if indicado { com(VERDE, 0.6) } else { LINHA_FORTE }), StrokeKind::Inside);
                let nome = if id == "local" { "Este PC".into() } else if do_drive > 1 { format!("Google Drive ({i})") } else { "Google Drive".into() };
                self.kit.icone(&p, if id == "local" { Icone::Disco } else { Icone::Nuvem }, caixa.min + vec2(24.0, 26.0), 17.0, VERDE);
                escrever(&p, caixa.min + vec2(42.0, 26.0), Align2::LEFT_CENTER, &nome, titulo(15.0), TEXTO);
                let marca = match (avancado, recente) {
                    (true, true) => "Mais recente e com mais progresso",
                    (true, _) => "Mais progresso",
                    (_, true) => "Mais recente",
                    _ => "",
                };
                caber(&p, caixa.min + vec2(16.0, 44.0), marca, forte(12.0), VERDE, l - 32.0, 1);
                let data = opcao["date"].as_str().map(crate::dados::segundos).filter(|d| *d > 0);
                let data = data.map_or("Data desconhecida".into(), |d| format!("{} ({})", crate::dados::dia(d), crate::dados::tempo_atras(d)));
                caber(&p, caixa.min + vec2(16.0, 66.0), &data, corpo(12.5), TEXTO_SUAVE, l - 32.0, 1);
                let arquivos = format!("{} arquivos, {}", opcao["files"].as_u64().unwrap_or(0), crate::dados::tamanho(opcao["bytes"].as_f64().unwrap_or(0.0)));
                caber(&p, caixa.min + vec2(16.0, 85.0), &arquivos, corpo(12.5), TEXTO_SUAVE, l - 32.0, 1);
                let progresso = opcao["progress"]["label"].as_str().unwrap_or("Progresso não informado pelo jogo");
                caber(&p, caixa.min + vec2(16.0, 104.0), progresso, corpo(12.5), TEXTO_FRACO, l - 32.0, 1);
                let b = Rect::from_min_size(pos2(caixa.left() + 12.0, caixa.bottom() - 48.0), vec2(l - 24.0, 36.0));
                let estilo = if indicado { Estilo::Principal } else { Estilo::Contorno };
                if self.kit.botao(ui, b, ("usar", i), "Usar este", None, estilo, save.respondida.is_none()).clicked() {
                    escolha = Some(opcao["id"].clone());
                }
                if save.foco == Some(i) {
                    p.rect_stroke(caixa.expand(3.0), 14, Stroke::new(2.0, VERDE_FORTE), StrokeKind::Outside);
                }
                if confirmar == Some(i) {
                    escolha = Some(opcao["id"].clone());
                }
            }
            ui.allocate_rect(Rect::from_min_max(inicio, pos2(inicio.x + largura, y + 176.0)), Sense::hover());
        });
        if save.respondida.is_none() {
            // Fechar sem escolher é "decidir depois": os dois saves ficam guardados.
            if let Some(id) = escolha {
                save.respondida = Some(motor().api("post", "/local/saves/choice/answer", json!({ "token": save.codigo, "choice": id })));
            } else if fechou {
                save.respondida = Some(motor().api("post", "/local/saves/choice/answer", json!({ "token": save.codigo })));
            }
        }
        self.save = Some(save);
    }
}

impl App {
    /// Desenha uma página e devolve onde ela ficou na lista de desenhos.
    fn desenhar_rota(&mut self, ui: &mut Ui, lugar: Rect, rota: Rota) -> Trecho {
        let camada = ui.layer_id();
        let onde = |ui: &Ui| ui.ctx().graphics_mut(|g| g.entry(camada).next_idx());
        let de = onde(ui);
        let mut area = ui.new_child(UiBuilder::new().max_rect(lugar).id_salt("corpo"));
        area.set_clip_rect(lugar);
        match rota {
            Rota::Inicio => self.tela_inicio(&mut area),
            Rota::Biblioteca => self.tela_biblioteca(&mut area, None),
            Rota::Colecao(id) => self.tela_biblioteca(&mut area, Some(&id)),
            Rota::Conquistas => self.tela_conquistas(&mut area),
            Rota::ConquistasDoJogo { loja, objeto, titulo } => self.tela_conquistas_do_jogo(&mut area, &loja, &objeto, &titulo),
            Rota::Perfil => self.tela_perfil(&mut area),
            Rota::Catalogo => self.tela_catalogo(&mut area),
            Rota::Downloads => self.tela_downloads(&mut area),
            Rota::Ajustes => self.tela_ajustes(&mut area),
            Rota::Jogo { loja, objeto, titulo } => self.tela_jogo(&mut area, &loja, &objeto, &titulo),
        }
        (de, onde(ui))
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _tela: &Context, entrada: &mut egui::RawInput) {
        if let Some(teste) = &mut self.teste {
            teste.mexer(entrada);
        }
        // O controle vira teclado. Com um jogo por cima, os apertos são dele.
        let com_pergunta = self.ocupada_com_pergunta();
        if let Some(tv) = &mut self.tv {
            let teclas = crate::controle::teclas();
            entrada.events.append(&mut tv.injetar);
            if entrada.focused && com_pergunta {
                entrada.events.extend(teclas.into_iter().flat_map(|key| {
                    [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE })
                }));
            } else if entrada.focused {
                tv.apertos.extend(teclas);
            }
        }
    }

    /// Também roda com a janela escondida: os avisos do motor nunca esperam por ela.
    fn logic(&mut self, tela: &Context, _quadro: &mut eframe::Frame) {
        self.sem_quadro += 1;
        if !self.fechando {
            self.receber(tela);
        }
        // Trocou o idioma: o que veio da loja no outro idioma é pedido de novo.
        if self.ingles != crate::ingles::ligado() {
            self.ingles = !self.ingles;
            self.inicio = Default::default();
            self.catalogo = Default::default();
            self.jogo = Default::default();
            self.perfil = Default::default();
            self.geral = Default::default();
        }
        // No Wayland, um programa não consegue desminimizar a própria janela, nem é avisado de que ela não aparece. Se
        // pediram para mostrar e o sistema não quis desenhar, abre outra no lugar, na mesma tela.
        if self.mostrar && !self.fechando {
            if self.sem_quadro >= 3 && self.aberta.elapsed() > Duration::from_secs(4) {
                *self.caixa.1.lock().unwrap() = Some(self.rota.clone());
                self.fechando = true;
                tela.send_viewport_cmd(ViewportCommand::Close);
            }
            tela.request_repaint();
        }
        self.kit.imagens.receber(tela);
    }

    fn ui(&mut self, ui: &mut Ui, quadro: &mut eframe::Frame) {
        let tela = ui.ctx().clone();
        self.sem_quadro = 0;
        self.mostrar = false;
        if let Some(mut teste) = self.teste.take() {
            teste.quadro(self, &tela, quadro.info().cpu_usage);
            self.teste = Some(teste);
        }
        self.ver_estado(&tela);
        let focada = tela.input(|i| i.focused);
        self.voltou_ao_foco = focada && !self.focada;
        self.focada = focada;
        if tela.input(|i| i.viewport().close_requested()) && !self.fechando {
            tela.send_viewport_cmd(ViewportCommand::CancelClose);
            motor().pedir_para_fechar();
        }

        let tudo = tela.content_rect();
        if std::mem::take(&mut self.pedir_tv) {
            self.abrir_tv(&tela);
        }
        if self.tela_tv(ui, tudo) {
            self.desenhar_save(&tela);
            self.desenhar_pergunta(&tela);
            self.desenhar_recados(ui, tudo);
            return;
        }
        ui.painter().rect_filled(tudo, 0, FUNDO);
        // Um brilho verde bem fraco atrás da barra de cima, como na Medusa.
        clarao(ui.painter(), pos2(tudo.center().x, tudo.top() - 120.0), vec2(1100.0, 420.0) * 0.7, com(VERDE, 0.08));
        let barra = Rect::from_min_size(tudo.min, vec2(tudo.width(), BARRA));
        self.barra(ui, barra);
        self.janelas_novas_na_frente(ui.ctx());

        let mut corpo_da_tela = Rect::from_min_max(pos2(tudo.left(), barra.bottom()), tudo.max);
        if !self.conectado {
            let aviso = Rect::from_min_size(corpo_da_tela.min, vec2(tudo.width(), 30.0));
            let p = ui.painter().clone();
            p.rect_filled(aviso, 0, com(AMARELO, 0.10));
            self.kit.icone(&p, Icone::SemNuvem, aviso.left_center() + vec2(32.0, 0.0), 14.0, AMARELO);
            escrever(&p, aviso.left_center() + vec2(48.0, 0.0), Align2::LEFT_CENTER, "Sem internet. Sua biblioteca e seus jogos continuam funcionando.", corpo(13.0), TEXTO_SUAVE);
            corpo_da_tela.min.y += 30.0;
        }
        if !self.jogo.midia.na_tela_cheia() && tela.input(|i| i.key_pressed(egui::Key::F11)) {
            self.pedir_tv = true;
        }
        // Voltar com o botão lateral do mouse ou Alt+seta.
        if tela.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1) || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))) {
            self.voltar();
        }

        self.entrou = false;
        if motor().ligado.load(std::sync::atomic::Ordering::SeqCst) && self.rota_desenhada.as_ref() != Some(&self.rota) {
            if let Some(antiga) = self.rota_desenhada.take().filter(|_| self.guardado.pegar(telas::ajustes::ANIMAR) != &json!(false)) {
                let frente = self.rota.ordem().cmp(&antiga.ordem());
                let trecho = self.desenhar_rota(ui, corpo_da_tela, antiga);
                self.troca = Some(Troca::nova(ui, trecho, frente));
            }
            self.entrou = true;
            self.rota_desenhada = Some(self.rota.clone());
        }
        let nova = self.desenhar_rota(ui, corpo_da_tela, self.rota.clone());
        if let Some(troca) = self.troca.take() {
            self.troca = troca.andar(ui, corpo_da_tela, nova);
        }

        self.janela_de_confirmacao(&tela);
        self.janela_dos_extraidos(&tela);
        self.desenhar_save(&tela);
        self.desenhar_pergunta(&tela);
        self.desenhar_recados(ui, tudo);
        self.bordas(ui, tudo);
    }


    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let estado = &self.estado_da_janela;
        if self.teste.is_none() && estado.is_object() {
            let mut guardada = JanelaGuardada::ler();
            // No Big Picture a tela é cheia: vale o jeito de antes dele.
            let cheia = estado["fullscreen"] == true || self.tv.is_some();
            guardada.maximizada = match &self.tv {
                Some(tv) => tv.maximizada,
                None => estado["maximized"].as_bool().unwrap_or(false),
            };
            if !guardada.maximizada && !cheia {
                guardada.largura = estado["width"].as_f64().unwrap_or(1280.0) as f32;
                guardada.altura = estado["height"].as_f64().unwrap_or(840.0) as f32;
            }
            guardada.gravar();
        }
        // Uma pergunta sem resposta vale como cancelada.
        if let Some(pergunta) = self.pergunta.take() {
            let _ = pergunta.resposta.send((pergunta.cancelar, false));
        }
    }
}

impl App {
    /// O egui guarda a ordem das janelas da última vez: sem isto, uma que reabre pode ficar atrás da que já estava aberta.
    fn janelas_novas_na_frente(&mut self, tela: &egui::Context) {
        let abertas: Vec<egui::LayerId> = tela.memory(|m| {
            let vistas = m.areas().visible_layer_ids();
            m.layer_ids().filter(|c| c.order == egui::Order::Foreground && vistas.contains(c)).collect()
        });
        for c in abertas.iter().filter(|c| !self.janelas_abertas.contains(c)) {
            tela.move_to_top(*c);
        }
        self.janelas_abertas = abertas;
    }
}

/// Rodinha de espera.
pub fn girar(tela: &Context, p: &egui::Painter, centro: egui::Pos2, raio: f32) {
    let t = tela.input(|i| i.time) as f32 * 4.5;
    let pontos: Vec<egui::Pos2> = (0..=24).map(|i| centro + raio * egui::Vec2::angled(t + i as f32 / 24.0 * 4.2)).collect();
    p.circle_stroke(centro, raio, Stroke::new(2.0, LINHA));
    p.line(pontos, Stroke::new(2.0, VERDE));
    tela.request_repaint_after(Duration::from_millis(16));
}

/// Janela por cima da tela. Devolve true quando a pessoa clicou fora ou apertou Esc.
pub fn janela(tela: &Context, nome: &str, largura: f32, dentro: impl FnOnce(&mut Ui, f32)) -> bool {
    let espaco = tela.content_rect();
    let largura = largura.min(espaco.width() - 80.0);
    let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(16).inner_margin(22).shadow(egui::epaint::Shadow {
        offset: [0, 16],
        blur: 48,
        spread: 0,
        color: Color32::from_black_alpha(170),
    });
    let r = egui::Modal::new(egui::Id::unique(nome)).frame(moldura).backdrop_color(Color32::from_black_alpha(165)).show(tela, |ui| {
        ui.set_width(largura - 44.0);
        ui.set_max_height(espaco.height() - 120.0);
        dentro(ui, largura - 44.0);
    });
    r.should_close()
}
