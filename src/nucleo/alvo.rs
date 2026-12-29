//! Qual programa aberto é o de cada jogo.

#[cfg(not(windows))]
pub use linux::Alvo;
#[cfg(windows)]
pub use windows::Alvo;

#[cfg(not(windows))]
mod linux {
    use std::path::Path;

    use serde_json::Value;

    use crate::nucleo::processos::Processo;
    use crate::nucleo::{proton, util};
    use crate::pastas::Pastas;

    /// Programas do próprio Wine e do Proton: estão abertos em qualquer jogo, e alguns já antes dele.
    const DO_WINE: &[&str] = &[
        "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe", "tabtip.exe", "conhost.exe", "wineboot.exe", "start.exe", "steam.exe", "cmd.exe",
        "rundll32.exe", "regsvr32.exe", "reg.exe", "regedit.exe", "msiexec.exe", "iexplore.exe", "xalia.exe", "winemenubuilder.exe", "wineserver", "wineserver64", "wine", "wine64",
        "wine-preloader", "wine64-preloader", "winecfg.exe", "spoolsv.exe", "umu.exe", "dllhost.exe", "wusa.exe", "ngen.exe", "mscorsvw.exe", "dxdiag.exe", "createfile.exe",
        "d3ddriverquery64.exe",
    ];

    /// O Linux guarda só 15 bytes do nome do processo.
    fn curto(nome: &str) -> String {
        let b = nome.as_bytes();
        String::from_utf8_lossy(&b[..b.len().min(15)]).to_lowercase()
    }

    /// O que se procura de cada jogo.
    pub struct Alvo {
        programa: String,
        pasta: String,
        nomes: [String; 2],
        do_windows: bool,
        prefixo: String,
        /// O prefixo é só deste jogo.
        so_dele: bool,
    }

    impl Alvo {
        pub fn novo(jogo: &Value, pastas: &Pastas) -> Option<Alvo> {
            let programa = jogo["executablePath"].as_str().filter(|p| !p.is_empty())?;
            let objeto = jogo["objectId"].as_str().unwrap_or("");
            let caminho = Path::new(programa);
            let nome = caminho.file_name()?.to_string_lossy().into_owned();
            let do_windows = crate::nucleo::abrir::e_do_windows(programa);
            let sem_final = if do_windows { nome[..nome.len() - 4].to_string() } else { nome.clone() };
            let prefixo = proton::prefixo_do_jogo(pastas, jogo["winePrefixPath"].as_str().unwrap_or(""), objeto).to_lowercase();
            Some(Alvo {
                programa: programa.to_string(),
                pasta: caminho.parent()?.to_string_lossy().to_lowercase(),
                nomes: [curto(&nome), curto(&sem_final)],
                do_windows,
                so_dele: prefixo.trim_end_matches('/').rsplit('/').next() == Some(objeto.to_lowercase().as_str()),
                prefixo,
            })
        }

        pub fn e_este(&self, p: &Processo) -> bool {
            let pasta = p.pasta.as_deref().unwrap_or("");
            if util::juntar(pasta, &p.nome) == self.programa {
                return true;
            }
            let pasta = pasta.to_lowercase();
            let nome = curto(&p.nome);
            let programa = p.programa.as_deref().unwrap_or("").to_lowercase();
            if !self.do_windows {
                return programa == self.programa.to_lowercase() || pasta == self.pasta && self.nomes.contains(&nome);
            }
            let mesmo_prefixo = p.prefixo.as_deref().map(str::to_lowercase).as_deref() == Some(self.prefixo.as_str());
            if p.prefixo.as_deref().is_some_and(|x| !x.is_empty()) && !mesmo_prefixo {
                return false;
            }
            if self.nomes.contains(&nome) && (mesmo_prefixo || pasta == self.pasta) {
                return true;
            }
            // Lançadores que abrem o jogo em outro .exe: vale qualquer programa do prefixo que seja só deste jogo. Só pelo nome do
            // programa: as threads dos que vêm com o Wine têm nomes de todo tipo.
            let no_wine = p.principal && programa.rsplit('/').next().unwrap_or("").starts_with("wine") && !DO_WINE.iter().any(|w| curto(w) == nome);
            no_wine && (mesmo_prefixo && self.so_dele || pasta == self.pasta)
        }
    }

    #[cfg(test)]
    mod testes {
        use serde_json::json;

        use super::*;

        fn pastas() -> Pastas {
            Pastas { programa: "/x".into(), recursos: "/r".into(), dados: "/d".into(), casa: "/home/eu".into(), cache: "/c".into() }
        }
        fn processo(nome: &str, pasta: &str, programa: &str, prefixo: Option<&str>) -> Processo {
            Processo { pid: 1, nome: nome.into(), principal: true, pasta: Some(pasta.into()), programa: Some(programa.into()), prefixo: prefixo.map(String::from), desde: None }
        }

