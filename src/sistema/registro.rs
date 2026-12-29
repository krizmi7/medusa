//! O Registro do Windows, só o que a Medusa usa.

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Registry::*;

use crate::so::{do_largo, largo};

pub const PESSOA: HKEY = HKEY_CURRENT_USER;
pub const MAQUINA: HKEY = HKEY_LOCAL_MACHINE;

struct Chave(HKEY);

impl Drop for Chave {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn abrir(raiz: HKEY, caminho: &str, para: u32) -> Option<Chave> {
    let mut chave = std::ptr::null_mut();
    let r = unsafe { RegOpenKeyExW(raiz, largo(caminho.as_ref()).as_ptr(), 0, para, &mut chave) };
    (r == 0).then_some(Chave(chave))
}

fn texto_de(chave: &Chave, nome: &str) -> Option<String> {
    let nome = largo(nome.as_ref());
    let mut tamanho = 0u32;
    unsafe {
        if RegGetValueW(chave.0, std::ptr::null(), nome.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut tamanho) != 0 {
            return None;
        }
        let mut dados = vec![0u16; tamanho as usize / 2 + 1];
        tamanho = (dados.len() * 2) as u32;
        let r = RegGetValueW(chave.0, std::ptr::null(), nome.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), dados.as_mut_ptr().cast(), &mut tamanho);
        (r == 0).then(|| do_largo(&dados))
    }
}

/// Um texto. Com o nome vazio, o valor "(Padrão)".
pub fn ler(raiz: HKEY, caminho: &str, nome: &str) -> Option<String> {
    texto_de(&abrir(raiz, caminho, KEY_READ)?, nome)
}

/// Um número.
pub fn ler_numero(raiz: HKEY, caminho: &str, nome: &str) -> Option<u32> {
    let (mut valor, mut tamanho) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(raiz, largo(caminho.as_ref()).as_ptr(), largo(nome.as_ref()).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut valor).cast(), &mut tamanho) };
    (r == 0).then_some(valor)
}

/// Os números e os dados de uma chave da pessoa, no formato do arquivo em que o Wine guarda o Registro.
pub fn como_o_wine(caminho: &str) -> Option<String> {
    let chave = abrir(PESSOA, caminho, KEY_READ)?;
    let mut linhas = vec![format!("[{}] 0", caminho.replace('\\', "\\\\"))];
    for i in 0.. {
        let (mut nome, mut dados) = (vec![0u16; 16_384], vec![0u8; 256 * 1024]);
        let (mut do_nome, mut dos_dados, mut tipo) = (nome.len() as u32, dados.len() as u32, 0u32);
        let r = unsafe { RegEnumValueW(chave.0, i, nome.as_mut_ptr(), &mut do_nome, std::ptr::null(), &mut tipo, dados.as_mut_ptr(), &mut dos_dados) };
        // 234: maior do que cabe. Não é uma conquista.
        if r == 234 {
            continue;
        }
        if r != 0 {
            break;
        }
        let nome = do_largo(&nome).replace('\\', "\\\\");
        let dados = &dados[..dos_dados as usize];
        linhas.push(match (tipo, <[u8; 4]>::try_from(dados)) {
            (REG_DWORD, Ok(n)) => format!("\"{nome}\"=dword:{:08x}", u32::from_le_bytes(n)),
            _ => format!("\"{nome}\"=hex:{}", dados.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(",")),
        });
    }
    Some(linhas.join("\n"))
}

/// Grava um texto, criando o caminho.
pub fn gravar(raiz: HKEY, caminho: &str, nome: &str, valor: &str) -> std::io::Result<()> {
    let valor = largo(valor.as_ref());
    let r = unsafe { RegSetKeyValueW(raiz, largo(caminho.as_ref()).as_ptr(), largo(nome.as_ref()).as_ptr(), REG_SZ, valor.as_ptr().cast(), (valor.len() * 2) as u32) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r as i32)) }
}

/// Apaga um valor. Não existir também serve.
pub fn apagar_valor(raiz: HKEY, caminho: &str, nome: &str) -> std::io::Result<()> {
    match unsafe { RegDeleteKeyValueW(raiz, largo(caminho.as_ref()).as_ptr(), largo(nome.as_ref()).as_ptr()) } {
        0 | 2 => Ok(()),
        r => Err(std::io::Error::from_raw_os_error(r as i32)),
    }
}

/// As pastas dos programas instalados desde `desde` (segundos desde 1970), como os instaladores as anotaram.
pub fn instalados_desde(desde: u64) -> Vec<String> {
    const LUGAR: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let mut saida = Vec::new();
    for (raiz, visao) in [(PESSOA, 0), (MAQUINA, KEY_WOW64_64KEY), (MAQUINA, KEY_WOW64_32KEY)] {
        let Some(lista) = abrir(raiz, LUGAR, KEY_READ | visao) else { continue };
        for i in 0.. {
            let mut nome = [0u16; 256];
            let mut tamanho = nome.len() as u32;
            let mut mudou: FILETIME = unsafe { std::mem::zeroed() };
            let r = unsafe { RegEnumKeyExW(lista.0, i, nome.as_mut_ptr(), &mut tamanho, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), &mut mudou) };
            if r != 0 {
                break;
            }
            let quando = ((mudou.dwHighDateTime as i64) << 32 | mudou.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600;
            if quando + 5 < desde as i64 {
                continue;
            }
            let Some(este) = abrir(raiz, &format!("{LUGAR}\\{}", do_largo(&nome)), KEY_READ | visao) else { continue };
            let pastas = ["Inno Setup: App Path", "InstallLocation"].iter().filter_map(|n| texto_de(&este, n));
            saida.extend(pastas.map(|p| p.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty()).map(|p| crate::nucleo::util::juntar(&p, "")));
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grava_le_e_apaga() {
        const LUGAR: &str = "Software\\MedusaTeste";
        gravar(PESSOA, LUGAR, "nome", "ção 日本").unwrap();
        assert_eq!(ler(PESSOA, LUGAR, "nome").as_deref(), Some("ção 日本"));
        apagar_valor(PESSOA, LUGAR, "nome").unwrap();
        apagar_valor(PESSOA, LUGAR, "nome").unwrap();
        assert_eq!(ler(PESSOA, LUGAR, "nome"), None);
        gravar(PESSOA, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MedusaTeste", "InstallLocation", "\"C:\\Jogos\\Dois\\..\\Um\"").unwrap();
        assert!(instalados_desde(1_700_000_000).contains(&"C:\\Jogos\\Um".to_string()));
        assert!(instalados_desde(9_700_000_000).is_empty());
        apagar_valor(PESSOA, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MedusaTeste", "InstallLocation").unwrap();
    }
}
