//! O registro das conquistas ganhas: juntar sem repetir, dar o XP, avisar e mostrar.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::esquema::{self, com_o_registro, nome_bonito};
use super::formatos::{self, Lida};
use crate::avisos::{self, Cartao, Tipo};
use crate::motor::{motor, registrar, Aviso};
use crate::nucleo::leituras::{self, CONQUISTAS};
use crate::nucleo::{banco, capas, progresso, util};

const DIA: i64 = 24 * 3600 * 1000;
const ORIGENS: [&str; 4] = ["medusa-local", "goldberg", "emulador", "steam-importado"];

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}
fn unico(v: &Value) -> String {
    progresso::nome_unico(t(v, "name"))
}
fn quando(v: &Value) -> i64 {
    v["unlockTime"].as_f64().unwrap_or(0.0) as i64
}

/// Data em ms: os arquivos usam segundos, ms ou nada.
fn data_certa(v: f64, agora: i64) -> i64 {
    let ms = if v < 1e11 { v * 1000.0 } else { v };
    if !v.is_finite() || v <= 0.0 || ms > (agora + DIA) as f64 { agora } else { ms.round() as i64 }
}

fn origem(v: &Value) -> Option<&'static str> {
    ORIGENS.iter().find(|o| v["origin"] == **o).copied()
}

fn item(nome: &str, quando: i64, origem: Option<&str>) -> Value {
    let mut i = json!({ "name": nome, "unlockTime": quando });
    if let Some(o) = origem {
        i["origin"] = json!(o);
    }
    i
}

/// Sem nomes vazios nem repetidos (fica a data mais antiga), com o nome exato da lista do jogo.
fn normalizar(lista: &[Value], esquema: &[Value], agora: i64) -> Vec<Value> {
    let certos: HashMap<String, &str> = esquema.iter().map(|i| (unico(i), t(i, "name"))).collect();
    let mut posicao: HashMap<String, usize> = HashMap::new();
    let mut saida: Vec<Value> = Vec::new();
    for i in lista {
        let chave = unico(i);
        if chave.is_empty() {
            continue;
        }
        let nome = certos.get(&chave).copied().unwrap_or(t(i, "name").trim());
        let data = data_certa(i["unlockTime"].as_f64().unwrap_or(0.0), agora);
        match posicao.get(&chave) {
            None => {
                posicao.insert(chave, saida.len());
                saida.push(item(nome, data, origem(i)));
            }
            Some(p) => {
                let velha = &saida[*p];
                saida[*p] = item(nome, data.min(quando(velha)), origem(velha).or(origem(i)));
            }
        }
    }
    saida
}

/// Junta o lido agora ao que já estava. A origem é a da primeira prova.
fn unir(atuais: &mut Vec<Value>, novas: Vec<Value>) -> (Vec<String>, bool) {
    let posicao: HashMap<String, usize> = atuais.iter().enumerate().map(|(i, v)| (unico(v), i)).collect();
    let (mut ganhas, mut mudou) = (Vec::new(), false);
    for nova in novas {
        match posicao.get(&unico(&nova)) {
            None => {
                ganhas.push(t(&nova, "name").to_string());
                atuais.push(nova);
                mudou = true;
            }
            Some(i) => {
                let velha = &atuais[*i];
                let de = origem(velha).or(origem(&nova));
                if quando(&nova) < quando(velha) || de != origem(velha) {
                    atuais[*i] = item(t(velha, "name"), quando(velha).min(quando(&nova)), de);
                    mudou = true;
                }
            }
        }
    }
    (ganhas, mudou)
}

/// Conquistas lidas dos arquivos do jogo, com a origem.
pub fn ganhas(lista: &[Lida], origem: &str) -> Vec<Value> {
    lista.iter().filter_map(|l| Some(item(&l.nome, l.quando?, Some(origem)))).collect()
}

