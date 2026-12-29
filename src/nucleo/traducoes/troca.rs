//! Trocar arquivos do jogo com volta garantida.
//!
//! Tudo o que a tradução muda fica guardado em .medusa-traducao, dentro da pasta do jogo: some junto com o jogo, acompanha a
//! pasta quando ela é movida e está sempre no mesmo disco. Os registros são os mesmos da Medusa normal.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use super::fatos::no_disco;
use super::versao::Par;
use super::Falha;
use crate::nucleo::util;

pub const GUARDADOS: &str = ".medusa-traducao";
const FOLGA: u64 = 2 * 1024 * 1024 * 1024;

type Resultado<T> = Result<T, Falha>;

#[derive(Default, Clone)]
pub struct Retrato {
    /// Caminho → (tamanho, quando mudou em ms).
    pub arquivos: Vec<(String, u64, f64)>,
    pub bytes: u64,
}

fn guardado(raiz: &Path, nome: &str) -> PathBuf {
    raiz.join(GUARDADOS).join(nome)
}

fn mudou(m: &std::fs::Metadata) -> f64 {
    m.mtime() as f64 * 1000.0 + m.mtime_nsec() as f64 / 1e6
}

fn assinar(tamanho: u64, mudou: f64) -> String {
    format!("{tamanho}:{}", (mudou / 1000.0).round())
}

fn assinatura(a: &Path) -> std::io::Result<String> {
    let m = std::fs::metadata(a)?;
    Ok(assinar(m.len(), mudou(&m)))
}

/// Caminho dentro da pasta do jogo; um pacote com "../" não escreve fora dela.
fn dentro(raiz: &Path, relativo: &str) -> Resultado<PathBuf> {
    if Path::new(relativo).components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(Falha::Texto("Caminho inválido no pacote da tradução".into()));
    }
    Ok(raiz.join(relativo))
}

fn originais(raiz: &Path, relativo: &str) -> Resultado<PathBuf> {
    dentro(&guardado(raiz, "originais"), relativo)
}

pub fn registro(raiz: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(guardado(raiz, "registro.json")).ok()?).ok().filter(Value::is_object)
}

fn escrever(raiz: &Path, nome: &str, v: &Value) -> Resultado<()> {
    Ok(util::gravar_arquivo(&guardado(raiz, nome), v.to_string().as_bytes())?)
}

/// Grava o resultado; só então o que estava pendente deixa de valer.
fn concluir(raiz: &Path, r: &Value) -> Resultado<()> {
    escrever(raiz, "registro.json", r)?;
    apagar(&guardado(raiz, "pendente.json"))
}

fn apagar(a: &Path) -> Resultado<()> {
    match std::fs::remove_file(a) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub fn pode_escrever(pasta: &Path) -> bool {
    let p = pasta.join(format!(".medusa-{}", util::codigo_novo()));
    std::fs::create_dir(&p).and_then(|_| std::fs::remove_dir(&p)).is_ok()
}

pub fn tirar_retrato(raiz: &Path) -> Resultado<Retrato> {
    fn visitar(pasta: &Path, prefixo: &str, r: &mut Retrato) -> std::io::Result<()> {
        for e in std::fs::read_dir(pasta)? {
            let e = e?;
            let nome = e.file_name().to_string_lossy().into_owned();
            if prefixo.is_empty() && nome == GUARDADOS {
                continue;
            }
            let tipo = e.file_type()?;
            if tipo.is_dir() {
                visitar(&e.path(), &format!("{prefixo}{nome}/"), r)?;
            } else if tipo.is_file() {
                let m = e.metadata()?;
                r.arquivos.push((format!("{prefixo}{nome}"), m.len(), mudou(&m)));
                r.bytes += m.len();
            }
        }
        Ok(())
    }
    let mut r = Retrato::default();
    visitar(raiz, "", &mut r)?;
    r.arquivos.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(r)
}

pub fn cabe(pasta: &Path, bytes: u64) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(pasta.as_os_str().as_bytes()) else { return false };
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // Sem saber quanto há, tenta.
    unsafe { libc::statvfs(c.as_ptr(), &mut s) != 0 || s.f_bavail as u64 * s.f_frsize as u64 > bytes + FOLGA }
}

fn copiar_com_data(de: &Path, para: &Path) -> Resultado<()> {
    if let Some(p) = para.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::copy(de, para)?;
    let m = std::fs::metadata(de)?;
    let f = std::fs::OpenOptions::new().write(true).open(para)?;
    f.set_times(std::fs::FileTimes::new().set_accessed(m.accessed()?).set_modified(m.modified()?))?;
    Ok(())
}

/// Guarda uma cópia dos arquivos antes de qualquer mudança.
pub fn guardar(raiz: &Path, relativos: &[String], mut contar: impl FnMut(&str), parou: &dyn Fn() -> bool) -> Resultado<()> {
    let _ = std::fs::remove_dir_all(guardado(raiz, "originais"));
    for r in relativos {
        if parou() {
            return Err(Falha::Cancelada);
        }
        copiar_com_data(&dentro(raiz, r)?, &originais(raiz, r)?)?;
        contar(r);
    }
    Ok(())
}

