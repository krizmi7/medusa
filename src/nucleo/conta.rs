//! A cópia da biblioteca no Google Drive (além do perfil e dos saves):
//!  - BIBLIOTECA.json: os jogos, o tempo, os favoritos, as coleções e as conquistas de cada um;
//!  - FONTES.json.gz: as fontes de download, com o conteúdo, para voltarem mesmo num PC sem o arquivo original.
//! O que está lá é juntado ao que está aqui (nada local é apagado) e, se o resultado mudou, ele é enviado de volta.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use md5::{Digest, Md5};
use serde_json::{json, Map, Value};

use super::saves::drive::{self, RAIZ};
use super::tempo::{self, este_pc, Conta};
use super::vitrine::fontes;
use super::{banco, conquistas, identificar, iguais, leituras, partidas, perfil, rede, saves, util, vitrine};
use crate::motor::{motor, registrar, Aviso};
use crate::sistema;

const BIBLIOTECA: &str = "BIBLIOTECA.json";
const FONTES: &str = "FONTES.json.gz";
const ESTADO: &str = "libre.account";

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

fn resumo_de(b: &[u8]) -> String {
    saves::arquivos::hex(&Md5::digest(b))
}

fn anotar(mudar: Value) {
    let mut e = banco::pegar("", ESTADO);
    if !e.is_object() {
        e = json!({});
    }
    mudar.as_object().into_iter().flatten().for_each(|(c, v)| e[c] = v.clone());
    let _ = banco::por("", ESTADO, &e);
}

// ---- o que vai ----

/// Só o que faz sentido em outro PC.
fn biblioteca() -> Value {
    let portatil = |v: &Value| v.as_str().filter(|u| u.starts_with("http://") || u.starts_with("https://")).map_or(Value::Null, |u| json!(u));
    let data = |v: &Value| Some(util::instante_de(v)).filter(|i| *i > 0).map_or(Value::Null, |i| json!(util::iso(i)));
    let mut jogos = Vec::new();
    for (chave, j) in banco::todos(banco::JOGOS) {
        if j["isDeleted"] == true {
            continue;
        }
        let mut e = json!({
            "shop": j["shop"], "objectId": j["objectId"], "title": j["title"], "playTimeInMilliseconds": j["playTimeInMilliseconds"].as_f64().unwrap_or(0.0).round() as i64,
            "lastTimePlayed": data(&j["lastTimePlayed"]), "addedToLibraryAt": data(&j["addedToLibraryAt"]),
        });
        if j["favorite"] == true {
            e["favorite"] = json!(true);
        }
        if let Some(ids) = j["collectionIds"].as_array().filter(|l| !l.is_empty()) {
            let mut ids = ids.clone();
            ids.sort_by_key(|i| i.as_str().unwrap_or("").to_string());
            e["collectionIds"] = json!(ids);
        }
        (e["executablePath"], e["launchOptions"]) = (j["executablePath"].clone(), j["launchOptions"].clone());
        for c in ["iconUrl", "libraryHeroImageUrl", "logoImageUrl"] {
            e[c] = portatil(&j[c]);
        }
        for (de, para) in [("libreSteamAppId", "libreSteamAppId"), ("libreTempo", "tempo")] {
            if !j[de].is_null() {
                e[para] = j[de].clone();
            }
        }
        let mut feitas: Vec<Value> = banco::pegar(leituras::CONQUISTAS, &chave)["unlockedAchievements"].as_array().into_iter().flatten().map(|u| {
            let mut f = json!({ "name": u["name"], "unlockTime": u["unlockTime"] });
            if u["origin"].is_string() {
                f["origin"] = u["origin"].clone();
            }
            f
        }).collect();
        feitas.sort_by_key(|f| t(f, "name").to_string());
        e["conquistas"] = json!(feitas);
        jogos.push(e);
    }
    jogos.sort_by_key(iguais::chave_de);
    let mut colecoes: Vec<Value> = banco::pegar("", "collections").as_array().into_iter().flatten().map(|c| json!({ "id": c["id"], "name": c["name"], "createdAt": c["createdAt"] })).collect();
    colecoes.sort_by_key(|c| t(c, "id").to_string());
    json!({ "formato": "medusa-biblioteca", "versao": 1, "jogos": jogos, "colecoes": colecoes })
}

