//! Passeio de teste: `--teste <pasta>`.
//!
//! Abre cada tela, fotografa a própria janela, rola as listas medindo o tempo dos quadros e mede a memória. Não abre
//! jogos, não baixa nem muda nada. No fim, fecha pelo caminho normal.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Context, ViewportCommand};

use crate::app::{App, Rota};
use crate::motor::motor;

static PASTA: OnceLock<PathBuf> = OnceLock::new();

static SEPARADO: AtomicBool = AtomicBool::new(false);

/// O passeio está numa casa só dele, porque a pessoa já tem uma Medusa aberta.
pub fn separado() -> bool {
    SEPARADO.load(Ordering::SeqCst)
}

/// Com outra Medusa aberta, o passeio não a fecha nem encosta nos dados dela: usa uma casa vazia, apagada no fim.
fn separar() {
    if !std::env::args().any(|a| a == "--teste") || copia() || !crate::sistema::ha_outra() {
        return;
    }
    let casa = std::env::temp_dir().join(format!("medusa-passeio-{}", std::process::id()));
    if std::fs::create_dir_all(&casa).is_err() {
        return;
    }
    // Antes de qualquer outra parte do programa começar.
    unsafe {
        std::env::set_var("HOME", &casa);
        #[cfg(windows)]
        for (nome, dentro) in [("USERPROFILE", ""), ("APPDATA", "AppData\\Roaming"), ("LOCALAPPDATA", "AppData\\Local")] {
            std::env::set_var(nome, casa.join(dentro));
        }
        for nome in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"] {
            std::env::remove_var(nome);
        }
    }
    SEPARADO.store(true, Ordering::SeqCst);
}

/// Alguns jogos e uma fonte grande, para as telas terem o que mostrar.
pub fn encher() {
    if !separado() {
        return;
    }
    let jogos = [
        ("883710", "Resident Evil 2"), ("292030", "The Witcher 3: Wild Hunt"), ("1245620", "ELDEN RING"), ("620", "Portal 2"), ("367520", "Hollow Knight"),
        ("1174180", "Red Dead Redemption 2"), ("1091500", "Cyberpunk 2077"), ("413150", "Stardew Valley"), ("1145360", "Hades"), ("504230", "Celeste"),
        ("268910", "Cuphead"), ("782330", "DOOM Eternal"), ("1593500", "God of War"), ("2050650", "Resident Evil 4"), ("105600", "Terraria"), ("753640", "Outer Wilds"),
    ];
    for (codigo, titulo) in jogos {
        if let Err(e) = crate::nucleo::jogos::adicionar(&serde_json::json!(["steam", codigo, titulo])) {
            anotar(&format!("ERRO ao encher a biblioteca do passeio: {e}"));
        }
    }
    let fonte = motor().pastas.programa.with_file_name("fonte-do-passeio.json");
    if fonte.is_file() {
        let antes = Instant::now();
        match crate::nucleo::vitrine::fontes::importar(&fonte.to_string_lossy()) {
            Ok(_) => anotar(&format!("fonte importada em {:.1} s", antes.elapsed().as_secs_f32())),
            Err(e) => anotar(&format!("ERRO ao importar a fonte: {e}")),
        }
    }
    anotar("passeio com biblioteca própria: há outra Medusa aberta");
}

/// No fim, com tudo já fechado.
pub fn arrumar() {
    if !separado() {
        return;
    }
    let casa = motor().pastas.casa.clone();
    if let Some(pasta) = PASTA.get() {
        for item in std::fs::read_dir(motor().pastas.registros()).into_iter().flatten().flatten() {
            let _ = std::fs::copy(item.path(), pasta.join(item.file_name()));
        }
    }
    if casa.file_name().is_some_and(|n| n.to_string_lossy().starts_with("medusa-passeio-")) {
        let _ = std::fs::remove_dir_all(casa);
    }
}