/// Registra. Chamar de novo com a mesma lista não repete nada. Devolve quantas são novas.
pub fn juntar(chave: &str, lidas: &[Value], avisar: bool) -> Result<usize, String> {
    if lidas.is_empty() {
        return Ok(0);
    }
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return Ok(0);
    }
    // A internet fica fora da fila: a lista pode ser baixada agora.
    let esquema = esquema::pegar(chave, false);
    let agora = util::agora_ms();
    let novas = normalizar(lidas, &esquema, agora);
    if novas.is_empty() {
        return Ok(0);
    }
    let datas: HashMap<String, i64> = novas.iter().map(|n| (unico(n), quando(n))).collect();
    let (mut ganhas, mudou, feitas, definicoes) = com_o_registro(chave, |r| {
        let antes = r["unlockedAchievements"].as_array().cloned().unwrap_or_default();
        let mut atuais = normalizar(&antes, &esquema, agora);
        // Limpa também as repetidas que versões antigas possam ter gravado.
        let limpou = atuais.len() != antes.len();
        let (ganhas, mudou) = unir(&mut atuais, novas);
        let mudou = mudou || limpou;
        if mudou {
            atuais.sort_by_key(quando);
            if !r.is_object() {
                *r = json!({});
            }
            if r["achievements"].is_null() {
                r["achievements"] = json!(esquema);
            }
            r["unlockedAchievements"] = json!(atuais);
        }
        let definicoes = r["achievements"].as_array().filter(|l| !l.is_empty()).cloned().unwrap_or_else(|| esquema.clone());
        (mudou, (ganhas, mudou, atuais, definicoes))
    })?;
    if !mudou {
        return Ok(0);
    }
    let (antes, xp, depois) = progresso::com_o_livro(|livro| {
        let nivel = |l: &progresso::Livro| l.resumo()["level"].as_i64().unwrap_or(1);
        let antes = nivel(livro);
        let xp = livro.avaliar(chave, t(&jogo, "title"), &definicoes, &feitas, agora);
        let mudou = !xp.conquistas.is_empty() || xp.platina.is_some();
        (mudou, (antes, xp, nivel(livro)))
    });
    if !xp.conquistas.is_empty() || xp.platina.is_some() {
        perfil_mudou();
    }
    if !ganhas.is_empty() {
        registrar(&format!("conquistas novas em {}: {}", t(&jogo, "title"), ganhas.join(", ")));
        if avisar {
            ganhas.sort_by_key(|n| datas.get(&progresso::nome_unico(n)).copied().unwrap_or(0));
            mostrar_avisos(&jogo, &ganhas, &esquema, &xp, (depois > antes).then_some(depois));
        }
    }
    mudou_na_tela(chave);
    Ok(ganhas.len())
}

/// Junta as que vieram do Drive (ou de outra entrada do mesmo jogo): vale a data mais antiga. As de antes de a pessoa zerar as
/// conquistas neste PC não voltam. Devolve se algo mudou.
pub fn unir_do_drive(chave: &str, de_la: &Value, base: Option<&Value>) -> Result<bool, String> {
    com_o_registro(chave, |r| {
        let zerado = r["resetAt"].as_f64().unwrap_or(0.0);
        let mut atuais = r["unlockedAchievements"].as_array().cloned().unwrap_or_default();
        let mut mudou = false;
        for nova in de_la.as_array().into_iter().flatten() {
            let (nome, Some(data)) = (t(nova, "name"), nova["unlockTime"].as_f64()) else { continue };
            if nome.is_empty() || data <= zerado {
                continue;
            }
            match atuais.iter_mut().find(|a| t(a, "name") == nome) {
                Some(a) if data >= quando(a) as f64 => {}
                Some(a) => {
                    *a = item(nome, data as i64, origem(a).or(origem(nova)));
                    mudou = true;
                }
                None => {
                    atuais.push(item(nome, data as i64, origem(nova)));
                    mudou = true;
                }
            }
        }
        if mudou {
            if !r.is_object() {
                *r = base.cloned().unwrap_or_else(|| json!({ "achievements": [] }));
            }
            r["unlockedAchievements"] = json!(atuais);
        }
        (mudou, mudou)
    })
}

/// O andamento das conquistas de contagem. Só mostra: completo não desbloqueia nada.
pub fn anotar_progresso(chave: &str, lista: Vec<Lida>) {
    if !lista.iter().any(|l| l.progresso.is_some()) {
        return;
    }
    let esquema = esquema::pegar(chave, false);
    let nomes: HashMap<String, &str> = esquema.iter().map(|i| (unico(i), t(i, "name"))).collect();
    let lista = formatos::com_nomes(lista, esquema.iter().map(|i| t(i, "name")));
    let numero = |n: f64| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) };
    let mudou = com_o_registro(chave, |r| {
        let mut mudou = false;
        if r.is_object() {
            for l in &lista {
                let (Some(nome), Some((feito, total))) = (nomes.get(&progresso::nome_unico(&l.nome)), l.progresso) else { continue };
                let novo = json!({ "value": numero(feito), "max": numero(total) });
                if r["progress"][*nome] != novo {
                    r["progress"][*nome] = novo;
                    mudou = true;
                }
            }
        }
        (mudou, mudou)
    });
    if mudou == Ok(true) {
        mudou_na_tela(chave);
    }
}

