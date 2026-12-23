//! Janelas da Medusa: criadas a pedido do processo principal (BrowserWindow do shim) e
//! controladas pelo nome (label) que ele escolhe.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::{Color, ProgressBarState, ProgressBarStatus};
use tauri::UserAttentionType;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::boot::Boot;
use crate::host::{self, Host};
use crate::{dialogs, native};

/// Identificação de navegador igual à de um Chrome comum (mesma ideia de services/privacy.ts).
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

#[derive(Clone, Debug, Default)]
pub struct WinMeta {
    pub focusable: bool,
    pub overlay: bool,
    pub managed: bool,
    pub destroying: bool,
    /// Já apareceu alguma vez (a janela nasce oculta e carrega antes de ser mostrada).
    pub shown: bool,
    /// Último nível de memória pedido ao WebView2 (true = reduzido).
    pub low_memory: bool,
}

fn meta() -> &'static Mutex<HashMap<String, WinMeta>> {
    static META: OnceLock<Mutex<HashMap<String, WinMeta>>> = OnceLock::new();
    META.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn meta_of(label: &str) -> Option<WinMeta> {
    meta().lock().unwrap().get(label).cloned()
}

fn num(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn flag(args: &Value, key: &str, default: bool) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// "#rrggbb", "#rrggbbaa" (CSS) ou "#aarrggbb" do Electron quando usado com 8 dígitos e o alfa
/// vier primeiro ("#00000000" é transparente nos dois formatos).
pub fn parse_color(value: Option<&str>) -> Option<Color> {
    let hex = value?.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    match hex.len() {
        6 => Some(Color(byte(0)?, byte(2)?, byte(4)?, 255)),
        // Electron: #AARRGGBB
        8 => Some(Color(byte(2)?, byte(4)?, byte(6)?, byte(0)?)),
        3 => {
            let c = |i: usize| u8::from_str_radix(&hex[i..i + 1].repeat(2), 16).ok();
            Some(Color(c(0)?, c(1)?, c(2)?, 255))
        }
        _ => None,
    }
}

/// Envolve o script de inicialização: só roda na interface da Medusa (não em about:blank nem em
/// páginas externas) e recebe a configuração da janela antes do preload.
pub fn wrap_init(config_js: &str, init: &str) -> String {
    format!(
        "(function(){{\n  var o = location.origin;\n  if (o !== {origin:?} && o !== 'https://tauri.localhost' && o !== 'tauri://localhost') return;\n  if (/medusa-dialog\\.html$/.test(location.pathname)) return;\n  {config_js}\n{init}\n}})();",
        origin = Boot::app_origin()
    )
}

pub fn app_url(page: &str, query: &str, hash: &str) -> String {
    let mut url = format!("{}/{}", Boot::app_origin(), page.trim_start_matches('/'));
    if !query.is_empty() {
        url.push('?');
        url.push_str(query);
    }
    if !hash.is_empty() {
        url.push('#');
        url.push_str(hash);
    }
    url
}

pub fn is_app_url(url: &Url) -> bool {
    match url.scheme() {
        "about" | "data" | "blob" | "tauri" | "local" | "gradient" => true,
        "http" | "https" => url
            .host_str()
            .map(|h| h == "tauri.localhost" || h.ends_with(".localhost"))
            .unwrap_or(false),
        _ => false,
    }
}

static APP_ICON: &[u8] = include_bytes!("../icons/icon.png");

pub fn create(host: &'static Host, args: &Value) -> Result<Value, String> {
    let label = args.get("label").and_then(Value::as_str).ok_or("janela sem nome")?.to_string();
    let width = num(args, "width").unwrap_or(800.0).max(100.0);
    let height = num(args, "height").unwrap_or(600.0).max(60.0);
    let focusable = flag(args, "focusable", true);
    let visible = flag(args, "visible", true);
    let transparent = flag(args, "transparent", false);
    let overlay = args.get("overlay").filter(|v| !v.is_null()).cloned();
    let devtools = host.boot.devtools;

    let config = json!({
        "label": label,
        "overlay": overlay,
        "minimizable": flag(args, "minimizable", true),
        "maximizable": flag(args, "maximizable", true),
        "resizable": flag(args, "resizable", true),
        "devtools": devtools,
    });
    let script = wrap_init(&format!("window.__MEDUSA_WIN__ = {config};"), &host.init_script);

    let app = host.app.clone();
    let page_app = host.app.clone();
    let nav_app = host.app.clone();
    let popup_app = host.app.clone();
    let mut builder = WebviewWindowBuilder::new(&host.app, &label, WebviewUrl::External("about:blank".parse().unwrap()))
        .title(args.get("title").and_then(Value::as_str).unwrap_or("Medusa"))
        .inner_size(width, height)
        .decorations(flag(args, "decorations", true))
        .resizable(flag(args, "resizable", true))
        .maximizable(flag(args, "maximizable", true))
        .minimizable(flag(args, "minimizable", true))
        .closable(flag(args, "closable", true))
        .fullscreen(flag(args, "fullscreen", false))
        .skip_taskbar(flag(args, "skipTaskbar", false))
        .always_on_top(flag(args, "alwaysOnTop", false))
        // Janela que não recebe foco (notificações): nasce oculta e aparece sem ativar, para não
        // tirar o foco de um jogo em tela cheia.
        .visible(visible && focusable)
        .focused(visible && focusable)
        .data_directory(host.boot.webview_dir())
        .additional_browser_args(&host.browser_args)
        .disable_drag_drop_handler()
        // Sem a lista cinza do navegador com o que já foi digitado: ela cobria as sugestões da Medusa.
        .general_autofill_enabled(false)
        .user_agent(USER_AGENT)
        .devtools(devtools)
        .initialization_script(script.as_str())
        .on_page_load(move |window, payload| {
            let finished = matches!(payload.event(), PageLoadEvent::Finished);
            host::log(&format!(
                "janela {}: {} {}",
                window.label(),
                if finished { "carregou" } else { "carregando" },
                payload.url()
            ));
            if !finished || payload.url().scheme() == "about" {
                return;
            }
            if host::host().map(|h| h.boot.devtools).unwrap_or(false) {
                window.open_devtools();
            }
            let label = window.label().to_string();
            if let Some(host) = host::host() {
                host.event("win-loaded", json!({ "label": label, "url": payload.url().as_str() }));
            }
            if payload.url().fragment().is_some_and(|hash| hash.starts_with("/big-picture")) {
                keep_page_focus(page_app.clone(), label.clone());
            }
            push_state(&page_app, &label);
        })
        .on_navigation(move |url| {
            if is_app_url(url) {
                return true;
            }
            if matches!(url.scheme(), "http" | "https" | "mailto") {
                let _ = native::open_external(&nav_app, url.as_str());
            }
            false
        })
        // Pedido de janela nova que escapou dos links (a interface não usa nenhuma): sem isto o WebView2
        // abria uma janela própria, com cara de navegador.
        .on_new_window(move |url, _features| {
            if !is_app_url(&url) && matches!(url.scheme(), "http" | "https" | "mailto") {
                let _ = native::open_external(&popup_app, url.as_str());
            }
            NewWindowResponse::Deny
        });

    if let (Some(x), Some(y)) = (num(args, "x"), num(args, "y")) {
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }
    // Ícone das janelas (barra de tarefas/Alt+Tab). Vem de icons/icon.png via include_bytes!, então
    // o Cargo recompila quando o ícone muda (o ícone padrão do contexto ficava com a versão antiga).
    if let Ok(icon) = tauri::image::Image::from_bytes(APP_ICON) {
        builder = builder.icon(icon).map_err(|e| format!("ícone da janela {label}: {e}"))?;
    }
    let (min_w, min_h) = (num(args, "minWidth").unwrap_or(0.0), num(args, "minHeight").unwrap_or(0.0));
    if min_w > 0.0 || min_h > 0.0 {
        builder = builder.min_inner_size(min_w, min_h);
    }
    let (max_w, max_h) = (num(args, "maxWidth").unwrap_or(0.0), num(args, "maxHeight").unwrap_or(0.0));
    if max_w > 0.0 && max_h > 0.0 {
        builder = builder.max_inner_size(max_w, max_h);
    }
    if transparent {
        builder = builder.transparent(true).shadow(false);
    } else {
        if let Some(color) = parse_color(args.get("backgroundColor").and_then(Value::as_str)) {
            builder = builder.background_color(color);
        }
        // hasShadow: false do Electron. Em janela sem moldura o Windows desenha uma borda clara junto
        // com a sombra (aparecia em volta da tela de carregamento do jogo).
        if !flag(args, "shadow", true) {
            builder = builder.shadow(false);
        }
    }

    let window = builder
        .build()
        .map_err(|e| format!("não foi possível criar a janela {label}: {e}"))?;
    // Antes da primeira navegação de verdade (a janela nasce em about:blank).
    native::disable_native_drag_regions(&window);
    meta().lock().unwrap().insert(
        label.clone(),
        WinMeta {
            focusable,
            overlay: overlay.is_some(),
            managed: true,
            destroying: false,
            shown: false,
            low_memory: false,
        },
    );
    if !focusable {
        native::set_focusable(&window, false);
        if visible {
            native::show_inactive(&window);
        }
    }
    push_state(&app, &label);
    Ok(Value::Null)
}

pub fn load(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let label = args.get("label").and_then(Value::as_str).unwrap_or("");
    let window = app.get_webview_window(label).ok_or_else(|| format!("janela {label} não existe"))?;
    let target = match args.get("url").and_then(Value::as_str) {
        Some(url) if url.starts_with("http://") || url.starts_with("https://") => url.to_string(),
        _ => app_url(
            args.get("page").and_then(Value::as_str).unwrap_or("index.html"),
            args.get("query").and_then(Value::as_str).unwrap_or(""),
            args.get("hash").and_then(Value::as_str).unwrap_or(""),
        ),
    };
    let url = Url::parse(&target).map_err(|e| format!("endereço inválido {target}: {e}"))?;
    window.navigate(url).map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub fn destroy(app: &AppHandle, label: &str) -> Result<Value, String> {
    if let Some(entry) = meta().lock().unwrap().get_mut(label) {
        entry.destroying = true;
    }
    if let Some(window) = app.get_webview_window(label) {
        window.destroy().map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

pub fn eval(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let label = args.get("label").and_then(Value::as_str).unwrap_or("");
    let code = args.get("code").and_then(Value::as_str).unwrap_or("");
    if let Some(window) = app.get_webview_window(label) {
        window.eval(code).map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

/// webContents.send(canal, ...args) → window.__medusaIpc({ch, args}) na janela.
pub fn deliver(app: &AppHandle, label: &str, payload: &Value) {
    let script = format!("window.__medusaIpc&&window.__medusaIpc({payload})");
    if label == "*" {
        for window in app.webview_windows().values() {
            let _ = window.eval(&script);
        }
    } else if let Some(window) = app.get_webview_window(label) {
        let _ = window.eval(&script);
    }
}

/// Foco na janela e na página dentro dela. Só a janela não basta: sem foco na página, o teclado e
/// o controle ficam sem resposta até o primeiro clique.
fn focus_page(window: &WebviewWindow) -> tauri::Result<()> {
    window.set_focus()?;
    let page: &tauri::Webview = window.as_ref();
    let _ = page.set_focus();
    Ok(())
}

/// Mantém o foco dentro da página do Big Picture enquanto a janela dele estiver na frente.
///
/// O Windows só entrega o controle ao processo que tem o foco, e quem lê o controle é o processo do
/// WebView2. O foco pedido na abertura pode voltar para a moldura da janela (tela cheia, janela
/// principal se escondendo, jogo que fechou), e aí o controle fica mudo até o primeiro clique.
/// Quando outra janela está na frente (um jogo, outro programa), nada é feito.
fn keep_page_focus(app: AppHandle, label: String) {
    static WATCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    {
        let mut watched = WATCHED.lock().unwrap();
        if watched.contains(&label) {
            return;
        }
        watched.push(label.clone());
    }

    std::thread::spawn(move || {
        let started = Instant::now();
        let mut last = None;
        // Na abertura a pessoa acabou de pedir o Big Picture: ele vem para a frente uma vez.
        let mut was_in_front = false;
        let mut logged = 0;

        while let Some(window) = app.get_webview_window(&label) {
            let visible = window.is_visible().unwrap_or(false);
            let focus = native::page_focus(&window);
            if visible && last != Some(focus) {
                if logged < 40 {
                    host::log(&format!("foco do Big Picture ({label}): {focus:?}"));
                    logged += 1;
                }
                last = Some(focus);
            }
            was_in_front |= focus != native::PageFocus::Elsewhere;

            if visible && focus == native::PageFocus::Frame {
                let page: &tauri::Webview = window.as_ref();
                let _ = page.set_focus();
            } else if visible && !was_in_front && started.elapsed() < Duration::from_secs(5) {
                let _ = focus_page(&window);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        WATCHED.lock().unwrap().retain(|item| item != &label);
    });
}

pub fn op(host: &'static Host, args: &Value) -> Result<Value, String> {
    let app = &host.app;
    let label = args.get("label").and_then(Value::as_str).unwrap_or("").to_string();
    let Some(window) = app.get_webview_window(&label) else {
        return Ok(Value::Null);
    };
    let value = args.get("value").cloned().unwrap_or(Value::Null);
    let focusable = meta_of(&label).map(|m| m.focusable).unwrap_or(true);
    let result = match args.get("op").and_then(Value::as_str).unwrap_or("") {
        "show" => {
            if focusable {
                window.show().and_then(|_| focus_page(&window))
            } else {
                native::show_inactive(&window);
                Ok(())
            }
        }
        "showInactive" => {
            native::show_inactive(&window);
            Ok(())
        }
        "hide" => window.hide(),
        "focus" => {
            if window.is_minimized().unwrap_or(false) {
                let _ = window.unminimize();
            }
            focus_page(&window)
        }
        "minimize" => window.minimize(),
        "maximize" => window.maximize(),
        "unmaximize" => window.unmaximize(),
        "restore" => window
            .unminimize()
            .and_then(|_| window.show())
            .and_then(|_| if focusable { focus_page(&window) } else { Ok(()) }),
        "fullscreen" => window.set_fullscreen(value.as_bool().unwrap_or(false)),
        "bounds" => {
            let x = num(&value, "x");
            let y = num(&value, "y");
            let w = num(&value, "width");
            let h = num(&value, "height");
            let mut result = Ok(());
            if let (Some(x), Some(y)) = (x, y) {
                result = window.set_position(LogicalPosition::new(x, y));
            }
            if let (Some(w), Some(h)) = (w, h) {
                result = result.and_then(|_| window.set_size(LogicalSize::new(w, h)));
            }
            result
        }
        "minSize" => window.set_min_size(Some(LogicalSize::new(
            num(&value, "width").unwrap_or(0.0),
            num(&value, "height").unwrap_or(0.0),
        ))),
        "title" => window.set_title(value.as_str().unwrap_or("Medusa")),
        "skipTaskbar" => window.set_skip_taskbar(value.as_bool().unwrap_or(false)),
        "focusable" => {
            let on = value.as_bool().unwrap_or(true);
            if let Some(entry) = meta().lock().unwrap().get_mut(&label) {
                entry.focusable = on;
            }
            native::set_focusable(&window, on);
            Ok(())
        }
        "ignoreMouse" => window.set_ignore_cursor_events(value.as_bool().unwrap_or(false)),
        "alwaysOnTop" => window.set_always_on_top(value.as_bool().unwrap_or(false)),
        "resizable" => window.set_resizable(value.as_bool().unwrap_or(true)),
        "progress" => {
            let progress = value.as_f64().unwrap_or(-1.0);
            let state = if progress < 0.0 {
                ProgressBarState {
                    status: Some(ProgressBarStatus::None),
                    progress: None,
                }
            } else if progress > 1.0 {
                ProgressBarState {
                    status: Some(ProgressBarStatus::Indeterminate),
                    progress: None,
                }
            } else {
                ProgressBarState {
                    status: Some(ProgressBarStatus::Normal),
                    progress: Some((progress * 100.0).round() as u64),
                }
            };
            window.set_progress_bar(state)
        }
        "flash" => window.request_user_attention(if value.as_bool().unwrap_or(false) {
            Some(UserAttentionType::Informational)
        } else {
            None
        }),
        "devtools" => {
            let open = match value.as_bool() {
                Some(v) => v,
                None => !window.is_devtools_open(),
            };
            if open {
                window.open_devtools();
            } else {
                window.close_devtools();
            }
            Ok(())
        }
        "zoom" => window.set_zoom(value.as_f64().unwrap_or(1.0)),
        "reload" => window.eval("location.reload()"),
        // Sem equivalente no WebView2: a Medusa só usa opacidade 0 em janelas ainda ocultas.
        "opacity" => Ok(()),
        _ => Ok(()),
    };
    push_state(app, &label);
    result.map(|_| Value::Null).map_err(|e| e.to_string())
}

/// Estado da janela no formato do Electron (coordenadas lógicas).
pub fn snapshot(window: &WebviewWindow) -> Value {
    let scale = window.scale_factor().unwrap_or(1.0);
    let minimized = window.is_minimized().unwrap_or(false);
    let mut state = json!({
        "maximized": window.is_maximized().unwrap_or(false),
        "minimized": minimized,
        "visible": window.is_visible().unwrap_or(false),
        "focused": window.is_focused().unwrap_or(false),
        "fullscreen": window.is_fullscreen().unwrap_or(false),
    });
    if !minimized {
        if let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) {
            let position: LogicalPosition<f64> = position.to_logical(scale);
            let size: LogicalSize<f64> = size.to_logical(scale);
            if size.width > 0.0 && size.height > 0.0 {
                state["x"] = json!(position.x.round() as i64);
                state["y"] = json!(position.y.round() as i64);
                state["width"] = json!(size.width.round() as i64);
                state["height"] = json!(size.height.round() as i64);
            }
        }
    }
    state
}

pub fn push_state(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else { return };
    let Some(entry) = meta_of(label) else { return };
    if !entry.managed || entry.destroying {
        return;
    }
    let state = snapshot(&window);
    // Fora da vista (bandeja, minimizada). A janela das conquistas não recebe foco e fica sempre no nível
    // reduzido: passa quase o tempo todo vazia.
    let visible = state["visible"] == json!(true);
    let shown = entry.shown || visible;
    let low = !entry.focusable || (shown && (!visible || state["minimized"] == json!(true)));
    if low != entry.low_memory || shown != entry.shown {
        if let Some(entry) = meta().lock().unwrap().get_mut(label) {
            entry.low_memory = low;
            entry.shown = shown;
        }
    }
    if low != entry.low_memory {
        native::set_low_memory(&window, low);
    }
    if entry.overlay {
        let _ = window.eval(&format!("window.__medusaWinState&&window.__medusaWinState({state})"));
    }
    if let Some(host) = host::host() {
        host.event("win-state", json!({ "label": label, "state": state }));
    }
}

/// Eventos das janelas (registrado em Builder::on_window_event).
pub fn on_event(window: &tauri::Window, event: &WindowEvent) {
    let label = window.label().to_string();
    let app = window.app_handle().clone();
    if label.starts_with("mds-dialog-") {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            dialogs::window_closed(&label);
        }
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            let Some(host) = host::host() else { return };
            let managed = meta_of(&label).map(|m| m.managed && !m.destroying).unwrap_or(false);
            if managed
                && host.node_connected.load(std::sync::atomic::Ordering::SeqCst)
                && !host.exiting.load(std::sync::atomic::Ordering::SeqCst)
            {
                // Quem decide é o processo principal (BrowserWindow "close", que pode cancelar).
                api.prevent_close();
                host.event("win-close-requested", json!({ "label": label }));
            }
        }
        WindowEvent::Destroyed => {
            let entry = meta().lock().unwrap().remove(&label);
            if let (Some(entry), Some(host)) = (entry, host::host()) {
                if entry.managed && !entry.destroying {
                    host.event("win-destroyed", json!({ "label": label }));
                }
            }
        }
        WindowEvent::Focused(_) | WindowEvent::Resized(_) | WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
            push_state(&app, &label);
        }
        _ => {}
    }
}

/// Botões da janela e arrastar (chamado pelo script medusa-window.js).
pub fn control(window: &WebviewWindow, action: &str, height: Option<f64>) {
    let _ = match action {
        "minimize" => window.minimize(),
        "toggleMaximize" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "close" => window.close(),
        "startDragging" => window.start_dragging(),
        "systemMenu" => {
            native::show_system_menu(window);
            Ok(())
        }
        "fitHeight" => {
            let scale = window.scale_factor().unwrap_or(1.0);
            let width = window.inner_size().map(|s| s.to_logical::<f64>(scale).width).unwrap_or(460.0);
            let height = height.unwrap_or(220.0).clamp(120.0, 720.0);
            window.set_size(LogicalSize::new(width, height)).and_then(|_| window.center())
        }
        _ => Ok(()),
    };
}

/// Telas no formato do módulo screen do Electron.
pub fn displays(app: &AppHandle) -> Value {
    let primary = app.primary_monitor().ok().flatten();
    let primary_key = primary.as_ref().map(|m| (m.position().x, m.position().y));
    let monitors = app.available_monitors().unwrap_or_default();
    let list: Vec<Value> = monitors
        .iter()
        .enumerate()
        .map(|(i, monitor)| {
            let scale = monitor.scale_factor();
            let position = monitor.position();
            let size = monitor.size();
            let work = monitor.work_area();
            let to = |v: f64| (v / scale).round() as i64;
            json!({
                "id": i + 1,
                "label": monitor.name().cloned().unwrap_or_else(|| format!("Tela {}", i + 1)),
                "scaleFactor": scale,
                "primary": primary_key == Some((position.x, position.y)),
                "bounds": { "x": to(position.x as f64), "y": to(position.y as f64), "width": to(size.width as f64), "height": to(size.height as f64) },
                "workArea": { "x": to(work.position.x as f64), "y": to(work.position.y as f64), "width": to(work.size.width as f64), "height": to(work.size.height as f64) },
            })
        })
        .collect();
    json!(list)
}