pub fn ler_argumentos() {
    separar();
    let mut args = std::env::args().skip_while(|a| a != "--teste").skip(1);
    if let Some(pasta) = args.next() {
        let _ = std::fs::create_dir_all(&pasta);
        let _ = PASTA.set(pasta.into());
        std::thread::spawn(|| {
            // Se algo travar, o teste não fica aberto para sempre.
            std::thread::sleep(Duration::from_secs(390));
            anotar("ERRO: o passeio não terminou a tempo");
            std::process::exit(3);
        });
        std::thread::spawn(|| {
            // O que depende de sites de fora: só lê.
            std::thread::sleep(Duration::from_secs(25));
            anotar(&match crate::nucleo::downloads::gofile::segredo(true) {
                Ok(_) => "gofile: o programa da página foi lido e executado".into(),
                Err(e) => format!("ERRO: gofile: {e}"),
            });
            anotar(&format!("traduções: {} na lista do site", crate::nucleo::traducoes::quantas()));
        });
    }
}

pub fn ligado() -> bool {
    PASTA.get().is_some()
}

fn anotar(texto: &str) {
    let Some(pasta) = PASTA.get() else { return };
    if let Ok(mut arquivo) = std::fs::OpenOptions::new().create(true).append(true).open(pasta.join("medidas.txt")) {
        let _ = writeln!(arquivo, "{texto}");
    }
    println!("{texto}");
}

/// No passeio: as imagens que demoraram.
pub fn imagem(origem: &str, tempo: Duration, veio: bool) {
    if ligado() && (tempo.as_secs_f32() > 1.0 || !veio) {
        anotar(&format!("  imagem {:.1} s{} {}", tempo.as_secs_f32(), if veio { "" } else { " NÃO VEIO" }, origem.chars().take(150).collect::<String>()));
    }
}

pub fn imagem_falhou(origem: &str, erro: &str) {
    if ligado() {
        anotar(&format!("  imagem com erro ({erro}): {}", origem.chars().take(150).collect::<String>()));
    }
}

