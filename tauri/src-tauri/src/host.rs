//! Ligação entre o Medusa.exe e o processo principal da Medusa (Node.js).
//!
//! O Medusa.exe abre um socket TCP em 127.0.0.1 (porta escolhida pelo sistema), inicia
//! `runtime\node.exe resources\app\main.mjs` com os dados de inicialização em MEDUSA_BOOT e espera
//! a conexão. Depois disso troca mensagens JSON, uma por linha (ver tauri/shim/electron-main.cjs).

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::boot::Boot;
use crate::{dialogs, native, tray, windows};

pub struct Host {
    pub app: AppHandle,
    pub boot: Boot,
    pub browser_args: String,
    pub init_script: String,
    /// Fila para a thread "medusa-envio": quem chama `send` (muitas vezes a thread das janelas) nunca
    /// espera pelo socket, mesmo com o processo principal ocupado.
    writer: Mutex<Option<mpsc::Sender<String>>>,
    pending: Mutex<HashMap<u64, tokio::sync::oneshot::Sender<Result<Value, String>>>>,
    next_id: AtomicU64,
    pub exiting: AtomicBool,
    pub node_connected: AtomicBool,
    child: Mutex<Option<Child>>,
}

static HOST: OnceLock<Host> = OnceLock::new();

pub fn host() -> Option<&'static Host> {
    HOST.get()
}

pub fn log(message: &str) {
    let line = format!("[{}] {}\n", timestamp(), message);
    if let Some(host) = host() {
        let dir = host.boot.logs_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.join("medusa-host.txt")) {
            let _ = file.write_all(line.as_bytes());
        }
    }
    let _ = std::io::stderr().write_all(line.as_bytes());
}

fn timestamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{now}")
}

fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..4u64 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(i ^ std::process::id() as u64);
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

impl Host {
    /// Envia uma mensagem ao processo principal (ignorada se ele já saiu).
    pub fn send(&self, message: &Value) {
        let mut line = message.to_string();
        line.push('\n');
        let mut writer = self.writer.lock().unwrap();
        if let Some(queue) = writer.as_ref() {
            if queue.send(line).is_err() {
                *writer = None;
            }
        }
    }

    pub fn event(&self, kind: &str, mut payload: Value) {
        if let Some(object) = payload.as_object_mut() {
            object.insert("t".into(), json!("event"));
            object.insert("kind".into(), json!(kind));
        }
        self.send(&payload);
    }

    pub fn ret(&self, id: u64, result: Result<Value, String>) {
        if id == 0 {
            if let Err(error) = result {
                log(&format!("falha sem resposta: {error}"));
            }
            return;
        }
        match result {
            Ok(value) => self.send(&json!({ "t": "ret", "id": id, "ok": true, "v": value })),
            Err(error) => self.send(&json!({ "t": "ret", "id": id, "ok": false, "e": error })),
        }
    }

