//! Jogos adicionados pelo programa: descobre qual é o jogo na Steam e completa capa, fundo, logo e conquistas. Sem achar,
//! guarda o motivo para a página do jogo.
//!
//! 1. Número gravado na pasta (steam_appid.txt, steam_settings, .ini de emulador) → certeza.
//! 2. Nomes candidatos (pistas.rs), na ordem de confiança, procurados na loja.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::{banco, capas, conquistas, pistas, rede, util, vitrine};
use crate::motor::{motor, registrar, Aviso};
use pistas::Pista;

const FICHAS: &str = "gameShopAssets";
const DIA: i64 = 24 * 3_600_000;
const DOIS_ANOS: i64 = 2 * 365 * DIA;

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

/// Nome + programa quando procurou: se mudarem, procura de novo.
fn assinatura(jogo: &Value) -> String {
    format!("{}|{}", t(jogo, "title").trim().to_lowercase(), t(jogo, "executablePath").trim().to_lowercase())
}

fn precisa(jogo: &Value, agora: i64) -> bool {
    let sabido = &jogo["libreIdentify"];
    let mudou = t(sabido, "sig") != assinatura(jogo);
    if !t(jogo, "libreSteamAppId").is_empty() {
        let de = t(sabido, "source").to_lowercase();
        return sabido.is_object() && mudou && sabido["status"] == "ok" && !["arquivo", "steam_", ".ini"].iter().any(|p| de.contains(p));
    }
    !sabido.is_object() || mudou || sabido["status"] == "offline" || agora - sabido["at"].as_i64().unwrap_or(0) > DIA
}

#[derive(Debug, PartialEq, Default)]
struct Achado {
    situacao: &'static str,
    appid: Option<String>,
    de: Option<String>,
    termo: Option<String>,
    porque: String,
    tentados: Vec<(String, String)>,
}

fn porque_nao(tentados: &[&(String, String)]) -> String {
    let nomes: Vec<String> = tentados.iter().take(5).map(|(termo, de)| format!("“{termo}” ({de})")).collect();
    let nomes = if nomes.is_empty() { "nenhum nome legível".to_string() } else { nomes.join(", ") };
    format!("A Medusa não achou este jogo na Steam. Procurou por {nomes}. Ele pode não estar à venda na Steam ou ter outro nome lá. Se você renomear o jogo com o nome da loja, a Medusa procura de novo sozinha.")
}

fn ano(ms: i64) -> String {
    util::iso(ms).chars().take(4).collect()
}

/// `procurar(termo, exato)`: os jogos da loja com esse nome; vazio = respondeu e não achou; nada = sem resposta.
fn procurar(lista: Vec<Pista>, exe: Option<i64>, procurar: &dyn Fn(&str, bool) -> Option<Vec<String>>, lancado: &dyn Fn(&str) -> Option<i64>) -> Achado {
    let (mut tentados, mut fora, mut sem_resposta) = (Vec::new(), Vec::new(), false);
    for p in lista {
        // Nome cortado só vale quando a data do .exe pode conferir o jogo achado.
        if p.precisa_da_data && exe.is_none() {
            continue;
        }
        let Some(ids) = procurar(&p.termo, p.exata) else {
            sem_resposta = true;
            continue;
        };
        tentados.push((p.termo.clone(), p.de.clone()));
        for id in ids {
            if let (true, Some(exe)) = (p.fraca, exe) {
                // Um .exe feito mais de 2 anos antes do lançamento não é daquele jogo (um clássico não é o remake).
                if let Some(quando) = lancado(&id).filter(|q| exe < q - DOIS_ANOS) {
                    fora.push(format!("{id} (lançado em {}, o .exe é de {})", ano(quando), ano(exe)));
                    continue;
                }
            }
            return Achado { situacao: "ok", appid: Some(id), de: Some(p.de), termo: Some(p.termo), tentados, ..Default::default() };
        }
    }
    if sem_resposta {
        let porque = "A Medusa não conseguiu consultar a loja da Steam agora (sem internet ou loja fora do ar). Ela tenta de novo sozinha.".into();
        return Achado { situacao: "offline", porque, tentados, ..Default::default() };
    }
    let mostrar: Vec<&(String, String)> = tentados.iter().filter(|(_, de)| !de.contains("sem a edição") && !de.contains("início")).collect();
    let mut porque = porque_nao(&mostrar);
    if !fora.is_empty() {
        porque += &format!(" Jogos de mesmo nome na Steam foram descartados por serem bem mais novos que o executável: {}.", fora[..fora.len().min(3)].join(", "));
    }
    Achado { situacao: "none", porque, tentados, ..Default::default() }
}

