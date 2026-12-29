//! Traduções para português do Brasil na página do jogo (Central de Traduções).
//!
//! Junta as partes: a lista do site (`lista`), qual serve para o jogo (`combina`), o pacote (`baixa`, `pacote`, `nsis`) e a troca
//! dos arquivos com volta (`troca`). Um trabalho por vez; a tela acompanha pelo "job".

mod adaptar;
mod baixa;
mod combina;
mod esqueleto;
mod fatos;
mod fluxo;
mod frases;
mod gamemaker;
mod ja;
mod lista;
mod nsis;
mod pacote;
mod regras;
mod roteiro;
mod site;
#[cfg(test)]
mod testes;
mod troca;
mod variantes;
mod versao;

use crate::so::Motivo;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use self::combina::{Combinada, Fatos};
use self::pacote::{Instalador, Item, Tipo};
use self::troca::Retrato;
use self::versao::{Comparacao, Par};
#[cfg(not(windows))]
use super::proton;
use super::{banco, identificar, instalar, jogos, leituras, partidas, util, vitrine};
use crate::motor::{motor, registrar};

#[derive(Debug)]
pub enum Falha {
    /// Já do jeito que a pessoa lê.
    Texto(String),
    Io(std::io::Error),
    /// O pacote não abriu: o detalhe vai só para o registro.
    Pacote(String),
    Internet,
    Cancelada,
    /// A tradução é de outra versão do jogo, que fica como estava: (o que a pessoa lê, o motivo).
    OutraVersao(&'static str, String),
}

impl From<std::io::Error> for Falha {
    fn from(e: std::io::Error) -> Falha {
        Falha::Io(e)
    }
}

/// Como vai para o registro.
impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Falha::Io(e) => write!(f, "{e}"),
            Falha::Pacote(d) => write!(f, "{d}"),
            Falha::OutraVersao(_, motivo) => write!(f, "outra versão ({motivo})"),
            _ => write!(f, "{}", self.para_a_pessoa()),
        }
    }
}

impl Falha {
    fn para_a_pessoa(&self) -> String {
        match self {
            Falha::Texto(t) => t.clone(),
            Falha::Io(e) => match crate::so::motivo(e) {
                Motivo::EmUso => "Um arquivo do jogo está em uso. Feche o jogo e tente de novo.",
                Motivo::SemPermissao => "Sem permissão para mexer na pasta do jogo. Confira se ela não está protegida.",
                Motivo::SemEspaco => "Falta espaço no disco para aplicar a tradução",
                Motivo::Outro => "Algo deu errado ao aplicar a tradução",
            }
            .into(),
            Falha::Pacote(_) => "Não foi possível abrir o pacote desta tradução".into(),
            Falha::Internet => "Não foi possível baixar a tradução. Confira a internet e tente de novo.".into(),
            Falha::Cancelada => "Cancelado".into(),
            Falha::OutraVersao(t, _) => t.to_string(),
        }
    }
}

const PROVADO: &str = "Os arquivos dela não combinam com os do seu jogo e não dá para adaptar: ele daria erro.";
const SUSPEITO: &str = "O seu jogo é de outra versão, e não deu para adaptar os textos com segurança.";

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn chave_de(p: &Value) -> Result<String, String> {
    if p["shop"].is_string() && p["objectId"].is_string() { Ok(format!("{}:{}", t(&p["shop"]), t(&p["objectId"]))) } else { Err("Jogo inválido.".into()) }
}

fn jogo_de(chave: &str) -> Option<Value> {
    Some(banco::pegar(banco::JOGOS, chave)).filter(|j| j.is_object() && j["isDeleted"] != true)
}

fn programa_de(jogo: &Value) -> Option<PathBuf> {
    Some(t(&jogo["executablePath"])).filter(|p| !p.is_empty()).map(PathBuf::from)
}

// ---- pasta do jogo ----

fn raiz_de(programa: &Path) -> Option<PathBuf> {
    fatos::subir(&jogos::pasta_do_jogo(programa).or_else(|| programa.parent().map(PathBuf::from))?)
}

/// A tradução pode ter partido de uma pasta acima da do programa.
fn pasta_aplicada(raiz: &Path) -> Option<PathBuf> {
    for p in raiz.ancestors().take(3).take_while(|p| !fatos::compartilhada(p)) {
        if p.join(troca::GUARDADOS).exists() && !ocupada(p) {
            if let Err(e) = troca::retomar(p) {
                registrar(&format!("traduções: retomar em {}: {e}", p.display()));
            }
        }
        if troca::registro(p).is_some() {
            return Some(p.into());
        }
    }
    None
}

// ---- o que existe para um jogo ----

#[derive(Clone)]
struct DaLoja {
    nome: String,
    lancado: Option<i64>,
    idiomas: String,
    requisitos: String,
}