    /// Pedido da interface (ipcRenderer.invoke) → processo principal → resposta.
    pub async fn invoke(&self, label: &str, channel: String, args: Value) -> Result<Value, String> {
        if !self.node_connected.load(Ordering::SeqCst) {
            return Err("o processo principal da Medusa não está em execução".into());
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        self.send(&json!({ "t": "invoke", "id": id, "w": label, "ch": channel, "args": args }));
        match rx.await {
            Ok(result) => result,
            Err(_) => Err("o processo principal da Medusa foi encerrado".into()),
        }
    }

    fn fail_pending(&self) {
        let pending: Vec<_> = self.pending.lock().unwrap().drain().collect();
        for (_, tx) in pending {
            let _ = tx.send(Err("o processo principal da Medusa foi encerrado".into()));
        }
    }
}

/// Inicia o processo principal e a ligação. Chamado no `setup` do Tauri.
pub fn start(app: &AppHandle, boot: Boot) -> Result<(), String> {
    let init_script = std::fs::read_to_string(boot.init_script_path()).unwrap_or_else(|error| {
        let _ = writeln!(std::io::stderr(), "medusa-init.js não encontrado: {error}");
        String::new()
    });
    let state = Host {
        app: app.clone(),
        browser_args: boot.browser_args(),
        boot,
        init_script,
        writer: Mutex::new(None),
        pending: Mutex::new(HashMap::new()),
        next_id: AtomicU64::new(1),
        exiting: AtomicBool::new(false),
        node_connected: AtomicBool::new(false),
        child: Mutex::new(None),
    };
    if HOST.set(state).is_err() {
        return Err("Medusa: ligação iniciada duas vezes".into());
    }
    let host = host().unwrap();
    log(&format!(
        "Medusa {} (Tauri) — dados em {} {}{}",
        app.package_info().version,
        host.boot.user_data.display(),
        if host.boot.portable { "(portátil)" } else { "" },
        if host.boot.lite { " — Modo Lite" } else { "" }
    ));

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("socket local: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = random_token();

    let boot_json = boot_payload(app, host, port, &token);
    spawn_node(host, &boot_json)?;

    std::thread::Builder::new()
        .name("medusa-node".into())
        .spawn(move || accept_loop(listener, token))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn path_string(path: Result<std::path::PathBuf, tauri::Error>) -> Value {
    match path {
        Ok(p) => json!(p.to_string_lossy()),
        Err(_) => Value::Null,
    }
}

fn boot_payload(app: &AppHandle, host: &Host, port: u16, token: &str) -> String {
    let resolver = app.path();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    json!({
        "port": port,
        "token": token,
        "exe": host.boot.exe.to_string_lossy(),
        "resources": host.boot.resources.to_string_lossy(),
        "appPath": host.boot.resources.join("app").to_string_lossy(),
        "version": app.package_info().version.to_string(),
        "name": "Medusa",
        "isPackaged": !host.boot.dev,
        "argv": argv,
        "paths": {
            "userData": host.boot.user_data.to_string_lossy(),
            "appData": path_string(resolver.data_dir()),
            "home": path_string(resolver.home_dir()),
            "temp": path_string(resolver.temp_dir()),
            "downloads": path_string(resolver.download_dir()),
            "documents": path_string(resolver.document_dir()),
            "desktop": path_string(resolver.desktop_dir()),
            "pictures": path_string(resolver.picture_dir()),
            "videos": path_string(resolver.video_dir()),
            "music": path_string(resolver.audio_dir()),
        },
        "displays": windows::displays(app),
    })
    .to_string()
}

fn spawn_node(host: &Host, boot_json: &str) -> Result<(), String> {
    let logs = host.boot.logs_dir();
    let _ = std::fs::create_dir_all(&logs);
    let log_path = logs.join("main-process.txt");
    if std::fs::metadata(&log_path).map(|m| m.len() > 4 * 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&log_path, logs.join("main-process.old.txt"));
    }
    let stdout = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| e.to_string())?;
    let stderr = stdout.try_clone().map_err(|e| e.to_string())?;

    let node = host.boot.node_path();
    let script = host.boot.main_script();
    log(&format!("iniciando {} {}", node.display(), script.display()));

    let mut command = Command::new(&node);
    // Os mapas de código ocupavam ~25 MB só para traduzir as linhas dos erros: ficam para quem abre com
    // as ferramentas de desenvolvedor (medusa-devtools.txt).
    if host.boot.devtools {
        command.arg("--enable-source-maps");
    }
    command
        // Área de objetos novos menor: devolve a memória da abertura em vez de guardá-la para depois.
        .arg("--max-semi-space-size=8")
        .arg(&script)
        .current_dir(&host.boot.exe_dir)
        .env("MEDUSA_BOOT", boot_json)
        .env("NODE_OPTIONS", "")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command
        .spawn()
        .map_err(|e| format!("não foi possível iniciar {}: {e}", node.display()))?;
    *host.child.lock().unwrap() = Some(child);
    Ok(())
}

/// Espera o processo principal se conectar e se identificar. Conexões de outros programas (sem o token,
/// ou que não dizem nada) são descartadas e a espera continua.
fn accept_node(host: &Host, listener: &TcpListener, token: &str) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    // 60 s cobre PCs lentos e antivírus examinando o node.exe.
    const LIMIT: Duration = Duration::from_secs(60);
    let _ = listener.set_nonblocking(true);
    let started = std::time::Instant::now();
    loop {
        if started.elapsed() > LIMIT || child_exited(host) {
            return Err("o processo principal não iniciou".into());
        }
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(e) => return Err(format!("socket: {e}")),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut reader = BufReader::new(stream);
        // Primeira linha: {"t":"hello","token":...}
        let mut first = String::new();
        let hello: Value = match reader.read_line(&mut first) {
            Ok(_) => serde_json::from_str(first.trim()).unwrap_or(Value::Null),
            Err(_) => Value::Null,
        };
        if hello.get("token").and_then(Value::as_str) != Some(token) {
            log("conexão local recusada (sem o token)");
            continue;
        }
        // O limite vale só para a identificação. No Windows ele pertence a cada cópia do socket: tem de
        // sair daqui ANTES de duplicar, senão 5 s de silêncio derrubariam a ligação.
        reader.get_ref().set_read_timeout(None).map_err(|e| format!("socket: {e}"))?;
        let writer = reader.get_ref().try_clone().map_err(|e| format!("socket: {e}"))?;
        return Ok((writer, reader));
    }
}

