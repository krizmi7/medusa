//! Completa a configuração de conquistas de um Goldberg/GSE que JÁ ESTÁ no jogo. Não instala, não baixa e não troca DLL
//! nenhuma: cria em steam_settings só o que falta (o número do jogo e a lista de conquistas, sem a qual ele recusa todas), e
//! guarda uma cópia do que mudar em steam_settings/medusa-backup.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::esquema;
use super::instalacao::{self, ler_texto};
use crate::motor::registrar;
use crate::nucleo::util;

fn copia_de_seguranca(ajustes: &Path, arquivo: &Path) -> std::io::Result<()> {
    if !arquivo.exists() {
        return Ok(());
    }
    let pasta = ajustes.join("medusa-backup");
    std::fs::create_dir_all(&pasta)?;
    let (nome, fim) = (arquivo.file_stem().unwrap_or_default().to_string_lossy(), arquivo.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    std::fs::copy(arquivo, pasta.join(format!("{nome}-{}{fim}", util::agora_iso().replace([':', '.'], "-")))).map(|_| ())
}

/// Copia o ícone já baixado para steam_settings/achievement_images, onde o emulador procura.
fn icone(ajustes: &Path, url: &str, nome: &str, fim: &str) -> String {
    let Some(de) = url.strip_prefix("local:").map(|u| PathBuf::from(percent_encoding::percent_decode_str(u).decode_utf8_lossy().into_owned())).filter(|a| a.is_file()) else { return String::new() };
    let seguro: String = nome.chars().map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '_' }).collect();
    let arquivo = format!("{seguro}{fim}.{}", de.extension().map_or("jpg".into(), |e| e.to_string_lossy()));
    let para = ajustes.join("achievement_images").join(&arquivo);
    let copiou = para.exists() || std::fs::create_dir_all(para.parent().unwrap_or(ajustes)).and_then(|_| std::fs::copy(&de, &para)).is_ok();
    if copiou { arquivo } else { String::new() }
}

fn para_o_goldberg(ajustes: &Path, i: &Value) -> Value {
    let t = |c: &str| i[c].as_str().unwrap_or("");
    let colorido = icone(ajustes, t("icon"), t("name"), "");
    let cinza = if t("icongray").is_empty() || t("icongray") == t("icon") { colorido.clone() } else { icone(ajustes, t("icongray"), t("name"), "_gray") };
    let nome = if t("displayName").is_empty() { t("name") } else { t("displayName") };
    json!({ "name": t("name"), "displayName": nome, "description": t("description"), "hidden": if i["hidden"] == true { "1" } else { "0" }, "icon": colorido, "icon_gray": cinza, "icongray": cinza })
}

/// Liga, no configs.main.ini do GSE, os contadores que não estão na lista dele. O que a pessoa escolheu fica.
fn com_contadores(ini: &str) -> Option<String> {
    let linha = |l: &str| l.trim().to_string();
    if ini.lines().any(|l| linha(l).split_once('=').is_some_and(|(c, _)| c.trim() == "allow_unknown_stats")) {
        return None;
    }
    const NOVA: &str = "allow_unknown_stats=1";
    if ini.lines().any(|l| linha(l) == "[main::stats]") {
        let linhas = ini.split_inclusive('\n').map(|l| if linha(l) == "[main::stats]" { format!("{}\n{NOVA}\n", l.trim_end()) } else { l.into() });
        return Some(linhas.collect());
    }
    Some(format!("{ini}{}[main::stats]\n{NOVA}\n", if ini.is_empty() || ini.ends_with('\n') { "" } else { "\n" }))
}

