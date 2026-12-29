//! O Windows: programas, pastas e links, avisos e uma Medusa de cada vez.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::{SHFileOperationW, ShellExecuteW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::motor::{registrar, Motor};
use crate::so::largo;

/// Prepara um programa de linha de comando: sem isto, um terminal pisca na tela.
pub fn ambiente_original(comando: &mut Command) {
    comando.creation_flags(CREATE_NO_WINDOW);
}

#[path = "atalho.rs"]
pub mod atalho;
#[path = "registro.rs"]
pub mod registro;

// ---- programas -----------------------------------------------------------------------------------

/// Tudo o que entra aqui fecha quando a Medusa fecha, mesmo que ela caia: o Windows encerra o grupo com o dono.
fn grupo() -> HANDLE {
    static GRUPO: LazyLock<usize> = LazyLock::new(|| unsafe {
        let grupo = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut regra: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        regra.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(grupo, JobObjectExtendedLimitInformation, (&raw const regra).cast(), std::mem::size_of_val(&regra) as u32);
        grupo as usize
    });
    *GRUPO as HANDLE
}

/// No Linux, o sinal que encerra o ajudante. Aqui há um jeito só.
pub const FORA: i32 = 0;

/// Abre um ajudante que não sobrevive à Medusa: se ela cair, o sistema o encerra.
pub fn abrir_junto(comando: Command) -> std::io::Result<std::process::Child> {
    abrir_junto_com(comando, FORA)
}

pub fn abrir_junto_com(mut comando: Command, _sinal: i32) -> std::io::Result<std::process::Child> {
    use std::os::windows::io::AsRawHandle;
    // Sem isto, um terminal pisca na tela.
    comando.creation_flags(CREATE_NO_WINDOW);
    let filho = comando.spawn()?;
    unsafe { AssignProcessToJobObject(grupo(), filho.as_raw_handle() as HANDLE) };
    Ok(filho)
}

/// Um jogo (ou o que o abre): continua aberto se a Medusa fechar. A saída dele vai para o arquivo, se vier um.
pub fn abrir_programa(mut comando: Command, saida: Option<std::fs::File>) -> Result<std::process::Child, String> {
    comando.stdin(Stdio::null());
    match saida {
        Some(arquivo) => comando.stdout(arquivo.try_clone().map_err(|e| e.to_string())?).stderr(arquivo),
        None => comando.stdout(Stdio::null()).stderr(Stdio::null()),
    };
    comando.spawn().map_err(|e| e.to_string())
}

/// Abre pelo próprio Windows, como um duplo clique: arquivos, pastas, links e programas que pedem administrador.
pub fn executar(alvo: &str, args: &str, pasta: Option<&Path>, como_administrador: bool) -> Result<(), String> {
    let (alvo, args) = (largo(alvo.as_ref()), largo(args.as_ref()));
    let pasta = pasta.map(|p| largo(p.as_os_str()));
    let verbo = como_administrador.then(|| largo("runas".as_ref()));
    let r = unsafe {
        let com = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let r = ShellExecuteW(
            std::ptr::null_mut(),
            verbo.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            alvo.as_ptr(),
            if args.len() > 1 { args.as_ptr() } else { std::ptr::null() },
            pasta.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            SW_SHOWNORMAL,
        ) as isize;
        if com >= 0 {
            CoUninitialize();
        }
        r
    };
    match r {
        33.. => Ok(()),
        // A pessoa respondeu "Não" na pergunta do Windows.
        5 if como_administrador => Err("cancelado".into()),
        2 | 3 => Err("não encontrado".into()),
        31 => Err("nenhum programa abre este tipo de arquivo".into()),
        n => Err(format!("o Windows não abriu (código {n})")),
    }
}

/// Um programa aberto, para saber quando ele termina.
pub struct Aberto(HANDLE);

// Um número do Windows, que vale em qualquer linha.
unsafe impl Send for Aberto {}
unsafe impl Sync for Aberto {}

impl Aberto {
    /// Espera ele fechar e devolve o código com que terminou.
    pub fn esperar(&self) -> u32 {
        let mut codigo = 0;
        unsafe {
            WaitForSingleObject(self.0, INFINITE);
            GetExitCodeProcess(self.0, &mut codigo);
        }
        codigo
    }

