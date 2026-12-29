//! As diferenças pequenas entre o Linux e o Windows: datas, disco, processos e arquivos. O que é maior tem arquivo próprio
//! (sistema/, bandeja/, avisos/, processos.rs).

use std::fs::File;
use std::io;
use std::path::Path;

// ---- datas ---------------------------------------------------------------------------------------

/// Um instante separado em partes. Os nomes e as contas são os do C: o ano conta de 1900 e o mês de 0.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Partes {
    pub tm_year: i32,
    pub tm_mon: i32,
    pub tm_mday: i32,
    pub tm_hour: i32,
    pub tm_min: i32,
    pub tm_sec: i32,
    /// Diferença para o horário universal, em segundos.
    pub tm_gmtoff: i64,
}

fn dias(ano: i64, mes: i64, dia: i64) -> i64 {
    let a = ano - (mes <= 2) as i64;
    let era = a.div_euclid(400);
    let aa = a - era * 400;
    let d = (153 * (mes + if mes > 2 { -3 } else { 9 }) + 2) / 5 + dia - 1;
    era * 146_097 + aa * 365 + aa / 4 - aa / 100 + d - 719_468
}

/// No horário universal.
pub fn universal(quando: i64) -> Partes {
    let (d, s) = (quando.div_euclid(86_400), quando.rem_euclid(86_400));
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let r = z - era * 146_097;
    let aa = (r - r / 1460 + r / 36_524 - r / 146_096) / 365;
    let no_ano = r - (365 * aa + aa / 4 - aa / 100);
    let m = (5 * no_ano + 2) / 153;
    let (dia, mes) = (no_ano - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let ano = aa + era * 400 + (mes <= 2) as i64;
    Partes { tm_year: (ano - 1900) as i32, tm_mon: mes as i32 - 1, tm_mday: dia as i32, tm_hour: (s / 3600) as i32, tm_min: (s / 60 % 60) as i32, tm_sec: (s % 60) as i32, tm_gmtoff: 0 }
}

/// Os segundos de partes no horário universal. Aceita dia 31 num mês de 30, como o C.
pub fn de_universal(p: &Partes) -> i64 {
    dias(p.tm_year as i64 + 1900, p.tm_mon as i64 + 1, 1) * 86_400 + (p.tm_mday as i64 - 1) * 86_400 + p.tm_hour as i64 * 3600 + p.tm_min as i64 * 60 + p.tm_sec as i64
}

#[cfg(not(windows))]
mod relogio {
    use super::Partes;

    pub fn local(quando: i64) -> Partes {
        let mut p: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&quando, &mut p) };
        Partes { tm_year: p.tm_year, tm_mon: p.tm_mon, tm_mday: p.tm_mday, tm_hour: p.tm_hour, tm_min: p.tm_min, tm_sec: p.tm_sec, tm_gmtoff: p.tm_gmtoff }
    }

    pub fn de_local(p: &Partes) -> i64 {
        let mut c: libc::tm = unsafe { std::mem::zeroed() };
        (c.tm_year, c.tm_mon, c.tm_mday, c.tm_hour, c.tm_min, c.tm_sec, c.tm_isdst) = (p.tm_year, p.tm_mon, p.tm_mday, p.tm_hour, p.tm_min, p.tm_sec, -1);
        unsafe { libc::mktime(&mut c) }
    }
}

#[cfg(windows)]
mod relogio {
    use super::{de_universal, universal, Partes};
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::{SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime};

    fn para(p: &Partes) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: (p.tm_year + 1900).clamp(1601, 30_827) as u16,
            wMonth: (p.tm_mon + 1) as u16,
            wDayOfWeek: 0,
            wDay: p.tm_mday as u16,
            wHour: p.tm_hour as u16,
            wMinute: p.tm_min as u16,
            wSecond: p.tm_sec as u16,
            wMilliseconds: 0,
        }
    }

    fn de(s: &SYSTEMTIME) -> Partes {
        Partes { tm_year: s.wYear as i32 - 1900, tm_mon: s.wMonth as i32 - 1, tm_mday: s.wDay as i32, tm_hour: s.wHour as i32, tm_min: s.wMinute as i32, tm_sec: s.wSecond as i32, tm_gmtoff: 0 }
    }

    pub fn local(quando: i64) -> Partes {
        let u = universal(quando);
        let mut s = para(&u);
        if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &para(&u), &mut s) } == 0 {
            return u;
        }
        let mut p = de(&s);
        p.tm_gmtoff = de_universal(&p) - quando;
        p
    }

    pub fn de_local(p: &Partes) -> i64 {
        // Arruma antes o que passou do limite (dia 31 de abril).
        let certo = universal(de_universal(p));
        let mut s = para(&certo);
        if unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), &para(&certo), &mut s) } == 0 {
            return de_universal(p);
        }
        de_universal(&de(&s))
    }
}

