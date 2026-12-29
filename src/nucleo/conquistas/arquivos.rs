//! Onde cada emulador guarda as conquistas de um jogo: no prefixo dele e ao lado do programa.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::RegexBuilder;
use serde_json::Value;

use super::formatos::Tipo;
use super::instalacao::{self, ler_texto, Instalacao};
use crate::motor::motor;
use crate::nucleo::{leituras, proton};

const PUBLICOS: &str = "Public/Documents";
/// (emulador, pasta no Windows, arquivo dentro da pasta do jogo). Pasta: 0 = ProgramData, 1 = documentos públicos,
/// 2 = AppData/Roaming, 3 = documentos, 4 = AppData/Local.
const LUGARES: &[(Tipo, u8, &str, &str)] = &[
    (Tipo::Codex, 1, "Steam/CODEX", "<id>/achievements.ini"),
    (Tipo::Codex, 2, "Steam/CODEX", "<id>/achievements.ini"),
    (Tipo::Goldberg, 2, "Goldberg SteamEmu Saves", "<id>/achievements.json"),
    (Tipo::Goldberg, 2, "GSE Saves", "<id>/achievements.json"),
    (Tipo::Rune, 1, "Steam/RUNE", "<id>/achievements.ini"),
    (Tipo::OnlineFix, 1, "OnlineFix", "<id>/Stats/Achievements.ini"),
    (Tipo::OnlineFix, 1, "OnlineFix", "<id>/Achievements.ini"),
    (Tipo::Rld, 0, "RLD!", "<id>/achievements.ini"),
    (Tipo::Rld, 0, "Steam/Player", "<id>/stats/achievements.ini"),
    (Tipo::Rld, 0, "Steam/RLD!", "<id>/stats/achievements.ini"),
    (Tipo::Rld, 0, "Steam/dodi", "<id>/stats/achievements.ini"),
    (Tipo::CreamApi, 2, "CreamAPI", "<id>/stats/CreamAPI.Achievements.cfg"),
    (Tipo::Skidrow, 3, "SKIDROW", "<id>/SteamEmu/UserStats/achiev.ini"),
    (Tipo::Skidrow, 3, "Player", "<id>/SteamEmu/UserStats/achiev.ini"),
    (Tipo::Skidrow, 4, "SKIDROW", "<id>/SteamEmu/UserStats/achiev.ini"),
    (Tipo::SmartSteamEmu, 2, "SmartSteamEmu", "<id>/User/Achievements.ini"),
    (Tipo::SmartSteamEmu, 2, "SmartSteamEmu", "<id>/stats.bin"),
    (Tipo::Empress, 2, "EMPRESS/remote", "<id>/achievements.json"),
    (Tipo::Empress, 1, "EMPRESS", "<id>/remote/<id>/achievements.json"),
    (Tipo::Razor1911, 2, ".1911", "<id>/achievement"),
    (Tipo::Rle, 2, "RLE", "<id>/achievements.ini"),
    (Tipo::Rle, 2, "RLE", "<id>/Achievements.ini"),
];

/// As pastas da pessoa dentro do prefixo: o Proton usa "steamuser", o Wine usa o nome dela no sistema.
struct Prefixo {
    raiz: PathBuf,
    pessoas: Vec<PathBuf>,
}