#[derive(Clone)]
enum Passo {
    Ir(Rota),
    /// Espera a tela ficar pronta: segundos.
    Esperar(f32),
    Foto(&'static str),
    Rolar(&'static str, f32),
    Memoria(&'static str),
    Buscar(&'static str),
    JogoDaBiblioteca(usize),
    JogoComDownloads,
    Baixar,
    Gerenciar,
    Conquistas,
    Saves,
    FecharJanelas,
    Tamanho(Option<[f32; 2]>),
    /// Abre a tela cheia, ou aperta uma tecla nela.
    Tv,
    SairDaTv,
    /// Uma parte dos Ajustes ou das opções do jogo, pela posição.
    Ajuste(usize),
    Opcao(usize),
    Tecla(egui::Key),
    Fim,
}

pub struct Passeio {
    passos: VecDeque<Passo>,
    anotada: &'static str,
    tecla: Option<egui::Key>,
    comecou: Instant,
    desde: Instant,
    anterior: Instant,
    intervalos: Vec<f32>,
    contas: Vec<f32>,
    rolando: f32,
    foto: Option<&'static str>,
    foto_pronta: Arc<AtomicBool>,
    pronto: bool,
}

impl Passeio {
    pub fn novo() -> Option<Passeio> {
        ligado().then(|| {
            use Passo::*;
            let passos = [
                Esperar(6.0), Foto("01-inicio"), Rolar("inicio", 5.0), Foto("02-inicio-embaixo"), Memoria("início"),
                Ir(Rota::Biblioteca), Esperar(4.0), Foto("03-biblioteca"), Rolar("biblioteca", 5.0), Foto("04-biblioteca-embaixo"), Memoria("biblioteca"),
                JogoDaBiblioteca(0), Esperar(7.0), Foto("05-jogo"), Rolar("jogo", 4.0), Foto("06-jogo-embaixo"),
                Gerenciar, Esperar(1.5), Foto("07-gerenciar"), FecharJanelas,
                Conquistas, Esperar(3.0), Foto("07b-conquistas"), FecharJanelas, Saves, Esperar(8.0), Foto("07c-saves"), FecharJanelas, Memoria("página do jogo"),
                JogoDaBiblioteca(1), Esperar(6.0), Foto("08-jogo-2"), JogoDaBiblioteca(2), Esperar(6.0), Foto("09-jogo-3"),
                Ir(Rota::Catalogo), Esperar(6.0), Foto("10-catalogo"), Rolar("catálogo", 8.0), Esperar(2.0), Foto("11-catalogo-embaixo"),
                Buscar("resident"), Esperar(4.0), Foto("12-busca"), Memoria("catálogo"),
                JogoComDownloads, Esperar(7.0), Foto("13-jogo-do-catalogo"), Baixar, Esperar(2.0), Foto("14-baixar"), FecharJanelas,
                Ir(Rota::Downloads), Esperar(2.0), Foto("15-downloads"),
                Ir(Rota::Ajustes), Esperar(3.0), Foto("16-configuracoes"), Rolar("configurações", 2.0), Foto("17-configuracoes-embaixo"),
                Tamanho(Some([1000.0, 640.0])), Esperar(1.0), Tamanho(Some([1000.0, 640.0])), Ir(Rota::Biblioteca), Esperar(3.0), Foto("18-pequena-biblioteca"),
                Ir(Rota::Catalogo), Esperar(3.0), Foto("19-pequena-catalogo"), JogoDaBiblioteca(0), Esperar(4.0), Foto("20-pequena-jogo"),
                Ir(Rota::Inicio), Esperar(4.0), Foto("21-pequena-inicio"), Tamanho(None),
                Tv, Esperar(5.0), Foto("22-tela-cheia"), Tecla(egui::Key::ArrowRight), Esperar(2.0), Tecla(egui::Key::PageUp), Esperar(3.0), Foto("23-tela-cheia-todos"),
                Memoria("tela cheia"), SairDaTv, Esperar(1.0),
                Ir(Rota::Biblioteca), Esperar(60.0), Memoria("parada na biblioteca há 1 min"), Esperar(110.0), Memoria("parada na biblioteca há 3 min"), Esperar(45.0), Fim,
            ];
            let mut passos = VecDeque::from(passos);
            // Para achar textos sem inglês: todas as partes, sem as medidas.
            if std::env::var_os("MEDUSA_SEM_INGLES").is_some() {
                passos.retain(|p| !matches!(p, Rolar(..) | Memoria(_) | Fim) && !matches!(p, Esperar(t) if *t > 20.0));
                const FOTOS: [&str; 17] = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "o0", "o1", "o2", "o3", "o4", "o5", "o6"];
                passos.push_back(Ir(Rota::Ajustes));
                for i in 0..10 {
                    passos.extend([Ajuste(i), Esperar(1.5), Foto(FOTOS[i]), Rolar("ajustes", 1.0), Esperar(0.5)]);
                }
                passos.extend([JogoDaBiblioteca(0), Esperar(4.0)]);
                for i in 0..7 {
                    passos.extend([Opcao(i), Esperar(3.0), Foto(FOTOS[10 + i]), FecharJanelas]);
                }
                passos.extend([Ir(Rota::Perfil), Esperar(4.0), Foto("p0"), Rolar("perfil", 2.0), Foto("p1"), Ir(Rota::Conquistas), Esperar(4.0), Foto("c0"), Rolar("conquistas", 2.0), Foto("c1"), Tv, Esperar(4.0)]);
                for foto in ["t0", "t1", "t2", "t3", "t4", "t5", "t6"] {
                    passos.extend([Tecla(egui::Key::PageDown), Esperar(3.0), Foto(foto)]);
                }
                passos.extend([SairDaTv, Esperar(1.0), Fim]);
            }
            let agora = Instant::now();
            Passeio { anotada: "", tecla: None, passos, comecou: agora, desde: agora, anterior: agora, intervalos: Vec::new(), contas: Vec::new(), rolando: 0.0, foto: None, foto_pronta: Arc::default(), pronto: false }
        })
    }

    /// A rodinha do mouse, no meio da janela.
    pub fn mexer(&mut self, entrada: &mut egui::RawInput) {
        if let Some(key) = self.tecla.take() {
            entrada.events.extend([true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }));
        }
        if self.rolando != 0.0 {
            let meio = entrada.screen_rect.map_or(egui::pos2(700.0, 400.0), |r| r.center() + vec2(60.0, 60.0));
            entrada.events.push(egui::Event::PointerMoved(meio));
            entrada.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -self.rolando),
                source: egui::MouseWheelSource::Wheel,
                phase: egui::TouchPhase::Move,
                modifiers: Default::default(),
            });
        }
    }

    pub fn quadro(&mut self, app: &mut App, tela: &Context, conta: Option<f32>) {
        let agora = Instant::now();
        let intervalo = (agora - self.anterior).as_secs_f32() * 1000.0;
        self.anterior = agora;
        if !self.pronto {
            // O relógio só começa com a biblioteca na mão.
            if app.jogos_prontos {
                self.pronto = true;
                #[cfg(not(windows))]
                std::thread::spawn(|| {
                    let tem = zbus::blocking::Connection::session().and_then(|c| zbus::blocking::fdo::DBusProxy::new(&c)?.list_activatable_names().map_err(Into::into));
                    anotar(&format!("janela de escolher arquivos do sistema: {}", tem.is_ok_and(|l| l.iter().any(|n| n.as_str() == "org.freedesktop.portal.Desktop"))));
                });
                anotar(&format!("biblioteca pronta em {:.1} s, {} jogos", self.comecou.elapsed().as_secs_f32(), app.jogos.len()));
                self.desde = agora;
            }
            tela.request_repaint_after(Duration::from_millis(50));
            return;
        }
        if self.foto_pronta.swap(false, Ordering::SeqCst) && self.foto.take().is_some() {
            self.proximo(agora);
        }
        let passou = (agora - self.desde).as_secs_f32();
        let Some(passo) = self.passos.front().cloned() else { return };
        match passo {
            Passo::Esperar(quanto) => {
                if passou >= quanto {
                    self.proximo(agora);
                }
                // Sem acelerar: espera como a pessoa esperaria, com a tela parada quando não há nada para desenhar.
                tela.request_repaint_after(Duration::from_millis(250));
                return;
            }
            Passo::Foto(nome) => {
                if self.anotada != nome {
                    self.anotada = nome;
                    anotar(&format!("{nome}: faltam {} imagens", app.kit.imagens.faltam()));
                    if nome.contains("inicio") {
                        anotar(&format!("{nome}: sugestões {:?}", app.inicio.quantos()));
                    } else if nome.contains("catalogo") || nome.contains("busca") {
                        anotar(&format!("{nome}: {:?} jogos", app.catalogo.quantos()));
                    }
                }
                if self.foto.is_none() {
                    self.foto = Some(nome);
                    let (pronta, acordar) = (self.foto_pronta.clone(), tela.clone());
                    let caminho = PASTA.get().unwrap().join(format!("{nome}.jpg"));
                    tela.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |foto| {
                        std::thread::spawn(move || guardar(&foto, &caminho));
                        pronta.store(true, Ordering::SeqCst);
                        acordar.request_repaint();
                    })));
                } else if passou > 5.0 {
                    anotar(&format!("foto {nome}: não veio"));
                    self.foto = None;
                    self.proximo(agora);
                }
            }
            Passo::Rolar(nome, quanto) => {
                if passou < quanto {
                    if self.rolando != 0.0 {
                        self.intervalos.push(intervalo);
                        self.contas.push(conta.unwrap_or(0.0) * 1000.0);
                    }
                    self.rolando = 24.0;
                } else {
                    self.rolando = 0.0;
                    self.resumir(nome);
                    self.proximo(agora);
                }
            }
            Passo::Memoria(nome) => {
                anotar(&memoria(nome));
                self.proximo(agora);
            }
            Passo::Ir(rota) => {
                app.ir(rota);
                self.proximo(agora);
            }
            Passo::Buscar(texto) => {
                app.catalogo.buscar(texto);
                self.proximo(agora);
            }
            Passo::JogoDaBiblioteca(qual) => {
                // Primeiro os da Steam, que têm todas as informações.
                let mut jogos: Vec<_> = app.jogos.iter().collect();
                jogos.sort_by_key(|j| (j.loja != "steam", -j.ultima));
                if let Some(jogo) = jogos.get(qual).map(|j| (*j).clone()) {
                    app.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
                }
                self.proximo(agora);
            }
            Passo::JogoComDownloads => {
                app.abrir_jogo("steam", "883710", "Resident Evil 2");
                self.proximo(agora);
            }
            Passo::Baixar => {
                let opcoes = app.jogo.opcoes();
                anotar(&format!("opções de download: {}", opcoes.len()));
                app.abrir_downloads_de("steam", "883710", "Resident Evil 2", opcoes);
                self.proximo(agora);
            }
            Passo::Gerenciar => {
                app.abrir_opcoes(crate::telas::opcoes::Parte::Geral);
                self.proximo(agora);
            }
            Passo::Conquistas => {
                if let Rota::Jogo { loja, objeto, titulo } = app.rota.clone() {
                    app.ir(Rota::ConquistasDoJogo { loja, objeto, titulo });
                }
                self.proximo(agora);
            }
            Passo::Ajuste(i) => {
                app.ajustes.ver_parte(i);
                self.proximo(agora);
            }
            Passo::Opcao(i) => {
                app.abrir_opcoes(crate::telas::opcoes::PARTES[i].0);
                self.proximo(agora);
            }
            Passo::Saves => {
                app.abrir_opcoes(crate::telas::opcoes::Parte::Saves);
                self.proximo(agora);
            }
            Passo::FecharJanelas => {
                app.jogo.fechar_janelas();
                self.proximo(agora);
            }
            Passo::Tamanho(tamanho) => {
                tela.send_viewport_cmd(ViewportCommand::Maximized(tamanho.is_none()));
                if let Some([l, a]) = tamanho {
                    tela.send_viewport_cmd(ViewportCommand::InnerSize(vec2(l, a)));
                }
                self.proximo(agora);
            }
            Passo::SairDaTv => {
                app.sair_da_tv(tela);
                self.proximo(agora);
            }
            Passo::Tv => {
                app.abrir_tv(tela);
                self.proximo(agora);
            }
            Passo::Tecla(tecla) => {
                self.tecla = Some(tecla);
                self.proximo(agora);
            }
            Passo::Fim => {
                anotar(&format!("fim em {:.0} s", self.comecou.elapsed().as_secs_f32()));
                motor().sair();
                self.passos.clear();
            }
        }
        tela.request_repaint();
    }

    fn proximo(&mut self, agora: Instant) {
        self.passos.pop_front();
        self.desde = agora;
    }

    fn resumir(&mut self, nome: &str) {
        let resumo = |lista: &mut Vec<f32>| {
            lista.sort_by(f32::total_cmp);
            let em = |parte: f32| lista.get(((lista.len() as f32 - 1.0) * parte) as usize).copied().unwrap_or(0.0);
            format!("meio {:.1} ms, 95% até {:.1} ms, 99% até {:.1} ms, pior {:.1} ms", em(0.5), em(0.95), em(0.99), em(1.0))
        };
        let quantos = self.intervalos.len();
        let total: f32 = self.intervalos.iter().sum();
        anotar(&format!("rolar {nome}: {quantos} quadros, {:.0} por segundo; entre quadros: {}; conta: {}", quantos as f32 / (total / 1000.0).max(0.001), resumo(&mut self.intervalos), resumo(&mut self.contas)));
        self.intervalos.clear();
        self.contas.clear();
    }
}