        #[test]
        fn reconhece_o_jogo() {
            let jogo = json!({ "objectId": "72850", "executablePath": "/jogos/Skyrim/SkyrimLauncher.exe" });
            let alvo = Alvo::novo(&jogo, &pastas()).unwrap();
            let wine = "/usr/bin/wine64-preloader";
            let dele = Some("/d/wine-prefixes/72850");
            // Nome cortado em 15 letras, no prefixo dele.
            assert!(alvo.e_este(&processo("SkyrimLauncher.", "/", wine, dele)));
            // O lançador abriu outro .exe.
            assert!(alvo.e_este(&processo("TESV.exe", "/", wine, dele)));
            assert!(!alvo.e_este(&processo("services.exe", "/jogos/Skyrim", wine, dele)));
            // Mesmo nome, em outro prefixo.
            assert!(!alvo.e_este(&processo("SkyrimLauncher.", "/jogos/Skyrim", wine, Some("/d/wine-prefixes/10"))));
            assert!(!alvo.e_este(&Processo { principal: false, ..processo("Finalizer", "/", wine, dele) }));
            // Aberto por fora da Medusa, na mesma pasta.
            assert!(alvo.e_este(&processo("SkyrimLauncher.", "/jogos/Skyrim", wine, None)));
            assert!(!alvo.e_este(&processo("firefox", "/home/eu", "/usr/bin/firefox", None)));

            let nativo = Alvo::novo(&json!({ "objectId": "1", "executablePath": "/jogos/Aço/jogo.x86_64" }), &pastas()).unwrap();
            assert!(nativo.e_este(&processo("qualquer", "/", "/jogos/Aço/jogo.x86_64", None)));
            assert!(nativo.e_este(&processo("jogo.x86_64", "/jogos/Aço", "/bin/bash", None)));
            assert!(!nativo.e_este(&processo("jogo.x86_64", "/outro", "/bin/bash", None)));
            assert!(Alvo::novo(&json!({ "objectId": "1" }), &pastas()).is_none());
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;

    use serde_json::Value;

    use crate::nucleo::processos::Processo;
    use crate::nucleo::util;
    use crate::pastas::Pastas;

    /// Os programas que a Medusa abriu e ainda não terminaram, por jogo.
    static FILHOS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

    /// O que se procura de cada jogo.
    pub struct Alvo {
        /// Em minúsculas e com as barras do Windows.
        programa: String,
        pasta: String,
        filho: Option<u32>,
        /// Quando a partida em andamento começou, em segundos desde 1970.
        desde: Option<i64>,
    }

    fn igual(caminho: &str) -> String {
        util::juntar(caminho, "").to_lowercase()
    }

    impl Alvo {
        pub fn novo(jogo: &Value, _pastas: &Pastas) -> Option<Alvo> {
            let programa = igual(jogo["executablePath"].as_str().filter(|p| !p.is_empty())?);
            let chave = format!("{}:{}", jogo["shop"].as_str().unwrap_or(""), jogo["objectId"].as_str().unwrap_or(""));
            Some(Alvo {
                pasta: Path::new(&programa).parent()?.to_string_lossy().into_owned(),
                programa,
                filho: FILHOS.lock().unwrap().as_ref().and_then(|f| f.get(&chave).copied()),
                desde: crate::nucleo::partidas::comecou(&chave),
            })
        }

        /// A Medusa abriu este programa. `None`: ele terminou.
        pub fn abriu(chave: &str, pid: Option<u32>) {
            let mut filhos = FILHOS.lock().unwrap();
            let filhos = filhos.get_or_insert_default();
            match pid {
                Some(pid) => filhos.insert(chave.into(), pid),
                None => filhos.remove(chave),
            };
        }

        pub fn e_este(&self, p: &Processo) -> bool {
            if self.filho == Some(p.pid) {
                return true;
            }
            let Some(programa) = p.programa.as_deref().map(igual) else { return false };
            if programa == self.programa {
                return true;
            }
            // Um programa que abre o jogo e fecha: a partida continua com o que ele abriu, na mesma pasta.
            let veio_dele = self.desde.is_some_and(|d| p.desde.is_some_and(|q| q >= d));
            veio_dele && Path::new(&programa).parent().is_some_and(|x| x.to_string_lossy() == self.pasta.as_str()) && !crate::nucleo::instalar::acompanhante(&p.nome)
        }
    }

    #[cfg(test)]
    mod testes {
        use super::*;

        fn processo(pid: u32, programa: &str, desde: i64) -> Processo {
            let nome = programa.rsplit('\\').next().unwrap().to_string();
            Processo { pid, nome, principal: true, pasta: None, programa: Some(programa.into()), prefixo: None, desde: Some(desde) }
        }

        #[test]
        fn reconhece_o_jogo() {
            let alvo = |desde| Alvo { programa: igual("D:/Jogos/Skyrim/SkyrimLauncher.exe"), pasta: igual("D:/Jogos/Skyrim"), filho: Some(7), desde };
            assert!(alvo(None).e_este(&processo(1, "d:\\jogos\\SKYRIM\\skyrimlauncher.exe", 0)));
            assert!(alvo(None).e_este(&processo(7, "C:\\outro.exe", 0)));
            // O mesmo nome em outra pasta é outro jogo.
            assert!(!alvo(None).e_este(&processo(1, "D:\\Outro\\SkyrimLauncher.exe", 0)));
            let tesv = |quando| processo(1, "D:\\Jogos\\Skyrim\\TESV.exe", quando);
            assert!(!alvo(None).e_este(&tesv(100)));
            assert!(alvo(Some(90)).e_este(&tesv(100)));
            assert!(!alvo(Some(110)).e_este(&tesv(100)));
            assert!(!alvo(Some(90)).e_este(&processo(1, "D:\\Jogos\\Skyrim\\CrashReporter.exe", 100)));
        }
    }
}
