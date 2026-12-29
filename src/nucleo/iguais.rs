//! O mesmo jogo em duas entradas da biblioteca. Um jogo adicionado pelo programa recebe um número diferente em cada PC: sem
//! isto, a biblioteca que vem do Drive entraria em dobro. Nenhum arquivo do jogo ou save é tocado ao juntar.

use icu_normalizer::DecomposingNormalizerBorrowed;
use serde_json::{json, Value};

use super::leituras::{CONQUISTAS, DOWNLOADS};
use super::tempo::{este_pc, Conta};
use super::{banco, conquistas, partidas, saves, util};
use crate::motor::registrar;

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

pub fn chave_de(j: &Value) -> String {
    format!("{}:{}", t(j, "shop"), t(j, "objectId"))
}

fn so_letras(titulo: &str) -> String {
    let sem_acento = DecomposingNormalizerBorrowed::new_nfd().normalize(titulo).into_owned();
    sem_acento.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect()
}
fn programa(j: &Value) -> String {
    t(j, "executablePath").trim().split(['/', '\\']).collect::<Vec<_>>().join("\\").to_lowercase()
}
/// A pasta e o nome do programa: o que continua igual em outro disco ou PC.
fn fim_do_programa(j: &Value) -> String {
    let p = programa(j);
    let partes: Vec<&str> = p.split('\\').collect();
    partes[partes.len().saturating_sub(2)..].join("\\")
}
fn appid(j: &Value) -> &str {
    if j["shop"] == "steam" { t(j, "objectId") } else { t(j, "libreSteamAppId") }
}
fn mesmo_titulo(a: &Value, b: &Value) -> bool {
    let a = so_letras(t(a, "title"));
    !a.is_empty() && a == so_letras(t(b, "title"))
}
fn mesmas_opcoes(a: &Value, b: &Value) -> bool {
    t(a, "launchOptions").trim() == t(b, "launchOptions").trim()
}
fn mesmo_appid(a: &Value, b: &Value) -> bool {
    !appid(a).is_empty() && appid(a) == appid(b)
}
/// Dois números diferentes do catálogo são jogos diferentes.
fn podem_ser(a: &Value, b: &Value) -> bool {
    chave_de(a) != chave_de(b) && (a["shop"] == "custom" || b["shop"] == "custom") && (appid(a).is_empty() || appid(b).is_empty() || appid(a) == appid(b))
}

/// Neste PC só o mesmo programa, aberto do mesmo jeito, é repetido: um emulador serve a vários jogos.
fn repetidos(a: &Value, b: &Value) -> bool {
    let p = programa(a);
    podem_ser(a, b) && !p.is_empty() && p == programa(b) && mesmas_opcoes(a, b) && (mesmo_titulo(a, b) || mesmo_appid(a, b))
}

/// O jogo que veio do Drive já está aqui com outro número? `existe_aqui`: o programa dele também existe neste PC.
pub fn e_o_do_drive(daqui: &Value, de_la: &Value, existe_aqui: bool) -> bool {
    if !podem_ser(daqui, de_la) {
        return false;
    }
    if repetidos(daqui, de_la) {
        return true;
    }
    if !mesmo_titulo(daqui, de_la) || !mesmas_opcoes(daqui, de_la) {
        return false;
    }
    let meu = programa(daqui);
    if existe_aqui && !meu.is_empty() && meu != programa(de_la) {
        // Duas instalações do mesmo jogo.
        return false;
    }
    mesmo_appid(daqui, de_la) || !meu.is_empty() && fim_do_programa(daqui) == fim_do_programa(de_la)
}

/// Fica a do catálogo; depois a mais jogada e a mais antiga.
fn ordem(a: &Value, b: &Value) -> std::cmp::Ordering {
    let jogado = |j: &Value| j["playTimeInMilliseconds"].as_f64().unwrap_or(0.0);
    let entrou = |j: &Value| Some(util::instante_de(&j["addedToLibraryAt"])).filter(|i| *i > 0).unwrap_or(i64::MAX);
    (a["shop"] == "custom").cmp(&(b["shop"] == "custom")).then(jogado(b).total_cmp(&jogado(a))).then(entrou(a).cmp(&entrou(b))).then(t(a, "objectId").cmp(t(b, "objectId")))
}

fn grupos(mut jogos: Vec<Value>) -> Vec<Vec<Value>> {
    jogos.sort_by(ordem);
    let mut saida = Vec::new();
    while !jogos.is_empty() {
        let fica = jogos.remove(0);
        let (iguais, resto): (Vec<_>, Vec<_>) = jogos.into_iter().partition(|j| repetidos(&fica, j));
        jogos = resto;
        if !iguais.is_empty() {
            saida.push(std::iter::once(fica).chain(iguais).collect());
        }
    }
    saida
}