/// Quando o jogo foi lançado na Steam, em milésimos.
fn lancamento(appid: &str) -> Option<i64> {
    static SABIDOS: LazyLock<Mutex<HashMap<String, Option<i64>>>> = LazyLock::new(Default::default);
    if let Some(q) = SABIDOS.lock().unwrap().get(appid) {
        return *q;
    }
    let r = rede::json(&format!("https://store.steampowered.com/api/appdetails?appids={appid}&filters=release_date&cc=us&l=english"), 15).ok()?;
    let data = &r[appid]["data"]["release_date"];
    let quando = if data["coming_soon"] == true { None } else { vitrine::catalogo::data_solta(t(data, "date")) };
    SABIDOS.lock().unwrap().insert(appid.into(), quando);
    quando
}

fn qual_e(jogo: &Value) -> Achado {
    // Sem o número que já se tinha: ele veio do nome, e é o nome que está sendo conferido.
    let mut limpo = jogo.clone();
    limpo["libreSteamAppId"] = Value::Null;
    if let Some((id, de)) = conquistas::instalacao::ver(&limpo).appids.first() {
        return Achado { situacao: "ok", appid: Some(id.clone()), de: Some(de.clone()), ..Default::default() };
    }
    let programa = t(jogo, "executablePath");
    procurar(pistas::nomes(t(jogo, "title"), programa), pistas::data_do_exe(programa), &vitrine::fichas::pelo_nome, &lancamento)
}

// ---- capas ----

fn cheio(v: &Value) -> Option<&str> {
    v.as_str().filter(|t| !t.is_empty())
}

/// A capa em pé da Steam. Nada quando o jogo só tem a imagem deitada.
fn em_pe(arte: &Value) -> Option<String> {
    cheio(&arte["library"]).filter(|l| arte["cover"].as_str() != Some(l)).map(String::from)
}

/// Quando a loja não informa a capa em pé: o endereço antigo da Steam e, por fim, a página do jogo na Wikipédia.
fn procurar_em_pe(appid: &str, titulo: &str) -> Option<String> {
    static FALTAM: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(Default::default);
    let agora = util::agora_ms();
    if !appid.is_empty() && FALTAM.lock().unwrap().get(appid).is_none_or(|q| agora - q > DIA) {
        let mut respondeu = true;
        for nome in ["library_600x900_2x.jpg", "library_600x900.jpg"] {
            let url = format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/{nome}");
            match ureq::head(&*rede::endereco(&url)).config().timeout_global(Some(Duration::from_secs(10))).http_status_as_error(false).build().call() {
                Ok(r) if r.status().is_success() && r.headers().get("content-type").is_some_and(|c| c.as_bytes().starts_with(b"image/")) => return Some(url),
                Ok(_) => {}
                Err(_) => respondeu = false,
            }
        }
        if respondeu {
            FALTAM.lock().unwrap().insert(appid.into(), agora);
        }
    }
    // Sem número e com nome de uma palavra só: o nome não basta para afirmar que é o mesmo jogo.
    if titulo.is_empty() || appid.is_empty() && titulo.split_whitespace().count() < 2 {
        return None;
    }
    let achada = vitrine::fora::achar("", titulo)?;
    (achada["art"]["poster"] == true).then(|| cheio(&achada["art"]["library"]).map(String::from)).flatten()
}

/// As imagens da loja completam as que faltam; `trocar`: o jogo é outro, e as da loja ganham.
fn juntar(ficha: &mut Map<String, Value>, arte: &Value, pe: Option<&str>, trocar: bool) {
    let meu = |ficha: &Map<String, Value>, c: &str| ficha.get(c).and_then(cheio).map(String::from);
    let escolher = |meu: Option<String>, da_loja: Option<&str>| if trocar { da_loja.map(String::from).or(meu) } else { meu.or(da_loja.map(String::from)) };
    // Um jogo novo sem capa em pé não herda a do jogo anterior.
    let capa = if trocar { pe.map(String::from) } else { escolher(meu(ficha, "coverImageUrl"), pe) };
    ficha.insert("coverImageUrl".into(), json!(capa));
    for (campo, da_loja) in [("libraryImageUrl", "cover"), ("libraryHeroImageUrl", "hero"), ("logoImageUrl", "logo")] {
        let v = escolher(meu(ficha, campo), cheio(&arte[da_loja])).unwrap_or_default();
        ficha.insert(campo.into(), json!(v));
    }
    let icone = meu(ficha, "iconUrl").or_else(|| cheio(&arte["icon"]).map(String::from));
    ficha.insert("iconUrl".into(), json!(icone));
}

const CAMPOS: [&str; 5] = ["coverImageUrl", "libraryImageUrl", "libraryHeroImageUrl", "logoImageUrl", "iconUrl"];

