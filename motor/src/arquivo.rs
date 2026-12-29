//! Um JSON grande que fica no disco: aqui só se guarda onde cada pedaço está.

use std::fs::File;

pub struct Arquivo(File);

impl Arquivo {
    /// Lê o arquivo inteiro uma vez. O texto é solto por quem chamou; o arquivo continua aberto para as consultas, e
    /// continua valendo mesmo que outro seja posto no lugar dele.
    pub fn abrir(caminho: &str) -> std::io::Result<(Arquivo, Vec<u8>)> {
        let mut arquivo = File::open(caminho)?;
        let mut texto = Vec::with_capacity(arquivo.metadata()?.len() as usize + 1);
        std::io::Read::read_to_end(&mut arquivo, &mut texto)?;
        Ok((Arquivo(arquivo), texto))
    }

    /// Só abre, para as consultas.
    pub fn reabrir(caminho: &str) -> std::io::Result<(Arquivo, ())> {
        Ok((Arquivo(File::open(caminho)?), ()))
    }

    pub fn ler(&self, inicio: u32, tamanho: u32) -> Option<String> {
        let mut texto = vec![0u8; tamanho as usize];
        ler_em(&self.0, &mut texto, inicio as u64).ok()?;
        String::from_utf8(texto).ok()
    }
}

#[cfg(unix)]
fn ler_em(arquivo: &File, texto: &mut [u8], inicio: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(arquivo, texto, inicio)
}

/// `seek_read` pode ler menos que o pedido, então continua até encher.
#[cfg(windows)]
fn ler_em(arquivo: &File, mut texto: &mut [u8], mut inicio: u64) -> std::io::Result<()> {
    while !texto.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(arquivo, texto, inicio) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                texto = &mut texto[n..];
                inicio += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Posição de um pedaço dentro do texto de onde ele saiu.
pub fn posicao(todo: &[u8], pedaco: &str) -> u32 {
    (pedaco.as_ptr() as usize - todo.as_ptr() as usize) as u32
}