/// No horário da pessoa.
pub use relogio::{de_local, local};

// ---- arquivos ------------------------------------------------------------------------------------

/// Quando o arquivo mudou, em nanossegundos desde 1970.
pub fn mudou(m: &std::fs::Metadata) -> i128 {
    match m.modified().map(|t| t.duration_since(std::time::UNIX_EPOCH)) {
        Ok(Ok(d)) => d.as_nanos() as i128,
        Ok(Err(antes)) => -(antes.duration().as_nanos() as i128),
        Err(_) => 0,
    }
}

/// Lê um pedaço do arquivo sem mexer em quem mais o lê.
#[cfg(unix)]
pub fn ler_em(arquivo: &File, destino: &mut [u8], em: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(arquivo, destino, em)
}

#[cfg(windows)]
pub fn ler_em(arquivo: &File, mut destino: &mut [u8], mut em: u64) -> io::Result<()> {
    // `seek_read` pode ler menos que o pedido.
    while !destino.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(arquivo, destino, em) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                destino = &mut destino[n..];
                em += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Troca o nome de um arquivo, no lugar do que estiver lá, mesmo que ele ainda esteja aberto para consulta.
pub fn renomear(de: impl AsRef<Path>, para: impl AsRef<Path>) -> io::Result<()> {
    medusa_motor::arquivo::renomear(de.as_ref(), para.as_ref())
}

/// Uma ligação para um arquivo que já existe. No Windows, ligações comuns pedem permissão de administrador: usa uma direta ou,
/// em outro disco, uma cópia.
pub fn ligar_arquivo(de: &Path, para: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(de, para);
    #[cfg(windows)]
    std::fs::hard_link(de, para).or_else(|_| std::fs::copy(de, para).map(|_| ()))
}

/// Por que o sistema não deixou mexer num arquivo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Motivo {
    EmUso,
    SemPermissao,
    SemEspaco,
    Outro,
}

#[cfg(unix)]
pub const SEM_ESPACO: i32 = libc::ENOSPC;
#[cfg(unix)]
pub const SEM_PERMISSAO: i32 = libc::EPERM;
#[cfg(windows)]
pub const SEM_ESPACO: i32 = 112;
#[cfg(windows)]
pub const SEM_PERMISSAO: i32 = 5;

pub fn motivo(e: &io::Error) -> Motivo {
    #[cfg(unix)]
    return match e.raw_os_error() {
        Some(libc::EBUSY | libc::ETXTBSY) => Motivo::EmUso,
        Some(libc::EPERM | libc::EACCES | libc::EROFS) => Motivo::SemPermissao,
        Some(libc::ENOSPC) => Motivo::SemEspaco,
        _ => Motivo::Outro,
    };
    #[cfg(windows)]
    match e.raw_os_error() {
        // Compartilhamento negado, trecho bloqueado e programa em execução.
        Some(32 | 33 | 1224) => Motivo::EmUso,
        Some(5 | 19) => Motivo::SemPermissao,
        Some(39 | 112) => Motivo::SemEspaco,
        _ => Motivo::Outro,
    }
}

/// Grava um arquivo que só a pessoa pode ler. No Windows, a pasta do usuário já é só dela.
pub fn gravar_so_minha(arquivo: &Path, dados: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut como = std::fs::OpenOptions::new();
    como.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut como, 0o600);
    let mut f = como.open(arquivo)?;
    f.write_all(dados)?;
    f.sync_all()
}

// ---- disco ---------------------------------------------------------------------------------------

/// (livre, total) do disco em que a pasta está.
#[cfg(unix)]
pub fn espaco(pasta: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(pasta.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let bloco = s.f_frsize as u64;
    Some((s.f_bavail as u64 * bloco, s.f_blocks as u64 * bloco))
}

#[cfg(windows)]
pub fn espaco(pasta: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let (mut livre, mut total) = (0u64, 0u64);
    let certo = unsafe { GetDiskFreeSpaceExW(largo(pasta.as_os_str()).as_ptr(), &mut livre, &mut total, std::ptr::null_mut()) };
    (certo != 0).then_some((livre, total))
}

/// As letras dos discos em que dá para guardar jogos (sem CD e sem rede).
#[cfg(windows)]
pub fn letras_dos_discos() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let letras = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|n| letras >> n & 1 == 1)
        .map(|n| format!("{}:\\", (b'A' + n) as char))
        // 2: removível. 3: fixo.
        .filter(|raiz| matches!(unsafe { GetDriveTypeW(largo(raiz.as_ref()).as_ptr()) }, 2 | 3))
        .collect()
}

