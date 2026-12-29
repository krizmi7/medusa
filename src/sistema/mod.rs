//! O que depende do sistema: abrir pastas e links, diálogos de arquivo, avisos e cópia única.

use std::path::PathBuf;
use std::sync::{mpsc, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::ingles::tr;

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub const CAMINHO: &percent_encoding::AsciiSet =
    &percent_encoding::CONTROLS.add(b' ').add(b'"').add(b'#').add(b'%').add(b'<').add(b'>').add(b'?').add(b'`').add(b'{').add(b'}');

/// Um arquivo como endereço "file://…", do jeito que o Node escreve. No Windows: file:///C:/pasta/arquivo ou, numa pasta da
/// rede, file://servidor/pasta/arquivo.
pub fn em_endereco(arquivo: &str) -> String {
    let caminho = if cfg!(windows) { arquivo.replace('\\', "/") } else { arquivo.to_string() };
    let comeco = match caminho.strip_prefix("//").filter(|_| cfg!(windows)) {
        Some(_) => "file:",
        None if caminho.starts_with('/') => "file://",
        None => "file:///",
    };
    format!("{comeco}{}", percent_encoding::utf8_percent_encode(&caminho, CAMINHO))
}

/// O contrário. Nada: não é o endereço de um arquivo.
pub fn do_endereco(url: &str) -> Option<String> {
    let caminho = percent_encoding::percent_decode_str(url.strip_prefix("file://")?).decode_utf8_lossy().into_owned();
    if !cfg!(windows) {
        return Some(caminho);
    }
    let com_letra = caminho.starts_with('/') && caminho.as_bytes().get(2) == Some(&b':');
    let caminho = if com_letra { caminho[1..].to_string() } else if caminho.starts_with('/') { caminho } else { format!("//{caminho}") };
    Some(caminho.replace('/', "\\"))
}

// ---- arquivos ------------------------------------------------------------------------------------

fn seletor(args: &Value) -> rfd::FileDialog {
    let mut seletor = rfd::FileDialog::new();
    if let Some(titulo) = args["title"].as_str().filter(|t| !t.is_empty()) {
        seletor = seletor.set_title(tr(titulo));
    }
    for filtro in args["filters"].as_array().into_iter().flatten() {
        // No Linux o nome diferencia maiúsculas: sem isto, "JOGO.EXE" não aparece na lista.
        let finais: Vec<String> = filtro["extensions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|e| e.trim_start_matches('.'))
            .flat_map(|e| [e.to_string(), e.to_uppercase()])
            .collect();
        if !finais.is_empty() {
            seletor = seletor.add_filter(filtro["name"].as_str().unwrap_or("Arquivos"), &finais);
        }
    }
    if let Some(inicial) = args["defaultPath"].as_str().filter(|t| !t.is_empty()).map(PathBuf::from) {
        if inicial.is_dir() {
            seletor = seletor.set_directory(&inicial);
        } else {
            if let Some(pasta) = inicial.parent().filter(|p| p.is_dir()) {
                seletor = seletor.set_directory(pasta);
            }
            if let Some(nome) = inicial.file_name() {
                seletor = seletor.set_file_name(nome.to_string_lossy());
            }
        }
    }
    seletor
}

/// Só nas compilações de teste: o arquivo MEDUSA_ESCOLHA diz o caminho que a pessoa "escolheu".
fn escolha_de_teste() -> Option<String> {
    let arquivo = cfg!(debug_assertions).then(|| std::env::var("MEDUSA_ESCOLHA").ok())??;
    std::fs::read_to_string(arquivo).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn escolher(args: &Value) -> Value {
    if let Some(caminho) = escolha_de_teste() {
        return json!({ "canceled": false, "filePaths": [caminho] });
    }
    let tem = |nome: &str| args["properties"].as_array().is_some_and(|l| l.iter().any(|p| p == nome));
    let seletor = seletor(args);
    let escolhidos: Vec<PathBuf> = if tem("openDirectory") {
        seletor.pick_folder().into_iter().collect()
    } else if tem("multiSelections") {
        seletor.pick_files().unwrap_or_default()
    } else {
        seletor.pick_file().into_iter().collect()
    };
    let lista: Vec<String> = escolhidos.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    json!({ "canceled": lista.is_empty(), "filePaths": lista })
}

pub fn salvar(args: &Value) -> Value {
    if let Some(caminho) = escolha_de_teste() {
        return json!({ "canceled": false, "filePath": caminho });
    }
    match seletor(args).save_file() {
        Some(caminho) => json!({ "canceled": false, "filePath": caminho.to_string_lossy() }),
        None => json!({ "canceled": true }),
    }
}

/// Impede o descanso de tela enquanto um jogo usa controle ou um download está em andamento.
pub fn manter_acordado(quem: &'static str, ligado: bool) {
    static QUEM: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let ligado = {
        let mut lista = QUEM.lock().unwrap();
        let antes = !lista.is_empty();
        lista.retain(|q| *q != quem);
        if ligado {
            lista.push(quem);
        }
        if antes == !lista.is_empty() {
            return;
        }
        !antes
    };
    // O sistema pode demorar a responder, e quem chama é a conversa com o motor, que não pode parar.
    static FILA: OnceLock<Mutex<mpsc::Sender<bool>>> = OnceLock::new();
    let fila = FILA.get_or_init(|| {
        let (fila, pedidos) = mpsc::channel();
        std::thread::spawn(move || {
            let mut pedido = Acordado::default();
            while let Ok(ligado) = pedidos.recv() {
                pedir_para_ficar_acordado(&mut pedido, ligado);
            }
        });
        Mutex::new(fila)
    });
    let _ = fila.lock().unwrap().send(ligado);
}


#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn arquivos_como_enderecos() {
        let ida_e_volta = |arquivo: &str, url: &str| {
            assert_eq!(em_endereco(arquivo), url);
            assert_eq!(do_endereco(url).as_deref(), Some(arquivo));
        };
        if cfg!(windows) {
            ida_e_volta("C:\\Meus Jogos\\fonte ç.json", "file:///C:/Meus%20Jogos/fonte%20%C3%A7.json");
            ida_e_volta("\\\\nas\\fontes\\a.json", "file://nas/fontes/a.json");
        } else {
            ida_e_volta("/home/eu/fonte ç.json", "file:///home/eu/fonte%20%C3%A7.json");
        }
        assert_eq!(do_endereco("https://a/b.json"), None);
    }
}
