//! Ícone da bandeja do sistema (Tray do Electron).

use serde_json::{json, Value};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::host;

fn load_icon(app: &AppHandle, path: Option<&str>) -> Option<Image<'static>> {
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        match Image::from_path(path) {
            Ok(image) => return Some(image),
            Err(error) => host::log(&format!("ícone da bandeja {path}: {error}")),
        }
    }
    app.default_window_icon().map(|icon| icon.clone().to_owned())
}

pub fn create(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("tray").to_string();
    let mut builder = TrayIconBuilder::with_id(id.clone()).tooltip("Medusa");
    if let Some(icon) = load_icon(app, args.get("icon").and_then(Value::as_str)) {
        builder = builder.icon(icon);
    }
    #[allow(deprecated)]
    let builder = builder.menu_on_left_click(false);
    builder
        .on_tray_icon_event(|tray, event| {
            let id = tray.id().as_ref().to_string();
            let name = match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => "click",
                TrayIconEvent::Click {
                    button: MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    ..
                } => "right-click",
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left, ..
                } => "double-click",
                _ => return,
            };
            if let Some(host) = host::host() {
                host.event("tray", json!({ "id": id, "name": name }));
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn build_items(app: &AppHandle, items: &[Value]) -> tauri::Result<Vec<Box<dyn tauri::menu::IsMenuItem<Wry>>>> {
    let mut out: Vec<Box<dyn tauri::menu::IsMenuItem<Wry>>> = Vec::new();
    for item in items {
        let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let label = item.get("label").and_then(Value::as_str).unwrap_or("");
        let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        match item.get("type").and_then(Value::as_str).unwrap_or("normal") {
            "separator" => out.push(Box::new(PredefinedMenuItem::separator(app)?)),
            "checkbox" => {
                let checked = item.get("checked").and_then(Value::as_bool).unwrap_or(false);
                out.push(Box::new(CheckMenuItem::with_id(app, id, label, enabled, checked, None::<&str>)?));
            }
            "submenu" => {
                let children = item.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
                let submenu = Submenu::with_id(app, id, label, enabled)?;
                for child in build_items(app, &children)? {
                    submenu.append(child.as_ref())?;
                }
                out.push(Box::new(submenu));
            }
            _ => out.push(Box::new(MenuItem::with_id(app, id, label, enabled, None::<&str>)?)),
        }
    }
    Ok(out)
}

pub fn set_menu(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("tray");
    let Some(tray) = app.tray_by_id(id) else { return Ok(Value::Null) };
    let items = args.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let menu = Menu::new(app).map_err(|e| e.to_string())?;
    for item in build_items(app, &items).map_err(|e| e.to_string())? {
        menu.append(item.as_ref()).map_err(|e| e.to_string())?;
    }
    tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub fn set_tooltip(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("tray");
    if let Some(tray) = app.tray_by_id(id) {
        tray.set_tooltip(args.get("text").and_then(Value::as_str))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

pub fn set_icon(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("tray");
    if let Some(tray) = app.tray_by_id(id) {
        tray.set_icon(load_icon(app, args.get("icon").and_then(Value::as_str)))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

pub fn destroy(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("tray");
    let _ = app.remove_tray_by_id(id);
    Ok(Value::Null)
}

/// Clique num item de menu (registrado em App::on_menu_event).
pub fn on_menu_event(id: &str) {
    if let Some(host) = host::host() {
        host.event("menu", json!({ "id": id }));
    }
}
