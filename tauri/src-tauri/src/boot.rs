//! Pastas e opções decididas antes de abrir qualquer janela.
//!
//! A pasta de dados segue exatamente a regra de `src/main/bootstrap-paths.ts`, para que a versão
//! Tauri use os mesmos dados da versão Electron:
//!  1. `medusa-portatil.txt` ao lado do Medusa.exe → `<pasta>\dados` (modo portátil);
//!  2. `%APPDATA%\Hydra Livre Local` com dados → continua nela (quem veio do Hydra Livre);
//!  3. senão `%APPDATA%\Medusa`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Boot {
    pub exe: PathBuf,
    pub exe_dir: PathBuf,
    pub resources: PathBuf,
    pub user_data: PathBuf,
    pub portable: bool,
    pub lite: bool,
    pub dev: bool,
    /// medusa-devtools.txt ao lado do Medusa.exe: ferramentas de desenvolvedor abertas em cada janela.
    pub devtools: bool,
}

const LEGACY_FOLDERS: &[&str] = &["Hydra Livre Local"];

fn has_user_data(folder: &Path) -> bool {
    folder.join("hydra-db").exists() || folder.join("libre").exists() || folder.join("Local Storage").exists()
}

fn roaming_app_data() -> PathBuf {
    if let Some(value) = std::env::var_os("APPDATA") {
        return PathBuf::from(value);
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home = PathBuf::from(home);
        return if cfg!(windows) {
            home.join("AppData").join("Roaming")
        } else {
            home.join(".config")
        };
    }
    std::env::temp_dir()
}

impl Boot {
    pub fn compute() -> Boot {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Medusa.exe"));
        let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let dev = std::env::var_os("MEDUSA_DEV").is_some();

        let resources = std::env::var_os("MEDUSA_RESOURCES")
            .map(PathBuf::from)
            .unwrap_or_else(|| exe_dir.join("resources"));

        let portable_flag = exe_dir.join("medusa-portatil.txt");
        let (user_data, portable) = if portable_flag.exists() {
            let data = exe_dir.join("dados");
            let _ = std::fs::create_dir_all(&data);
            (data, true)
        } else {
            let app_data = roaming_app_data();
            let legacy = LEGACY_FOLDERS
                .iter()
                .map(|name| app_data.join(name))
                .find(|folder| has_user_data(folder));
            (legacy.unwrap_or_else(|| app_data.join("Medusa")), false)
        };

        // Modo Lite: o arquivo-sinal é o mesmo da versão Electron (services/lite-mode.ts).
        let lite = user_data.join("libre").join("modo-leve").exists();

        let devtools = dev || std::env::var_os("MEDUSA_DEVTOOLS").is_some() || exe_dir.join("medusa-devtools.txt").exists();
        Boot {
            exe,
            exe_dir,
            resources,
            user_data,
            portable,
            lite,
            dev,
            devtools,
        }
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.user_data.join("logs")
    }

    /// Pasta do WebView2 (cache, armazenamento local da interface). Dentro da pasta de dados para
    /// que o modo portátil leve tudo junto.
    pub fn webview_dir(&self) -> PathBuf {
        self.user_data.join("WebView2")
    }

    /// Argumentos do navegador embutido. Precisam ser iguais em todas as janelas (o WebView2
    /// compartilha um único processo de navegador por pasta de dados).
    pub fn browser_args(&self) -> String {
        let mut args = vec![
            // Padrão do Tauri no Windows.
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion".to_string(),
            // Som de conquista sem clique (a janela de notificação nunca recebe foco).
            "--autoplay-policy=no-user-gesture-required".to_string(),
            // A interface busca dados de Steam, Wikipédia e fontes direto da página; no Electron o
            // processo principal liberava o CORS dessas respostas (window-manager.ts).
            "--disable-web-security".to_string(),
            // Mesma escolha da versão Electron: pintura na CPU, só a composição na GPU.
            "--disable-gpu-rasterization".to_string(),
            "--disable-renderer-backgrounding".to_string(),
        ];
        if self.lite {
            args.push("--disable-gpu".to_string());
            args.push("--disable-smooth-scrolling".to_string());
        }
        args.join(" ")
    }

    /// Endereço base da interface embutida.
    pub fn app_origin() -> &'static str {
        if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        }
    }

    pub fn node_path(&self) -> PathBuf {
        if let Some(path) = std::env::var_os("MEDUSA_NODE") {
            return PathBuf::from(path);
        }
        let bundled = self.exe_dir.join("runtime").join(if cfg!(windows) { "node.exe" } else { "node" });
        if bundled.exists() {
            return bundled;
        }
        PathBuf::from(if cfg!(windows) { "node.exe" } else { "node" })
    }

    pub fn main_script(&self) -> PathBuf {
        std::env::var_os("MEDUSA_MAIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.resources.join("app").join("main.mjs"))
    }

    pub fn init_script_path(&self) -> PathBuf {
        self.resources.join("app").join("medusa-init.js")
    }
}