pub fn mudou_na_tela(chave: &str) {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-update-achievements".into(), args: json!([chave]) });
}

/// O XP faz parte do perfil: com o Google Drive ligado, ele é enviado quando não houver jogo aberto.
fn perfil_mudou() {
    let mut extra = banco::pegar("", "libre.profile");
    if !extra.is_object() {
        extra = json!({ "featured": [] });
    }
    extra["updatedAt"] = json!(util::agora_ms());
    let _ = banco::por("", "libre.profile", &extra);
    if leituras::ajustes_da_medusa()["drive"] == true {
        super::vigia::enviar_perfil();
    }
}

// ---- avisos ----

/// Menos jogadores que isto (em %): o aviso fica dourado.
const RARA: f64 = 10.0;

fn por_cento(p: f64) -> String {
    let casas = if p < 10.0 { 1 } else { 0 };
    crate::ingles::numero(if p < 0.1 { "<0,1".into() } else { format!("{p:.casas$}").trim_end_matches(".0").replace('.', ",") })
}

/// O ícone guardado neste PC, se houver.
fn no_pc(icone: &str) -> Option<std::path::PathBuf> {
    let copia = if icone.starts_with("https://") { capas::copia(icone) } else { None };
    let caminho = copia.as_deref().unwrap_or(icone).strip_prefix("local:")?;
    Some(percent_encoding::percent_decode_str(caminho).decode_utf8_lossy().into_owned().into())
}

fn mostrar_avisos(jogo: &Value, nomes: &[String], esquema: &[Value], xp: &progresso::Ganhos, nivel: Option<i64>) {
    if leituras::preferencias()["achievementNotificationsEnabled"] == false {
        return;
    }
    let definicoes: HashMap<String, &Value> = esquema.iter().map(|i| (unico(i), i)).collect();
    let premios: HashMap<String, &Value> = xp.conquistas.iter().map(|p| (unico(p), p)).collect();
    let do_jogo = no_pc(t(jogo, "iconUrl"));
    let mut cartoes = Vec::new();
    // Muitas de uma vez viram um aviso só, com o que falta.
    let mostradas = if nomes.len() > 4 { 3 } else { nomes.len() };
    for nome in nomes.iter().take(mostradas) {
        let chave = progresso::nome_unico(nome);
        let d = definicoes.get(&chave).copied().unwrap_or(&Value::Null);
        let mut c = Cartao::novo(Tipo::Conquista, d["displayName"].as_str().map_or_else(|| nome_bonito(nome), String::from), t(d, "description"));
        if let Some(p) = premios.get(&chave) {
            let quantos = p["percent"].as_f64().map_or(String::new(), |x| format!(" · {}% dos jogadores", por_cento(x)));
            c.raridade = Some((t(&p["tier"], "id").into(), format!("{}{quantos}", t(&p["tier"], "label"))));
            c.xp = p["xp"].as_i64();
        }
        c.rara = d["percent"].as_f64().is_some_and(|p| p < RARA);
        c.oculta = d["hidden"] == true;
        c.icone = no_pc(t(d, "icon")).or(do_jogo.clone());
        cartoes.push(c);
    }
    if nomes.len() > mostradas {
        let mut c = Cartao::novo(Tipo::Conquista, format!("Mais {} conquistas", nomes.len() - mostradas), t(jogo, "title"));
        c.icone = do_jogo.clone();
        cartoes.push(c);
    }
    if let Some((bonus, quantas)) = xp.platina {
        let mut c = Cartao::novo(Tipo::Platina, format!("{} platinado", t(jogo, "title")), format!("Todas as {quantas} conquistas"));
        (c.icone, c.xp) = (do_jogo, Some(bonus as i64));
        cartoes.push(c);
    }
    if let Some(nivel) = nivel {
        cartoes.push(Cartao::novo(Tipo::Nivel, format!("Nível {nivel}"), "Você subiu de nível na Medusa"));
    }
    avisos::mostrar(cartoes);
}