fn accept_loop(listener: TcpListener, token: String) {
    let host = host().unwrap();
    let (mut stream, mut reader) = match accept_node(host, &listener, &token) {
        Ok(connection) => connection,
        Err(reason) => {
            node_failed(host, &reason);
            return;
        }
    };
    drop(listener);

    let (queue, outgoing) = mpsc::channel::<String>();
    let sender = std::thread::Builder::new().name("medusa-envio".into()).spawn(move || {
        while let Ok(line) = outgoing.recv() {
            if stream.write_all(line.as_bytes()).is_err() {
                break;
            }
        }
    });
    if let Err(error) = sender {
        node_failed(host, &format!("thread de envio: {error}"));
        return;
    }
    *host.writer.lock().unwrap() = Some(queue);
    host.node_connected.store(true, Ordering::SeqCst);
    log("processo principal conectado");
    host.event("ready", json!({ "displays": windows::displays(&host.app) }));

    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(message) => dispatch(host, message),
                    Err(error) => log(&format!("mensagem inválida do processo principal: {error}")),
                }
            }
        }
    }

    host.node_connected.store(false, Ordering::SeqCst);
    *host.writer.lock().unwrap() = None;
    host.fail_pending();
    if host.exiting.load(Ordering::SeqCst) {
        return;
    }
    node_failed(host, "o processo principal foi encerrado inesperadamente");
}

