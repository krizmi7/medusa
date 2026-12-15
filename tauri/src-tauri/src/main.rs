//! Medusa.exe — a casca nativa da Medusa (Tauri 2 + WebView2).
//!
//! No lugar do Electron (Chromium inteiro + Node dentro do mesmo executável), a Medusa agora usa:
//!  • o WebView2 que já vem no Windows para desenhar a interface (a mesma interface React);
//!  • um Node.js comum (runtime\node.exe) para o processo principal (src/main), sem Chromium;
//!  • este executável em Rust para janelas, bandeja, diálogos, notificações e a ligação entre os dois.
//!
//! Veja tauri/README-TAURI.md.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod boot;
mod dialogs;
mod host;
mod memory;
mod native;
mod protocols;
mod tray;
mod windows;

use tauri::{Manager, RunEvent};

/// `Medusa.exe --quit`: fecha a Medusa que estiver aberta, pelo caminho normal.
const QUIT_ARG: &str = "--quit";

fn main() {
    native::wait_previous_instance();
    // Aberta pelo ícone (sem argumentos): se outra cópia da Medusa está aberta, esta toma o lugar dela.
    if std::env::args_os().len() == 1 && !native::replace_other_copy(QUIT_ARG) {
        return;
    }
    let boot = boot::Boot::compute();

    let app = tauri::Builder::default()
        // Instância única (como app.requestSingleInstanceLock): a segunda abertura entrega os
        // argumentos (atalhos medusa://, --hidden...) para a que já está aberta.
        .plugin(tauri_plugin_single_instance::init(|_app, argv, cwd| {
            if argv.iter().any(|arg| arg == QUIT_ARG) {
                host::request_quit();
                return;
            }
            if let Some(host) = host::host() {
                host.event("second-instance", serde_json::json!({ "argv": argv, "cwd": cwd }));
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        // Sem o script de links do plugin: ele mandava ao navegador até os links da própria Medusa
        // (Ctrl/Shift + clique num jogo). Os links ficam com shim/medusa-window.js.
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // Assíncronos: o pedido é atendido numa thread de trabalho e a thread principal (que desenha
        // as janelas e entrega as respostas da interface) fica livre enquanto o disco é lido.
        .register_asynchronous_uri_scheme_protocol("local", |_ctx, request, responder| {
            tauri::async_runtime::spawn_blocking(move || responder.respond(protocols::local(request)));
        })
        .register_asynchronous_uri_scheme_protocol("gradient", |_ctx, request, responder| {
            tauri::async_runtime::spawn_blocking(move || responder.respond(protocols::gradient(request)));
        })
        .invoke_handler(tauri::generate_handler![
            host::ipc_invoke,
            host::ipc_send,
            host::win_open_url,
            host::win_control,
            host::dialog_answer,
            host::js_log
        ])
        .on_window_event(windows::on_event)
        .on_menu_event(|_app, event| tray::on_menu_event(event.id().as_ref()))
        .setup(move |app| {
            // "--quit" sem nenhuma Medusa aberta (com uma aberta, o pedido já foi entregue a ela acima).
            if std::env::args().any(|arg| arg == QUIT_ARG) {
                std::process::exit(0);
            }
            let handle = app.handle().clone();
            if let Err(error) = host::start(&handle, boot.clone()) {
                host::log(&format!("ERRO ao iniciar: {error}"));
                dialogs::error_box(
                    &handle,
                    "Medusa",
                    &format!("A Medusa não conseguiu iniciar:\n{error}\n\nConfira se a pasta \"runtime\" e a pasta \"resources\" estão ao lado do Medusa.exe."),
                );
                std::process::exit(1);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("falha ao montar a Medusa");

    app.run(|app, event| match event {
        // Sem janelas a Medusa continua na bandeja; só sai quando o processo principal pede.
        RunEvent::ExitRequested { api, code, .. } => {
            let exiting = host::host()
                .map(|h| h.exiting.load(std::sync::atomic::Ordering::SeqCst))
                .unwrap_or(true);
            if code.is_none() && !exiting {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            native::set_power(false, false);
            let _ = app.webview_windows();
        }
        _ => {}
    });
}
