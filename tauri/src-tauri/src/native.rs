//! Funções do sistema: abrir arquivos e links, área de transferência, notificações, impedir o
//! descanso de tela, janelas que não roubam o foco e reiniciar a Medusa.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};

use serde_json::Value;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::boot::Boot;
use crate::host;

pub fn open_external(app: &AppHandle, url: &str) -> Result<Value, String> {
    let lower = url.to_ascii_lowercase();
    // Mesma regra de services/privacy.ts: só http(s) e mailto.
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")) {
        return Err(format!("endereço recusado: {url}"));
    }
    if tauri::Url::parse(url).map(|u| crate::windows::is_app_url(&u)).unwrap_or(false) {
        return Err(format!("endereço da própria Medusa, não abre no navegador: {url}"));
    }
    // Só o site, sem o caminho: basta para descobrir de onde veio uma página aberta sem querer.
    crate::host::log(&format!("abrindo fora da Medusa: {}", url.split(['/', '?', '#']).nth(2).unwrap_or("mailto")));
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

/// shell.openPath do Electron: abre com o programa padrão, com a pasta do arquivo como pasta de
/// trabalho (importante para jogos). Devolve "" quando deu certo ou a mensagem de erro.
pub fn open_path(app: &AppHandle, target: &str) -> String {
    #[cfg(windows)]
    {
        let _ = app;
        windows_impl::shell_execute(target)
    }
    #[cfg(not(windows))]
    {
        match app.opener().open_path(target, None::<&str>) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        }
    }
}

pub fn show_item_in_folder(app: &AppHandle, target: &str) -> Result<Value, String> {
    app.opener().reveal_item_in_dir(target).map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub fn clipboard_write(app: &AppHandle, text: &str) -> Result<Value, String> {
    app.clipboard().write_text(text.to_string()).map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub fn notify(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let title = args.get("title").and_then(Value::as_str).unwrap_or("Medusa");
    let body = args.get("body").and_then(Value::as_str).unwrap_or("");
    let mut builder = app.notification().builder().title(title).body(body);
    if let Some(icon) = args.get("icon").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        builder = builder.icon(icon);
    }
    builder.show().map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

// ---- impedir o descanso (powerSaveBlocker) ------------------------------------------------------

fn power_sender() -> &'static Mutex<mpsc::Sender<(bool, bool)>> {
    static SENDER: OnceLock<Mutex<mpsc::Sender<(bool, bool)>>> = OnceLock::new();
    SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(bool, bool)>();
        // SetThreadExecutionState vale para a thread que o chamou: uma thread só para isso.
        std::thread::Builder::new()
            .name("medusa-power".into())
            .spawn(move || {
                while let Ok((display, system)) = rx.recv() {
                    #[cfg(windows)]
                    {
                        windows_impl::execution_state(display, system);
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = (display, system);
                    }
                }
            })
            .ok();
        Mutex::new(tx)
    })
}

pub fn set_power(display: bool, system: bool) {
    let _ = power_sender().lock().unwrap().send((display, system));
}

// ---- janelas que não recebem foco ---------------------------------------------------------------

pub fn set_focusable(window: &WebviewWindow, focusable: bool) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            windows_impl::set_no_activate(hwnd.0 as isize, !focusable);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, focusable);
    }
}

/// Onde está o foco do Windows em relação a uma janela da Medusa.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageFocus {
    /// Dentro da página: teclado e controle chegam à interface.
    Page,
    /// Na moldura da janela: ela está na frente, mas a página não recebe nada.
    Frame,
    /// Outra janela está na frente (um jogo, outro programa, um diálogo).
    Elsewhere,
}

pub fn page_focus(window: &WebviewWindow) -> PageFocus {
    #[cfg(windows)]
    {
        match window.hwnd() {
            Ok(hwnd) => windows_impl::page_focus(hwnd.0 as isize),
            Err(_) => PageFocus::Elsewhere,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        PageFocus::Page
    }
}

pub fn show_inactive(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            windows_impl::show_no_activate(hwnd.0 as isize);
            return;
        }
    }
    let _ = window.show();
}