fn completar_pasta(pasta: &Path, appid: Option<&str>, esquema: &[Value]) -> std::io::Result<Vec<&'static str>> {
    let mut mudou = Vec::new();
    let ajustes = std::fs::read_dir(pasta)?.flatten().find(|e| e.file_name().eq_ignore_ascii_case("steam_settings")).map_or_else(|| pasta.join("steam_settings"), |e| e.path());
    std::fs::create_dir_all(&ajustes)?;
    let tem_numero = [pasta.join("steam_appid.txt"), ajustes.join("steam_appid.txt")].iter().any(|a| ler_texto(a).is_some_and(|t| t.trim_start().starts_with(|c: char| c.is_ascii_digit())));
    if let (false, Some(id)) = (tem_numero, appid) {
        std::fs::write(ajustes.join("steam_appid.txt"), id)?;
        mudou.push("número do jogo");
    }

    // O GSE só guarda contadores ("faça 20 vezes") se for deixado.
    let gse = ["steam_api.dll", "steam_api64.dll"].iter().filter_map(|d| std::fs::read(pasta.join(d)).ok()).any(|d| d.windows(19).any(|j| j == b"allow_unknown_stats"));
    let ini = ajustes.join("configs.main.ini");
    if let Some(novo) = gse.then(|| com_contadores(&ler_texto(&ini).unwrap_or_default())).flatten() {
        copia_de_seguranca(&ajustes, &ini)?;
        std::fs::write(&ini, novo)?;
        mudou.push("contadores");
    }

    if !esquema.is_empty() {
        let arquivo = ajustes.join("achievements.json");
        let texto = ler_texto(&arquivo);
        let mut lista: Vec<Value> = texto.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        let nome = |i: &Value| i["name"].as_str().unwrap_or("").to_uppercase();
        let faltam: Vec<&Value> = esquema.iter().filter(|i| !lista.iter().any(|l| nome(l) == nome(i))).collect();
        if !faltam.is_empty() {
            copia_de_seguranca(&ajustes, &arquivo)?;
            lista.extend(faltam.into_iter().map(|i| para_o_goldberg(&ajustes, i)));
            util::gravar_arquivo(&arquivo, serde_json::to_string_pretty(&lista)?.as_bytes())?;
            mudou.push("lista de conquistas");
        }
    }
    Ok(mudou)
}

/// Sem nada faltando, não escreve nada. Devolve o que mudou e o que não deu certo.
pub fn completar(chave: &str, jogo: &Value) -> (Vec<String>, Vec<String>) {
    let (mut feitas, mut falhas) = (Vec::new(), Vec::new());
    // Olha a pasta agora: a DLL pode ter sido trocada há poucos segundos, e o jogo já vai abrir.
    instalacao::esquecer(chave);
    let i = instalacao::ver(jogo);
    if i.com_goldberg.is_empty() {
        return (feitas, falhas);
    }
    let esquema = esquema::pegar(chave, false);
    for pasta in &i.com_goldberg {
        match completar_pasta(pasta, i.appids.first().map(|(id, _)| id.as_str()), &esquema) {
            Ok(m) if m.is_empty() => {}
            Ok(m) => {
                instalacao::esquecer(chave);
                registrar(&format!("emulador completado em {}: {}", pasta.display(), m.join(", ")));
                feitas.push(m.join(", "));
            }
            Err(e) => {
                registrar(&format!("emulador não completado em {}: {e}", pasta.display()));
                falhas.push(format!("A configuração do emulador não pôde ser completada em {}.", pasta.display()));
            }
        }
    }
    (feitas, falhas)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn completa_so_o_que_falta() {
        let raiz = std::env::temp_dir().join(format!("medusa-emulador-{}", std::process::id()));
        std::fs::create_dir_all(&raiz).unwrap();
        std::fs::write(raiz.join("steam_api64.dll"), "xx allow_unknown_stats xx").unwrap();
        let esquema = [json!({ "name": "A", "displayName": "Um" }), json!({ "name": "B", "hidden": true })];
        assert_eq!(completar_pasta(&raiz, Some("480"), &esquema).unwrap().len(), 3);
        assert!(completar_pasta(&raiz, Some("480"), &esquema).unwrap().is_empty());
        let ajustes = raiz.join("steam_settings");
        assert_eq!(std::fs::read_to_string(ajustes.join("steam_appid.txt")).unwrap(), "480");
        std::fs::write(ajustes.join("achievements.json"), r#"[{"name":"a","displayName":"Meu"}]"#).unwrap();
        assert_eq!(completar_pasta(&raiz, None, &esquema).unwrap(), ["lista de conquistas"]);
        let l: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(ajustes.join("achievements.json")).unwrap()).unwrap();
        assert_eq!((l.len(), &l[0]["displayName"], &l[1]["hidden"]), (2, &json!("Meu"), &json!("1")));
        assert_eq!(std::fs::read_dir(ajustes.join("medusa-backup")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn contadores_do_gse() {
        assert_eq!(com_contadores("[a]\nallow_unknown_stats = 0\n"), None);
        assert_eq!(com_contadores("[main::stats]\r\nx=1\n").unwrap(), "[main::stats]\nallow_unknown_stats=1\nx=1\n");
        assert_eq!(com_contadores("[a]").unwrap(), "[a]\n[main::stats]\nallow_unknown_stats=1\n");
    }
}
