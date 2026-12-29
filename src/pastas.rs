//! Pastas e arquivos decididos antes de abrir qualquer janela. As regras são as mesmas da Medusa em Tauri
//! (tauri/src-tauri/src/boot.rs), porque os dados são os mesmos.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

pub struct Pastas {
    /// Arquivo que a pessoa abre (no AppImage, o próprio .AppImage).
    pub programa: PathBuf,
    pub recursos: PathBuf,
    pub dados: PathBuf,
    pub casa: PathBuf,
    pub cache: PathBuf,
}

const ANTIGAS: &[&str] = &["Hydra Livre Local"];

fn tem_dados(pasta: &Path) -> bool {
    ["hydra-db", "libre", "Local Storage"].iter().any(|nome| pasta.join(nome).exists())
}

/// Até a 1.5, a interface guardava as escolhas dela e as imagens em pastas "medusa-rust".
fn trazer_da_versao_de_teste(casa: &Path, dados: &Path, cache: &Path) {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| casa.join(".config"));
    let (velho, novo) = (config.join("medusa-rust/interface.json"), dados.join("interface.json"));
    if velho.is_file() && !novo.exists() && std::fs::create_dir_all(dados).is_ok() && std::fs::copy(&velho, &novo).is_ok() {
        let _ = std::fs::remove_file(&velho);
        let _ = std::fs::remove_dir(velho.with_file_name(""));
    }
    // A pasta nova pode já existir: a Medusa antiga também usava esse nome.
    let velha = cache.with_file_name("medusa-rust");
    for item in std::fs::read_dir(&velha).into_iter().flatten().flatten() {
        let novo = cache.join(item.file_name());
        if !novo.exists() && std::fs::create_dir_all(cache).is_ok() {
            let _ = std::fs::rename(item.path(), novo);
        }
    }
    let _ = std::fs::remove_dir(velha);
}

impl Pastas {
    pub fn achar() -> Pastas {
        let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let interno = std::env::current_exe().unwrap_or_else(|_| "Medusa".into());
        let pacote = interno.parent().map(Path::to_path_buf).unwrap_or_default();
        let programa = std::env::var_os("APPIMAGE").map(PathBuf::from).unwrap_or(interno);
        let ao_lado = programa.parent().map(Path::to_path_buf).unwrap_or_default();

        let dados = if ao_lado.join("medusa-portatil.txt").exists() {
            ao_lado.join("dados")
        } else {
            let config = casa.join(".config");
            ANTIGAS.iter().map(|nome| config.join(nome)).find(|p| tem_dados(p)).unwrap_or_else(|| config.join("Medusa"))
        };
        let recursos = std::env::var_os("MEDUSA_RESOURCES").map(PathBuf::from).unwrap_or_else(|| pacote.join("resources"));
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| casa.join(".cache")).join("medusa");
        trazer_da_versao_de_teste(&casa, &dados, &cache);
        Pastas { programa, recursos, dados, casa, cache }
    }

    /// O que só esta interface lembra.
    pub fn guardado(&self) -> PathBuf {
        self.dados.join("interface.json")
    }

    pub fn registros(&self) -> PathBuf {
        self.dados.join("logs")
    }

    /// Pastas da pessoa (Downloads, Documentos…), com os nomes que o sistema usa.
    pub fn da_pessoa(&self) -> Value {
        let escolhidas = std::fs::read_to_string(self.casa.join(".config/user-dirs.dirs")).unwrap_or_default();
        let achar = |chave: &str, padrao: &str| {
            escolhidas
                .lines()
                .find_map(|linha| linha.trim().strip_prefix(&format!("XDG_{chave}_DIR=")))
                .map(|valor| valor.trim_matches('"').replace("$HOME", &self.casa.to_string_lossy()))
                .unwrap_or_else(|| self.casa.join(padrao).to_string_lossy().into_owned())
        };
        json!({
            "userData": self.dados.to_string_lossy(),
            "appData": self.casa.join(".local/share").to_string_lossy(),
            "home": self.casa.to_string_lossy(),
            "temp": std::env::temp_dir().to_string_lossy(),
            "downloads": achar("DOWNLOAD", "Downloads"),
            "documents": achar("DOCUMENTS", "Documents"),
            "desktop": achar("DESKTOP", "Desktop"),
            "pictures": achar("PICTURES", "Pictures"),
            "videos": achar("VIDEOS", "Videos"),
            "music": achar("MUSIC", "Music"),
        })
    }
}
