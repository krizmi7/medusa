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

#[cfg(not(windows))]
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
            let _ = crate::so::renomear(item.path(), novo);
        }
    }
    let _ = std::fs::remove_dir(velha);
}

/// Uma pasta do Windows, no lugar em que a pessoa a deixou (ela pode estar em outro disco ou no OneDrive).
#[cfg(windows)]
pub fn do_windows(qual: &windows_sys::core::GUID) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    unsafe {
        let mut texto = std::ptr::null_mut();
        let certo = SHGetKnownFolderPath(qual, 0, std::ptr::null_mut(), &mut texto) >= 0 && !texto.is_null();
        let caminho = certo.then(|| {
            let tamanho = (0..).take_while(|i| *texto.add(*i) != 0).count();
            crate::so::do_largo(std::slice::from_raw_parts(texto, tamanho))
        });
        CoTaskMemFree(texto.cast());
        caminho.filter(|c| !c.is_empty()).map(PathBuf::from)
    }
}

/// Um programa que vem com o Windows, pelo caminho inteiro.
#[cfg(windows)]
pub fn do_sistema(nome: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(nome)
}

impl Pastas {
    #[cfg(windows)]
    pub fn achar() -> Pastas {
        use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Profile};
        let pasta = |nome: &str| std::env::var_os(nome).filter(|v| !v.is_empty()).map(PathBuf::from);
        let casa = pasta("USERPROFILE").or_else(|| do_windows(&FOLDERID_Profile)).unwrap_or_else(std::env::temp_dir);
        let programa = std::env::current_exe().unwrap_or_else(|_| "Medusa.exe".into());
        let ao_lado = programa.parent().map(Path::to_path_buf).unwrap_or_default();
        let portatil = ao_lado.join("medusa-portatil.txt").exists();
        let dados = if portatil {
            ao_lado.join("dados")
        } else {
            let gerais = pasta("APPDATA").unwrap_or_else(|| casa.join("AppData").join("Roaming"));
            ANTIGAS.iter().map(|nome| gerais.join(nome)).find(|p| tem_dados(p)).unwrap_or_else(|| gerais.join("Medusa"))
        };
        let recursos = pasta("MEDUSA_RESOURCES").unwrap_or_else(|| ao_lado.join("resources"));
        // Portátil: nada fora da pasta dela.
        let cache = if portatil {
            dados.join("cache")
        } else {
            pasta("LOCALAPPDATA").or_else(|| do_windows(&FOLDERID_LocalAppData)).unwrap_or_else(|| casa.join("AppData").join("Local")).join("Medusa").join("cache")
        };
        Pastas { programa, recursos, dados, casa, cache }
    }

    #[cfg(not(windows))]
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

    /// Um programa que vem com a Medusa ("ludusavi/ludusavi"), com o nome que ele tem neste sistema.
    pub fn ajudante(&self, nome: &str) -> PathBuf {
        if cfg!(windows) {
            let nome = if nome == "7zzs" { "7z" } else { nome };
            return self.recursos.join(format!("{}.exe", nome.replace('/', "\\")));
        }
        self.recursos.join(nome)
    }

    /// O que só esta interface lembra.
    pub fn guardado(&self) -> PathBuf {
        self.dados.join("interface.json")
    }

    pub fn registros(&self) -> PathBuf {
        self.dados.join("logs")
    }

    /// Pastas da pessoa (Downloads, Documentos…), com os nomes que o sistema usa.
    #[cfg(windows)]
    pub fn da_pessoa(&self) -> Value {
        use windows_sys::Win32::UI::Shell::*;
        let achar = |qual, padrao: &str| do_windows(qual).unwrap_or_else(|| self.casa.join(padrao)).to_string_lossy().into_owned();
        json!({
            "userData": self.dados.to_string_lossy(),
            "appData": achar(&FOLDERID_RoamingAppData, "AppData\\Roaming"),
            "home": self.casa.to_string_lossy(),
            "temp": std::env::temp_dir().to_string_lossy(),
            "downloads": achar(&FOLDERID_Downloads, "Downloads"),
            "documents": achar(&FOLDERID_Documents, "Documents"),
            "desktop": achar(&FOLDERID_Desktop, "Desktop"),
            "pictures": achar(&FOLDERID_Pictures, "Pictures"),
            "videos": achar(&FOLDERID_Videos, "Videos"),
            "music": achar(&FOLDERID_Music, "Music"),
        })
    }

    /// Pastas da pessoa (Downloads, Documentos…), com os nomes que o sistema usa.
    #[cfg(not(windows))]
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
