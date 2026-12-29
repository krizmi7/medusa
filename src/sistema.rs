//! O que depende do sistema: abrir pastas e links, diálogos de arquivo, avisos e cópia única.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::ingles::tr;
use crate::motor::{registrar, Motor};

/// Variáveis que o AppImage cria. Os jogos e programas abertos daqui não as recebem.
const DO_APPIMAGE: [&str; 4] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

pub fn ambiente_original(comando: &mut Command) {
    if std::env::var_os("APPIMAGE").is_some() {
        for nome in DO_APPIMAGE {
            comando.env_remove(nome);
        }
    }
}

/// Abre um ajudante que não sobrevive à Medusa: se ela cair, o sistema o encerra. Quem abre é uma linha que vive tanto quanto
/// a Medusa, porque para o sistema o "dono" é a linha, e não o programa.
pub fn abrir_junto(comando: Command) -> std::io::Result<std::process::Child> {
    abrir_junto_com(comando, libc::SIGTERM)
}

/// `sinal`: como o sistema o encerra. Nem todo programa obedece ao pedido educado.
pub fn abrir_junto_com(mut comando: Command, sinal: i32) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    type Pedido = (Command, mpsc::Sender<std::io::Result<std::process::Child>>);
    static FILA: OnceLock<Mutex<mpsc::Sender<Pedido>>> = OnceLock::new();
    unsafe {
        comando.pre_exec(move || {
            libc::prctl(libc::PR_SET_PDEATHSIG, sinal);
            Ok(())
        });
    }
    let fila = FILA.get_or_init(|| {
        let (fila, pedidos) = mpsc::channel::<Pedido>();
        std::thread::spawn(move || {
            while let Ok((mut c, volta)) = pedidos.recv() {
                let _ = volta.send(c.spawn());
            }
        });
        Mutex::new(fila)
    });
    let (volta, espera) = mpsc::channel();
    let parou = || std::io::Error::other("não foi possível abrir o ajudante");
    fila.lock().unwrap().send((comando, volta)).map_err(|_| parou())?;
    espera.recv().map_err(|_| parou())?
}

