//! Os programas abertos, para saber quais jogos estão rodando. No Linux, lê /proc direto, só o que a Medusa usa.

#[cfg(not(windows))]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Processo {
    pub pid: u32,
    pub nome: String,
    pub pasta: Option<String>,
    pub programa: Option<String>,
    /// O nome é o do próprio programa, e não o de uma thread dele.
    pub principal: bool,
    /// Pasta do Proton em que ele roda.
    pub prefixo: Option<String>,
    /// Quando abriu, em segundos desde 1970. Só no Windows.
    pub desde: Option<i64>,
}

#[cfg(not(windows))]
mod linux {
    use std::collections::BTreeSet;
    use std::io::Read;
    use std::path::{Path, PathBuf};

    use super::Processo;

    const PREFIXO: &[u8] = b"STEAM_COMPAT_DATA_PATH=";

    fn texto(p: PathBuf) -> String {
        p.to_string_lossy().into_owned()
    }

    fn nome(pasta: &Path) -> Option<String> {
        let mut bytes = Vec::with_capacity(16);
        std::fs::File::open(pasta.join("comm")).ok()?.read_to_end(&mut bytes).ok()?;
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|n| !n.is_empty())
    }

    fn numeros(pasta: &Path) -> Vec<u32> {
        let mut lista: Vec<u32> = std::fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        lista.sort_unstable();
        lista
    }

    /// Programas do sistema não mudam o nome das threads para o de um jogo.
    fn do_sistema(exe: &str) -> bool {
        let base = exe.rsplit('/').next().unwrap_or("");
        !base.starts_with("wine") && ["/usr/", "/bin/", "/lib", "/opt/", "/app/"].iter().any(|p| exe.starts_with(p))
    }

    pub fn abertos() -> Vec<Processo> {
        listar(Path::new("/proc"))
    }

    /// O programa carregou esta biblioteca? O caminho vem em minúsculas.
    pub fn usa(pid: u32, biblioteca: &str) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/maps")).is_ok_and(|m| m.to_lowercase().contains(biblioteca))
    }

    fn listar(raiz: &Path) -> Vec<Processo> {
        let mut lista = Vec::new();
        let mut ambiente = Vec::new();
        for pid in numeros(raiz) {
            let pasta = raiz.join(pid.to_string());
            let exe = std::fs::read_link(pasta.join("exe")).ok().map(texto).map(|e| match e.strip_suffix(" (deleted)") {
                // O programa foi atualizado enquanto estava aberto.
                Some(certo) => certo.to_string(),
                None => e,
            });
            let cwd = std::fs::read_link(pasta.join("cwd")).ok().map(texto);
            // Do núcleo do sistema, ou de outra pessoa: não dá para saber de onde é.
            if exe.is_none() && cwd.is_none() {
                continue;
            }
            let Some(nome_dele) = nome(&pasta) else { continue };
            ambiente.clear();
            if let Ok(mut arquivo) = std::fs::File::open(pasta.join("environ")) {
                let _ = arquivo.read_to_end(&mut ambiente);
            }
            // Repetida, vale a última, como num objeto do JavaScript.
            let prefixo = ambiente.split(|b| *b == 0).rev().find_map(|v| v.strip_prefix(PREFIXO)).map(|v| String::from_utf8_lossy(v).into_owned());
            // Alguns jogos trocam o nome da thread principal; o do programa fica em outra.
            let mut outros = BTreeSet::new();
            if prefixo.is_some() || exe.as_deref().is_some_and(|e| !do_sistema(e)) {
                let tarefas = pasta.join("task");
                outros.extend(numeros(&tarefas).into_iter().filter(|t| *t != pid).filter_map(|t| nome(&tarefas.join(t.to_string()))));
                outros.remove(&nome_dele);
            }
            let com = |nome: String, principal: bool| Processo { pid, nome, principal, pasta: cwd.clone(), programa: exe.clone(), prefixo: prefixo.clone(), desde: None };
            lista.push(com(nome_dele, true));
            lista.extend(outros.into_iter().map(|n| com(n, false)));
        }
        lista
    }
}

#[cfg(windows)]
mod windows {
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::*;

    use super::Processo;
    use crate::so::do_largo;

