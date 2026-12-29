//! O ícone perto do relógio e os avisos do Windows, que saem dele.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_LARGE_ICON, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{abrir, recentes};
use crate::ingles::tr;
use crate::motor::{motor, registrar};
use crate::nucleo::abrir::Pedido;
use crate::sistema;
use crate::so::largo;

const DO_ICONE: u32 = WM_APP + 1;
const AVISAR: u32 = WM_APP + 2;
/// Clique no balão de um aviso (NIN_BALLOONUSERCLICK).
const NO_AVISO: u32 = WM_USER + 5;
const MOSTRAR: usize = 1;
const FECHAR: usize = 2;
const JOGOS: usize = 10;

static JANELA: AtomicIsize = AtomicIsize::new(0);
static LISTA: Mutex<Vec<(String, Pedido)>> = Mutex::new(Vec::new());

struct Aviso {
    titulo: String,
    texto: String,
    icone: HICON,
}

/// Um ícone feito de uma imagem.
fn icone(imagem: image::DynamicImage, lado: u32) -> HICON {
    let mut png = std::io::Cursor::new(Vec::new());
    let quadrada = imagem.resize_to_fill(lado, lado, image::imageops::FilterType::Triangle).into_rgba8();
    if quadrada.write_to(&mut png, image::ImageFormat::Png).is_err() {
        return std::ptr::null_mut();
    }
    let b = png.into_inner();
    unsafe { CreateIconFromResourceEx(b.as_ptr(), b.len() as u32, 1, 0x0003_0000, lado as i32, lado as i32, LR_DEFAULTCOLOR) }
}

fn da_medusa(lado: u32) -> HICON {
    image::load_from_memory(include_bytes!("../../recursos/icone.png")).map_or(std::ptr::null_mut(), |i| icone(i, lado))
}

fn dados(janela: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = janela;
    d.uID = 1;
    d
}

/// Copia um texto para um campo de tamanho fixo, sem cortar uma letra ao meio.
fn por(campo: &mut [u16], texto: &str) {
    let mut i = 0;
    for c in texto.chars() {
        let mut b = [0; 2];
        let b = c.encode_utf16(&mut b);
        if i + b.len() >= campo.len() {
            break;
        }
        campo[i..i + b.len()].copy_from_slice(b);
        i += b.len();
    }
    campo[i] = 0;
}

fn por_na_barra(janela: HWND) -> bool {
    let mut d = dados(janela);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = DO_ICONE;
    d.hIcon = da_medusa(unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32);
    por(&mut d.szTip, "Medusa");
    unsafe {
        let certo = Shell_NotifyIconW(NIM_ADD, &d) != 0;
        DestroyIcon(d.hIcon);
        certo
    }
}

fn menu(janela: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        let item = |n: usize, nome: &str| {
            AppendMenuW(m, MF_STRING, n, largo(nome.replace('&', "&&").as_ref()).as_ptr());
        };
        let linha = || {
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        };
        item(MOSTRAR, &tr("Abrir Medusa"));
        linha();
        let jogos = LISTA.lock().unwrap().clone();
        for (i, (nome, _)) in jogos.iter().enumerate() {
            item(JOGOS + i, nome);
        }
        if !jogos.is_empty() {
            linha();
        }
        item(FECHAR, &tr("Fechar"));
        let mut onde = POINT { x: 0, y: 0 };
        GetCursorPos(&mut onde);
        // Sem isto, o menu não some com um clique fora dele.
        SetForegroundWindow(janela);
        let escolha = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, onde.x, onde.y, 0, janela, std::ptr::null()) as usize;
        PostMessageW(janela, WM_NULL, 0, 0);
        DestroyMenu(m);
        match escolha {
            0 => {}
            MOSTRAR => motor().mostrar(),
            FECHAR => motor().sair(),
            n => {
                if let Some((_, pedido)) = jogos.get(n.wrapping_sub(JOGOS)) {
                    abrir(pedido.clone());
                }
            }
        }
    }
}

unsafe extern "system" fn atender(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        DO_ICONE => match l as u32 {
            WM_LBUTTONUP | NO_AVISO => motor().mostrar(),
            WM_RBUTTONUP => menu(janela),
            _ => {}
        },
        AVISAR => {
            let aviso = unsafe { Box::from_raw(l as *mut Aviso) };
            let mut d = dados(janela);
            d.uFlags = NIF_INFO;
            por(&mut d.szInfoTitle, &aviso.titulo);
            // Sem texto, o Windows não mostra nada.
            por(&mut d.szInfo, if aviso.texto.is_empty() { " " } else { &aviso.texto });
            d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
            d.hBalloonIcon = aviso.icone;
            unsafe {
                if Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
                    registrar(&format!("o Windows não mostrou o aviso: {}", aviso.titulo));
                }
                DestroyIcon(aviso.icone);
            }
        }
        // A barra de tarefas foi refeita: o ícone precisa voltar.
        m if m != 0 && m == barra_refeita() => {
            por_na_barra(janela);
        }
        _ => return unsafe { DefWindowProcW(janela, mensagem, w, l) },
    }
    0
}

fn barra_refeita() -> u32 {
    static NUMERO: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| unsafe { RegisterWindowMessageW(largo("TaskbarCreated".as_ref()).as_ptr()) });
    *NUMERO
}

pub fn criar() {
    let _ = std::thread::Builder::new().name("bandeja".into()).spawn(|| {
        *LISTA.lock().unwrap() = recentes();
        barra_refeita();
        let janela = sistema::janela_oculta("MedusaBandeja", "Medusa", atender);
        if janela.is_null() {
            return registrar("bandeja indisponível");
        }
        JANELA.store(janela as isize, Ordering::SeqCst);
        // Aberta junto com o Windows, a barra pode ainda não estar pronta: ela avisa quando estiver.
        por_na_barra(janela);
        sistema::ouvir();
    });
}

/// Refaz a lista dos jogos recentes.
pub fn atualizar() {
    std::thread::spawn(|| {
        let jogos = recentes();
        *LISTA.lock().unwrap() = jogos;
    });
}

/// Tira o ícone: sem isto, ele fica na barra até o mouse passar por cima.
pub fn tirar() {
    let janela = JANELA.swap(0, Ordering::SeqCst);
    if janela != 0 {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &dados(janela as HWND)) };
    }
}

/// Um aviso do próprio Windows.
pub fn avisar(titulo: &str, texto: &str, imagem: &str) {
    let janela = JANELA.load(Ordering::SeqCst);
    if janela == 0 {
        return registrar(&format!("aviso sem ícone na barra: {titulo}"));
    }
    let lado = unsafe { GetSystemMetrics(SM_CXICON) }.clamp(32, 128) as u32;
    let desenho = std::fs::read(imagem).ok().filter(|_| !imagem.is_empty()).and_then(|b| crate::imagens::decifrar(&b)).map_or(std::ptr::null_mut(), |i| icone(i, lado));
    let aviso = Box::new(Aviso { titulo: titulo.into(), texto: texto.into(), icone: if desenho.is_null() { da_medusa(lado) } else { desenho } });
    let aviso = Box::into_raw(aviso);
    if unsafe { PostMessageW(janela as HWND, AVISAR, 0, aviso as LPARAM) } == 0 {
        drop(unsafe { Box::from_raw(aviso) });
    }
}