fn da_loja(appid: &str) -> Option<DaLoja> {
    static VISTOS: Mutex<Option<HashMap<String, DaLoja>>> = Mutex::new(None);
    if let Some(d) = VISTOS.lock().unwrap().get_or_insert_default().get(appid) {
        return Some(d.clone());
    }
    let f = vitrine::jogo::buscar(appid, "english")?;
    let d = DaLoja {
        nome: t(&f["name"]).into(),
        lancado: vitrine::catalogo::data_solta(t(&f["release_date"]["date"])),
        idiomas: t(&f["supported_languages"]).into(),
        requisitos: t(&f["pc_requirements"]["minimum"]).into(),
    };
    VISTOS.lock().unwrap().get_or_insert_default().insert(appid.into(), d.clone());
    Some(d)
}

/// Título de download ("Jogo v1.2 [grupo]") → só o nome.
fn nome_limpo(titulo: &str) -> String {
    let limpo = regras::trocar_um(regras::regra!(r"\s*[[(]?\bv\.?\s?\d+(?:\.\d+)+.*$", "i"), titulo, "");
    let limpo = limpo.trim();
    if limpo.is_empty() { titulo.into() } else { limpo.into() }
}

/// Loja, versões e data da instalação, para comparar com o que cada tradução aceita.
fn fatos_da_instalacao(jogo: Option<&Value>, raiz: Option<&Path>) -> Fatos {
    let Some((jogo, raiz)) = jogo.zip(raiz) else { return Fatos::default() };
    let Some(programa) = programa_de(jogo) else { return Fatos::default() };
    let mut versoes = fatos::versoes_do_programa(&programa);
    versoes.extend(fatos::versoes_no_nome(&format!("{} {}", raiz.display(), t(&jogo["title"]))));
    Fatos { loja: fatos::loja(raiz, &programa), versoes, gerado: versao::gerado_em(&programa), ..Default::default() }
}

/// As traduções que o site tem para este jogo e o que a loja diz do português oficial.
fn procurar<'a>(chave: &str, jogo: Option<&Value>, p: &Value, base: &Fatos, lista: &'a [Value]) -> (&'static str, Vec<Combinada<'a>>) {
    let (loja, objeto) = chave.split_once(':').unwrap_or(("", chave));
    let appid = if loja == "custom" { jogo.and_then(|_| identificar::deste(chave)) } else { Some(objeto.into()) };
    let mut titulos: Vec<String> = Vec::new();
    // O nome da loja vale também quando a pessoa deu outro ao jogo.
    let da_vitrine = leituras::ficha(objeto, loja).unwrap_or_default();
    for n in [jogo.map(|j| t(&j["title"])), p["title"].as_str(), da_vitrine["title"].as_str()].into_iter().flatten().filter(|n| !n.is_empty()).map(nome_limpo) {
        if !titulos.contains(&n) {
            titulos.push(n);
        }
    }
    let achar = |titulo: &str, d: Option<&DaLoja>| {
        combina::achar(&Fatos { titulo: titulo.into(), lancado: d.and_then(|d| d.lancado), requisitos: d.map(|d| d.requisitos.clone()).unwrap_or_default(), ..base.clone() }, lista)
    };
    let mut oficial = combina::portugues_oficial(t(&p["languages"]));
    // Jogo adicionado pelo programa: o título pode ser só o nome do arquivo, então vale também o da Steam. A data de lançamento
    // (que separa um remake do original) só é pedida quando há o que separar.
    let possivel = titulos.iter().any(|n| !achar(n, None).is_empty());
    let numero = |a: &String| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit());
    let detalhes = appid.filter(numero).filter(|_| possivel || oficial == "desconhecido" || loja == "custom").and_then(|a| da_loja(&a));
    if let Some(d) = &detalhes {
        if loja == "custom" && !titulos.contains(&d.nome) {
            titulos.push(d.nome.clone());
        }
        if oficial == "desconhecido" {
            oficial = combina::portugues_oficial(&d.idiomas);
        }
    }
    let mut opcoes = titulos.iter().map(|n| achar(n, detalhes.as_ref())).find(|o| !o.is_empty()).unwrap_or_default();
    // O jogo já vem com textos em português do Brasil: só interessa a dublagem feita por fãs.
    if oficial == "br" {
        opcoes.retain(|o| o.traducao["kind"] != "texto");
    }
    (oficial, opcoes)
}

fn itens(l: &Option<Arc<Value>>) -> &[Value] {
    l.as_ref().and_then(|l| l["items"].as_array()).map_or(&[], |l| l)
}

/// Quais opções de download servem para a tradução que o site tem. null = não há tradução para o jogo.
pub fn downloads_que_servem(p: &Value) -> Result<Value, String> {
    let chave = chave_de(p)?;
    let lista = lista::pegar();
    let (_, opcoes) = procurar(&chave, jogo_de(&chave).as_ref(), p, &Fatos::default(), itens(&lista));
    let candidatas: Vec<_> = opcoes.iter().filter(|o| o.veredito != "improvavel" && o.traducao["files"].as_array().is_some_and(|f| !f.is_empty())).collect();
    let Some(primeira) = candidatas.first() else { return Ok(Value::Null) };
    let servem: Vec<&Value> = p["downloads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| {
            let loja = regras::tem(regras::regra!(r"\bgog\b", "i"), &format!("{} {}", t(&d["title"]), t(&d["source"]))).then_some("GOG");
            let versoes = fatos::versoes_no_nome(t(&d["title"]));
            candidatas.iter().any(|c| combina::serve_no_download(c.traducao, &versoes, loja, c.veredito == "boa"))
        })
        .map(|d| &d["id"])
        .collect();
    Ok(json!({ "supported": primeira.traducao["supported"], "compatible": servem }))
}

