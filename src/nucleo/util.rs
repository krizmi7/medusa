//! Miudezas do motor que imitam o que o JavaScript faz, para os dados ficarem iguais.

#[cfg(any(not(windows), test))]
use std::cmp::Ordering;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// "steam:123" a partir de (loja, código).
pub fn chave(args: &Value) -> String {
    format!("{}:{}", args[0].as_str().unwrap_or(""), args[1].as_str().unwrap_or(""))
}

pub fn agora_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Como o `toISOString()`: 2026-12-27T17:55:38.887Z.
pub fn iso(ms: i64) -> String {
    let (dias, resto) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // Dias desde 1970 para ano, mês e dia (calendário gregoriano, contando os anos a partir de março).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let d = z.rem_euclid(146_097);
    let a = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let do_ano = d - (365 * a + a / 4 - a / 100);
    let m = (5 * do_ano + 2) / 153;
    let dia = do_ano - (153 * m + 2) / 5 + 1;
    let mes = if m < 10 { m + 3 } else { m - 9 };
    let ano = a + era * 400 + (mes <= 2) as i64;
    format!("{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}.{:03}Z", resto / 3_600_000, resto / 60_000 % 60, resto / 1000 % 60, resto % 1000)
}

pub fn agora_iso() -> String {
    iso(agora_ms())
}

/// Ordem em que "GE-Proton10" vem depois de "GE-Proton9".
#[cfg(any(not(windows), test))]
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    let numero = |i: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = 0u64;
        while let Some(d) = i.peek().and_then(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d as u64);
            i.next();
        }
        n
    };
    loop {
        let ordem = match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => numero(&mut x).cmp(&numero(&mut y)),
            (Some(p), Some(q)) => {
                x.next();
                y.next();
                p.to_lowercase().cmp(q.to_lowercase())
            }
        };
        if ordem != Ordering::Equal {
            return ordem;
        }
    }
}

/// Junta e simplifica um caminho como o `path.join` do Node neste sistema ("a/./b/../c" vira "a/c"). No Windows, as duas barras
/// valem e o resultado sai com a dele.
pub fn juntar(pasta: &str, nome: &str) -> String {
    let inteiro = if pasta.is_empty() { nome.to_string() } else { format!("{pasta}{}{nome}", std::path::MAIN_SEPARATOR) };
    simplificar(&inteiro, cfg!(windows))
}

/// O último pedaço de um caminho. Num disco inteiro ("D:\\"), o próprio caminho.
pub fn ultimo_nome(caminho: &str) -> &str {
    let barra = |c: char| c == '/' || cfg!(windows) && c == '\\';
    caminho.trim_end_matches(barra).rsplit(barra).next().filter(|n| !n.is_empty() && !(cfg!(windows) && n.ends_with(':'))).unwrap_or(caminho)
}

fn simplificar(inteiro: &str, do_windows: bool) -> String {
    let barra = |c: char| c == '/' || do_windows && c == '\\';
    let b = inteiro.as_bytes();
    let com_letra = do_windows && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let (disco, resto) = if com_letra { inteiro.split_at(2) } else { ("", inteiro) };
    let raiz = resto.starts_with(barra);
    // Uma pasta da rede: \\servidor\pasta.
    let da_rede = do_windows && disco.is_empty() && raiz && resto[1..].starts_with(barra) && !resto[2..].starts_with(barra) && resto.len() > 2;
    let mut partes: Vec<&str> = Vec::new();
    for p in resto.split(barra) {
        match p {
            "" | "." => {}
            ".." if partes.last().is_some_and(|u| *u != "..") => {
                partes.pop();
            }
            ".." if raiz => {}
            p => partes.push(p),
        }
    }
    let sep = if do_windows { "\\" } else { "/" };
    let comeco = if da_rede { "\\\\" } else if raiz { sep } else { "" };
    format!("{disco}{comeco}{}", partes.join(sep))
}

/// Um caminho de dentro de uma pasta, escrito com "/" em qualquer sistema.
pub fn com_barras(caminho: &Path) -> String {
    let t = caminho.to_string_lossy();
    if cfg!(windows) { t.replace('\\', "/") } else { t.into_owned() }
}

/// O caminho como este sistema o escreve.
pub fn como_texto(caminho: &Path) -> String {
    let t = caminho.to_string_lossy();
    if cfg!(windows) { t.replace('/', "\\") } else { t.into_owned() }
}