/// A entrada que ficou no lugar desta.
pub fn no_lugar(j: &Value) -> Option<Value> {
    let outra = j["libreUnitedInto"].as_str().filter(|_| j["isDeleted"] == true)?;
    Some(banco::pegar(banco::JOGOS, outra)).filter(|o| o.is_object() && o["isDeleted"] != true)
}

fn uniao(a: &Value, b: &Value) -> Vec<Value> {
    let mut l: Vec<Value> = Vec::new();
    for c in [a, b].iter().filter_map(|v| v.as_array()).flatten() {
        if !l.contains(c) {
            l.push(c.clone());
        }
    }
    l
}

fn juntar(fica: &str, sai: &str) {
    let (jogo_que_fica, outro) = (banco::pegar(banco::JOGOS, fica), banco::pegar(banco::JOGOS, sai));
    let perdidas = banco::pegar(CONQUISTAS, sai);
    if perdidas["unlockedAchievements"].as_array().is_some_and(|l| !l.is_empty()) {
        let _ = conquistas::registro::unir_do_drive(fica, &perdidas["unlockedAchievements"], Some(&perdidas));
    }
    const FICHAS: &str = "gameShopAssets";
    let ficha = banco::pegar(FICHAS, sai);
    if ficha.is_object() && banco::pegar(FICHAS, fica).is_null() {
        let mut f = ficha;
        (f["shop"], f["objectId"]) = (jogo_que_fica["shop"].clone(), jogo_que_fica["objectId"].clone());
        let _ = banco::por(FICHAS, fica, &f);
    }
    let pasta_de_saves = if cfg!(test) { Ok(()) } else { saves::locais::herdar_escolha(t(&outro, "objectId"), t(&jogo_que_fica, "objectId")) };
    if let Err(e) = pasta_de_saves {
        registrar(&format!("repetidos: pasta de saves de {}: {e}", t(&outro, "title")));
    }
    let mut perfil = banco::pegar("", "libre.profile");
    if perfil["favoriteGame"]["key"] == sai {
        perfil["favoriteGame"] = json!({ "key": fica, "title": jogo_que_fica["title"] });
        let _ = banco::por("", "libre.profile", &perfil);
    }
    // A que fica é gravada antes: se a Medusa fechar no meio, sobra uma repetida, nunca falta o jogo.
    partidas::mudar_jogo(fica, |j| {
        Conta::do_jogo(j, este_pc()).somar(&Conta::do_jogo(&outro, este_pc()), este_pc()).por_em(j);
        if util::instante_de(&outro["lastTimePlayed"]) > util::instante_de(&j["lastTimePlayed"]) {
            j["lastTimePlayed"] = outro["lastTimePlayed"].clone();
        }
        j["favorite"] = json!(j["favorite"] == true || outro["favorite"] == true);
        j["collectionIds"] = json!(uniao(&j["collectionIds"], &outro["collectionIds"]));
        if outro["automaticCloudSync"] == true {
            j["automaticCloudSync"] = json!(true);
        }
        if j["shop"] == "custom" && t(j, "libreSteamAppId").is_empty() && !t(&outro, "libreSteamAppId").is_empty() {
            j["libreSteamAppId"] = outro["libreSteamAppId"].clone();
        }
    });
    partidas::mudar_jogo(sai, |j| (j["isDeleted"], j["executablePath"], j["libreUnitedInto"]) = (json!(true), Value::Null, json!(fica)));
    registrar(&format!("repetidos: {} ({sai}) juntado a {fica}", t(&outro, "title")));
}

/// Tem versões ou download próprios: não dá para juntar sem mexer neles.
fn tem_coisas_suas(chave: &str) -> bool {
    let v = banco::pegar("", &format!("medusa.versions:{chave}"));
    let quantos = |c: &str| v[c].as_array().map_or(0, Vec::len);
    quantos("versions") > 1 || quantos("downloads") > 0 || !banco::pegar(DOWNLOADS, chave).is_null()
}