fn wait_child_exit(host: &Host, timeout: Duration) {
    let started = std::time::Instant::now();
    while started.elapsed() < timeout {
        if child_exited(host) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(child) = host.child.lock().unwrap().as_mut() {
        let _ = child.kill();
    }
}

fn child_exited(host: &Host) -> bool {
    let mut guard = host.child.lock().unwrap();
    match guard.as_mut() {
        Some(child) => matches!(child.try_wait(), Ok(Some(_))),
        None => true,
    }
}

fn node_failed(host: &Host, reason: &str) {
    log(&format!("ERRO: {reason}"));
    if host.exiting.swap(true, Ordering::SeqCst) {
        return;
    }
    let logs = host.boot.logs_dir();
    dialogs::error_box(
        &host.app,
        "Medusa",
        &format!(
            "A Medusa precisou fechar: {reason}.\n\nOs registros ficam em:\n{}\n(main-process.txt e medusa-host.txt)",
            logs.display()
        ),
    );
    host.app.exit(1);
}

/// Mensagens vindas do processo principal.
fn dispatch(host: &'static Host, message: Value) {
    match message.get("t").and_then(Value::as_str) {
        Some("reply") => {
            let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
            let sender = host.pending.lock().unwrap().remove(&id);
            if let Some(tx) = sender {
                let result = if message.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    Ok(message.get("v").cloned().unwrap_or(Value::Null))
                } else {
                    Err(message.get("e").and_then(Value::as_str).unwrap_or("erro").to_string())
                };
                let _ = tx.send(result);
            }
        }
        Some("send") => {
            let label = message.get("w").and_then(Value::as_str).unwrap_or("");
            let payload = json!({
                "ch": message.get("ch").cloned().unwrap_or(Value::Null),
                "args": message.get("args").cloned().unwrap_or(json!([])),
            });
            windows::deliver(&host.app, label, &payload);
        }
        Some("call") => {
            let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
            let method = message.get("m").and_then(Value::as_str).unwrap_or("").to_string();
            let args = message.get("a").cloned().unwrap_or(Value::Null);
            handle_call(host, id, &method, args);
        }
        _ => {}
    }
}

fn str_arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

fn handle_call(host: &'static Host, id: u64, method: &str, args: Value) {
    let app = &host.app;
    match method {
        // ---- janelas ----
        "win.create" => host.ret(id, windows::create(host, &args)),
        "win.load" => host.ret(id, windows::load(app, &args)),
        "win.op" => host.ret(id, windows::op(host, &args)),
        "win.destroy" => host.ret(id, windows::destroy(app, str_arg(&args, "label"))),
        "win.eval" => host.ret(id, windows::eval(app, &args)),
        "screen.get" => host.ret(id, Ok(windows::displays(app))),

        // ---- bandeja ----
        "tray.create" => host.ret(id, tray::create(app, &args)),
        "tray.menu" => host.ret(id, tray::set_menu(app, &args)),
        "tray.tooltip" => host.ret(id, tray::set_tooltip(app, &args)),
        "tray.icon" => host.ret(id, tray::set_icon(app, &args)),
        "tray.destroy" => host.ret(id, tray::destroy(app, &args)),

        // ---- diálogos (bloqueiam: rodam em outra thread) ----
        "dialog.open" | "dialog.save" | "dialog.message" => {
            let method = method.to_string();
            std::thread::spawn(move || {
                let result = match method.as_str() {
                    "dialog.open" => dialogs::open(host, &args),
                    "dialog.save" => dialogs::save(host, &args),
                    _ => dialogs::message(host, &args),
                };
                host.ret(id, result);
            });
        }
        "dialog.error" => {
            let title = str_arg(&args, "title").to_string();
            let message = str_arg(&args, "message").to_string();
            let app = app.clone();
            std::thread::spawn(move || dialogs::error_box(&app, &title, &message));
            host.ret(id, Ok(Value::Null));
        }

        // ---- sistema ----
        "shell.openExternal" => host.ret(id, native::open_external(app, str_arg(&args, "url"))),
        "shell.openPath" => {
            let target = str_arg(&args, "path").to_string();
            std::thread::spawn(move || {
                let message = native::open_path(&host.app, &target);
                host.ret(id, Ok(json!(message)));
            });
        }
        "shell.showItemInFolder" => host.ret(id, native::show_item_in_folder(app, str_arg(&args, "path"))),
        "shell.trash" => host.ret(id, Err("lixeira não disponível".into())),
        "proc.metrics" => {
            // Toolhelp + GetProcessMemoryInfo: rápido, mas fora da thread do evento por garantia.
            std::thread::spawn(move || host.ret(id, Ok(crate::memory::metrics())));
        }
        "proc.windows" => {
            let exe = str_arg(&args, "exe").to_string();
            std::thread::spawn(move || host.ret(id, Ok(json!(native::window_kind(&exe)))));
        }
        "clipboard.write" => host.ret(id, native::clipboard_write(app, str_arg(&args, "text"))),
        "notify" => host.ret(id, native::notify(app, &args)),
        "power.set" => {
            let display = args.get("display").and_then(Value::as_bool).unwrap_or(false);
            let system = args.get("system").and_then(Value::as_bool).unwrap_or(false);
            native::set_power(display, system);
            host.ret(id, Ok(Value::Null));
        }

        // ---- encerramento ----
        "app.exit" => {
            let code = args.get("code").and_then(Value::as_i64).unwrap_or(0) as i32;
            host.exiting.store(true, Ordering::SeqCst);
            let relaunch = args.get("relaunch").filter(|v| !v.is_null()).cloned();
            log(&format!(
                "encerrando (código {code}){}",
                if relaunch.is_some() { " e reiniciando" } else { "" }
            ));
            native::set_power(false, false);
            host.ret(id, Ok(Value::Null));
            if let Some(relaunch) = relaunch {
                // Espera o Node fechar o banco de dados (LevelDB) antes de abrir a nova instância.
                wait_child_exit(host, Duration::from_secs(5));
                native::relaunch(&host.boot, relaunch.get("args"));
            }
            host.app.exit(code);
        }

        other => host.ret(id, Err(format!("método desconhecido: {other}"))),
    }
}