/// Arquivos de Programas, onde os instaladores de tradução deixam rastros.
#[cfg(windows)]
fn arquivos_de_programas(_jogo: &Value) -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from).filter(|p| p.is_dir()).collect()
}

/// Arquivos de Programas do prefixo do jogo, onde os instaladores de tradução deixam rastros.
#[cfg(not(windows))]
fn arquivos_de_programas(jogo: &Value) -> Vec<PathBuf> {
    let c = PathBuf::from(proton::prefixo_do_jogo(&motor().pastas, t(&jogo["winePrefixPath"]), t(&jogo["objectId"]))).join("drive_c");
    [c.join("Program Files"), c.join("Program Files (x86)")].into_iter().filter(|p| p.is_dir()).collect()
}

/// Quantas traduções o site tem agora (para o passeio de teste).
pub fn quantas() -> usize {
    itens(&lista::pegar()).len()
}

pub fn do_jogo(p: &Value) -> Result<Value, String> {
    let chave = chave_de(p)?;
    let jogo = jogo_de(&chave);
    let raiz = jogo.as_ref().and_then(programa_de).and_then(|p| raiz_de(&p));
    let pasta = raiz.as_deref().and_then(pasta_aplicada);
    let aplicada = pasta.as_deref().and_then(troca::registro);
    let lista = lista::pegar();
    let base = fatos_da_instalacao(jogo.as_ref(), raiz.as_deref());
    let (oficial, opcoes) = procurar(&chave, jogo.as_ref(), p, &base, itens(&lista));

    let ja = match (&raiz, &aplicada, &jogo) {
        (Some(raiz), None, Some(jogo)) => ja::sinal(&ja::Pergunta {
            raiz: raiz.clone(),
            nomes: [t(&jogo["title"]), t(&p["title"])].into_iter().chain(opcoes.iter().map(|o| t(&o.traducao["game"]))).filter(|n| !n.is_empty()).map(String::from).collect(),
            oficial: oficial == "br" || oficial == "pt",
            programas: arquivos_de_programas(jogo),
        }),
        _ => None,
    };
    let resumo = aplicada.as_ref().zip(pasta.as_deref()).map(|(a, pasta)| {
        let inteira = troca::inteira(pasta, a);
        let origem = itens(&lista).iter().find(|i| i["id"] == a["id"]);
        let nova = origem.filter(|o| o["version"] != a["version"] || !o["files"].as_array().into_iter().flatten().any(|f| f["url"] == a["file"]));
        json!({
            "id": a["id"], "title": a["title"], "version": a["version"], "link": a["link"], "appliedAt": a["appliedAt"], "undo": a["undo"], "intact": inteira,
            "mismatch": inteira && a["forced"] != true && versao::diferente(&troca::pares_trocados(pasta, a)).is_some(),
            "adapted": a["adapted"], "update": nova.map(|n| n["version"].clone()),
        })
    });
    Ok(json!({
        "official": oficial,
        "available": lista.is_some(),
        "installed": raiz.is_some(),
        "folder": pasta.or(raiz),
        "store": base.loja,
        "options": opcoes.iter().map(combina::para_a_tela).collect::<Vec<_>>(),
        "applied": resumo,
        "already": ja,
        "donationUrl": format!("{}/p/doacao.html", site::SITE),
        "job": trabalho_de(&chave).map(|x| x.visao()),
    }))
}

// ---- trabalho em andamento ----

struct Trabalho {
    visao: Mutex<Value>,
    parar: AtomicBool,
    pasta: Mutex<PathBuf>,
    /// O instalador fechou sem mudar nada: guarda o que é preciso para conferir de novo.
    esperando: Mutex<Option<(Retrato, bool, Value)>>,
}

static TRABALHOS: Mutex<Option<HashMap<String, Arc<Trabalho>>>> = Mutex::new(None);

fn trabalhos<T>(f: impl FnOnce(&mut HashMap<String, Arc<Trabalho>>) -> T) -> T {
    f(TRABALHOS.lock().unwrap().get_or_insert_default())
}

fn trabalho_de(chave: &str) -> Option<Arc<Trabalho>> {
    trabalhos(|l| l.get(chave).cloned())
}

impl Trabalho {
    fn visao(&self) -> Value {
        self.visao.lock().unwrap().clone()
    }
    fn mudar(&self, mudanca: Value) {
        let mut v = self.visao.lock().unwrap();
        v["progress"] = json!(0);
        for (k, x) in mudanca.as_object().into_iter().flatten() {
            v[k] = x.clone();
        }
    }
    fn andando(&self) -> bool {
        ["baixando", "conferindo", "guardando", "aplicando", "instalador"].contains(&t(&self.visao.lock().unwrap()["stage"]))
    }
    fn parou(&self) -> bool {
        self.parar.load(Ordering::SeqCst)
    }
    fn onde(&self) -> PathBuf {
        self.pasta.lock().unwrap().clone()
    }
}