/// Muda quando uma fonte é regravada, incluída, removida ou reordenada, sem ler o conteúdo delas.
fn marca_das_fontes() -> String {
    let mut linhas: Vec<String> = banco::todos(fontes::FONTES)
        .into_iter()
        .map(|(id, f)| {
            let m = std::fs::metadata(vitrine::catalogo::arquivo_da_fonte(&id)).ok();
            let arquivo = m.map(|m| (m.len(), m.modified().ok().and_then(|q| q.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis())));
            format!("{id} {} {} {} {} {} {arquivo:?}", f["url"], f["name"], f["order"], f["pinned"], f["createdAt"])
        })
        .collect();
    linhas.sort();
    resumo_de(linhas.join("\n").as_bytes())
}

/// Escreve as fontes no arquivo, uma por vez para não ocupar a memória. Devolve quantas são e o resumo do conteúdo (sem a data).
fn escrever_fontes(arquivo: &std::path::Path) -> Result<(usize, String), String> {
    struct Dois<W: Write>(W, Md5);
    impl<W: Write> Write for Dois<W> {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write_all(b)?;
            self.1.update(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }
    let erro = |e: std::io::Error| e.to_string();
    let saida = flate2::write::GzEncoder::new(std::io::BufWriter::new(std::fs::File::create(arquivo).map_err(erro)?), flate2::Compression::default());
    let mut saida = std::io::BufWriter::with_capacity(1 << 16, Dois(saida, Md5::new()));
    let mut lista = banco::todos(fontes::FONTES);
    lista.sort_by(|(_, a), (_, b)| a["order"].as_f64().unwrap_or(0.0).total_cmp(&b["order"].as_f64().unwrap_or(0.0)).then_with(|| t(a, "url").cmp(t(b, "url"))));
    saida.write_all(b"{\"formato\":\"medusa-fontes\",\"versao\":1,\"fontes\":[").map_err(erro)?;
    let mut quantas = 0;
    for (id, f) in lista {
        let Some(conteudo) = fontes::original(&id) else { continue };
        let mut cabeca = json!({ "url": f["url"], "name": f["name"] });
        for c in ["order", "pinned", "createdAt"] {
            if !f[c].is_null() {
                cabeca[c] = f[c].clone();
            }
        }
        let cabeca = cabeca.to_string();
        write!(saida, "{}{},\"conteudo\":", if quantas > 0 { "," } else { "" }, &cabeca[..cabeca.len() - 1]).map_err(erro)?;
        serde_json::to_writer(&mut saida, &conteudo).map_err(|e| e.to_string())?;
        saida.write_all(b"}").map_err(erro)?;
        quantas += 1;
    }
    saida.write_all(b"]").map_err(erro)?;
    let Dois(mut gz, resumo) = saida.into_inner().map_err(|e| e.to_string())?;
    // A data vem depois do que foi resumido: sozinha, ela não é uma mudança.
    write!(gz, ",\"atualizado_em\":{}}}", json!(util::agora_iso())).map_err(erro)?;
    gz.finish().and_then(|mut f| f.flush()).map_err(erro)?;
    Ok((quantas, saves::arquivos::hex(&resumo.finalize())))
}

// ---- o que vem ----

#[derive(Default, Debug)]
struct Resultado {
    entraram: usize,
    atualizados: usize,
    conquistas: usize,
    fontes: usize,
    enviados: Vec<&'static str>,
}

fn juntar_biblioteca(de_la: &Value, r: &mut Resultado) {
    // Coleções: união pelo número.
    let mut colecoes = banco::pegar("", "collections").as_array().cloned().unwrap_or_default();
    let tinha = colecoes.len();
    for c in de_la["colecoes"].as_array().into_iter().flatten().filter(|c| !t(c, "id").is_empty()) {
        if !colecoes.iter().any(|x| x["id"] == c["id"]) {
            colecoes.push(c.clone());
        }
    }
    if colecoes.len() != tinha {
        let _ = banco::por("", "collections", &json!(colecoes));
    }
    let mut novos = Vec::new();
    for item in de_la["jogos"].as_array().into_iter().flatten() {
        if ["shop", "objectId", "title"].iter().any(|c| t(item, c).is_empty()) {
            continue;
        }
        let mut chave = iguais::chave_de(item);
        let mut daqui = banco::pegar(banco::JOGOS, &chave);
        let programa = Some(t(item, "executablePath")).filter(|p| !p.is_empty() && std::path::Path::new(p).exists()).map(String::from);
        if daqui["isDeleted"] == true {
            // Removido neste PC: continua removido. Juntado a outra entrada: os dados vão para a que ficou.
            let Some(outro) = iguais::no_lugar(&daqui) else { continue };
            (chave, daqui) = (iguais::chave_de(&outro), outro);
        } else if !daqui.is_object() {
            if let Some((c, j)) = banco::todos(banco::JOGOS).into_iter().find(|(_, j)| j["isDeleted"] != true && iguais::e_o_do_drive(j, item, programa.is_some())) {
                (chave, daqui) = (c, j);
            }
        }
        let conta = Conta::de_la(&item["tempo"], &item["playTimeInMilliseconds"]);
        if !daqui.is_object() {
            let ou = |v: &Value, padrao: Value| if v.is_null() { padrao } else { v.clone() };
            let mut j = json!({
                "title": item["title"], "iconUrl": item["iconUrl"], "libraryHeroImageUrl": item["libraryHeroImageUrl"], "logoImageUrl": item["logoImageUrl"],
                "objectId": item["objectId"], "shop": item["shop"], "remoteId": null, "isDeleted": false, "playTimeInMilliseconds": conta.total(), "libreTempo": conta.json(),
                "lastTimePlayed": item["lastTimePlayed"], "addedToLibraryAt": ou(&item["addedToLibraryAt"], json!(util::agora_iso())), "favorite": item["favorite"] == true,
                "collectionIds": ou(&item["collectionIds"], json!([])), "executablePath": programa, "launchOptions": if programa.is_some() { item["launchOptions"].clone() } else { Value::Null },
            });
            if !item["libreSteamAppId"].is_null() {
                j["libreSteamAppId"] = item["libreSteamAppId"].clone();
            }
            if banco::por(banco::JOGOS, &chave, &j).is_ok() {
                r.entraram += 1;
                novos.push(j);
            }
        } else {
            let mut mudou = false;
            partidas::mudar_jogo(&chave, |j| {
                let antes = j.clone();
                // Aberto agora: o tempo fica para a próxima vez, ele ainda está sendo contado.
                if !partidas::aberto(&chave) {
                    Conta::do_jogo(j, este_pc()).juntar(&conta).por_em(j);
                }
                if util::instante_de(&item["lastTimePlayed"]) > util::instante_de(&j["lastTimePlayed"]) {
                    j["lastTimePlayed"] = item["lastTimePlayed"].clone();
                }
                if item["favorite"] == true {
                    j["favorite"] = json!(true);
                }
                let mut ids = j["collectionIds"].as_array().cloned().unwrap_or_default();
                let quantas = ids.len();
                for id in item["collectionIds"].as_array().into_iter().flatten() {
                    if !ids.contains(id) {
                        ids.push(id.clone());
                    }
                }
                if ids.len() != quantas {
                    j["collectionIds"] = json!(ids);
                }
                if t(j, "executablePath").is_empty() && programa.is_some() {
                    j["executablePath"] = json!(programa);
                    if j["launchOptions"].is_null() {
                        j["launchOptions"] = item["launchOptions"].clone();
                    }
                }
                mudou = *j != antes;
            });
            r.atualizados += mudou as usize;
        }
        if item["conquistas"].as_array().is_some_and(|l| !l.is_empty()) && conquistas::registro::unir_do_drive(&chave, &item["conquistas"], None).unwrap_or(false) {
            r.conquistas += 1;
        }
    }
    if !novos.is_empty() {
        // As imagens dos que chegaram, uma por vez.
        std::thread::spawn(move || {
            novos.iter().filter(|j| j["shop"] == "steam").for_each(|j| drop(vitrine::jogo::buscar_capas(t(j, "objectId"))));
            biblioteca_mudou();
            identificar::todos();
        });
    }
}

fn biblioteca_mudou() {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
}

// ---- ir e vir ----

/// Um arquivo provisório, apagado no fim.
struct Provisorio(PathBuf);
impl Provisorio {
    fn novo(nome: &str) -> Provisorio {
        Provisorio(std::env::temp_dir().join(format!("medusa-{}-{nome}", util::codigo_novo())))
    }
    fn caminho(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}
impl Drop for Provisorio {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn linha(args: &[&str]) -> Result<String, String> {
    drive::da_linha(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>()).map_err(String::from)
}

/// Nome → resumo do que está na pasta da Medusa no Drive.
pub fn no_drive() -> Result<Map<String, Value>, String> {
    let lista: Vec<Value> = serde_json::from_str(&linha(&["lsjson", RAIZ, "--files-only", "--hash"])?).map_err(|e| e.to_string())?;
    Ok(lista.iter().map(|i| (t(i, "Name").to_string(), json!(["md5", "MD5"].iter().find_map(|h| i["Hashes"][h].as_str()).unwrap_or("").to_lowercase()))).collect())
}

fn baixar(nome: &str) -> Result<Vec<u8>, String> {
    let p = Provisorio::novo(nome);
    linha(&["copyto", &format!("{RAIZ}/{nome}"), &p.caminho()])?;
    std::fs::read(&p.0).map_err(|e| e.to_string())
}

pub fn enviar(nome: &str, dados: &[u8]) -> Result<(), String> {
    let p = Provisorio::novo(nome);
    std::fs::write(&p.0, dados).map_err(|e| e.to_string())?;
    linha(&["copyto", &p.caminho(), &format!("{RAIZ}/{nome}")]).map(|_| ())
}

fn uma_vez(tudo: bool) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    let estado = banco::pegar("", ESTADO);
    let la = no_drive()?;
    let resumo_la = |nome: &str| la.get(nome).and_then(Value::as_str).filter(|h| !h.is_empty() || la.contains_key(nome));

    if let Some(h) = resumo_la(BIBLIOTECA).filter(|h| tudo || estado["libraryFile"] != *h) {
        let v: Value = serde_json::from_slice(&baixar(BIBLIOTECA)?).map_err(|_| "A biblioteca do Drive não pôde ser lida.")?;
        if v["formato"] == "medusa-biblioteca" {
            tempo::acertar_todos();
            juntar_biblioteca(&v, &mut r);
        }
        anotar(json!({ "libraryFile": h }));
    }
    if let Some(h) = resumo_la(FONTES).filter(|h| tudo || estado["sourcesFile"] != *h) {
        let dados = baixar(FONTES)?;
        r.fontes = fontes::juntar_do_drive(flate2::read::GzDecoder::new(&dados[..])).map_err(|e| format!("As fontes do Drive não puderam ser lidas: {e}"))?;
        anotar(json!({ "sourcesFile": h }));
    }

    // Vai o que mudou: o resultado da junção, ou o que foi feito neste PC.
    tempo::acertar_todos();
    let mut biblioteca = biblioteca();
    let corpo = resumo_de(biblioteca.to_string().as_bytes());
    let estado = banco::pegar("", ESTADO);
    if estado["libraryBody"] != corpo.as_str() || !la.contains_key(BIBLIOTECA) {
        biblioteca["atualizado_em"] = json!(util::agora_iso());
        let texto = serde_json::to_string_pretty(&biblioteca).map_err(|e| e.to_string())?;
        enviar(BIBLIOTECA, texto.as_bytes())?;
        anotar(json!({ "libraryBody": corpo, "libraryFile": resumo_de(texto.as_bytes()) }));
        r.enviados.push(BIBLIOTECA);
    }
    let marca = marca_das_fontes();
    if estado["sourcesFiles"] != marca.as_str() || !la.contains_key(FONTES) {
        let p = Provisorio::novo(FONTES);
        let (quantas, corpo) = escrever_fontes(&p.0)?;
        if quantas > 0 && (estado["sourcesBody"] != corpo.as_str() || !la.contains_key(FONTES)) {
            linha(&["copyto", &p.caminho(), &format!("{RAIZ}/{FONTES}")])?;
            anotar(json!({ "sourcesBody": corpo, "sourcesFile": resumo_de(&std::fs::read(&p.0).map_err(|e| e.to_string())?) }));
            r.enviados.push(FONTES);
        }
        anotar(json!({ "sourcesFiles": marca }));
    }
    anotar(json!({ "syncedAt": util::agora_ms() }));
    if r.fontes > 0 {
        vitrine::mudou();
    }
    if r.entraram + r.atualizados + r.conquistas > 0 {
        biblioteca_mudou();
    }
    if r.entraram + r.atualizados + r.conquistas + r.fontes + r.enviados.len() > 0 {
        registrar(&format!("conta sincronizada: {r:?}"));
    }
    sistema::soltar_memoria();
    Ok(r)
}

static VEZ: Mutex<()> = Mutex::new(());

/// Junta a biblioteca, as conquistas e as fontes do Drive com as deste PC. `tudo`: baixa mesmo o que já é conhecido.
pub fn sincronizar(tudo: bool) {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    if leituras::ajustes_da_medusa()["drive"] != true || !rede::conectado() || motor().saindo.load(Ordering::SeqCst) {
        return;
    }
    let _mexendo = saves::Mexendo::novo();
    if let Err(e) = uma_vez(tudo) {
        registrar(&format!("conta: a sincronização com o Drive falhou: {e}"));
    }
}

static HORA: (Mutex<Option<Instant>>, Condvar) = (Mutex::new(None), Condvar::new());

/// Algo mudou: envia daqui a pouco, juntando as mudanças seguidas.
pub fn depois(espera: Duration) {
    if leituras::ajustes_da_medusa()["drive"] == true {
        *HORA.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + espera);
        HORA.1.notify_all();
    }
}

pub fn vigiar() {
    let _ = std::thread::Builder::new().name("conta".into()).spawn(|| {
        saves::locais::preparar();
        // Entradas repetidas do mesmo jogo são juntadas antes de tudo; depois, as horas gravadas nos saves.
        std::thread::sleep(Duration::from_secs(2));
        if iguais::juntar_repetidos() > 0 {
            biblioteca_mudou();
        }
        tempo::de_todos();
        saves::ligar::pedido_do_assistente();
        perfil::ao_ligar();
        sincronizar(false);
        let mut ultima = Instant::now();
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(60));
            if rede::conectado() {
                saves::locais::atualizar_lista();
            }
        });
        while !motor().saindo.load(Ordering::SeqCst) {
            let agora = {
                let hora = HORA.0.lock().unwrap_or_else(|e| e.into_inner());
                let (mut hora, _) = HORA.1.wait_timeout(hora, Duration::from_secs(5)).unwrap_or_else(|e| e.into_inner());
                hora.take_if(|h| *h <= Instant::now()).is_some()
            };
            if agora || ultima.elapsed() > Duration::from_secs(15 * 60) {
                sincronizar(false);
                ultima = Instant::now();
            }
        }
    });
}