/// Um jogo. Devolve (mudou alguma coisa, descobriu qual é).
fn um(chave: &str, jogo: Value) -> (bool, bool) {
    let (mut jogo, mut mudou, mut novo) = (jogo, false, false);
    if precisa(&jogo, util::agora_ms()) {
        let achado = qual_e(&jogo);
        let agora = banco::pegar(banco::JOGOS, chave);
        if !agora.is_object() || agora["isDeleted"] == true {
            return (false, false);
        }
        novo = achado.appid.is_some() && achado.appid.as_deref() != agora["libreSteamAppId"].as_str();
        super::partidas::mudar_jogo(chave, |j| {
            j["libreIdentify"] = json!({ "status": achado.situacao, "source": achado.de, "term": achado.termo, "reason": achado.porque, "at": util::agora_ms(), "sig": assinatura(j) });
            // Sem resposta da loja não apaga um número que já existia.
            if novo {
                j["libreSteamAppId"] = json!(achado.appid);
            }
        });
        jogo = banco::pegar(banco::JOGOS, chave);
        mudou = true;
        match achado.situacao {
            "ok" if novo => registrar(&format!("identificação: {} é {} na Steam ({})", t(&jogo, "title"), achado.appid.unwrap_or_default(), achado.de.unwrap_or_default())),
            "none" => registrar(&format!("identificação: {} não achado: {:?}", t(&jogo, "title"), achado.tentados)),
            _ => {}
        }
    }
    let appid = t(&jogo, "libreSteamAppId").to_string();
    let guardada = banco::pegar(FICHAS, chave);
    let mut minha = guardada.as_object().cloned();
    if let Some(f) = minha.as_mut() {
        capas::sem_icone_na_capa(f, &jogo["iconUrl"]);
    }
    let limpou = minha.as_ref() != guardada.as_object();
    let tem = |c: &str| minha.as_ref().and_then(|f| f.get(c)).and_then(cheio).is_some();
    if !novo && !limpou && tem("coverImageUrl") && tem("libraryHeroImageUrl") && tem("logoImageUrl") {
        return (mudou, novo);
    }
    let arte = if appid.is_empty() { Value::Null } else { vitrine::fichas::abrir().resolver(std::slice::from_ref(&appid), true).remove(&appid).unwrap_or_default() };
    let atual = minha.as_ref().and_then(|f| f.get("coverImageUrl")).and_then(cheio).filter(|_| !novo).map(String::from);
    let pe = em_pe(&arte).or(atual).or_else(|| procurar_em_pe(&appid, cheio(&arte["meta"]["name"]).unwrap_or(t(&jogo, "title"))));
    if arte.is_null() && pe.is_none() && !limpou {
        return (mudou, novo);
    }
    let mut ficha = minha.unwrap_or_default();
    for (c, v) in [("objectId", jogo["objectId"].clone()), ("shop", jogo["shop"].clone()), ("title", jogo["title"].clone()), ("logoPosition", Value::Null), ("downloadSources", json!([]))] {
        ficha.entry(c).or_insert(v);
    }
    juntar(&mut ficha, &arte, pe.as_deref(), novo);
    let igual = guardada.is_object() && CAMPOS.iter().all(|c| cheio(&guardada[*c]) == ficha.get(*c).and_then(cheio));
    if igual && !novo {
        return (mudou, novo);
    }
    ficha.insert("updatedAt".into(), json!(util::agora_ms()));
    let _ = banco::por(FICHAS, chave, &Value::Object(ficha));
    // Fundo da página: o do jogo, a menos que a pessoa tenha escolhido um.
    let dela = cheio(&jogo["libraryHeroImageUrl"]).is_some_and(|h| !h.starts_with("data:")) && jogo["libreArtChecked"] != true;
    if let Some(fundo) = cheio(&arte["hero"]).filter(|f| !dela && jogo["libraryHeroImageUrl"].as_str() != Some(f)) {
        super::partidas::mudar_jogo(chave, |j| {
            j["libraryHeroImageUrl"] = json!(fundo);
            if cheio(&j["iconUrl"]).is_none() {
                j["iconUrl"] = arte["icon"].clone();
            }
            j["libreArtChecked"] = json!(true);
        });
    }
    (true, novo)
}

/// Busca as capas que faltam, confere todos os jogos adicionados pelo programa, e espera terminar.
pub fn todos() {
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let _tarefa = vitrine::Tarefa::nova();
    let mut mudou = false;
    if vitrine::jogo::capas_que_faltam() {
        motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
    }
    for (chave, jogo) in banco::todos(banco::JOGOS) {
        if jogo["shop"] != "custom" || jogo["isDeleted"] == true || motor().saindo.load(Ordering::SeqCst) {
            continue;
        }
        let (m, novo) = um(&chave, jogo);
        mudou |= m;
        if m {
            motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
        }
        if novo {
            // As conquistas do jogo recém-identificado.
            conquistas::esquema::pegar(&chave, true);
            conquistas::vigia::ler_de_novo(&chave);
            conquistas::local::ativar(&chave, false);
        }
    }
    if mudou {
        vitrine::mudou();
    }
}

