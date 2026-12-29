//! O aviso no Windows: uma janela transparente, sempre em cima, que não pega o foco nem o mouse.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Janela, Lugar};
use crate::so::largo;

pub struct Tela {
    janela: HWND,
    escala: f32,
    canto: POINT,
    erguida: Instant,
}

fn erro(o_que: &str) -> String {
    format!("{o_que} (código {})", unsafe { GetLastError() })
}

unsafe extern "system" fn atender(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        // Os cliques passam para o jogo, e a janela em uso continua a mesma.
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => unsafe { DefWindowProcW(janela, mensagem, w, l) },
    }
}

/// O monitor da janela em uso (o do jogo): a parte livre dele, sem a barra de tarefas, e a escala. Com um jogo em tela cheia, o
/// monitor inteiro.
fn monitor() -> Option<(RECT, f32)> {
    unsafe {
        let em_uso = GetForegroundWindow();
        let m = MonitorFromWindow(em_uso, MONITOR_DEFAULTTOPRIMARY);
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut i) == 0 {
            return None;
        }
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let (mut j, t) = (std::mem::zeroed::<RECT>(), i.rcMonitor);
        let cheia = !em_uso.is_null() && GetWindowRect(em_uso, &mut j) != 0 && j.left <= t.left && j.top <= t.top && j.right >= t.right && j.bottom >= t.bottom;
        Some((if cheia { t } else { i.rcWork }, (dx as f32 / 96.0).clamp(1.0, 4.0)))
    }
}

impl Tela {
    pub fn abrir(lugar: Lugar) -> Result<Tela, String> {
        let (area, escala) = monitor().ok_or_else(|| erro("monitor não achado"))?;
        let (l, a) = super::desenho::medida(escala);
        let canto = POINT {
            x: area.left + (area.right - area.left - l as i32) * lugar.coluna as i32 / 2,
            y: if lugar.embaixo { area.bottom - a as i32 } else { area.top },
        };
        unsafe {
            let classe = largo("MedusaAviso".as_ref());
            let aqui = GetModuleHandleW(std::ptr::null());
            let mut c: WNDCLASSEXW = std::mem::zeroed();
            c.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            c.lpfnWndProc = Some(atender);
            c.hInstance = aqui;
            c.lpszClassName = classe.as_ptr();
            // Já registrada pelo aviso anterior: continua valendo.
            RegisterClassExW(&c);
            let jeito = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let janela = CreateWindowExW(jeito, classe.as_ptr(), largo("Medusa".as_ref()).as_ptr(), WS_POPUP, canto.x, canto.y, l as i32, a as i32, std::ptr::null_mut(), std::ptr::null_mut(), aqui, std::ptr::null());
            if janela.is_null() {
                return Err(erro("janela não criada"));
            }
            ShowWindow(janela, SW_SHOWNOACTIVATE);
            Ok(Tela { janela, escala, canto, erguida: Instant::now() })
        }
    }

    /// Volta para cima de tudo: outro programa pode ter entrado na frente.
    fn erguer(&mut self) {
        self.erguida = Instant::now();
        unsafe { SetWindowPos(self.janela, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW) };
    }
}

impl Janela for Tela {
    fn escala(&self) -> f32 {
        self.escala
    }

    fn quadro(&mut self, pixels: &[u32], largura: u32, altura: u32) -> Result<(), String> {
        if pixels.len() < (largura * altura) as usize {
            return Err("quadro incompleto".into());
        }
        if self.erguida.elapsed() > Duration::from_millis(500) {
            self.erguer();
        }
        unsafe {
            let tela = GetDC(std::ptr::null_mut());
            let folha = CreateCompatibleDC(tela);
            let mut m: BITMAPINFO = std::mem::zeroed();
            m.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            // Negativa: de cima para baixo.
            (m.bmiHeader.biWidth, m.bmiHeader.biHeight, m.bmiHeader.biPlanes, m.bmiHeader.biBitCount) = (largura as i32, -(altura as i32), 1, 32);
            let mut memoria = std::ptr::null_mut();
            let figura = CreateDIBSection(folha, &m, DIB_RGB_COLORS, &mut memoria, std::ptr::null_mut(), 0);
            let mut certo = 0;
            if !figura.is_null() {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), memoria.cast::<u32>(), (largura * altura) as usize);
                let antes = SelectObject(folha, figura);
                let (tamanho, origem) = (SIZE { cx: largura as i32, cy: altura as i32 }, POINT { x: 0, y: 0 });
                let mistura = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                certo = UpdateLayeredWindow(self.janela, tela, &self.canto, &tamanho, folha, &origem, 0, &mistura, ULW_ALPHA);
                SelectObject(folha, antes);
                DeleteObject(figura);
            }
            let falha = erro("quadro não desenhado");
            DeleteDC(folha);
            ReleaseDC(std::ptr::null_mut(), tela);
            if certo == 0 { Err(falha) } else { Ok(()) }
        }
    }

    fn esperar(&mut self, prazo: Duration) -> Result<(), String> {
        let fim = Instant::now() + prazo;
        unsafe {
            let mut m: MSG = std::mem::zeroed();
            loop {
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                if IsWindow(self.janela) == 0 {
                    return Err("a janela foi fechada".into());
                }
                let falta = fim.saturating_duration_since(Instant::now());
                if falta.is_zero() {
                    return Ok(());
                }
                MsgWaitForMultipleObjects(0, std::ptr::null(), 0, falta.as_millis().max(1) as u32, QS_ALLINPUT);
            }
        }
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.janela) };
    }
}