    pub fn fechou(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    pub fn pid(&self) -> u32 {
        unsafe { GetProcessId(self.0) }
    }
}

impl Drop for Aberto {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// O programa pede administrador: só o próprio Windows pode abri-lo, depois de perguntar à pessoa.
pub const PEDE_ADMINISTRADOR: i32 = 740;
/// A pessoa respondeu "Não".
pub const RECUSADO: i32 = 1223;

/// Como `executar`, devolvendo o programa aberto. O erro é o código do Windows.
pub fn executar_e_seguir(alvo: &Path, args: &str, pasta: Option<&Path>, como_administrador: bool, escondido: bool) -> Result<Aberto, i32> {
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    let (alvo, args) = (largo(alvo.as_os_str()), largo(args.as_ref()));
    let pasta = pasta.map(|p| largo(p.as_os_str()));
    let verbo = largo("runas".as_ref());
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        i.lpVerb = if como_administrador { verbo.as_ptr() } else { std::ptr::null() };
        i.lpFile = alvo.as_ptr();
        i.lpParameters = args.as_ptr();
        i.lpDirectory = pasta.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
        i.nShow = if escondido { SW_HIDE } else { SW_SHOWNORMAL };
        let r = if ShellExecuteExW(&mut i) != 0 { Ok(Aberto(i.hProcess)) } else { Err(GetLastError() as i32) };
        if com >= 0 {
            CoUninitialize();
        }
        // Aberto por outro programa que já estava no ar: não há o que esperar.
        r.and_then(|a| if a.0.is_null() { Err(0) } else { Ok(a) })
    }
}

/// Um argumento como o Windows o separa (CommandLineToArgvW).
pub fn aspas(texto: &str) -> String {
    // A pasta sugerida a um instalador NSIS: ele a lê até o fim da linha, sem aspas.
    if texto.starts_with("/D=") {
        return texto.into();
    }
    if !texto.is_empty() && !texto.contains([' ', '\t', '"']) {
        return texto.into();
    }
    let mut s = String::from("\"");
    let mut barras = 0;
    for c in texto.chars() {
        match c {
            '\\' => barras += 1,
            '"' => {
                s.extend(std::iter::repeat_n('\\', barras * 2 + 1));
                s.push('"');
                barras = 0;
            }
            c => {
                s.extend(std::iter::repeat_n('\\', barras));
                s.push(c);
                barras = 0;
            }
        }
    }
    s.extend(std::iter::repeat_n('\\', barras * 2));
    s.push('"');
    s
}

/// Abre um programa e segue ele, sem perguntar nada. O erro é o código do Windows.
pub fn abrir_programa_com_codigo(mut comando: Command) -> Result<Aberto, i32> {
    use std::os::windows::io::IntoRawHandle;
    comando.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    comando.spawn().map(|filho| Aberto(filho.into_raw_handle() as HANDLE)).map_err(|e| e.raw_os_error().unwrap_or(2))
}

/// Abre um programa e segue ele. Se ele pedir administrador, o Windows pergunta.
pub fn abrir_e_seguir(programa: &Path, args: &[String], ambiente: &[(String, String)], pasta: Option<&Path>) -> Result<Aberto, String> {
    let mut c = Command::new(programa);
    c.envs(ambiente.iter().map(|(n, v)| (n, v)));
    for a in args {
        c.raw_arg(aspas(a));
    }
    if let Some(p) = pasta {
        c.current_dir(p);
    }
    let r = match abrir_programa_com_codigo(c) {
        Err(PEDE_ADMINISTRADOR) => executar_e_seguir(programa, &args.iter().map(|a| aspas(a)).collect::<Vec<_>>().join(" "), pasta, false, false),
        r => r,
    };
    r.map_err(|e| if e == RECUSADO { "O Windows precisa da sua permissão para abrir este programa.".into() } else { std::io::Error::from_raw_os_error(e).to_string() })
}

pub fn abrir(alvo: &str) -> Result<(), String> {
    if alvo.is_empty() {
        return Err("nada para abrir".into());
    }
    let caminho = Path::new(alvo);
    let pasta = caminho.is_file().then(|| caminho.parent()).flatten();
    executar(alvo, "", pasta, false)
}

/// Move um arquivo para a Lixeira do sistema, de onde dá para restaurar.
pub fn para_a_lixeira(arquivo: &Path) -> std::io::Result<()> {
    if !arquivo.exists() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    // Sem o caminho inteiro, o Windows apaga em vez de mandar para a Lixeira.
    let inteiro = std::path::absolute(arquivo)?;
    let mut lista = largo(inteiro.as_os_str());
    lista.push(0);
    let mut pedido: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    pedido.wFunc = FO_DELETE;
    pedido.pFrom = lista.as_ptr();
    pedido.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    match unsafe { SHFileOperationW(&mut pedido) } {
        0 if pedido.fAnyOperationsAborted == 0 => Ok(()),
        n => Err(std::io::Error::other(format!("a Lixeira não aceitou o arquivo (código {n})"))),
    }
}

pub fn mostrar_na_pasta(alvo: &str) -> Result<(), String> {
    let caminho = Path::new(alvo);
    if !caminho.exists() {
        let pasta = caminho.ancestors().find(|p| p.is_dir()).ok_or("não encontrado")?;
        return abrir(&pasta.to_string_lossy());
    }
    // O Explorador lê o argumento do jeito dele: as aspas vão só em volta do caminho.
    Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", alvo.replace('/', "\\"))).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// A nova espera esta terminar de fechar: senão ela acharia que já há uma aberta.
pub fn reabrir(programa: &Path) {
    let _ = Command::new(programa).env(DEPOIS_DE, std::process::id().to_string()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

const DEPOIS_DE: &str = "MEDUSA_DEPOIS_DE";

// ---- avisos --------------------------------------------------------------------------------------

pub fn notificar(_motor: Arc<Motor>, args: &Value) {
    let texto = |chave: &str| crate::ingles::tr(args[chave].as_str().unwrap_or("")).into_owned();
    crate::bandeja::avisar(&texto("title"), &texto("body"), args["icon"].as_str().unwrap_or(""));
}

/// O pedido vale para a linha que o faz, e ela vive tanto quanto a Medusa.
pub type Acordado = bool;

pub fn pedir_para_ficar_acordado(pedido: &mut Acordado, ligado: bool) {
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    if *pedido != ligado {
        unsafe { SetThreadExecutionState(if ligado { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
        *pedido = ligado;
    }
}

// ---- este PC -------------------------------------------------------------------------------------

/// O nome deste PC na rede, o mesmo que o Node dá.
pub fn nome_do_pc() -> String {
    use windows_sys::Win32::Networking::WinSock::{GetHostNameW, WSAStartup, WSADATA};
    let mut nome = [0u16; 256];
    unsafe {
        let mut dados: WSADATA = std::mem::zeroed();
        WSAStartup(0x0202, &mut dados);
        if GetHostNameW(nome.as_mut_ptr(), nome.len() as i32) != 0 {
            return std::env::var("COMPUTERNAME").unwrap_or_default();
        }
    }
    crate::so::do_largo(&nome)
}

/// O idioma do Windows, como em "pt-BR".
pub fn idioma() -> String {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut nome = [0u16; 85];
    unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, nome.as_mut_ptr(), nome.len() as i32, 0) };
    crate::so::do_largo(&nome)
}

/// Devolve ao sistema a sobra das alocações e as páginas que só serviram para abrir. O que ainda for usado volta sozinho.
pub fn soltar_memoria() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    unsafe {
        HeapCompact(GetProcessHeap(), 0);
        EmptyWorkingSet(GetCurrentProcess());
    }
}

// ---- uma Medusa de cada vez ----------------------------------------------------------------------
// O banco só aceita uma. Os nomes e o recado são os mesmos que a Medusa até a 1.4 usa (tauri-plugin-single-instance), então
// cada uma sabe quando a outra está aberta e consegue pedir para ela fechar. Abrir de novo a mesma Medusa mostra a que já está
// aberta; abrir outra versão a substitui.

const TRAVA: &str = "org.medusa.launcher-sim";
const CLASSE: &str = "org.medusa.launcher-sic";
const NOME: &str = "org.medusa.launcher-siw";
/// Pasta e argumentos separados por zero.
const RECADO: usize = 1543;
/// O mesmo, separados por "|", das versões mais antigas.
const RECADO_ANTIGO: usize = 1542;

pub enum Lugar {
    /// Só esta está aberta. A trava dura enquanto o programa durar.
    Livre(Option<()>),
    /// Já havia uma Medusa aberta: ela recebeu o pedido.
    Entregue,
    /// A outra Medusa está aberta e não fechou.
    Ocupado,
}

/// Qual Medusa é esta: a versão e a data do arquivo, para notar um arquivo trocado sem mudar a versão.
fn esta() -> isize {
    static ESTA: LazyLock<isize> = LazyLock::new(|| {
        let data = std::env::current_exe().ok().and_then(|a| std::fs::metadata(a).ok()).map_or(0, |m| crate::so::mudou(&m) / 1_000_000);
        let resumo = sha1_smol::Sha1::from(format!("{}/{data}", env!("CARGO_PKG_VERSION"))).digest().bytes();
        // Nunca 0 nem 1, que é o que as antigas respondem a um pedido que não conhecem.
        (i32::from_le_bytes([resumo[0], resumo[1], resumo[2], resumo[3] & 0x7f]) | 2) as isize
    });
    *ESTA
}

fn mensagem_qual() -> u32 {
    static QUAL: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(largo("MedusaQual".as_ref()).as_ptr()) });
    *QUAL
}

fn janela_da_outra() -> HWND {
    unsafe { FindWindowW(largo(CLASSE.as_ref()).as_ptr(), largo(NOME.as_ref()).as_ptr()) }
}

/// Há uma Medusa aberta, seja qual for?
pub fn ha_outra() -> bool {
    !janela_da_outra().is_null()
}

fn chamar(janela: HWND, args: &[String]) -> bool {
    let mut texto = std::env::current_dir().unwrap_or_default().to_string_lossy().into_owned();
    for a in args {
        texto.push('\0');
        texto.push_str(a);
    }
    let recado = COPYDATASTRUCT { dwData: RECADO, cbData: texto.len() as u32, lpData: texto.as_ptr() as *mut c_void };
    unsafe {
        // Quem está na frente pode ceder a vez: sem isto, a janela da outra só piscaria na barra.
        let mut pid = 0;
        GetWindowThreadProcessId(janela, &mut pid);
        AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(janela, WM_COPYDATA, 0, (&raw const recado) as LPARAM, SMTO_NORMAL, 10_000, std::ptr::null_mut()) != 0
    }
}

fn qual(janela: HWND) -> Option<isize> {
    let mut resposta = 0usize;
    let certo = unsafe { SendMessageTimeoutW(janela, mensagem_qual(), 0, 0, SMTO_ABORTIFHUNG, 3000, &mut resposta) };
    (certo != 0).then_some(resposta as isize)
}

/// Espera um programa terminar.
pub fn esperar_programa(pid: u32, limite: Duration) -> bool {
    unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if p.is_null() {
            return true;
        }
        let r = WaitForSingleObject(p, limite.as_millis() as u32);
        CloseHandle(p);
        r == WAIT_OBJECT_0
    }
}

pub fn tomar_lugar() -> Lugar {
    esta();
    let inicio = Instant::now();
    if let Some(antiga) = std::env::var(DEPOIS_DE).ok().and_then(|p| p.parse::<u32>().ok()) {
        unsafe { std::env::remove_var(DEPOIS_DE) };
        esperar_programa(antiga, Duration::from_secs(20));
    }
    let mut pediu = false;
    loop {
        let trava = unsafe { CreateMutexW(std::ptr::null(), 1, largo(TRAVA.as_ref()).as_ptr()) };
        if trava.is_null() {
            return Lugar::Livre(None);
        }
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            abrir_recepcao();
            return Lugar::Livre(Some(()));
        }
        // Não segura a trava da outra.
        unsafe { CloseHandle(trava) };
        let janela = janela_da_outra();
        if !janela.is_null() {
            if qual(janela) == Some(esta()) {
                chamar(janela, &std::env::args().collect::<Vec<_>>());
                return Lugar::Entregue;
            }
            // Outra versão: fecha pelo caminho normal, que espera os saves em andamento.
            if !pediu {
                pediu = chamar(janela, &["Medusa".into(), "--quit".into()]);
            }
        }
        if inicio.elapsed() > Duration::from_secs(65) {
            return Lugar::Ocupado;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// `--quit`: pede para a Medusa aberta fechar.
pub fn pedir_saida() {
    let janela = janela_da_outra();
    if !janela.is_null() {
        chamar(janela, &["Medusa".into(), "--quit".into()]);
    }
}

fn atender(args: Vec<String>) {
    std::thread::spawn(move || {
        let desde = Instant::now();
        // O pedido pode chegar enquanto esta ainda abre.
        let motor = loop {
            if let Some(m) = crate::motor::se_pronto() {
                break m;
            }
            if desde.elapsed() > Duration::from_secs(20) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if args.iter().any(|a| a == "--quit") {
            motor.sair();
        } else if let Some(chave) = crate::nucleo::abrir::link_de_jogo(&args) {
            crate::nucleo::abrir::pelo_atalho(motor, &chave);
        } else {
            motor.mostrar();
        }
    });
}

unsafe extern "system" fn recepcao(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if mensagem == mensagem_qual() {
        return esta();
    }
    if mensagem != WM_COPYDATA {
        return unsafe { DefWindowProcW(janela, mensagem, w, l) };
    }
    let recado = unsafe { &*(l as *const COPYDATASTRUCT) };
    let separador = match recado.dwData {
        RECADO => '\0',
        RECADO_ANTIGO => '|',
        _ => return 1,
    };
    let bytes = if recado.lpData.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(recado.lpData as *const u8, recado.cbData as usize) } };
    let texto = String::from_utf8_lossy(bytes);
    let texto = if separador == '|' { texto.split('\0').next().unwrap_or("") } else { &texto };
    atender(texto.split(separador).skip(1).map(String::from).collect());
    1
}

/// A janela, sem nada para ver, que recebe os pedidos das outras Medusas.
fn abrir_recepcao() {
    let (pronto, espera) = mpsc::channel();
    let _ = std::thread::Builder::new().name("recepcao".into()).spawn(move || {
        let janela = janela_oculta(CLASSE, NOME, recepcao);
        let _ = pronto.send(!janela.is_null());
        ouvir();
    });
    if espera.recv_timeout(Duration::from_secs(5)) != Ok(true) {
        registrar("a recepção de outras Medusas não abriu");
    }
}

pub type Atendente = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Uma janela que não aparece em lugar nenhum: só recebe mensagens.
pub fn janela_oculta(classe: &str, nome: &str, quem: Atendente) -> HWND {
    unsafe {
        let (classe, nome) = (largo(classe.as_ref()), largo(nome.as_ref()));
        let aqui = GetModuleHandleW(std::ptr::null());
        let mut c: WNDCLASSEXW = std::mem::zeroed();
        c.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        c.lpfnWndProc = Some(quem);
        c.hInstance = aqui;
        c.lpszClassName = classe.as_ptr();
        RegisterClassExW(&c);
        CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, classe.as_ptr(), nome.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), aqui, std::ptr::null())
    }
}

