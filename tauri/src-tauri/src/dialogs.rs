//! Diálogos do Electron (dialog.showOpenDialog, showSaveDialog, showMessageBox, showErrorBox).
//!
//! Arquivos e pastas usam o seletor nativo do Windows. A caixa de mensagem usa uma janelinha
//! própria (medusa-dialog.html) porque a Medusa pode mostrar mais de três botões (conflito de
//! saves: "Decidir depois" + cada revisão do Drive), o que a caixa nativa não permite.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, MessageDialogKind};

use crate::host::Host;
use crate::windows;

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn file_dialog(host: &Host, args: &Value) -> FileDialogBuilder<tauri::Wry> {
    let mut builder = host.app.dialog().file();
    if let Some(title) = str_arg(args, "title") {
        builder = builder.set_title(title);
    }
    if let Some(filters) = args.get("filters").and_then(Value::as_array) {
        for filter in filters {
            let name = filter.get("name").and_then(Value::as_str).unwrap_or("Arquivos");
            let extensions: Vec<String> = filter
                .get("extensions")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(|e| e.trim_start_matches('.').to_string())
                        .collect()
                })
                .unwrap_or_default();
            if extensions.is_empty() {
                continue;
            }
            let refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
            builder = builder.add_filter(name, &refs);
        }
    }
    if let Some(default_path) = str_arg(args, "defaultPath") {
        let path = PathBuf::from(default_path);
        if path.is_dir() {
            builder = builder.set_directory(&path);
        } else {
            if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                builder = builder.set_directory(parent);
            }
            if let Some(name) = path.file_name() {
                builder = builder.set_file_name(name.to_string_lossy());
            }
        }
    }
    if let Some(parent) = str_arg(args, "parent").and_then(|label| host.app.get_webview_window(label)) {
        builder = builder.set_parent(&parent);
    }
    builder
}

pub fn open(host: &Host, args: &Value) -> Result<Value, String> {
    let properties: Vec<String> = args
        .get("properties")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    let has = |name: &str| properties.iter().any(|p| p == name);
    let builder = file_dialog(host, args);
    let paths: Vec<PathBuf> = if has("openDirectory") {
        builder
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .into_iter()
            .collect()
    } else if has("multiSelections") {
        builder
            .blocking_pick_files()
            .map(|list| list.into_iter().filter_map(|p| p.into_path().ok()).collect())
            .unwrap_or_default()
    } else {
        builder.blocking_pick_file().and_then(|p| p.into_path().ok()).into_iter().collect()
    };
    let list: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
    Ok(json!({ "canceled": list.is_empty(), "filePaths": list }))
}

pub fn save(host: &Host, args: &Value) -> Result<Value, String> {
    let path = file_dialog(host, args).blocking_save_file().and_then(|p| p.into_path().ok());
    Ok(match path {
        Some(path) => json!({ "canceled": false, "filePath": path.to_string_lossy() }),
        None => json!({ "canceled": true }),
    })
}

pub fn error_box(app: &AppHandle, title: &str, message: &str) {
    app.dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Error)
        .blocking_show();
}

// ---- caixa de mensagem própria -----------------------------------------------------------------

struct Pending {
    label: String,
    cancel_id: i64,
    sender: mpsc::Sender<(i64, bool)>,
}

fn pending() -> &'static Mutex<HashMap<u64, Pending>> {
    static PENDING: OnceLock<Mutex<HashMap<u64, Pending>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn message(host: &Host, args: &Value) -> Result<Value, String> {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let label = format!("mds-dialog-{id}");
    let buttons = args.get("buttons").cloned().unwrap_or_else(|| json!(["OK"]));
    let count = buttons.as_array().map(Vec::len).unwrap_or(1).max(1) as i64;
    let cancel_id = args.get("cancelId").and_then(Value::as_i64).unwrap_or(count - 1);
    let data = json!({
        "id": id,
        "type": args.get("type").cloned().unwrap_or(json!("none")),
        "title": args.get("title").cloned().unwrap_or(json!("Medusa")),
        "message": args.get("message").cloned().unwrap_or(json!("")),
        "detail": args.get("detail").cloned().unwrap_or(json!("")),
        "buttons": buttons,
        "defaultId": args.get("defaultId").cloned().unwrap_or(json!(0)),
        "cancelId": cancel_id,
        "checkboxLabel": args.get("checkboxLabel").cloned().unwrap_or(json!("")),
        "checkboxChecked": args.get("checkboxChecked").cloned().unwrap_or(json!(false)),
    });

    let (tx, rx) = mpsc::channel();
    pending().lock().unwrap().insert(
        id,
        Pending {
            label: label.clone(),
            cancel_id,
            sender: tx,
        },
    );

    let url = windows::app_url("medusa-dialog.html", "", "");
    let built = WebviewWindowBuilder::new(&host.app, &label, WebviewUrl::External(url.parse().map_err(|e| format!("{e}"))?))
        .title(args.get("title").and_then(Value::as_str).unwrap_or("Medusa"))
        .inner_size(480.0, 230.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .data_directory(host.boot.webview_dir())
        .additional_browser_args(&host.browser_args)
        .disable_drag_drop_handler()
        .general_autofill_enabled(false)
        .background_color(tauri::window::Color(13, 18, 17, 255))
        .initialization_script(format!("window.__MEDUSA_DIALOG__ = {data};").as_str())
        .build();
    if let Err(error) = built {
        pending().lock().unwrap().remove(&id);
        // Sem janela: cai para a caixa nativa (até dois botões).
        let text = format!(
            "{}{}",
            args.get("message").and_then(Value::as_str).unwrap_or(""),
            args.get("detail")
                .and_then(Value::as_str)
                .map(|d| format!("\n\n{d}"))
                .unwrap_or_default()
        );
        crate::host::log(&format!("caixa de mensagem própria falhou ({error}); usando a nativa"));
        let ok = host
            .app
            .dialog()
            .message(text)
            .title(args.get("title").and_then(Value::as_str).unwrap_or("Medusa"))
            .blocking_show();
        let response = if ok {
            args.get("defaultId").and_then(Value::as_i64).unwrap_or(0)
        } else {
            cancel_id
        };
        return Ok(json!({ "response": response, "checkboxChecked": false }));
    }

    // Espera a resposta (sem limite: a pessoa pode deixar a caixa aberta).
    let (response, checked) = loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if host.app.get_webview_window(&label).is_none() {
                    break (cancel_id, false);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break (cancel_id, false),
        }
    };
    pending().lock().unwrap().remove(&id);
    if let Some(window) = host.app.get_webview_window(&label) {
        let _ = window.destroy();
    }
    Ok(json!({ "response": response, "checkboxChecked": checked }))
}

pub fn answer(id: u64, response: i64, checked: bool) {
    if let Some(entry) = pending().lock().unwrap().get(&id) {
        let _ = entry.sender.send((response, checked));
    }
}

/// A caixa foi fechada sem escolher (Alt+F4): vale o botão de cancelar.
pub fn window_closed(label: &str) {
    let map = pending().lock().unwrap();
    if let Some(entry) = map.values().find(|p| p.label == label) {
        let _ = entry.sender.send((entry.cancel_id, false));
    }
}