fn ocupada(pasta: &Path) -> bool {
    trabalhos(|l| l.values().any(|x| x.onde() == pasta && (x.andando() || x.esperando.lock().unwrap().is_some())))
}

/// Há uma tradução sendo aplicada?
pub fn trabalhando() -> bool {
    trabalhos(|l| l.values().any(|x| x.andando()))
}

pub fn trabalho(p: &Value) -> Result<Value, String> {
    Ok(trabalho_de(&chave_de(p)?).map_or(Value::Null, |x| x.visao()))
}

struct Obra {
    chave: String,
    jogo: Value,
    programa: PathBuf,
    raiz: PathBuf,
    traducao: Value,
    /// Endereço do pacote.
    pacote: String,
    pedido: Value,
}

impl Obra {
    fn a_forca(&self) -> bool {
        self.pedido["force"] == true
    }
    fn titulo(&self) -> &str {
        t(&self.traducao["title"])
    }
}

pub fn aplicar(p: &Value) -> Result<Value, String> {
    let chave = chave_de(p)?;
    if trabalhando() {
        return Err("Já existe uma tradução sendo aplicada. Espere ela terminar.".into());
    }
    let jogo = jogo_de(&chave);
    let Some((jogo, programa)) = jogo.and_then(|j| programa_de(&j).map(|p| (j, p))) else { return Err("Instale o jogo e escolha o executável dele antes de traduzir".into()) };
    if partidas::aberto(&chave) {
        return Err(ABERTO.into());
    }
    let raiz = raiz_de(&programa).ok_or("Não foi possível saber qual é a pasta deste jogo")?;
    let lista = lista::pegar();
    let traducao = itens(&lista).iter().find(|i| i["id"] == p["id"]).cloned().unwrap_or_default();
    let arquivos = traducao["files"].as_array().cloned().unwrap_or_default();
    let arquivo = arquivos.iter().find(|f| f["url"] == p["file"]).or(arquivos.first()).ok_or("Esta tradução não está mais na lista do site")?;
    let pacote = t(&arquivo["url"]).to_string();

    if let Some(x) = trabalho_de(&chave) {
        descartar_espera(&x);
    }
    let x = Arc::new(Trabalho {
        visao: Mutex::new(json!({ "stage": "baixando", "id": traducao["id"], "progress": 0, "message": null, "folder": raiz, "installers": [] })),
        parar: AtomicBool::new(false),
        pasta: Mutex::new(raiz.clone()),
        esperando: Mutex::new(None),
    });
    trabalhos(|l| l.insert(chave.clone(), x.clone()));
    let visao = x.visao();
    let obra = Obra { chave, jogo, programa, raiz, traducao, pacote, pedido: p.clone() };
    std::thread::spawn(move || {
        // O PC não dorme no meio.
        crate::sistema::manter_acordado("traducao", true);
        if let Err(e) = fazer(&x, &obra) {
            terminou_mal(&x, obra.titulo(), &e);
        }
        crate::sistema::manter_acordado("traducao", false);
        crate::sistema::soltar_memoria();
    });
    Ok(visao)
}

const ABERTO: &str = "Feche o jogo antes de mexer na tradução";

fn terminou_mal(x: &Trabalho, titulo: &str, e: &Falha) {
    if x.parou() || matches!(e, Falha::Cancelada) {
        return x.mudar(json!({ "stage": "cancelado", "message": null }));
    }
    registrar(&format!("traduções: {titulo}: {e}"));
    x.mudar(json!({ "stage": if matches!(e, Falha::OutraVersao(..)) { "incompativel" } else { "erro" }, "message": e.para_a_pessoa() }));
}

/// Onde o pacote é baixado e aberto. Fora da memória: um pacote pode ter gigabytes.
fn pasta_de_trabalho(id: &str) -> PathBuf {
    let numeros: String = id.chars().filter(char::is_ascii_digit).collect();
    let fim = &numeros[numeros.len().saturating_sub(19)..];
    motor().pastas.dados.join("traducoes-em-andamento").join(if fim.is_empty() { "pacote" } else { fim })
}