fn guardar(foto: &egui::ColorImage, caminho: &std::path::Path) {
    let [l, a] = foto.resolution();
    let cores: Vec<u8> = foto.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    if let (Some(foto), Ok(arquivo)) = (image::RgbImage::from_raw(l as u32, a as u32, cores), std::fs::File::create(caminho)) {
        let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(arquivo), 90).encode_image(&foto);
    }
}

/// Memória só deste programa e de tudo que ele abriu.
#[cfg(windows)]
fn memoria(nome: &str) -> String {
    let lista = crate::nucleo::processos::memoria_daqui();
    let total: f64 = lista.iter().map(|(_, m)| m).sum();
    let mut texto = String::new();
    for (programa, m) in lista {
        let _ = write!(texto, "  {programa} {m:.0}");
    }
    format!("memória, {nome}: {total:.0} MB:{texto}")
}

/// É o processo que mostra a pasta deste AppImage?
#[cfg(not(windows))]
fn leitor_deste(pid: u32) -> bool {
    let appimage = std::env::var("APPIMAGE").unwrap_or_default();
    !appimage.is_empty() && std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| e.to_string_lossy() == appimage)
}

/// Memória (PSS) deste programa e de tudo que ele abriu.
#[cfg(not(windows))]
fn memoria(nome: &str) -> String {
    let mut pais = Vec::new();
    for item in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = item.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(texto) = std::fs::read_to_string(item.path().join("stat")) else { continue };
        // "pid (nome com espaços) S pai …"
        let Some((antes, depois)) = texto.rsplit_once(") ") else { continue };
        let pai = depois.split(' ').nth(1).and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
        pais.push((pid, pai, antes.split_once('(').map_or("", |(_, n)| n).to_string()));
    }
    let mut meus = vec![std::process::id()];
    // O AppImage deixa outro processo, que lê o arquivo compactado.
    for (pid, ..) in &pais {
        // Com outra Medusa aberta, só conta o que é deste passeio.
        if separado() && !leitor_deste(*pid) {
            continue;
        }
        let programa = std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ["/medusa", "/medusa-x86_64.appimage"].iter().any(|n| programa.ends_with(n)) && !meus.contains(pid) {
            meus.push(*pid);
        }
    }
    let mut i = 0;
    while i < meus.len() {
        let deste = meus[i];
        let filhos: Vec<u32> = pais.iter().filter(|(pid, pai, _)| *pai == deste && !meus.contains(pid)).map(|(pid, ..)| *pid).collect();
        meus.extend(filhos);
        i += 1;
    }
    let mut total = 0.0;
    let mut texto = String::new();
    for pid in meus {
        let Ok(mapa) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) else { continue };
        let campo = |qual: &str| mapa.lines().find(|l| l.starts_with(qual)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0;
        let pss = campo("Pss:");
        total += pss;
        let programa = pais.iter().find(|(p, ..)| *p == pid).map_or("", |(_, _, n)| n);
        let _ = write!(texto, "  {programa} {pss:.0} (anônima {:.0}, arquivos {:.0}, compartilhada {:.0})", campo("Pss_Anon:"), campo("Pss_File:"), campo("Pss_Shmem:"));
    }
    format!("memória, {nome}: {total:.0} MB:{texto}")
}