/// O jogo aberto só passa a registrar conquistas depois de reaberto.
pub fn pedir_para_reiniciar(icone: &str) {
    let mut c = Cartao::novo(Tipo::Reiniciar, "Para ativar as conquistas", "Feche e abra de novo pela Medusa");
    c.icone = no_pc(icone);
    avisos::mostrar(vec![c]);
}

// ---- para as telas ----

/// Todas as conquistas do jogo, com o que já foi ganho. Sem a lista da Steam, as ganhas aparecem com um nome legível.
pub fn do_jogo(chave: &str) -> Value {
    let mostrar_ocultas = leituras::preferencias()["showHiddenAchievementsDescription"] == true;
    let esquema = esquema::pegar(chave, false);
    let guardado = banco::pegar(CONQUISTAS, chave);
    let feitas = guardado["unlockedAchievements"].as_array().cloned().unwrap_or_default();
    let mut ganhas: HashMap<String, (f64, Option<&str>)> = HashMap::new();
    for f in feitas.iter().filter(|f| !t(f, "name").trim().is_empty()) {
        let data = f["unlockTime"].as_f64().unwrap_or(0.0);
        let g = ganhas.entry(unico(f)).or_insert((data, None));
        g.0 = g.0.min(data);
        g.1 = f["origin"].as_str().or(g.1);
    }
    let data = |d: f64| if d.fract() == 0.0 { json!(d as i64) } else { json!(d) };
    let mut vistas = HashSet::new();
    let mut lista: Vec<Value> = Vec::new();
    for d in &esquema {
        let chave = unico(d);
        vistas.insert(chave.clone());
        let mut i = d.clone();
        if t(d, "displayName").is_empty() || d["displayName"] == d["name"] {
            i["displayName"] = json!(nome_bonito(t(d, "name")));
        }
        if t(d, "icongray").is_empty() || t(d, "icongray").ends_with('/') {
            i["icongray"] = d["icon"].clone();
        }
        i["unlocked"] = json!(ganhas.contains_key(&chave));
        if let Some((quando, origem)) = ganhas.get(&chave) {
            i["unlockTime"] = data(*quando);
            i["origin"] = json!(origem);
        } else {
            i["unlockTime"] = Value::Null;
            i["progress"] = guardado["progress"][t(d, "name")].clone();
            if d["hidden"] == true && !mostrar_ocultas {
                i["description"] = Value::Null;
            }
        }
        lista.push(i);
    }
    for f in &feitas {
        let chave = unico(f);
        if chave.is_empty() || !vistas.insert(chave.clone()) {
            continue;
        }
        let (quando, origem) = ganhas[&chave];
        lista.push(json!({ "name": f["name"], "displayName": nome_bonito(t(f, "name")), "icon": "", "icongray": "", "hidden": false, "unlocked": true, "unlockTime": data(quando), "origin": origem }));
    }
    let n = |v: &Value, c: &str, falta: f64| v[c].as_f64().unwrap_or(falta);
    // Ganhas da mais nova à mais antiga; depois as outras, das mais comuns às mais raras, com as ocultas no fim.
    lista.sort_by(|a, b| {
        let (ga, gb) = (a["unlocked"] == true, b["unlocked"] == true);
        gb.cmp(&ga).then_with(|| match ga {
            true => n(b, "unlockTime", 0.0).total_cmp(&n(a, "unlockTime", 0.0)),
            false => (a["hidden"] == true).cmp(&(b["hidden"] == true)).then_with(|| n(b, "percent", -1.0).total_cmp(&n(a, "percent", -1.0))),
        })
    });
    Value::Array(lista)
}