fn fazer(x: &Trabalho, o: &Obra) -> Result<(), Falha> {
    let parou = || x.parou();
    let pasta = pasta_de_trabalho(t(&o.traducao["id"]));
    let info = baixa::conferir(&o.pacote)?;
    std::fs::create_dir_all(&pasta)?;
    // Pacote, conteúdo dele e conteúdo do instalador.
    if !troca::cabe(&pasta, info.tamanho * 4) {
        return Err(std::io::Error::from_raw_os_error(crate::so::SEM_ESPACO).into());
    }
    let final_ = o.pacote.split(['?', '#']).next().and_then(|u| u.rsplit_once('.')).map_or("rar", |u| u.1);
    let arquivo = pasta.join(format!("pacote.{final_}"));
    baixa::baixar(&o.pacote, &arquivo, &info, &|n| if info.tamanho > 0 { x.mudar(json!({ "progress": n as f64 / info.tamanho as f64 })) }, &parou)?;

    x.mudar(json!({ "stage": "conferindo" }));
    let aberto = pasta.join("pacote");
    limpar(&aberto)?;
    pacote::extrair(&arquivo, &aberto, t(&o.traducao["password"]), &parou)?;

    let lista = pacote::instaladores(&aberto);
    let nome_de = |i: &Instalador| util::com_barras(i.arquivo.strip_prefix(&aberto).unwrap_or(&i.arquivo));
    let instalador = lista.iter().find(|i| o.pedido["installer"] == nome_de(i)).or_else(|| pacote::escolher(&lista, fatos::loja(&o.raiz, &o.programa)));
    if instalador.is_none() && !lista.is_empty() {
        x.mudar(json!({ "stage": "escolher", "installers": lista.iter().map(nome_de).collect::<Vec<_>>() }));
        return Ok(());
    }

    // Tradução aplicada antes sai primeiro: a cópia de segurança é sempre do jogo original.
    if let Some(p) = pasta_aplicada(&o.raiz) {
        if troca::registro(&p).is_some_and(|r| r["undo"] == true) {
            troca::desfazer(&p)?;
        }
    }
    let mut origem = json!({});
    for c in ["id", "title", "version", "updated", "link"] {
        origem[c] = o.traducao[c].clone();
    }
    origem["file"] = json!(o.pacote);
    if o.a_forca() {
        origem["forced"] = json!(true);
    }

    let mut feita = direto(x, o, &origem, instalador, &aberto)?;
    if let Some(i) = instalador.filter(|_| feita.is_none()) {
        if o.pedido["useInstaller"] != true {
            x.mudar(json!({ "stage": "so-instalador" }));
            return Ok(());
        }
        feita = pelo_instalador(x, o, &origem, i)?;
    }
    if feita.is_some() {
        x.mudar(json!({ "stage": "pronto", "message": null }));
        let _ = std::fs::remove_dir_all(&pasta);
    } else if instalador.is_none() {
        // Pacote sem instalador que não se encaixa na pasta: a pessoa segue as instruções da postagem.
        x.mudar(json!({ "stage": "pasta", "folder": aberto }));
    }
    Ok(())
}