pub fn descartar(raiz: &Path) {
    let _ = std::fs::remove_dir_all(raiz.join(GUARDADOS));
}

fn textos(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect()
}

/// O registro final: a origem e o que mudou.
fn montar(origem: &Value, modo: &str, desfaz: bool, trocados: Vec<Value>, novos: Vec<Value>) -> Value {
    let mut r = origem.clone();
    r["appliedAt"] = json!(util::agora_iso());
    r["mode"] = json!(modo);
    r["undo"] = json!(desfaz);
    r["replaced"] = json!(trocados);
    r["added"] = json!(novos);
    r
}

/// Troca os arquivos um a um. Se algo falhar no meio, volta tudo como estava. `tirados`: os que a tradução tira do jogo.
pub fn aplicar(raiz: &Path, arquivos: &[(PathBuf, String)], origem: &Value, mut contar: impl FnMut(), tirados: &[String]) -> Resultado<Value> {
    let (mut existentes, mut novos): (Vec<String>, Vec<String>) = Default::default();
    // O nome que vale é o que já está no disco: "Data" e "data" são a mesma pasta para o jogo.
    let deste_jeito = |nome: &str| -> Resultado<String> {
        dentro(raiz, nome)?;
        Ok(no_disco(raiz, nome).strip_prefix(raiz).map_or(nome.to_string(), |p| p.to_string_lossy().into_owned()))
    };
    let arquivos: Vec<(&PathBuf, String)> = arquivos.iter().map(|(de, para)| Ok((de, deste_jeito(para)?))).collect::<Resultado<_>>()?;
    let tirados: Vec<String> = tirados.iter().map(|t| deste_jeito(t)).collect::<Resultado<_>>()?;
    for (_, para) in &arquivos {
        let lista = if raiz.join(para).exists() { &mut existentes } else { &mut novos };
        if !lista.contains(para) {
            lista.push(para.clone());
        }
    }
    let trocados = existentes.clone();
    existentes.extend(tirados.iter().cloned());
    guardar(raiz, &existentes, |_| {}, &|| false)?;
    escrever(raiz, "pendente.json", &json!({ "mode": "automatico", "existing": existentes, "added": novos }))?;

    let mudados = |l: &[String]| l.iter().map(|r| Ok(json!({ "path": r, "after": assinatura(&raiz.join(r))? }))).collect::<Resultado<Vec<Value>>>();
    let mut fazer = || -> Resultado<Value> {
        for (de, para) in &arquivos {
            let alvo = raiz.join(para);
            std::fs::create_dir_all(alvo.parent().unwrap_or(raiz))?;
            std::fs::copy(de, &alvo)?;
            contar();
        }
        for r in &tirados {
            apagar(&raiz.join(r))?;
        }
        let mut lista = mudados(&trocados)?;
        lista.extend(tirados.iter().map(|r| json!({ "path": r, "after": "" })));
        let r = montar(origem, "automatico", true, lista, mudados(&novos)?);
        concluir(raiz, &r)?;
        Ok(r)
    };
    fazer().or_else(|e| voltar(raiz, &existentes, &novos).and(Err(e)))
}

/// Volta tudo como estava. Se um arquivo não puder voltar, a cópia dele continua guardada.
fn voltar(raiz: &Path, existentes: &[String], novos: &[String]) -> Resultado<()> {
    for r in existentes {
        copiar_com_data(&originais(raiz, r)?, &dentro(raiz, r)?)?;
    }
    for r in novos {
        apagar(&dentro(raiz, r)?)?;
    }
    descartar(raiz);
    Ok(())
}

/// Chamar com a cópia de segurança pronta, antes de abrir o instalador.
pub fn comecar_instalador(raiz: &Path, origem: &Value, antes: &Retrato, com_copia: bool) -> Resultado<()> {
    escrever(raiz, "pendente.json", &json!({ "mode": "instalador", "origin": origem, "backedUp": com_copia, "before": antes.arquivos }))
}

/// Termina o que ficou pela metade (a Medusa foi fechada ou o PC desligou).
pub fn retomar(raiz: &Path) -> Resultado<()> {
    let Some(p) = std::fs::read(guardado(raiz, "pendente.json")).ok().and_then(|d| serde_json::from_slice::<Value>(&d).ok()) else {
        // Parou durante a cópia de segurança: nada do jogo foi mexido, é só a cópia que sobrou.
        if registro(raiz).is_none() {
            descartar(raiz);
        }
        return Ok(());
    };
    if p["mode"] == "automatico" {
        return voltar(raiz, &textos(&p["existing"]), &textos(&p["added"]));
    }
    let arquivos = p["before"].as_array().into_iter().flatten().filter_map(|a| Some((a[0].as_str()?.to_string(), a[1].as_u64()?, a[2].as_f64()?))).collect();
    if registrar_instalador(raiz, &Retrato { arquivos, bytes: 0 }, p["backedUp"] == true, &p["origin"])?.is_none() {
        descartar(raiz);
    }
    Ok(())
}