    /// O caminho do programa e quando ele abriu. Funciona também com os abertos como administrador.
    fn detalhes(pid: u32) -> Option<(String, i64)> {
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                return None;
            }
            let mut nome = vec![0u16; 32_768];
            let mut tamanho = nome.len() as u32;
            let certo = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, nome.as_mut_ptr(), &mut tamanho) != 0;
            let (mut desde, mut a, mut b, mut c): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
            GetProcessTimes(p, &mut desde, &mut a, &mut b, &mut c);
            CloseHandle(p);
            // Centenas de nanossegundos desde 1601.
            let desde = ((desde.dwHighDateTime as i64) << 32 | desde.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600;
            certo.then(|| (do_largo(&nome[..tamanho as usize]), desde))
        }
    }

    pub fn abertos() -> Vec<Processo> {
        let mut lista = Vec::new();
        unsafe {
            let retrato = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if retrato == INVALID_HANDLE_VALUE {
                return lista;
            }
            let mut p: PROCESSENTRY32W = std::mem::zeroed();
            p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut mais = Process32FirstW(retrato, &mut p) != 0;
            while mais {
                if p.th32ProcessID != 0 {
                    let (programa, desde) = detalhes(p.th32ProcessID).unzip();
                    let pasta = programa.as_deref().and_then(|c| Path::new(c).parent()).map(|c| c.to_string_lossy().into_owned());
                    lista.push(Processo { pid: p.th32ProcessID, nome: do_largo(&p.szExeFile), pasta, programa, principal: true, prefixo: None, desde });
                }
                mais = Process32NextW(retrato, &mut p) != 0;
            }
            CloseHandle(retrato);
        }
        lista
    }

    /// Quanta memória, em MB, só este programa e os que ele abriu usam: (nome, MB).
    pub fn memoria_daqui() -> Vec<(String, f64)> {
        use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
        let mut meus = vec![(std::process::id(), "Medusa".to_string())];
        unsafe {
            let retrato = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut p: PROCESSENTRY32W = std::mem::zeroed();
            p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut mais = Process32FirstW(retrato, &mut p) != 0;
            while mais {
                if meus.iter().any(|m| m.0 == p.th32ParentProcessID) {
                    meus.push((p.th32ProcessID, do_largo(&p.szExeFile)));
                }
                mais = Process32NextW(retrato, &mut p) != 0;
            }
            CloseHandle(retrato);
            meus.into_iter()
                .filter(|(_, nome)| !nome.eq_ignore_ascii_case("conhost.exe"))
                .map(|(pid, nome)| {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
                    let tamanho = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                    K32GetProcessMemoryInfo(h, (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), tamanho);
                    CloseHandle(h);
                    (nome, m.PrivateUsage as f64 / 1_048_576.0)
                })
                .collect()
        }
    }

    /// O programa carregou esta biblioteca? O caminho vem em minúsculas.
    pub fn usa(pid: u32, biblioteca: &str) -> bool {
        let procurada = crate::nucleo::util::juntar(biblioteca, "").to_lowercase();
        unsafe {
            // As bibliotecas de um programa de 32 bits também entram.
            let retrato = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if retrato == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut m: MODULEENTRY32W = std::mem::zeroed();
            m.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut mais = Module32FirstW(retrato, &mut m) != 0;
            let mut achou = false;
            while mais && !achou {
                achou = do_largo(&m.szExePath).to_lowercase() == procurada;
                mais = Module32NextW(retrato, &mut m) != 0;
            }
            CloseHandle(retrato);
            achou
        }
    }

    /// Algum destes programas mostra uma janela de verdade? Uma caixa de mensagem (um erro, por exemplo) não conta.
    pub fn com_janela(pids: &[u32]) -> bool {
        use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        struct Busca<'a>(&'a [u32], bool);
        unsafe extern "system" fn ver(janela: HWND, busca: LPARAM) -> i32 {
            unsafe {
                let busca = &mut *(busca as *mut Busca);
                let mut pid = 0;
                GetWindowThreadProcessId(janela, &mut pid);
                if !busca.0.contains(&pid) || IsWindowVisible(janela) == 0 {
                    return 1;
                }
                let (mut classe, mut r) = ([0u16; 64], std::mem::zeroed::<RECT>());
                GetClassNameW(janela, classe.as_mut_ptr(), classe.len() as i32);
                GetWindowRect(janela, &mut r);
                // #32770: a classe das caixas de mensagem.
                busca.1 = do_largo(&classe) != "#32770" && (r.right - r.left > 200 && r.bottom - r.top > 150 || IsIconic(janela) != 0);
                !busca.1 as i32
            }
        }
        let mut busca = Busca(pids, false);
        unsafe { EnumWindows(Some(ver), (&raw mut busca) as LPARAM) };
        busca.1
    }

    #[cfg(test)]
    mod testes {
        #[test]
        fn ve_as_bibliotecas() {
            let kernel = crate::pastas::do_sistema("kernel32.dll").to_string_lossy().to_lowercase();
            assert!(super::usa(std::process::id(), &kernel));
            assert!(!super::usa(std::process::id(), "c:\\nada.dll"));
        }

        #[test]
        fn acha_este_programa() {
            let eu = std::env::current_exe().unwrap();
            let lista = super::abertos();
            let p = lista.iter().find(|p| p.pid == std::process::id()).unwrap();
            assert!(p.programa.as_deref().unwrap().eq_ignore_ascii_case(&eu.to_string_lossy()));
            assert!(p.desde.unwrap() > 1_600_000_000);
        }
    }
}