/// Junta as entradas repetidas. Devolve quantas saíram.
pub fn juntar_repetidos() -> usize {
    let todos: Vec<Value> = banco::todos(banco::JOGOS).into_iter().map(|(_, j)| j).collect();
    let (fora, dentro): (Vec<Value>, Vec<Value>) = todos.into_iter().partition(|j| j["isDeleted"] == true);
    let aberto = |j: &Value| partidas::aberto(&chave_de(j));
    let mut quantos = 0;
    // Repetida tirada à mão: o tempo e as conquistas dela passam para a que ficou.
    for tirado in fora.iter().filter(|j| t(j, "libreUnitedInto").is_empty()) {
        if let Some(irmao) = dentro.iter().find(|j| e_o_do_drive(j, tirado, false)).filter(|j| !aberto(j)) {
            juntar(&chave_de(irmao), &chave_de(tirado));
            quantos += 1;
        }
    }
    for grupo in grupos(dentro) {
        // Aberto agora: fica para a próxima vez.
        if grupo.iter().any(aberto) {
            continue;
        }
        for outro in grupo[1..].iter().filter(|j| !tem_coisas_suas(&chave_de(j))) {
            juntar(&chave_de(&grupo[0]), &chave_de(outro));
            quantos += 1;
        }
    }
    quantos
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quem_e_repetido() {
        let j = |loja: &str, id: &str, titulo: &str, exe: &str| json!({ "shop": loja, "objectId": id, "title": titulo, "executablePath": exe });
        let (a, b) = (j("custom", "1", "Celeste", "C:\\J\\Celeste\\Celeste.exe"), j("custom", "2", "céleste!", "c:/j/celeste/celeste.exe"));
        assert!(repetidos(&a, &b));
        assert!(!repetidos(&a, &j("custom", "2", "Outro", "C:\\J\\Celeste\\Celeste.exe")));
        assert!(!repetidos(&j("steam", "1", "Celeste", "x/y"), &j("steam", "2", "Celeste", "x/y")));
        // De outro PC: vale a pasta e o nome do programa.
        let de_la = j("custom", "9", "Celeste", "D:\\Games\\Celeste\\Celeste.exe");
        assert!(e_o_do_drive(&a, &de_la, false));
        assert!(!e_o_do_drive(&a, &de_la, true));
        assert!(!e_o_do_drive(&a, &j("custom", "9", "Celeste", "D:\\Games\\Outra\\Celeste.exe"), false));
        let mut com_opcoes = de_la.clone();
        com_opcoes["launchOptions"] = json!("-x");
        assert!(!e_o_do_drive(&a, &com_opcoes, false));
        let mut do_catalogo = j("steam", "504230", "Celeste", "");
        assert!(!e_o_do_drive(&do_catalogo, &de_la, false));
        let mut de_la = de_la;
        de_la["libreSteamAppId"] = json!("504230");
        assert!(e_o_do_drive(&do_catalogo, &de_la, false));
        do_catalogo["executablePath"] = a["executablePath"].clone();
        let g = grupos(vec![a, b, do_catalogo]);
        assert_eq!((g.len(), g[0].len(), t(&g[0][0], "shop")), (1, 3, "steam"));
    }

    #[test]
    fn junta_sem_perder() {
        let _banco = banco::testes::banco_de_teste("iguais");
        let por = |id: &str, ms: i64, extra: Value| {
            let mut j = json!({ "shop": "custom", "objectId": id, "title": "Jogo", "isDeleted": false, "executablePath": "/j/Jogo/jogo.exe", "playTimeInMilliseconds": ms });
            extra.as_object().unwrap().iter().for_each(|(c, v)| j[c] = v.clone());
            banco::por(banco::JOGOS, &format!("custom:{id}"), &j).unwrap();
        };
        por("a", 5000, json!({ "libreTempo": { "base": 0, "devices": { este_pc(): 5000 }, "floor": 0, "shown": 5000 }, "collectionIds": ["x"] }));
        por("b", 3000, json!({ "libreTempo": { "base": 0, "devices": { este_pc(): 3000 }, "floor": 0, "shown": 3000 }, "favorite": true, "collectionIds": ["x", "y"], "lastTimePlayed": "2026-01-02T00:00:00.000Z" }));
        assert_eq!(juntar_repetidos(), 1);
        let (a, b) = (banco::pegar(banco::JOGOS, "custom:a"), banco::pegar(banco::JOGOS, "custom:b"));
        assert_eq!((&a["playTimeInMilliseconds"], &a["favorite"], &a["collectionIds"], t(&a, "lastTimePlayed")), (&json!(8000), &json!(true), &json!(["x", "y"]), "2026-01-02T00:00:00.000Z"));
        assert_eq!((&b["isDeleted"], t(&b, "libreUnitedInto")), (&json!(true), "custom:a"));
        assert_eq!(chave_de(&no_lugar(&b).unwrap()), "custom:a");
        assert_eq!(juntar_repetidos(), 0);
    }
}