pub fn mesmo_conteudo(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// Depois do instalador original: descobre o que ele mudou, guarda só as cópias desses arquivos e apaga as outras. Nada, sem
/// mexer em nada, quando nada mudou (desistência ou outra pasta escolhida).
pub fn registrar_instalador(raiz: &Path, antes: &Retrato, com_copia: bool, origem: &Value) -> Resultado<Option<Value>> {
    let depois = tirar_retrato(raiz)?;
    let velhos: HashMap<&str, (u64, f64)> = antes.arquivos.iter().map(|a| (a.0.as_str(), (a.1, a.2))).collect();
    let agora: HashMap<&str, (u64, f64)> = depois.arquivos.iter().map(|a| (a.0.as_str(), (a.1, a.2))).collect();
    let (mut trocados, mut novos): (Vec<&str>, Vec<&str>) = Default::default();
    for (nome, tamanho, quando) in &depois.arquivos {
        match velhos.get(nome.as_str()) {
            None => novos.push(nome),
            Some(v) if v.0 != *tamanho => trocados.push(nome),
            Some(v) if v.1 != *quando && !(com_copia && mesmo_conteudo(&originais(raiz, nome)?, &dentro(raiz, nome)?)?) => trocados.push(nome),
            _ => {}
        }
    }
    // Os apagados pelo instalador também voltam ao desfazer.
    trocados.extend(antes.arquivos.iter().map(|a| a.0.as_str()).filter(|n| !agora.contains_key(n)));
    if trocados.is_empty() && novos.is_empty() {
        return Ok(None);
    }
    if com_copia {
        let ficam: HashSet<&str> = trocados.iter().copied().collect();
        for a in antes.arquivos.iter().filter(|a| !ficam.contains(a.0.as_str())) {
            apagar(&originais(raiz, &a.0)?)?;
        }
        tirar_vazias(&guardado(raiz, "originais"));
    }
    let descrever = |l: Vec<&str>| l.into_iter().map(|n| json!({ "path": n, "after": agora.get(n).map_or(String::new(), |a| assinar(a.0, a.1)) })).collect::<Vec<_>>();
    let r = montar(origem, "instalador", com_copia, descrever(trocados), descrever(novos));
    concluir(raiz, &r)?;
    Ok(Some(r))
}

fn tirar_vazias(pasta: &Path) {
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            tirar_vazias(&e.path());
        }
    }
    let _ = std::fs::remove_dir(pasta);
}

fn arquivos_de<'a>(r: &'a Value, qual: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    r[qual].as_array().into_iter().flatten().map(|f| (f["path"].as_str().unwrap_or(""), f["after"].as_str().unwrap_or("")))
}

/// A tradução ainda está no jogo? Uma atualização do jogo pode ter trocado os arquivos de volta.
pub fn inteira(raiz: &Path, r: &Value) -> bool {
    let mut ha = false;
    for (caminho, depois) in arquivos_de(r, "replaced").chain(arquivos_de(r, "added")).filter(|f| !f.1.is_empty()) {
        ha = true;
        if dentro(raiz, caminho).is_ok_and(|a| assinatura(&a).is_ok_and(|s| s == depois)) {
            return true;
        }
    }
    !ha
}

/// Cada arquivo trocado, ao lado da cópia do original.
pub fn pares_trocados(raiz: &Path, r: &Value) -> Vec<Par> {
    if r["undo"] != true {
        return Vec::new();
    }
    arquivos_de(r, "replaced").filter(|f| !f.1.is_empty()).filter_map(|(c, _)| Some(Par { nome: c.into(), original: originais(raiz, c).ok()?, traduzido: dentro(raiz, c).ok()? })).collect()
}

/// Volta os arquivos originais e tira os que a tradução criou. (restaurados, os que mudaram depois e ficam como estão)
pub fn desfazer(raiz: &Path) -> Resultado<(usize, usize)> {
    let Some(r) = registro(raiz) else { return Ok((0, 0)) };
    if r["undo"] != true {
        return Err(Falha::Texto("Esta tradução foi aplicada sem cópia de segurança".into()));
    }
    let agora = |c: &str| dentro(raiz, c).ok().and_then(|a| assinatura(&a).ok()).unwrap_or_default();
    let (mut voltaram, mut ficaram) = (0, 0);
    for (caminho, depois) in arquivos_de(&r, "replaced") {
        let a = agora(caminho);
        if !a.is_empty() && a != depois {
            ficaram += 1;
            continue;
        }
        copiar_com_data(&originais(raiz, caminho)?, &dentro(raiz, caminho)?)?;
        voltaram += 1;
    }
    let mut pastas: HashSet<PathBuf> = HashSet::new();
    for (caminho, depois) in arquivos_de(&r, "added") {
        if agora(caminho) != depois {
            continue;
        }
        let a = dentro(raiz, caminho)?;
        apagar(&a)?;
        pastas.extend(a.parent().map(PathBuf::from));
    }
    for p in pastas.iter().filter(|p| *p != raiz) {
        let _ = std::fs::remove_dir(p);
    }
    descartar(raiz);
    Ok((voltaram, ficaram))
}