// ---- processos -----------------------------------------------------------------------------------

/// Pede para um programa fechar. No Windows, é o mesmo que encerrar: não há um pedido que valha para todos.
pub fn pedir_para_fechar(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        matar(pid);
    }
}

/// Devolve se deu certo: um programa aberto como administrador só fecha com a permissão da pessoa.
pub fn matar(pid: u32) -> bool {
    #[cfg(unix)]
    return unsafe { libc::kill(pid as i32, libc::SIGKILL) } == 0;
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if p.is_null() {
            return false;
        }
        let certo = TerminateProcess(p, 1) != 0;
        CloseHandle(p);
        certo
    }
}

/// Termina a Medusa sem desmontar as bibliotecas que outras partes ainda podem estar usando.
pub fn terminar() -> ! {
    #[cfg(unix)]
    unsafe {
        libc::_exit(0)
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        // Diferente do ExitProcess, não chama o fim de cada biblioteca (o driver de vídeo é uma delas).
        TerminateProcess(GetCurrentProcess(), 0);
        std::process::abort()
    }
}

// ---- textos do Windows ---------------------------------------------------------------------------

/// Texto como o Windows espera: UTF-16 com zero no fim.
#[cfg(windows)]
pub fn largo(texto: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    texto.encode_wide().chain([0]).collect()
}

/// O contrário: até o primeiro zero.
#[cfg(windows)]
pub fn do_largo(texto: &[u16]) -> String {
    String::from_utf16_lossy(&texto[..texto.iter().position(|c| *c == 0).unwrap_or(texto.len())])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas_ida_e_volta() {
        // 29/02/2024 12:34:56 e um dia antes de 1970.
        let p = universal(1_709_210_096);
        assert_eq!((p.tm_year, p.tm_mon, p.tm_mday, p.tm_hour, p.tm_min, p.tm_sec), (124, 1, 29, 12, 34, 56));
        assert_eq!((universal(-1).tm_year, universal(-1).tm_mon, universal(-1).tm_mday, universal(-1).tm_sec), (69, 11, 31, 59));
        for t in [0, 1_709_210_096, 951_782_400, 4_102_444_799, -86_401] {
            assert_eq!(de_universal(&universal(t)), t);
            assert_eq!(de_local(&local(t.max(0))), t.max(0));
            let l = local(t.max(0));
            assert_eq!(de_universal(&l) - l.tm_gmtoff, t.max(0));
        }
        // 31 de abril vira 1º de maio.
        let p = Partes { tm_year: 125, tm_mon: 3, tm_mday: 31, ..Default::default() };
        assert_eq!(universal(de_universal(&p)).tm_mon, 4);
    }

    #[test]
    fn arquivos() {
        let base = std::env::temp_dir().join(format!("medusa-só-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::write(&a, "novo").unwrap();
        std::fs::write(&b, "velho").unwrap();
        renomear(&a, &b).unwrap();
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "novo");
        let mut d = [0; 2];
        // Com o antigo ainda aberto para consulta.
        let aberto = File::open(&b).unwrap();
        std::fs::write(&a, "mais").unwrap();
        renomear(&a, &b).unwrap();
        ler_em(&aberto, &mut d, 2).unwrap();
        assert_eq!((&d, std::fs::read_to_string(&b).unwrap().as_str(), a.exists()), (b"vo", "mais", false));
        drop(aberto);
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 1);
        std::fs::write(&b, "novo").unwrap();
        ler_em(&File::open(&b).unwrap(), &mut d, 2).unwrap();
        assert_eq!(&d, b"vo");
        assert!(ler_em(&File::open(&b).unwrap(), &mut d, 3).is_err());
        let (livre, total) = espaco(&base).unwrap();
        assert!(livre > 0 && total >= livre);
        gravar_so_minha(&a, b"x").unwrap();
        ligar_arquivo(&a, &base.join("c")).unwrap();
        assert_eq!(std::fs::read(base.join("c")).unwrap(), b"x");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
