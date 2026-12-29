//! Baixa um pacote de tradução do endereço oficial e confere se chegou inteiro.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::Falha;
use crate::nucleo::rede;

pub struct Pacote {
    pub tamanho: u64,
    /// SHA-256 publicado pelo Hugging Face, quando existe.
    pub sha256: Option<String>,
}

fn respondeu(codigo: u16) -> Falha {
    Falha::Texto(format!("O servidor das traduções respondeu {codigo}. Tente mais tarde."))
}

fn sem_internet(e: impl std::fmt::Display) -> Falha {
    crate::motor::registrar(&format!("traduções: {e}"));
    Falha::Internet
}

pub fn conferir(url: &str) -> Result<Pacote, Falha> {
    let r = ureq::head(&*rede::endereco(url)).config().max_redirects(0).max_redirects_will_error(false).http_status_as_error(false).timeout_global(Some(Duration::from_secs(60))).build().call().map_err(sem_internet)?;
    match r.status().as_u16() {
        404 => return Err(Falha::Texto("O arquivo desta tradução não está mais disponível".into())),
        c @ 400.. => return Err(respondeu(c)),
        _ => {}
    }
    let cabecalho = |n: &str| r.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let resumo = cabecalho("x-linked-etag").trim_start_matches("W/").replace('"', "").to_lowercase();
    Ok(Pacote { tamanho: cabecalho("x-linked-size").parse().unwrap_or(0), sha256: (resumo.len() == 64 && resumo.bytes().all(|b| b.is_ascii_hexdigit())).then_some(resumo) })
}

fn sha256(arquivo: &Path) -> Option<String> {
    use sha2::Digest;
    let (mut f, mut conta, mut pedaco) = (std::fs::File::open(arquivo).ok()?, sha2::Sha256::new(), vec![0u8; 256 * 1024]);
    loop {
        match f.read(&mut pedaco).ok()? {
            0 => return Some(crate::nucleo::saves::arquivos::hex(&conta.finalize())),
            n => conta.update(&pedaco[..n]),
        }
    }
}

fn completo(arquivo: &Path, p: &Pacote) -> bool {
    let Ok(m) = std::fs::metadata(arquivo) else { return false };
    if p.tamanho > 0 && m.len() != p.tamanho {
        return false;
    }
    p.sha256.as_ref().map_or(p.tamanho > 0, |h| sha256(arquivo).is_some_and(|x| x == *h))
}

/// Uma tentativa, a partir do que já está no disco.
fn transferir(url: &str, parcial: &Path, contar: &dyn Fn(u64), parou: &dyn Fn() -> bool) -> Result<(), Falha> {
    let comeco = std::fs::metadata(parcial).map_or(0, |m| m.len());
    let mut pedido = crate::nucleo::rede::agente().get(&*rede::endereco(url)).config().http_status_as_error(false).timeout_recv_response(Some(Duration::from_secs(45))).timeout_connect(Some(Duration::from_secs(45))).build();
    if comeco > 0 {
        pedido = pedido.header("Range", format!("bytes={comeco}-"));
    }
    let r = pedido.call().map_err(sem_internet)?;
    let codigo = r.status().as_u16();
    if codigo == 416 {
        return Ok(());
    }
    if !(200..300).contains(&codigo) {
        return Err(respondeu(codigo));
    }
    let continua = codigo == 206;
    let mut arquivo = std::fs::OpenOptions::new().create(true).write(true).truncate(!continua).open(parcial)?;
    let mut recebidos = if continua { arquivo.seek(SeekFrom::End(0))? } else { 0 };
    // O corpo é lido em outra linha: sem nenhum dado por 45 s, a conexão é refeita de onde parou.
    let (manda, chega) = std::sync::mpsc::sync_channel::<std::io::Result<Vec<u8>>>(8);
    std::thread::spawn(move || {
        let mut corpo = r.into_body().into_reader();
        loop {
            let mut d = vec![0u8; 256 * 1024];
            let fim = match corpo.read(&mut d) {
                Ok(n) => {
                    d.truncate(n);
                    n == 0 || manda.send(Ok(d)).is_err()
                }
                Err(e) => {
                    let _ = manda.send(Err(e));
                    true
                }
            };
            if fim {
                break;
            }
        }
    });
    loop {
        let mut espera = 0;
        let d = loop {
            if parou() {
                return Err(Falha::Cancelada);
            }
            match chega.recv_timeout(Duration::from_millis(250)) {
                Ok(d) => break Some(d.map_err(sem_internet)?),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
                Err(_) if espera >= 180 => return Err(Falha::Internet),
                Err(_) => espera += 1,
            }
        };
        let Some(d) = d else { return Ok(()) };
        arquivo.write_all(&d)?;
        recebidos += d.len() as u64;
        contar(recebidos);
    }
}

pub fn baixar(url: &str, arquivo: &Path, p: &Pacote, contar: &dyn Fn(u64), parou: &dyn Fn() -> bool) -> Result<(), Falha> {
    if completo(arquivo, p) {
        return Ok(());
    }
    std::fs::create_dir_all(arquivo.parent().unwrap_or(Path::new("/")))?;
    let parcial = PathBuf::from(format!("{}.parcial", arquivo.display()));
    let mut ultima = Falha::Internet;
    for tentativa in 0..4u64 {
        for _ in 0..tentativa * 8 {
            if parou() {
                return Err(Falha::Cancelada);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if let Err(e) = transferir(url, &parcial, contar, parou) {
            if matches!(e, Falha::Cancelada) {
                return Err(e);
            }
            ultima = e;
            continue;
        }
        let tamanho = std::fs::metadata(&parcial).map_or(0, |m| m.len());
        if p.tamanho > 0 && tamanho < p.tamanho {
            ultima = Falha::Internet;
            continue;
        }
        let certo = p.sha256.as_ref().map_or(p.tamanho == 0 || tamanho == p.tamanho, |h| sha256(&parcial).is_some_and(|x| x == *h));
        if certo {
            crate::so::renomear(&parcial, arquivo)?;
            return Ok(());
        }
        let _ = std::fs::remove_file(&parcial);
        ultima = Falha::Texto("O arquivo baixado chegou com defeito".into());
    }
    Err(ultima)
}