static PEDIDO: AtomicBool = AtomicBool::new(false);

/// O mesmo, sem esperar. Vários pedidos seguidos valem por um.
pub fn depois() {
    if !PEDIDO.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            PEDIDO.store(false, Ordering::SeqCst);
            todos();
        });
    }
}

/// Algum jogo ficou sem resposta da loja: vale tentar quando a internet voltar.
pub fn falta_algum() -> bool {
    let agora = util::agora_ms();
    banco::todos(banco::JOGOS).iter().any(|(_, j)| j["shop"] == "custom" && j["isDeleted"] != true && precisa(j, agora)) || !vitrine::jogo::sem_capas().is_empty()
}

/// Este jogo, agora: a página dele foi aberta e ainda não se sabe qual é.
pub fn deste(chave: &str) -> Option<String> {
    /// Uma vez por jogo a cada abertura da Medusa.
    static TENTADOS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    let ler = || cheio(&banco::pegar(banco::JOGOS, chave)["libreSteamAppId"]).map(String::from);
    if ler().is_none() && (TENTADOS.lock().unwrap().insert(chave.into()) || precisa(&banco::pegar(banco::JOGOS, chave), util::agora_ms())) {
        todos();
    }
    ler()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pista(termo: &str, de: &str, fraca: bool, precisa_da_data: bool) -> Pista {
        Pista { termo: termo.into(), de: de.into(), exata: fraca, fraca, precisa_da_data }
    }

    #[test]
    fn remake_nao_e_o_classico() {
        let loja = |termo: &str, _: bool| Some(if termo == "Resident Evil 2" { vec!["883710".to_string()] } else { vec![] });
        let lancado = |_: &str| Some(1_548_374_400_000);
        let lista = || vec![pista("Resident Evil 2", "pasta do jogo", true, false)];
        // 1999: o de agora foi lançado em 2019.
        let a = procurar(lista(), Some(915_148_800_000), &loja, &lancado);
        assert_eq!((a.situacao, a.appid.is_none()), ("none", true));
        assert!(a.porque.contains("883710 (lançado em 2019, o .exe é de 1999)"), "{}", a.porque);
        let a = procurar(lista(), Some(1_546_300_800_000), &loja, &lancado);
        assert_eq!((a.situacao, a.appid.as_deref()), ("ok", Some("883710")));
        assert_eq!(procurar(lista(), None, &|_, _| None, &lancado).situacao, "offline");
        // Nome cortado, sem a data do .exe para conferir: nem procura.
        assert!(procurar(vec![pista("Resident Evil 2", "x (início)", true, true)], None, &loja, &lancado).tentados.is_empty());
    }

    #[test]
    fn quando_procurar() {
        let jogo = json!({ "title": "A", "executablePath": "/a.exe" });
        assert!(precisa(&jogo, 0));
        let com = |s: &str, em: i64| { let mut j = jogo.clone(); j["libreIdentify"] = json!({ "status": s, "at": em, "sig": assinatura(&jogo), "source": "pasta do jogo" }); j };
        assert!(!precisa(&com("none", 0), DIA));
        assert!(precisa(&com("none", 0), DIA + 1));
        assert!(precisa(&com("offline", 0), 1));
        let mut achado = com("ok", 0);
        achado["libreSteamAppId"] = json!("620");
        assert!(!precisa(&achado, DIA * 9));
        achado["title"] = json!("B");
        assert!(precisa(&achado, 0));
    }

    #[test]
    fn capas_completam_sem_trocar_as_da_pessoa() {
        let arte = json!({ "library": "pe", "cover": "deitada", "hero": "fundo", "logo": "logo", "icon": "icone" });
        let mut f = json!({ "coverImageUrl": "minha", "libraryImageUrl": "", "logoImageUrl": null }).as_object().unwrap().clone();
        juntar(&mut f, &arte, Some("pe"), false);
        assert_eq!(Value::Object(f.clone()), json!({ "coverImageUrl": "minha", "libraryImageUrl": "deitada", "logoImageUrl": "logo", "libraryHeroImageUrl": "fundo", "iconUrl": "icone" }));
        juntar(&mut f, &json!({ "cover": "outra" }), None, true);
        assert_eq!((&f["coverImageUrl"], &f["libraryImageUrl"], &f["logoImageUrl"]), (&Value::Null, &json!("outra"), &json!("logo")));
    }
}