// ---- arrastar a janela pelo cabeçalho -------------------------------------------------------------

/// Desliga as "regiões não-cliente" do WebView2 (CSS -webkit-app-region), que o wry liga sempre.
///
/// Com elas ligadas o WebView2 cria uma janelinha nativa invisível para cada retângulo arrastável do
/// cabeçalho e, a cada mudança de layout (toda troca de página), recalcula e reposiciona todas na
/// thread principal: ~0,9 s de CPU por troca de página, tempo em que a janela não entrega imagens
/// nem respostas da interface. O arrastar, o duplo clique (maximizar) e o menu do sistema (botão
/// direito) continuam pelo medusa-window.js → win_control ("startDragging", "toggleMaximize",
/// "systemMenu"). Vale a partir da próxima navegação (a janela nasce em about:blank).
pub fn disable_native_drag_regions(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        let label = window.label().to_string();
        let result = window.with_webview(move |webview| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings9;
            use windows_core::Interface;
            let done = webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings9>())
                .and_then(|settings| settings.SetIsNonClientRegionSupportEnabled(false));
            if let Err(error) = done {
                host::log(&format!("janela {label}: regiões de arrastar nativas continuam ligadas ({error})"));
            }
        });
        if let Err(error) = result {
            host::log(&format!("janela {}: sem acesso ao WebView2 ({error})", window.label()));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// Janela escondida ou minimizada: pede ao WebView2 que devolva memória (caches, imagens decodificadas);
/// ao voltar, ele retoma o normal. A página continua rodando (downloads, conquistas e avisos seguem).
pub fn set_low_memory(window: &WebviewWindow, low: bool) {
    #[cfg(windows)]
    {
        // Sem registro de erro: WebView2 antigo só não tem o recurso.
        let _ = window.with_webview(move |webview| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            };
            use windows_core::Interface;
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            let _ = webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level));
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (window, low);
    }
}

/// Menu do sistema (Restaurar, Mover, Tamanho, Minimizar, Maximizar, Fechar) na posição do mouse,
/// como o botão direito na barra de título de uma janela comum.
pub fn show_system_menu(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            let maximized = window.is_maximized().unwrap_or(false);
            let minimized = window.is_minimized().unwrap_or(false);
            let resizable = window.is_resizable().unwrap_or(true);
            let maximizable = window.is_maximizable().unwrap_or(true) && resizable;
            let minimizable = window.is_minimizable().unwrap_or(true);
            windows_impl::system_menu(hwnd.0 as isize, maximized, minimized, resizable, maximizable, minimizable);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

// ---- reiniciar -----------------------------------------------------------------------------------

pub fn relaunch(boot: &Boot, args: Option<&Value>) {
    let args: Vec<String> = match args.and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        None => std::env::args().skip(1).collect(),
    };
    let mut command = std::process::Command::new(&boot.exe);
    command
        .args(&args)
        .current_dir(&boot.exe_dir)
        // A nova instância espera esta sair antes de abrir (senão a trava de instância única a
        // encerraria na hora).
        .env("MEDUSA_RELAUNCH_WAIT", std::process::id().to_string());
    match command.spawn() {
        Ok(_) => host::log("nova instância iniciada"),
        Err(error) => host::log(&format!("não foi possível reiniciar: {error}")),
    }
}