// ---------------------------------------------------------------------------------------------
// Comandos chamados pela interface
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub async fn ipc_invoke(webview: tauri::WebviewWindow, channel: String, args: Value) -> Result<Value, String> {
    let Some(host) = host() else {
        return Err("Medusa ainda iniciando".into());
    };
    let label = webview.label().to_string();
    static FIRST: AtomicBool = AtomicBool::new(true);
    if FIRST.swap(false, Ordering::SeqCst) {
        log(&format!("interface conectada (janela {label}, primeiro pedido: {channel})"));
    }
    let name = channel.clone();
    let result = host.invoke(&label, channel, args).await;
    if let Err(error) = &result {
        log(&format!("pedido {name} da janela {label} falhou: {error}"));
    }
    result
}

/// Erros de JavaScript da interface (medusa-window.js) vão para medusa-host.txt.
#[tauri::command]
pub fn js_log(webview: tauri::WebviewWindow, message: String) {
    log(&format!(
        "interface ({}): {}",
        webview.label(),
        message.chars().take(2000).collect::<String>()
    ));
}

#[tauri::command]
pub fn ipc_send(webview: tauri::WebviewWindow, channel: String, args: Value) {
    if let Some(host) = host() {
        host.send(&json!({ "t": "ipcsend", "w": webview.label(), "ch": channel, "args": args }));
    }
}

#[tauri::command]
pub fn win_open_url(webview: tauri::WebviewWindow, url: String) {
    if let Some(host) = host() {
        if host.node_connected.load(Ordering::SeqCst) {
            host.event("win-open-url", json!({ "label": webview.label(), "url": url }));
            return;
        }
        let _ = native::open_external(&host.app, &url);
    }
}

#[tauri::command]
pub fn win_control(webview: tauri::WebviewWindow, action: String, height: Option<f64>) {
    windows::control(&webview, &action, height);
}

#[tauri::command]
pub fn dialog_answer(id: u64, response: i64, checkbox_checked: Option<bool>) {
    dialogs::answer(id, response, checkbox_checked.unwrap_or(false));
}

/// Pedido para encerrar vindo de fora: `Medusa.exe --quit` com a Medusa já aberta (ver main.rs). Passa
/// pelo encerramento normal (espera saves em andamento), ao contrário de encerrar o processo à força.
pub fn request_quit() {
    if let Some(host) = host() {
        if host.node_connected.load(Ordering::SeqCst) {
            host.event("quit-request", json!({}));
        } else {
            host.app.exit(0);
        }
    }
}