/// Um código único, no formato do `randomUUID()`.
pub fn codigo_novo() -> String {
    let mut b = [0u8; 16];
    if cfg!(windows) {
        use std::hash::{BuildHasher, Hasher};
        // O Rust sorteia as chaves dele com o gerador do sistema.
        for parte in b.chunks_exact_mut(8) {
            parte.copy_from_slice(&std::hash::RandomState::new().build_hasher().finish().to_le_bytes());
        }
        let mais = (agora_ms() as u64).to_le_bytes();
        b.iter_mut().zip(mais).for_each(|(b, m)| *b ^= m);
    } else if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b)).is_err() {
        b = (agora_ms() as u128 * 1_000_003 + std::process::id() as u128).to_le_bytes();
    }
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// Grava ao lado e troca: o arquivo nunca fica pela metade.
pub fn gravar_arquivo(arquivo: &Path, dados: &[u8]) -> std::io::Result<()> {
    if let Some(pasta) = arquivo.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let mut parcial = arquivo.as_os_str().to_owned();
    parcial.push(format!(".r{}.tmp", std::process::id()));
    std::fs::write(&parcial, dados)?;
    crate::so::renomear(&parcial, arquivo)
}

/// "2026-12-27T17:55:38.887Z" (ou com fuso) em milissegundos.
pub fn instante(d: &str) -> i64 {
    let n = |de: usize, ate: usize| d.get(de..ate).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let (a, m, dia) = (n(0, 4), n(5, 7), n(8, 10));
    let (a2, m2) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
    let era = a2.div_euclid(400);
    let do_ano = a2 - era * 400;
    let dias = era * 146_097 + do_ano * 365 + do_ano / 4 - do_ano / 100 + (153 * m2 + 2) / 5 + dia - 1 - 719_468;
    let resto = d.get(19..).unwrap_or("");
    let fracao: String = resto.strip_prefix('.').unwrap_or("").chars().take_while(char::is_ascii_digit).chain("000".chars()).take(3).collect();
    let fuso = resto.rfind(['+', '-']).map_or(0, |i| {
        let f = &resto[i..];
        let minutos = f.get(1..3).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) * 60 + f.get(4..6).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
        if f.starts_with('-') { -minutos } else { minutos }
    });
    ((dias * 24 + n(11, 13)) * 60 + n(14, 16) - fuso) * 60_000 + n(17, 19) * 1000 + fracao.parse::<i64>().unwrap_or(0)
}

/// O mesmo, de um campo que pode faltar (0).
pub fn instante_de(v: &serde_json::Value) -> i64 {
    v.as_str().filter(|t| t.len() >= 10).map_or(0, instante)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_no_fim_do_caminho() {
        assert_eq!((ultimo_nome("/a/b c/"), ultimo_nome("/")), ("b c", "/"));
        #[cfg(windows)]
        assert_eq!((ultimo_nome("C:\\a\\b.json"), ultimo_nome("D:\\"), ultimo_nome("D:/x/y")), ("b.json", "D:\\", "y"));
    }

    #[test]
    fn datas() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_798_394_138_887), "2026-12-27T17:55:38.887Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso(-1), "1969-12-31T23:59:59.999Z");
    }

    #[test]
    fn ordem_natural_e_caminhos() {
        let mut nomes = vec!["Proton 9.0", "GE-Proton9-20", "GE-Proton10-3", "Proton 10.0", "GE-Proton9-3"];
        nomes.sort_by(|a, b| natural(b, a));
        assert_eq!(nomes, ["Proton 10.0", "Proton 9.0", "GE-Proton10-3", "GE-Proton9-20", "GE-Proton9-3"]);
        assert_eq!(simplificar("/a/b//../c.exe", false), "/a/c.exe");
        assert_eq!(juntar("", "jogo.exe"), "jogo.exe");
        assert_eq!(simplificar("//x", false), "/x");
        assert_eq!(simplificar("a\\b/c", false), "a\\b/c");
        assert_eq!(simplificar("D:\\Jogos/Um\\..\\Dois\\", true), "D:\\Jogos\\Dois");
        assert_eq!(simplificar("c:\\", true), "c:\\");
        assert_eq!(simplificar("\\\\nas\\jogos/a", true), "\\\\nas\\jogos\\a");
        assert_eq!(simplificar("Dados/save.dat", true), "Dados\\save.dat");
    }
}
