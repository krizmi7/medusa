//! Os programas abertos, para saber quais jogos estão rodando. Lê /proc direto, só o que a Medusa usa.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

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
}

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

pub fn listar(raiz: &Path) -> Vec<Processo> {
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
        let com = |nome: String, principal: bool| Processo { pid, nome, principal, pasta: cwd.clone(), programa: exe.clone(), prefixo: prefixo.clone() };
        lista.push(com(nome_dele, true));
        lista.extend(outros.into_iter().map(|n| com(n, false)));
    }
    lista
}