impl Prefixo {
    fn do_jogo(jogo: &Value) -> Option<Prefixo> {
        let caminho = proton::prefixo_do_jogo(&motor().pastas, jogo["winePrefixPath"].as_str().unwrap_or(""), jogo["objectId"].as_str().unwrap_or(""));
        Prefixo::em(Path::new(&caminho), motor().pastas.casa.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }

    fn em(caminho: &Path, pessoa: String) -> Option<Prefixo> {
        // O Proton, sozinho, guarda o prefixo numa pasta "pfx".
        let raiz = [caminho.join("drive_c"), caminho.join("pfx/drive_c")].into_iter().find(|p| p.is_dir())?;
        let mut pessoas: Vec<PathBuf> = Vec::new();
        for nome in [pessoa.as_str(), "steamuser"] {
            // Uma costuma ser só um atalho para a outra.
            if let Some(p) = raiz.join("users").join(nome).canonicalize().ok().filter(|p| !nome.is_empty() && !pessoas.contains(p)) {
                pessoas.push(p);
            }
        }
        Some(Prefixo { raiz, pessoas })
    }

    fn pastas(&self, qual: u8) -> Vec<PathBuf> {
        let de_cada = |p: &str| self.pessoas.iter().map(|x| x.join(p)).collect();
        match qual {
            0 => vec![self.raiz.join("ProgramData")],
            1 => vec![self.raiz.join("users").join(PUBLICOS)],
            2 => de_cada("AppData/Roaming"),
            3 => de_cada("Documents"),
            _ => de_cada("AppData/Local"),
        }
    }
}

/// Todos os números que o jogo pode usar.
pub fn numeros(jogo: &Value, i: &Instalacao) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in i.appids.iter().map(|(id, _)| id.as_str()).chain(jogo["objectId"].as_str()) {
        // Dishonored tem três.
        let todos: &[&str] = if id == "205100" { &["205100", "217980", "31292"] } else { &[id] };
        for id in todos {
            if !id.is_empty() && !ids.iter().any(|x| x == id) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

static CAMPOS_DO_GSE: LazyLock<regex::Regex> =
    LazyLock::new(|| RegexBuilder::new(r"^[ \t]*(local_save_path|saves_folder_name)[ \t]*=[ \t]*(.+?)[ \t]*\r?$").case_insensitive(true).multi_line(true).build().unwrap());

/// Pastas trocadas em steam_settings/configs.user.ini e local_save.txt.
fn do_goldberg(pasta: &Path, prefixo: Option<&Prefixo>) -> Vec<PathBuf> {
    let mut lista = vec![pasta.join("GSE Saves"), pasta.join("Goldberg SteamEmu Saves")];
    let ajustes = pasta.join("steam_settings");
    if let Some(t) = ler_texto(&ajustes.join("local_save.txt")).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        lista.push(pasta.join(t.replace('\\', "/")));
    }
    for c in CAMPOS_DO_GSE.captures_iter(&ler_texto(&ajustes.join("configs.user.ini")).unwrap_or_default()) {
        let valor = c[2].trim_matches(['"', '\'']).trim().replace('\\', "/");
        if valor.is_empty() {
            continue;
        }
        if c[1].eq_ignore_ascii_case("local_save_path") {
            match (valor.split_once(":/"), prefixo) {
                (Some((letra, resto)), Some(p)) if letra.eq_ignore_ascii_case("c") => lista.push(p.raiz.join(resto)),
                (Some((letra, resto)), _) if letra.eq_ignore_ascii_case("z") => lista.push(Path::new("/").join(resto)),
                (Some(_), _) => {}
                (None, _) => lista.push(pasta.join(valor.trim_start_matches("./"))),
            }
        } else if !valor.contains('/') {
            lista.extend(prefixo.into_iter().flat_map(|p| p.pastas(2)).map(|p| p.join(&valor)));
        }
    }
    lista
}

/// Os arquivos de conquistas deste jogo que existem agora.
pub fn achar(jogo: &Value, com_steam: bool) -> Vec<(Tipo, PathBuf)> {
    let i = instalacao::ver(jogo);
    let ids = numeros(jogo, &i);
    let prefixo = Prefixo::do_jogo(jogo);
    let mut lista: Vec<(Tipo, PathBuf)> = Vec::new();
    if let Some(p) = &prefixo {
        for (tipo, onde, pasta, arquivo) in LUGARES {
            for base in p.pastas(*onde).iter().map(|b| b.join(pasta)).filter(|b| b.is_dir()) {
                lista.extend(ids.iter().map(|id| (*tipo, base.join(arquivo.replace("<id>", id)))));
            }
        }
    }
    if let Some(pasta) = i.programa.as_deref().and_then(Path::parent) {
        for base in do_goldberg(pasta, prefixo.as_ref()).iter().filter(|b| b.is_dir()) {
            lista.extend(ids.iter().map(|id| (Tipo::Goldberg, base.join(id).join("achievements.json"))));
        }
        lista.push((Tipo::UserStats, pasta.join("SteamData/user_stats.ini")));
        lista.push((Tipo::TresDm, pasta.join("3DMGAME/Player/stats/achievements.ini")));
        lista.extend(i.pastas.iter().map(|p| (Tipo::UniverseLan, p.join("UniverseLANData/Achievements.ini"))));
    }
    if let (Some(gog), Some(p)) = (&i.gog, &prefixo) {
        lista.extend(p.pastas(4).iter().map(|b| (Tipo::UniverseLan, b.join("UniverseLAN").join(gog).join("UniverseLANData/Achievements.ini"))));
        // Uma pasta por usuário do emulador.
        for base in p.pastas(2).iter().map(|b| b.join("NemirtingasGalaxyEmu")) {
            let usuarios = std::fs::read_dir(base).into_iter().flatten().flatten();
            lista.extend(usuarios.map(|u| (Tipo::NemirtingasGalaxy, u.path().join(gog).join("achievements.json"))));
        }
    }
    if com_steam {
        for conta in std::fs::read_dir(leituras::pasta_da_steam().join("userdata")).into_iter().flatten().flatten() {
            lista.extend(i.appids.iter().map(|(id, _)| (Tipo::Steam, conta.path().join(format!("config/librarycache/{id}.json")))));
        }
    }
    lista.retain(|(_, a)| a.is_file());
    let mut vistos = std::collections::HashSet::new();
    lista.retain(|(_, a)| vistos.insert(a.clone()));
    lista
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn numeros_e_pastas() {
        let i = Instalacao { appids: vec![("205100".into(), String::new())], ..Default::default() };
        assert_eq!(numeros(&json!({ "objectId": "abc" }), &i), ["205100", "217980", "31292", "abc"]);

        let raiz = std::env::temp_dir().join(format!("medusa-arquivos-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("pfx/drive_c/users/steamuser")).unwrap();
        std::os::unix::fs::symlink("steamuser", raiz.join("pfx/drive_c/users/eu")).unwrap();
        let p = Prefixo::em(&raiz, "eu".into()).unwrap();
        assert_eq!(p.pessoas.len(), 1);
        std::fs::create_dir_all(raiz.join("jogo/steam_settings")).unwrap();
        std::fs::write(raiz.join("jogo/steam_settings/configs.user.ini"), "[user::saves]\r\nlocal_save_path=./saves\r\nsaves_folder_name=Meu\r\n").unwrap();
        let l = do_goldberg(&raiz.join("jogo"), Some(&p));
        assert!(l.contains(&raiz.join("jogo/saves")));
        assert!(l.iter().any(|x| x.ends_with("AppData/Roaming/Meu")));
        let _ = std::fs::remove_dir_all(raiz);
    }
}