/// Programa que continua aberto depois da Medusa: não herda os arquivos abertos por ela (um deles mantém o AppImage
/// montado em /tmp).
fn independente(comando: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        comando.pre_exec(|| {
            for arquivo in 3..1024 {
                libc::fcntl(arquivo, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            Ok(())
        });
    }
}

fn soltar(mut comando: Command) -> Result<(), String> {
    ambiente_original(&mut comando);
    independente(&mut comando);
    comando.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut filho = comando.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

/// Um jogo (ou o que o abre): continua aberto se a Medusa fechar. A saída dele vai para o arquivo, se vier um.
pub fn abrir_programa(mut comando: Command, saida: Option<std::fs::File>) -> Result<std::process::Child, String> {
    use std::os::unix::process::CommandExt;
    ambiente_original(&mut comando);
    independente(&mut comando);
    unsafe {
        comando.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    comando.stdin(Stdio::null());
    match saida {
        Some(arquivo) => comando.stdout(arquivo.try_clone().map_err(|e| e.to_string())?).stderr(arquivo),
        None => comando.stdout(Stdio::null()).stderr(Stdio::null()),
    };
    comando.spawn().map_err(|e| e.to_string())
}

pub fn abrir(alvo: &str) -> Result<(), String> {
    if alvo.is_empty() {
        return Err("nada para abrir".into());
    }
    let mut comando = Command::new("xdg-open");
    comando.arg(alvo);
    if let Some(casa) = std::env::var_os("HOME") {
        comando.current_dir(casa);
    }
    soltar(comando).map_err(|e| format!("xdg-open: {e}"))
}

/// Move um arquivo para a Lixeira do sistema, de onde dá para restaurar.
pub fn para_a_lixeira(arquivo: &Path) -> std::io::Result<()> {
    let casa = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    let lixeira = casa.ok_or(std::io::ErrorKind::NotFound)?.join("Trash");
    na_lixeira(arquivo, &lixeira)
}

fn na_lixeira(arquivo: &Path, lixeira: &Path) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::DirBuilderExt;
    for pasta in ["files", "info"] {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(lixeira.join(pasta))?;
    }
    let nome = arquivo.file_name().ok_or(std::io::ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
    let mut agora: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        libc::localtime_r(&t, &mut agora);
    }
    let quando = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", agora.tm_year + 1900, agora.tm_mon + 1, agora.tm_mday, agora.tm_hour, agora.tm_min, agora.tm_sec);
    for n in 1..1000 {
        let livre = if n == 1 { nome.clone() } else { format!("{n}.{nome}") };
        // Criar o recado primeiro reserva o nome.
        let recado = lixeira.join("info").join(format!("{livre}.trashinfo"));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&recado) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let caminho = percent_encoding::utf8_percent_encode(&arquivo.to_string_lossy(), CAMINHO).to_string();
        let r = f.write_all(format!("[Trash Info]\nPath={caminho}\nDeletionDate={quando}\n").as_bytes()).and_then(|_| {
            let destino = lixeira.join("files").join(&livre);
            if destino.exists() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { std::fs::rename(arquivo, destino) }
        });
        if r.is_err() {
            let _ = std::fs::remove_file(&recado);
        }
        return r;
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

pub fn mostrar_na_pasta(alvo: &str) -> Result<(), String> {
    let caminho = Path::new(alvo);
    let endereco = format!("file://{}", percent_encoding::utf8_percent_encode(alvo, CAMINHO));
    let pelo_gerenciador = zbus::blocking::Connection::session().and_then(|c| {
        c.call_method(Some("org.freedesktop.FileManager1"), "/org/freedesktop/FileManager1", Some("org.freedesktop.FileManager1"), "ShowItems", &(vec![endereco], ""))
    });
    if pelo_gerenciador.is_ok() {
        return Ok(());
    }
    let pasta = if caminho.is_dir() { caminho } else { caminho.parent().unwrap_or(caminho) };
    abrir(&pasta.to_string_lossy())
}

pub const CAMINHO: &percent_encoding::AsciiSet =
    &percent_encoding::CONTROLS.add(b' ').add(b'"').add(b'#').add(b'%').add(b'<').add(b'>').add(b'?').add(b'`').add(b'{').add(b'}');

/// A nova espera esta terminar de fechar: senão ela acharia que já há uma aberta.
pub fn reabrir(programa: &Path) {
    let mut comando = Command::new(programa);
    comando.env(DEPOIS_DE, std::process::id().to_string());
    let _ = soltar(comando);
}

const DEPOIS_DE: &str = "MEDUSA_DEPOIS_DE";

// ---- arquivos ------------------------------------------------------------------------------------

fn seletor(args: &Value) -> rfd::FileDialog {
    let mut seletor = rfd::FileDialog::new();
    if let Some(titulo) = args["title"].as_str().filter(|t| !t.is_empty()) {
        seletor = seletor.set_title(tr(titulo));
    }
    for filtro in args["filters"].as_array().into_iter().flatten() {
        // No Linux o nome diferencia maiúsculas: sem isto, "JOGO.EXE" não aparece na lista.
        let finais: Vec<String> = filtro["extensions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|e| e.trim_start_matches('.'))
            .flat_map(|e| [e.to_string(), e.to_uppercase()])
            .collect();
        if !finais.is_empty() {
            seletor = seletor.add_filter(filtro["name"].as_str().unwrap_or("Arquivos"), &finais);
        }
    }
    if let Some(inicial) = args["defaultPath"].as_str().filter(|t| !t.is_empty()).map(PathBuf::from) {
        if inicial.is_dir() {
            seletor = seletor.set_directory(&inicial);
        } else {
            if let Some(pasta) = inicial.parent().filter(|p| p.is_dir()) {
                seletor = seletor.set_directory(pasta);
            }
            if let Some(nome) = inicial.file_name() {
                seletor = seletor.set_file_name(nome.to_string_lossy());
            }
        }
    }
    seletor
}

/// Só nas compilações de teste: o arquivo MEDUSA_ESCOLHA diz o caminho que a pessoa "escolheu".
fn escolha_de_teste() -> Option<String> {
    let arquivo = cfg!(debug_assertions).then(|| std::env::var("MEDUSA_ESCOLHA").ok())??;
    std::fs::read_to_string(arquivo).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn escolher(args: &Value) -> Value {
    if let Some(caminho) = escolha_de_teste() {
        return json!({ "canceled": false, "filePaths": [caminho] });
    }
    let tem = |nome: &str| args["properties"].as_array().is_some_and(|l| l.iter().any(|p| p == nome));
    let seletor = seletor(args);
    let escolhidos: Vec<PathBuf> = if tem("openDirectory") {
        seletor.pick_folder().into_iter().collect()
    } else if tem("multiSelections") {
        seletor.pick_files().unwrap_or_default()
    } else {
        seletor.pick_file().into_iter().collect()
    };
    let lista: Vec<String> = escolhidos.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    json!({ "canceled": lista.is_empty(), "filePaths": lista })
}

pub fn salvar(args: &Value) -> Value {
    if let Some(caminho) = escolha_de_teste() {
        return json!({ "canceled": false, "filePath": caminho });
    }
    match seletor(args).save_file() {
        Some(caminho) => json!({ "canceled": false, "filePath": caminho.to_string_lossy() }),
        None => json!({ "canceled": true }),
    }
}

// ---- avisos --------------------------------------------------------------------------------------

pub fn notificar(motor: Arc<Motor>, args: &Value) {
    let texto = |chave: &str| args[chave].as_str().unwrap_or("").to_string();
    let mut aviso = notify_rust::Notification::new();
    aviso.appname("Medusa").summary(&tr(&texto("title"))).body(&tr(&texto("body")));
    let icone = texto("icon");
    if icone.starts_with('/') {
        aviso.icon(&icone);
    }
    aviso.action("default", &tr("Abrir"));
    match aviso.show() {
        Ok(aberto) => aberto.wait_for_action(|acao| {
            if acao == "default" {
                motor.mostrar();
            }
        }),
        Err(erro) => registrar(&format!("aviso não mostrado: {erro}")),
    }
}

/// Impede o descanso de tela enquanto um jogo usa controle ou um download está em andamento.
pub fn manter_acordado(quem: &'static str, ligado: bool) {
    static QUEM: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let ligado = {
        let mut lista = QUEM.lock().unwrap();
        let antes = !lista.is_empty();
        lista.retain(|q| *q != quem);
        if ligado {
            lista.push(quem);
        }
        if antes == !lista.is_empty() {
            return;
        }
        !antes
    };
    // O sistema pode demorar a responder, e quem chama é a conversa com o motor, que não pode parar.
    static FILA: OnceLock<Mutex<mpsc::Sender<bool>>> = OnceLock::new();
    let fila = FILA.get_or_init(|| {
        let (fila, pedidos) = mpsc::channel();
        std::thread::spawn(move || {
            let mut pedido = None;
            while let Ok(ligado) = pedidos.recv() {
                pedir_para_ficar_acordado(&mut pedido, ligado);
            }
        });
        Mutex::new(fila)
    });
    let _ = fila.lock().unwrap().send(ligado);
}

fn pedir_para_ficar_acordado(pedido: &mut Option<(zbus::blocking::Connection, u32)>, ligado: bool) {
    const NOME: &str = "org.freedesktop.ScreenSaver";
    const CAMINHO: &str = "/org/freedesktop/ScreenSaver";
    if ligado && pedido.is_none() {
        let novo = zbus::blocking::Connection::session().and_then(|c| {
            let resposta = c.call_method(Some(NOME), CAMINHO, Some(NOME), "Inhibit", &("Medusa", "Jogo ou download em andamento"))?;
            let codigo: u32 = resposta.body().deserialize()?;
            Ok((c, codigo))
        });
        *pedido = novo.ok();
    } else if !ligado {
        if let Some((c, codigo)) = pedido.take() {
            let _ = c.call_method(Some(NOME), CAMINHO, Some(NOME), "UnInhibit", &codigo);
        }
    }
}

// ---- uma Medusa de cada vez ----------------------------------------------------------------------
// O banco só aceita uma. O nome no D-Bus é o mesmo que a Medusa até a 1.4 usa (tauri-plugin-single-instance), então cada uma
// sabe quando a outra está aberta. Abrir de novo a mesma Medusa mostra a que já está aberta; abrir outra versão a substitui.

const NOME: &str = "org.medusa.launcher.SingleInstance";
const CAMINHO_DBUS: &str = "/org/medusa/launcher/SingleInstance";
const INTERFACE: &str = "org.SingleInstance.DBus";

struct Recepcao;

/// Qual Medusa é esta: a versão e a data do arquivo, para notar um arquivo trocado sem mudar a versão.
fn esta() -> String {
    static ESTA: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let arquivo = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok());
        let data = arquivo.and_then(|a| std::fs::metadata(a).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
        format!("{}/{data}", env!("CARGO_PKG_VERSION"))
    });
    ESTA.clone()
}

#[zbus::interface(name = "org.SingleInstance.DBus")]
impl Recepcao {
    /// As Medusas até a 1.4 e as de teste não respondem isto.
    fn qual(&self) -> String {
        esta()
    }

    fn execute_callback(&mut self, argv: Vec<String>, _cwd: String) {
        let motor = crate::motor::motor();
        if argv.iter().any(|a| a == "--quit") {
            motor.sair();
        } else if let Some(chave) = crate::nucleo::abrir::link_de_jogo(&argv) {
            std::thread::spawn(move || crate::nucleo::abrir::pelo_atalho(motor, &chave));
        } else {
            motor.mostrar();
        }
    }
}

pub enum Lugar {
    /// Só esta está aberta. A ligação precisa continuar viva.
    Livre(Option<zbus::blocking::Connection>),
    /// Já havia uma Medusa aberta: ela recebeu o pedido.
    Entregue,
    /// A outra Medusa está aberta e não fechou.
    Ocupado,
}

fn dono(ligacao: &zbus::blocking::Connection) -> Option<String> {
    let resposta = ligacao
        .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetConnectionUnixProcessID", &NOME)
        .ok()?;
    let pid: u32 = resposta.body().deserialize().ok()?;
    let programa = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(programa.file_name()?.to_string_lossy().into_owned())
}

/// Há uma Medusa aberta, seja qual for?
pub fn ha_outra() -> bool {
    zbus::blocking::Connection::session().is_ok_and(|l| dono(&l).is_some())
}

fn chamar(ligacao: &zbus::blocking::Connection, args: Vec<String>) -> bool {
    ligacao.call_method(Some(NOME), CAMINHO_DBUS, Some(INTERFACE), "ExecuteCallback", &(args, "/")).is_ok()
}

pub fn tomar_lugar() -> Lugar {
    esta();
    let inicio = Instant::now();
    if let Some(antiga) = std::env::var(DEPOIS_DE).ok().filter(|p| p.bytes().all(|b| b.is_ascii_digit())) {
        unsafe { std::env::remove_var(DEPOIS_DE) };
        while Path::new(&format!("/proc/{antiga}")).exists() && inicio.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let mut pediu = false;
    loop {
        let tentativa = zbus::blocking::connection::Builder::session()
            .and_then(|b| b.name(NOME))
            .map(|b| b.replace_existing_names(false).allow_name_replacements(false))
            .and_then(|b| b.serve_at(CAMINHO_DBUS, Recepcao))
            .and_then(|b| b.build());
        match tentativa {
            Ok(ligacao) => return Lugar::Livre(Some(ligacao)),
            Err(zbus::Error::NameTaken) => {}
            // Sem D-Bus: segue, e o próprio banco recusa uma segunda cópia.
            Err(_) => return Lugar::Livre(None),
        }
        let Ok(ligacao) = zbus::blocking::Connection::session() else { return Lugar::Livre(None) };
        let args: Vec<String> = std::env::args().collect();
        let qual = ligacao.call_method(Some(NOME), CAMINHO_DBUS, Some(INTERFACE), "Qual", &()).ok().and_then(|r| r.body().deserialize::<String>().ok());
        if qual.is_some_and(|q| q == esta()) {
            chamar(&ligacao, args);
            return Lugar::Entregue;
        }
        // Outra versão: fecha pelo caminho normal, que espera os saves em andamento.
        if !pediu {
            pediu = chamar(&ligacao, vec!["Medusa".into(), "--quit".into()]);
        }
        if inicio.elapsed() > Duration::from_secs(65) {
            return Lugar::Ocupado;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// `--quit`: pede para a Medusa aberta fechar.
pub fn pedir_saida() {
    if let Ok(ligacao) = zbus::blocking::Connection::session() {
        chamar(&ligacao, vec!["Medusa".into(), "--quit".into()]);
    }
}

/// Devolve ao sistema a sobra do malloc e as partes dos programas (o nosso e o driver de vídeo) que só serviram para
/// abrir. O que ainda for usado volta sozinho do arquivo. Só mexe em pedaços que nunca foram alterados na memória.
pub fn soltar_memoria() {
    unsafe { libc::malloc_trim(0) };
    let Ok(mapa) = std::fs::read_to_string("/proc/self/smaps") else { return };
    let mut pedaco: Option<(usize, usize)> = None;
    for linha in mapa.lines() {
        let mut campos = linha.split_ascii_whitespace();
        let Some(primeiro) = campos.next() else { continue };
        let faixa = primeiro.split_once('-').and_then(|(a, b)| Some((usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?)));
        if let Some(faixa) = faixa {
            let permissoes = campos.next().unwrap_or("");
            let arquivo = campos.nth(3).unwrap_or("");
            // As placas de vídeo aparecem em /dev: nelas não se mexe.
            pedaco = (matches!(permissoes, "r-xp" | "r--p") && arquivo.starts_with('/') && !arquivo.starts_with("/dev/") && !arquivo.starts_with("/memfd")).then_some(faixa);
        } else if primeiro == "Anonymous:" {
            if let (Some((de, ate)), Some("0")) = (pedaco.take(), campos.next()) {
                unsafe { libc::madvise(de as *mut libc::c_void, ate - de, libc::MADV_DONTNEED) };
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn manda_para_a_lixeira() {
        let base = std::env::temp_dir().join(format!("medusa-lixeira-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let (arquivo, lixeira) = (base.join("client secret ção.json"), base.join("Trash"));
        for n in ["um", "dois"] {
            std::fs::write(&arquivo, n).unwrap();
            na_lixeira(&arquivo, &lixeira).unwrap();
            assert!(!arquivo.exists());
        }
        // O segundo não toma o lugar do primeiro.
        assert_eq!(std::fs::read_to_string(lixeira.join("files/client secret ção.json")).unwrap(), "um");
        assert_eq!(std::fs::read_to_string(lixeira.join("files/2.client secret ção.json")).unwrap(), "dois");
        let recado = std::fs::read_to_string(lixeira.join("info/client secret ção.json.trashinfo")).unwrap();
        assert!(recado.starts_with("[Trash Info]\nPath=/") && recado.contains("client%20secret%20%C3%A7%C3%A3o.json\nDeletionDate=2"), "{recado}");
        // O que não existe não deixa recado.
        assert!(na_lixeira(&arquivo, &lixeira).is_err());
        assert_eq!(std::fs::read_dir(lixeira.join("info")).unwrap().count(), 2);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