fn limpar(pasta: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(pasta) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// O que há dentro do instalador, sem executá-lo.
struct Conteudo {
    origem: PathBuf,
    itens: Vec<Item>,
    so_troca: bool,
    /// O que o roteiro do instalador faria neste jogo.
    seguido: Option<nsis::Seguido>,
    /// O instalador recusaria este jogo: o aviso que ele daria.
    recusa: Option<String>,
}

/// Nada: não dá para ver tudo.
fn abrir_instalador(x: &Trabalho, o: &Obra, i: &Instalador, destino: &Path) -> Result<Option<Conteudo>, Falha> {
    limpar(destino)?;
    let parou = || x.parou();
    let ver = || -> Result<Option<Conteudo>, Falha> {
        match i.tipo {
            Tipo::Nsis => {
                let extraido = destino.join("instalador");
                std::fs::create_dir_all(&extraido)?;
                let (tipo, motivo, recusa) = match nsis::seguir(&i.arquivo, destino, &extraido, &o.raiz, &o.programa, &parou)? {
                    Ok(mut s) => return Ok(Some(Conteudo { origem: s.origem.clone(), itens: std::mem::take(&mut s.itens), so_troca: true, seguido: Some(s), recusa: None })),
                    Err(nsis::Parada::Cancelada) => return Err(Falha::Cancelada),
                    Err(nsis::Parada::Recusado(m)) => ("recusado", m.clone(), Some(m)),
                    Err(nsis::Parada::NaoDa(m)) => ("não dá", m, None),
                };
                registrar(&format!("traduções: {}: roteiro {tipo}: {motivo}", o.titulo()));
                Ok(Some(Conteudo { origem: extraido, itens: pacote::listar(&i.arquivo, "")?, so_troca: false, seguido: None, recusa }))
            }
            Tipo::Inno => {
                pacote::extrair_inno(&i.arquivo, destino, &parou)?;
                let (origem, itens, so_troca) = pacote::ler_inno(destino)?;
                Ok(Some(Conteudo { origem, itens, so_troca, seguido: None, recusa: None }))
            }
            _ => Ok(None),
        }
    };
    match ver() {
        Err(Falha::Cancelada) => Err(Falha::Cancelada),
        Err(e) => {
            registrar(&format!("traduções: não abriu por dentro; fica o instalador: {e}"));
            Ok(None)
        }
        r => r,
    }
}

/// Troca os arquivos sem abrir instalador nenhum. Nada: não há certeza suficiente para isso.
fn direto(x: &Trabalho, o: &Obra, origem: &Value, instalador: Option<&Instalador>, aberto: &Path) -> Result<Option<Value>, Falha> {
    let conteudo = match instalador {
        Some(i) => abrir_instalador(x, o, i, &aberto.with_file_name("pacote-arquivos"))?,
        None => {
            let itens = pacote::percorrer(aberto).into_iter().filter(|n| !n.eq_ignore_ascii_case("SENHA.txt")).map(|caminho| Item { caminho, ..Default::default() }).collect();
            Some(Conteudo { origem: aberto.into(), itens, so_troca: true, seguido: None, recusa: None })
        }
    };
    let Some(c) = conteudo else { return conferir_versao(o, &[]).map(|_| None) };
    // O roteiro do instalador já disse exatamente o que muda; sem ele, a lista de arquivos é a única pista.
    let (itens, so_troca) = if c.seguido.is_some() { (c.itens, true) } else { pacote::planejar(&c.itens) };
    let so_troca = so_troca && c.so_troca;
    if itens.is_empty() {
        return conferir_versao(o, &[]).map(|_| None);
    }
    let encaixe = match &c.seguido {
        Some(s) => pacote::Encaixe { pasta: s.pasta.clone(), existem: pacote::quantos_existem(&s.pasta, &itens), total: itens.len() },
        None => pacote::melhor_pasta(&o.raiz, &o.programa, &itens),
    };
    registrar(&format!(
        "traduções: {}: {}/{} arquivos existem em {}{}{}",
        o.titulo(),
        encaixe.existem,
        encaixe.total,
        encaixe.pasta.display(),
        if c.seguido.is_some() { " (pelo roteiro)" } else { "" },
        if so_troca { "" } else { " (só com o instalador)" }
    ));
    // Parte dos arquivos da tradução que precisa existir no jogo: para aplicar sem o instalador, quase todos; para levar os
    // textos a outra versão, que pode não ter todos os arquivos, basta a maior parte.
    let quase_todos = |n: usize| n as f64 >= encaixe.total as f64 * 0.9;
    let pares = pares_de(&itens, &c.origem, &encaixe.pasta);
    if quase_todos(pares.len()) && ja_iguais(x, &pares)? {
        return Err(Falha::Texto("Este jogo já está com esta tradução".into()));
    }
    let errada = problema_de_versao(o, &pares);
    let mut adaptada = if (so_troca || errada.is_some()) && encaixe.existem as f64 >= encaixe.total as f64 * 0.5 { adaptar_textos(x, o, &itens, so_troca, &pares, &c.origem)? } else { None };
    if let Some(e) = errada.as_ref().filter(|_| adaptada.is_none()) {
        return Err(Falha::OutraVersao(e.0, e.1.clone()));
    }
    if let Some(r) = c.recusa.filter(|_| adaptada.is_none() && !o.a_forca()) {
        return Err(Falha::OutraVersao(PROVADO, r));
    }
    // Frases do jogo que a tradução não tem, a partir das quais ela é tratada como de outra versão.
    adaptada = adaptada.filter(|a| errada.is_some() || a.faltam >= 3);
    match &adaptada {
        None => {
            let certa = c.seguido.as_ref().map_or(quase_todos(encaixe.existem), |s| s.pasta_certa);
            if !so_troca || !certa {
                return Ok(None);
            }
        }
        Some(a) => registrar(&format!("traduções: {}: adaptada, {}/{} frases, {} novas no jogo", o.titulo(), a.feitas, a.total, a.faltam)),
    }
    if !troca::pode_escrever(&encaixe.pasta) {
        return Err(std::io::Error::from_raw_os_error(crate::so::SEM_PERMISSAO).into());
    }

    // O registro e as cópias ficam sempre na pasta do jogo, mesmo quando os arquivos são de uma dentro dela.
    let base = if encaixe.pasta.starts_with(&o.raiz) { &o.raiz } else { &encaixe.pasta };
    let prefixo = util::com_barras(encaixe.pasta.strip_prefix(base).unwrap_or(Path::new("")));
    let com_prefixo = |n: &str| if prefixo.is_empty() { n.to_string() } else { format!("{prefixo}/{n}") };
    let arquivos: Vec<(PathBuf, String)> = match &adaptada {
        Some(a) => a.arquivos.iter().map(|(de, n)| (de.clone(), com_prefixo(n))).collect(),
        None => itens.iter().map(|i| (c.origem.join(&i.caminho), com_prefixo(&i.caminho))).collect(),
    };
    // Tudo precisa ter saído do pacote antes de tocar no jogo.
    for (de, _) in &arquivos {
        std::fs::metadata(de)?;
    }
    if x.parou() {
        return Err(Falha::Cancelada);
    }
    *x.pasta.lock().unwrap() = base.clone();
    x.mudar(json!({ "stage": "aplicando", "folder": base }));
    let mut registro = origem.clone();
    if let Some(a) = &adaptada {
        registro["adapted"] = json!({ "done": a.feitas, "total": a.total });
    }
    let tirados: Vec<String> = c.seguido.iter().filter(|_| adaptada.is_none()).flat_map(|s| s.tirados.iter().map(|n| com_prefixo(n))).collect();
    let (mut feitos, total) = (0, arquivos.len());
    let contar = || {
        feitos += 1;
        x.mudar(json!({ "stage": "aplicando", "progress": feitos as f64 / total as f64 }));
    };
    troca::aplicar(base, &arquivos, &registro, contar, &tirados).map(Some)
}

/// Todos os arquivos da tradução já estão no jogo, idênticos.
fn ja_iguais(x: &Trabalho, pares: &[Par]) -> Result<bool, Falha> {
    for p in pares {
        if std::fs::metadata(&p.original)?.len() != std::fs::metadata(&p.traduzido)?.len() {
            return Ok(false);
        }
    }
    for p in pares {
        if x.parou() {
            return Err(Falha::Cancelada);
        }
        if !troca::mesmo_conteudo(&p.original, &p.traduzido)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Leva os textos da tradução para os arquivos do jogo instalado. Nada: não dá para fazer com segurança.
fn adaptar_textos(x: &Trabalho, o: &Obra, itens: &[Item], so_troca: bool, pares: &[Par], origem: &Path) -> Result<Option<adaptar::Pacote>, Falha> {
    if o.a_forca() || o.traducao["kind"] == "dublagem" {
        return Ok(None);
    }
    // Num instalador com opções, só ele sabe quais dos arquivos novos usar.
    let novos: Vec<(String, PathBuf)> = itens.iter().filter(|i| so_troca && !pares.iter().any(|p| p.nome == i.caminho)).map(|i| (i.caminho.clone(), origem.join(&i.caminho))).collect();
    let destino = PathBuf::from(format!("{}-adaptados", origem.display()));
    limpar(&destino)?;
    match adaptar::pacote(pares, &novos, &destino, &|| x.parou()) {
        Err(Falha::Cancelada) => Err(Falha::Cancelada),
        Err(e) => {
            registrar(&format!("traduções: adaptar: {e}"));
            Ok(None)
        }
        r => r,
    }
}

/// Arquivos da tradução que existem no jogo. Dos repetidos (opções do instalador), fica o primeiro.
fn pares_de(itens: &[Item], origem: &Path, pasta: &Path) -> Vec<Par> {
    let mut ja = std::collections::HashSet::new();
    itens.iter().filter(|i| ja.insert(i.caminho.to_lowercase())).map(|i| Par { nome: i.caminho.clone(), original: fatos::no_disco(pasta, &i.caminho), traduzido: origem.join(&i.caminho) }).filter(|p| p.original.is_file() && p.traduzido.is_file()).collect()
}

/// Por que a tradução não é da versão instalada, antes de mexer em qualquer coisa. Nada: pode ser.
fn problema_de_versao(o: &Obra, pares: &[Par]) -> Option<(&'static str, String)> {
    if o.a_forca() {
        return None;
    }
    if let Some(p) = versao::diferente(pares) {
        return Some((PROVADO, p.nome.clone()));
    }
    let fatos = Fatos { titulo: t(&o.traducao["game"]).into(), ..fatos_da_instalacao(Some(&o.jogo), Some(&o.raiz)) };
    let suspeita = combina::julgar(&fatos, &o.traducao)?.razoes.into_iter().find(|r| ["jogo-mais-novo", "versao-diferente"].contains(r))?;
    (!pares.iter().any(|p| versao::comparar(&p.original, &p.traduzido) == Some(Comparacao::Mesma))).then(|| (SUSPEITO, suspeita.into()))
}

fn conferir_versao(o: &Obra, pares: &[Par]) -> Result<(), Falha> {
    problema_de_versao(o, pares).map_or(Ok(()), |(t, d)| Err(Falha::OutraVersao(t, d)))
}

// ---- com o instalador original ----

fn pelo_instalador(x: &Trabalho, o: &Obra, origem: &Value, i: &Instalador) -> Result<Option<Value>, Falha> {
    let raiz = &o.raiz;
    if !troca::pode_escrever(raiz) {
        return Err(std::io::Error::from_raw_os_error(crate::so::SEM_PERMISSAO).into());
    }
    let antes = troca::tirar_retrato(raiz)?;
    let com_copia = o.pedido["withoutBackup"] != true;
    if com_copia {
        if !troca::cabe(raiz, antes.bytes) {
            x.mudar(json!({ "stage": "sem-espaco" }));
            return Ok(None);
        }
        x.mudar(json!({ "stage": "guardando" }));
        let tamanhos: HashMap<&str, u64> = antes.arquivos.iter().map(|a| (a.0.as_str(), a.1)).collect();
        let nomes: Vec<String> = antes.arquivos.iter().map(|a| a.0.clone()).collect();
        let mut copiados = 0;
        let contar = |n: &str| {
            copiados += tamanhos.get(n).copied().unwrap_or(0);
            x.mudar(json!({ "stage": "guardando", "progress": copiados as f64 / antes.bytes.max(1) as f64 }));
        };
        if let Err(e) = troca::guardar(raiz, &nomes, contar, &|| x.parou()) {
            troca::descartar(raiz);
            return Err(e);
        }
    }
    troca::comecar_instalador(raiz, origem, &antes, com_copia)?;
    x.mudar(json!({ "stage": "instalador", "folder": raiz }));
    *x.esperando.lock().unwrap() = Some((antes, com_copia, origem.clone()));
    // Já sugere a pasta do jogo aos instaladores que aceitam isso. O /D do NSIS vem por último.
    let pasta = if cfg!(windows) { util::como_texto(raiz) } else { format!("Z:{}", raiz.to_string_lossy().replace('/', "\\")) };
    let parametros = match i.tipo {
        Tipo::Nsis => vec![format!("/D={pasta}")],
        Tipo::Inno => vec![format!("/DIR={pasta}")],
        _ => Vec::new(),
    };
    let abriu = instalar::abrir_e_esperar(&o.jogo, &i.arquivo, &parametros);
    registrar(&format!("traduções: {} ({}): o instalador {}", o.titulo(), o.chave, if abriu { "foi fechado" } else { "não abriu" }));
    conferir(x, (!abriu).then_some("O instalador não abriu"))
}

/// Vê o que o instalador mudou no jogo.
fn conferir(x: &Trabalho, motivo: Option<&str>) -> Result<Option<Value>, Falha> {
    let Some((antes, com_copia, origem)) = x.esperando.lock().unwrap().clone() else { return Ok(None) };
    x.mudar(json!({ "stage": "conferindo" }));
    let raiz = x.onde();
    let Some(r) = troca::registrar_instalador(&raiz, &antes, com_copia, &origem)? else {
        x.mudar(json!({ "stage": "nada-mudou", "message": motivo }));
        return Ok(None);
    };
    *x.esperando.lock().unwrap() = None;
    // Só com o instalador fechado dá para ver o que ele pôs no jogo: se for de outra versão, volta tudo.
    if origem["forced"] != true {
        if let Some(p) = versao::diferente(&troca::pares_trocados(&raiz, &r)) {
            let nome = p.nome.clone();
            troca::desfazer(&raiz)?;
            return Err(Falha::OutraVersao(PROVADO, nome));
        }
    }
    Ok(Some(r))
}

fn descartar_espera(x: &Trabalho) {
    let Some((antes, com_copia, origem)) = x.esperando.lock().unwrap().take() else { return };
    // Algo pode ter mudado depois da última conferência: nesse caso a cópia continua valendo.
    let raiz = x.onde();
    if matches!(troca::registrar_instalador(&raiz, &antes, com_copia, &origem), Ok(None)) {
        troca::descartar(&raiz);
    }
}

/// O instalador terminou depois de a Medusa ter conferido: confere de novo.
pub fn conferir_de_novo(p: &Value) -> Result<Value, String> {
    let Some(x) = trabalho_de(&chave_de(p)?) else { return Ok(Value::Null) };
    if !x.andando() {
        match conferir(&x, None) {
            Ok(Some(_)) => x.mudar(json!({ "stage": "pronto", "message": null })),
            Ok(None) => {}
            Err(e) => terminou_mal(&x, "conferir de novo", &e),
        }
    }
    Ok(x.visao())
}

/// Cancela o que está em andamento ou fecha o aviso do que terminou.
pub fn fechar(p: &Value) -> Result<Value, String> {
    let chave = chave_de(p)?;
    let Some(x) = trabalho_de(&chave) else { return Ok(Value::Null) };
    if x.andando() {
        // Com os arquivos do jogo sendo trocados ou o instalador aberto, não há como parar no meio.
        if !["aplicando", "instalador"].contains(&t(&x.visao()["stage"])) {
            x.parar.store(true, Ordering::SeqCst);
        }
        return Ok(x.visao());
    }
    descartar_espera(&x);
    trabalhos(|l| l.remove(&chave));
    let v = x.visao();
    // Em "pasta", a pessoa está usando os arquivos.
    if v["stage"] != "pasta" {
        let _ = std::fs::remove_dir_all(pasta_de_trabalho(t(&v["id"])));
    }
    Ok(Value::Null)
}

pub fn remover(p: &Value) -> Result<Value, String> {
    let chave = chave_de(p)?;
    if trabalho_de(&chave).is_some_and(|x| x.andando()) {
        return Err("Espere a tradução terminar de ser aplicada".into());
    }
    if partidas::aberto(&chave) {
        return Err(ABERTO.into());
    }
    let raiz = jogo_de(&chave).as_ref().and_then(programa_de).and_then(|p| raiz_de(&p));
    let pasta = raiz.as_deref().and_then(pasta_aplicada).ok_or("Nenhuma tradução aplicada pela Medusa neste jogo")?;
    let (voltaram, ficaram) = troca::desfazer(&pasta).map_err(|e| {
        registrar(&format!("traduções: desfazer em {}: {e}", pasta.display()));
        e.para_a_pessoa()
    })?;
    Ok(json!({ "restored": voltaram, "kept": ficaram }))
}