/// Só na versão de desenvolvimento: um roteiro roda ao lado de outra Medusa aberta, sem chamá-la nem fechá-la.
pub fn com_roteiro() -> bool {
    cfg!(debug_assertions) && std::env::var_os("MEDUSA_ROTEIRO").is_some()
}

/// Só na versão de desenvolvimento: os dados são uma cópia dos de outra Medusa, e os downloads dela não continuam aqui.
pub fn copia() -> bool {
    cfg!(debug_assertions) && std::env::var_os("MEDUSA_COPIA").is_some()
}

/// Segue um roteiro (MEDUSA_ROTEIRO=<arquivo>): em cada linha, os segundos a esperar, o canal e os argumentos.
pub fn roteiro() {
    let Some(texto) = std::env::var("MEDUSA_ROTEIRO").ok().and_then(|a| std::fs::read_to_string(a).ok()) else { return };
    for linha in texto.lines().filter(|l| !l.trim().is_empty()) {
        let mut p = linha.splitn(3, ' ');
        let espera = p.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        std::thread::sleep(std::time::Duration::from_secs_f64(espera));
        let (canal, args) = (p.next().unwrap_or(""), p.next().unwrap_or("[]"));
        if canal == "download" {
            let d = crate::nucleo::banco::pegar("downloads", args);
            eprintln!("ROTEIRO {args}: {} fila={} {:.3} {} de {} em {} extraindo={} erro={}", d["status"], d["queued"], d["progress"].as_f64().unwrap_or(0.0), d["bytesDownloaded"], d["fileSize"], d["folderName"], d["extracting"], d["error"]);
            continue;
        }
        if canal == "links" {
            let a: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
            let (meio, uri) = (a[0].as_i64().unwrap_or(-1), a[1].as_str().unwrap_or(""));
            let daqui = crate::nucleo::downloads::links(&serde_json::json!({ "downloader": meio, "uri": uri }), &|| true);
            eprintln!("LINKS {meio} {uri}: {daqui:?}");
            continue;
        }
        if canal == "sair" {
            eprintln!("ROTEIRO fim");
            return crate::motor::motor().sair();
        }
        if canal == "jogar" {
            crate::nucleo::abrir::pelo_atalho(crate::motor::motor(), args);
            eprintln!("ROTEIRO jogar {args}");
            continue;
        }
        if canal == "memoria" {
            eprintln!("{}", memoria(args));
            continue;
        }
        if canal == "limpar" {
            for (chave, d) in crate::nucleo::banco::todos("downloads") {
                let r = crate::motor::motor().esperar("cancelGameDownload", serde_json::json!([d["shop"].clone(), d["objectId"].clone()]));
                eprintln!("ROTEIRO tirou {chave}: {r:?}");
            }
            continue;
        }
        // "&canal": segue sem esperar a resposta.
        if let Some(canal) = canal.strip_prefix('&') {
            let (canal, args) = (canal.to_string(), serde_json::from_str(args).unwrap_or_default());
            std::thread::spawn(move || {
                let r = crate::motor::motor().esperar(&canal, args);
                eprintln!("ROTEIRO &{canal}: {r:?}");
            });
            continue;
        }
        let antes = Instant::now();
        let r = crate::motor::motor().esperar(canal, serde_json::from_str(args).unwrap_or_default());
        eprintln!("ROTEIRO {canal} ({} ms): {}", antes.elapsed().as_millis(), format!("{r:?}").chars().take(1200).collect::<String>());
    }
    eprintln!("ROTEIRO fim");
}