/// Entrega as mensagens às janelas desta linha, para sempre.
pub fn ouvir() {
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn manda_para_a_lixeira() {
        let arquivo = std::env::temp_dir().join(format!("medusa lixeira ção {}.txt", std::process::id()));
        std::fs::write(&arquivo, "x").unwrap();
        para_a_lixeira(&arquivo).unwrap();
        assert!(!arquivo.exists());
        assert!(para_a_lixeira(&arquivo).is_err());
    }

    #[test]
    fn este_pc() {
        assert!(!nome_do_pc().is_empty());
        assert!(idioma().len() >= 2);
        assert!(esta() > 1);
    }

    #[test]
    fn aspas_do_windows() {
        assert_eq!(aspas("-dx11"), "-dx11");
        assert_eq!(aspas("C:\\Meus Jogos\\"), "\"C:\\Meus Jogos\\\\\"");
        assert_eq!(aspas("a\"b"), "\"a\\\"b\"");
        assert_eq!(aspas(""), "\"\"");
        assert_eq!(aspas("/D=C:\\Um jogo"), "/D=C:\\Um jogo");
    }

    #[test]
    fn segue_um_programa() {
        let cmd = Path::new(&std::env::var("SystemRoot").unwrap()).join("System32\\cmd.exe");
        assert_eq!(abrir_e_seguir(&cmd, &["/c".into(), "exit 5".into()], &[], None).unwrap().esperar(), 5);
        assert_eq!(executar_e_seguir(&cmd, "/c exit 6", None, false, true).ok().map(|a| a.esperar()), Some(6));
        assert!(abrir_e_seguir(Path::new("C:\\nao\\existe.exe"), &[], &[], None).is_err());
    }

    #[test]
    fn ajudante_abre_sem_terminal() {
        let mut c = Command::new("cmd.exe");
        c.args(["/c", "exit 7"]);
        assert_eq!(abrir_junto(c).unwrap().wait().unwrap().code(), Some(7));
    }
}