/// A página de Conquistas: todos os jogos, com raridade e XP.
pub fn de_tudo() -> Value {
    let livro = progresso::ler();
    let consulta = progresso::Consulta::nova(&livro);
    let com_steam = leituras::preferencias()["enableSteamAchievements"] == true;
    let vazio = Vec::new();
    let mut jogos = Vec::new();
    for (chave, dele) in banco::todos(CONQUISTAS) {
        let esquema = dele["achievements"].as_array().unwrap_or(&vazio);
        let feitas = dele["unlockedAchievements"].as_array().unwrap_or(&vazio);
        if esquema.is_empty() && feitas.is_empty() {
            continue;
        }
        let jogo = banco::pegar(banco::JOGOS, &chave);
        if !jogo.is_object() || jogo["isDeleted"] == true {
            continue;
        }
        let ganhas: HashMap<String, f64> = feitas.iter().map(|f| (t(f, "name").to_uppercase(), f["unlockTime"].as_f64().unwrap_or(0.0))).collect();
        let previsao = progresso::Previsao::nova(esquema);
        let inteiro = |n: f64| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) };
        let (mut total_xp, mut quantas) = (livro.0["plat"][&chave]["x"].as_f64().unwrap_or(0.0), 0);
        let mut lista = Vec::with_capacity(esquema.len());
        for d in esquema {
            let nome = t(d, "name");
            let porcento = d["percent"].as_f64();
            let quando = ganhas.get(&nome.to_uppercase()).copied().filter(|q| *q != 0.0);
            let dado = quando.and_then(|_| consulta.dado(&chave, nome));
            let (previsto, estimado) = previsao.xp(nome);
            quantas += quando.is_some() as usize;
            total_xp += dado.unwrap_or(0.0);
            let cinza = if t(d, "icongray").is_empty() { t(d, "icon") } else { t(d, "icongray") };
            lista.push(json!({
                "name": nome,
                "displayName": d["displayName"].as_str().unwrap_or(nome),
                "description": t(d, "description"),
                "icon": if quando.is_some() { t(d, "icon") } else { cinza },
                "hidden": d["hidden"] == true,
                "percent": porcento,
                "tier": progresso::faixa(porcento).0,
                "xp": inteiro(dado.unwrap_or(previsto)),
                "xpSource": if dado.is_some() { "concedido" } else if estimado { "estimado" } else { "raridade" },
                "unlockTime": quando.map(|q| inteiro(if q > 1e12 { q } else { q * 1000.0 })),
            }));
        }
        let origem = super::origem(&chave, &jogo, com_steam);
        let mut provadas: Vec<&str> = Vec::new();
        for o in feitas.iter().filter_map(|f| f["origin"].as_str()) {
            if !provadas.contains(&o) {
                provadas.push(o);
            }
        }
        let origens = if provadas.is_empty() { origem.into_iter().collect() } else { provadas };
        let icone = [&jogo["customIconUrl"], &jogo["iconUrl"]].into_iter().find(|i| i.as_str().is_some_and(|i| !i.is_empty()));
        jogos.push(json!({
            "key": chave, "shop": jogo["shop"], "objectId": jogo["objectId"], "title": jogo["title"], "iconUrl": icone,
            "total": lista.len(), "unlocked": quantas, "xp": inteiro(total_xp), "origin": origem, "origins": origens, "achievements": lista,
        }));
    }
    jogos.sort_by(|a, b| b["unlocked"].as_u64().cmp(&a["unlocked"].as_u64()).then_with(|| medusa_motor::catalogo::colador().compare(t(a, "title"), t(b, "title"))));
    Value::Array(jogos)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_sem_repetir() {
        let agora = 1_800_000_000_000;
        let esquema = [json!({ "name": "Ach_Um" })];
        let l = normalizar(&[json!({ "name": " ach_um ", "unlockTime": 1_700_000_000 }), json!({ "name": "ACH_UM", "unlockTime": 0, "origin": "goldberg" }), json!({ "name": "" })], &esquema, agora);
        assert_eq!(l, [json!({ "name": "Ach_Um", "unlockTime": 1_700_000_000_000i64, "origin": "goldberg" })]);
        let mut atuais = l.clone();
        assert_eq!(unir(&mut atuais, l), (vec![], false));
        assert_eq!(unir(&mut atuais, vec![json!({ "name": "B", "unlockTime": 5 })]), (vec!["B".to_string()], true));
        assert_eq!(unir(&mut atuais, vec![json!({ "name": "B", "unlockTime": 9, "origin": "emulador" })]), (vec![], true));
        assert_eq!(atuais[1], json!({ "name": "B", "unlockTime": 5, "origin": "emulador" }));
        assert_eq!(data_certa(1_700_000_000.0, agora), 1_700_000_000_000);
        assert_eq!(data_certa(9e15, agora), agora);
    }

    #[test]
    fn porcentagens() {
        assert_eq!([0.05, 7.0, 7.25, 42.4].map(por_cento), ["<0,1", "7", "7,2", "42"]);
    }
}
