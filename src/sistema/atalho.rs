//! Atalhos do Windows (.lnk), feitos pelo próprio sistema.

use std::ffi::c_void;
use std::path::Path;

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};

use crate::so::largo;

const SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const I_SHELL_LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const I_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

type Texto = unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT;

/// As funções dos dois objetos, na ordem em que o Windows as define. As que não são usadas só guardam o lugar.
#[repr(C)]
struct Base {
    pedir: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    segurar: unsafe extern "system" fn(*mut c_void) -> u32,
    soltar: unsafe extern "system" fn(*mut c_void) -> u32,
}
#[repr(C)]
struct Ligacao {
    base: Base,
    ler: [usize; 4],
    descricao: Texto,
    ler_pasta: usize,
    pasta: Texto,
    ler_args: usize,
    args: Texto,
    outros: [usize; 5],
    icone: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT,
    relativo: usize,
    resolver: usize,
    programa: Texto,
}
#[repr(C)]
struct Arquivo {
    base: Base,
    outros: [usize; 3],
    gravar: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT,
}

/// Cria (ou refaz) um atalho.
pub fn criar(atalho: &Path, programa: &Path, args: &str, descricao: &str, icone: &Path) -> Result<(), String> {
    let certo = |r: HRESULT| if r >= 0 { Ok(()) } else { Err(format!("o Windows não criou o atalho (código {r:#x})")) };
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let fazer = || -> Result<(), String> {
            let mut l: *mut *const Ligacao = std::ptr::null_mut();
            certo(CoCreateInstance(&SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &I_SHELL_LINK, (&raw mut l).cast()))?;
            let (eu, f) = (l.cast::<c_void>(), &**l);
            let r = (|| {
                certo((f.programa)(eu, largo(programa.as_os_str()).as_ptr()))?;
                certo((f.args)(eu, largo(args.as_ref()).as_ptr()))?;
                certo((f.pasta)(eu, largo(programa.parent().unwrap_or(programa).as_os_str()).as_ptr()))?;
                certo((f.descricao)(eu, largo(descricao.as_ref()).as_ptr()))?;
                certo((f.icone)(eu, largo(icone.as_os_str()).as_ptr(), 0))?;
                let mut a: *mut *const Arquivo = std::ptr::null_mut();
                certo((f.base.pedir)(eu, &I_PERSIST_FILE, (&raw mut a).cast()))?;
                let g = &**a;
                let r = certo((g.gravar)(a.cast(), largo(atalho.as_os_str()).as_ptr(), 1));
                (g.base.soltar)(a.cast());
                r
            })();
            (f.base.soltar)(eu);
            r
        };
        let r = fazer();
        if com >= 0 {
            CoUninitialize();
        }
        r
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn cria_um_atalho() {
        let pasta = std::env::temp_dir().join(format!("medusa atalho ç {}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let (a, p) = (pasta.join("Jogo é bom.lnk"), std::env::current_exe().unwrap());
        super::criar(&a, &p, "medusa://run?shop=steam&objectId=1", "Jogo", &p).unwrap();
        let dados = std::fs::read(&a).unwrap();
        assert_eq!(&dados[..4], &[0x4c, 0, 0, 0]);
        let largo: Vec<u8> = "medusa://run?shop=steam&objectId=1".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(dados.windows(largo.len()).any(|j| j == largo));
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