/// Chamado no início do main(): se esta instância veio de um reinício, espera a anterior fechar.
pub fn wait_previous_instance() {
    let Some(pid) = std::env::var("MEDUSA_RELAUNCH_WAIT").ok().and_then(|v| v.parse::<u32>().ok()) else {
        return;
    };
    std::env::remove_var("MEDUSA_RELAUNCH_WAIT");
    #[cfg(windows)]
    {
        let _ = windows_impl::wait_pid(pid, 15_000);
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}

/// Só pode haver uma Medusa aberta, e fechar a janela pode deixá-la na bandeja. Ao abrir OUTRA cópia do
/// programa (uma versão nova, por exemplo), a instância única mostrava a janela da antiga, como se a nova
/// não tivesse mudado nada. Aqui a antiga é fechada pelo caminho normal (com os saves concluídos) e a
/// nova continua. Devolve false quando esta cópia não deve abrir.
pub fn replace_other_copy(quit_arg: &str) -> bool {
    #[cfg(windows)]
    return windows_impl::replace_other_copy(quit_arg);
    #[cfg(not(windows))]
    {
        let _ = quit_arg;
        true
    }
}

/// Janela que um programa aberto mostra: "window" (a dele), "dialog" (parado numa caixa de mensagem) ou "none".
pub fn window_kind(exe: &str) -> &'static str {
    #[cfg(windows)]
    {
        windows_impl::window_kind(exe)
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        "none"
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::OsStr;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, GetWindowThreadProcessId, MessageBoxW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, IDRETRY,
        MB_ICONINFORMATION, MB_RETRYCANCEL, MB_SETFOREGROUND, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn shell_execute(target: &str) -> String {
        let path = Path::new(target);
        if !path.exists() {
            return format!("Failed to open path: {target} não existe");
        }
        let directory = path.parent().map(|p| wide(p.as_os_str())).unwrap_or_else(|| vec![0]);
        let file = wide(path.as_os_str());
        let verb = wide(OsStr::new("open"));
        unsafe {
            let co = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            let result = ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                directory.as_ptr(),
                SW_SHOWNORMAL,
            ) as isize;
            if co >= 0 {
                CoUninitialize();
            }
            if result > 32 {
                String::new()
            } else {
                format!("Failed to open path (código {result})")
            }
        }
    }

    pub fn execution_state(display: bool, system: bool) {
        let mut flags = ES_CONTINUOUS;
        if system || display {
            flags |= ES_SYSTEM_REQUIRED;
        }
        if display {
            flags |= ES_DISPLAY_REQUIRED;
        }
        unsafe {
            SetThreadExecutionState(flags);
        }
    }

    pub fn set_no_activate(hwnd: isize, on: bool) {
        let hwnd = hwnd as HWND;
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let bits = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize;
            let next = if on { style | bits } else { style & !bits };
            if next != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
            }
        }
    }

    pub fn page_focus(hwnd: isize) -> super::PageFocus {
        use super::PageFocus;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, IsChild, GUITHREADINFO};

        let hwnd = hwnd as HWND;
        unsafe {
            if GetForegroundWindow() != hwnd {
                return PageFocus::Elsewhere;
            }
            let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let mut info: GUITHREADINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            if GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus.is_null() {
                return PageFocus::Frame;
            }
            // A página é desenhada por uma janela filha que pertence ao processo do WebView2.
            let mut owner = 0u32;
            GetWindowThreadProcessId(info.hwndFocus, &mut owner);
            if owner != std::process::id() && IsChild(hwnd, info.hwndFocus) != 0 {
                PageFocus::Page
            } else {
                PageFocus::Frame
            }
        }
    }

    pub fn show_no_activate(hwnd: isize) {
        unsafe {
            ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE);
        }
    }

    pub fn system_menu(hwnd: isize, maximized: bool, minimized: bool, resizable: bool, maximizable: bool, minimizable: bool) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnableMenuItem, GetCursorPos, GetSystemMenu, PostMessageW, SetForegroundWindow, SetMenuDefaultItem, TrackPopupMenu, MF_BYCOMMAND,
            MF_ENABLED, MF_GRAYED, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_SYSCOMMAND,
        };
        let hwnd = hwnd as HWND;
        unsafe {
            let menu = GetSystemMenu(hwnd, 0);
            if menu.is_null() {
                return;
            }
            let state = |on: bool| if on { MF_BYCOMMAND | MF_ENABLED } else { MF_BYCOMMAND | MF_GRAYED };
            // O Windows só ajusta esses itens sozinho quando o menu abre pela moldura padrão.
            EnableMenuItem(menu, SC_RESTORE, state(maximized || minimized));
            EnableMenuItem(menu, SC_MOVE, state(!maximized && !minimized));
            EnableMenuItem(menu, SC_SIZE, state(!maximized && !minimized && resizable));
            EnableMenuItem(menu, SC_MINIMIZE, state(!minimized && minimizable));
            EnableMenuItem(menu, SC_MAXIMIZE, state(!maximized && maximizable));
            EnableMenuItem(menu, SC_CLOSE, state(true));
            SetMenuDefaultItem(menu, SC_CLOSE, 0);
            let mut point = POINT { x: 0, y: 0 };
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, 0, hwnd, std::ptr::null());
            if command != 0 {
                PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
            }
        }
    }

    /// Caminho do programa de um processo.
    fn image_of(pid: u32) -> Option<std::path::PathBuf> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; 32_768];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size);
            CloseHandle(process);
            (ok != 0).then(|| std::ffi::OsString::from_wide(&buffer[..size as usize]).into())
        }
    }

    struct WindowSearch {
        exe: String,
        kind: &'static str,
    }

    unsafe extern "system" fn visit_window(hwnd: HWND, param: LPARAM) -> BOOL {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, IsWindowVisible};
        unsafe {
            let search = &mut *(param as *mut WindowSearch);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let is_game = image_of(pid).is_some_and(|path| path.to_string_lossy().to_lowercase() == search.exe);
            if !is_game {
                return 1;
            }
            let mut class = [0u16; 32];
            let size = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            // Classe das caixas de mensagem do Windows. Uma aberta vale mais que a janela atrás dela.
            if String::from_utf16_lossy(&class[..size]) == "#32770" {
                search.kind = "dialog";
                return 0;
            }
            search.kind = "window";
            1
        }
    }

    pub fn window_kind(exe: &str) -> &'static str {
        use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
        let mut search = WindowSearch { exe: exe.to_lowercase(), kind: "none" };
        unsafe {
            EnumWindows(Some(visit_window), &mut search as *mut WindowSearch as LPARAM);
        }
        search.kind
    }

    /// Janela invisível do tauri-plugin-single-instance (identifier do tauri.conf.json + "-sic"/"-siw").
    fn running_copy() -> Option<(u32, std::path::PathBuf)> {
        let class = wide(OsStr::new("org.medusa.launcher-sic"));
        let name = wide(OsStr::new("org.medusa.launcher-siw"));
        unsafe {
            let window = FindWindowW(class.as_ptr(), name.as_ptr());
            if window.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            image_of(pid).map(|path| (pid, path))
        }
    }

    pub fn replace_other_copy(quit_arg: &str) -> bool {
        let Ok(current) = std::env::current_exe() else { return true };
        let same = |other: &Path| match (other.canonicalize(), current.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => other.to_string_lossy().eq_ignore_ascii_case(&current.to_string_lossy()),
        };
        loop {
            let Some((pid, other)) = running_copy() else { return true };
            if same(&other) {
                return true;
            }
            // `--quit` passa pela instância única e chega à cópia aberta.
            let _ = std::process::Command::new(&current).arg(quit_arg).status();
            if wait_pid(pid, 12_000) {
                return true;
            }
            let text = format!(
                "Outra cópia da Medusa está aberta e ainda não fechou:\n{}\n\nEla pode estar terminando um save. Se for uma versão antiga, feche-a pelo ícone perto do relógio (botão direito, Sair).\n\nTentar de novo?",
                other.display()
            );
            let (text, title) = (wide(OsStr::new(&text)), wide(OsStr::new("Medusa")));
            let answer = unsafe {
                MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_RETRYCANCEL | MB_ICONINFORMATION | MB_SETFOREGROUND)
            };
            if answer != IDRETRY {
                return false;
            }
        }
    }

    /// Devolve false se o processo continuar aberto depois do prazo.
    pub fn wait_pid(pid: u32, timeout_ms: u32) -> bool {
        unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                return true;
            }
            let result = WaitForSingleObject(handle, timeout_ms);
            CloseHandle(handle);
            result == WAIT_OBJECT_0
        }
    }
}