/// A internet voltou.
pub fn voltou() {
    std::thread::spawn(|| {
        perfil::ao_ligar();
        sincronizar(false);
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_a_biblioteca() {
        let _banco = banco::testes::banco_de_teste("conta");
        let daqui = json!({ "shop": "custom", "objectId": "aqui", "title": "Jogo Um", "isDeleted": false, "executablePath": "/x/Jogo/jogo.exe", "playTimeInMilliseconds": 1000, "collectionIds": ["c1"] });
        banco::por(banco::JOGOS, "custom:aqui", &daqui).unwrap();
        banco::por(banco::JOGOS, "steam:5", &json!({ "shop": "steam", "objectId": "5", "title": "Tirado", "isDeleted": true })).unwrap();
        banco::por(leituras::CONQUISTAS, "custom:aqui", &json!({ "achievements": [], "resetAt": 50, "unlockedAchievements": [{ "name": "A", "unlockTime": 100 }] })).unwrap();
        let antes = biblioteca();
        assert_eq!(antes["jogos"].as_array().unwrap().len(), 1);
        let de_la = json!({
            "jogos": [
                { "shop": "custom", "objectId": "la", "title": "Jogo Um", "executablePath": "D:\\Outro\\Jogo\\jogo.exe", "playTimeInMilliseconds": 5000, "favorite": true, "collectionIds": ["c2"],
                  "lastTimePlayed": "2026-05-05T10:00:00.000Z", "conquistas": [{ "name": "A", "unlockTime": 90 }, { "name": "B", "unlockTime": 40 }, { "name": "C", "unlockTime": 60, "origin": "goldberg" }] },
                { "shop": "steam", "objectId": "5", "title": "Tirado", "conquistas": [] },
                { "shop": "", "objectId": "x", "title": "ruim" }
            ],
            "colecoes": [{ "id": "c2", "name": "Dois", "createdAt": "x" }]
        });
        let mut r = Resultado::default();
        juntar_biblioteca(&de_la, &mut r);
        assert_eq!((r.entraram, r.atualizados, r.conquistas), (0, 1, 1));
        let j = banco::pegar(banco::JOGOS, "custom:aqui");
        assert_eq!((&j["playTimeInMilliseconds"], &j["favorite"], &j["collectionIds"], t(&j, "executablePath")), (&json!(5000), &json!(true), &json!(["c1", "c2"]), "/x/Jogo/jogo.exe"));
        assert_eq!(banco::pegar(leituras::CONQUISTAS, "custom:aqui")["unlockedAchievements"], json!([{ "name": "A", "unlockTime": 90 }, { "name": "C", "unlockTime": 60, "origin": "goldberg" }]));
        assert_eq!(banco::pegar(banco::JOGOS, "steam:5")["isDeleted"], true);
        assert_eq!(banco::pegar("", "collections")[0]["name"], "Dois");
        let mut r = Resultado::default();
        juntar_biblioteca(&de_la, &mut r);
        assert_eq!((r.entraram, r.atualizados, r.conquistas), (0, 0, 0));
    }
}