/// `--sites <meio> <endereço> [pasta]`: acha o link num site de verdade e, com uma pasta, baixa o arquivo.
#[cfg(debug_assertions)]
pub fn sites() {
    use crate::nucleo::downloads::{http, sites};
    let args: Vec<String> = std::env::args().skip_while(|a| a != "--sites").skip(1).collect();
    let achado = sites::achar(args[0].parse().unwrap_or(-1), &args[1], &|| true);
    println!("{achado:?}");
    if let (Ok(partes), Some(pasta)) = (achado, args.get(2)) {
        let b = http::Baixada::comecar(pasta.into(), partes, || Err("sem outro link".into()), |l| Ok(l.into()));
        for _ in 0..240 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if b.situacao().fase != http::Fase::Baixando {
                break;
            }
        }
        b.parar();
        println!("{:?}", b.situacao());
    }
}

/// `--pistas <arquivo>`: uma lista de [título, programa]; escreve o que se acha do nome de cada um.
#[cfg(debug_assertions)]
pub fn pistas() {
    let lista: Vec<(String, String)> = serde_json::from_slice(&std::fs::read(std::env::args().nth(2).unwrap()).unwrap()).unwrap();
    for (titulo, programa) in lista {
        println!("{}", crate::nucleo::pistas::em_json(&titulo, &programa));
    }
}
