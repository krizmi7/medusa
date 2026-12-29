//! O coração da sincronização: compara o save deste PC, o do Drive e o último que os dois tiveram em comum, e decide o que
//! enviar, o que aplicar e quando perguntar. As mesmas regras de libre/cloud.cjs, com o mesmo formato no Drive.
//!
//! Regras que nunca mudam: nada é enviado sem ser conferido depois; nada deste PC é trocado sem uma cópia de recuperação;
//! versões do Drive nunca são apagadas; na dúvida, pergunta ou não faz nada.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{json, Value};

use super::arquivos::{self, aplicar, chaves, digital, hash_da_pasta, planejar, Arquivo, Chaves, Pacote};
use super::drive::Falha;
use super::wine::Raizes;
use crate::nucleo::util;

/// Um arquivo no Drive.
#[derive(Clone, Debug)]
pub struct Entrada {
    /// A partir da pasta listada.
    pub caminho: String,
    pub nome: String,
    pub bytes: i64,
    pub quando: String,
}

pub trait Nuvem: Send + Sync {
    fn listar(&self, pasta: &str, com_subpastas: bool) -> Result<Vec<Entrada>, Falha>;
    fn copiar_pasta(&self, de: &str, para: &str) -> Result<(), Falha>;
    fn copiar_arquivo(&self, de: &str, para: &str) -> Result<(), Falha>;
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fase {
    Antes,
    Depois,
    /// O botão "Sincronizar".
    Manual,
    /// O botão "Restaurar".
    Restaurar,
}

/// Depois de uma sincronização deste PC, por este tempo não se pergunta de novo ao Drive antes de jogar.
pub const RECENTE: i64 = 2 * 60 * 1000;

pub struct Pedido<'a> {
    pub titulo: &'a str,
    pub fase: Fase,
    /// Uma versão escolhida do histórico, que vira a atual.
    pub revisao: Option<&'a str>,
    /// Pasta deste jogo neste PC (última versão em comum e cópias de recuperação).
    pub guardados: PathBuf,
    /// Pasta deste jogo no Drive.
    pub remoto: String,
    pub nuvem: Arc<dyn Nuvem>,
    pub raizes: Raizes,
    pub recente: i64,
    /// Escreve o pacote com os saves de agora e estes arquivos a mais. Devolve se havia algum.
    pub fotografar: &'a dyn Fn(&Path, &[PathBuf]) -> Result<bool, String>,
    pub neste_pc: &'a dyn Fn(&str) -> Result<PathBuf, String>,
    pub permitir: &'a dyn Fn(&str, &str) -> bool,
    pub jogo_fechado: &'a dyn Fn() -> Result<bool, String>,
    /// Pergunta qual versão vale. Nada: "decidir depois".
    pub escolher: &'a dyn Fn(Vec<Value>) -> Option<String>,
    /// Quanto do jogo foi feito neste save, quando dá para saber: [(cópia, caminho original)].
    pub progresso: &'a dyn Fn(&[(PathBuf, String)]) -> Value,
    pub contar: &'a dyn Fn(&'static str),
}

// ---- o histórico ----

#[derive(Clone, Debug, PartialEq)]
pub struct Versao {
    pub id: String,
    hash: String,
    pub antes: Vec<String>,
    pub quando: Option<String>,
}

pub struct Historico {
    versoes: HashMap<String, Versao>,
    /// As que não têm outra depois. Mais de uma: dois PCs seguiram caminhos diferentes.
    pub pontas: Vec<Versao>,
}

static NOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(root|[0-9a-f]{32}(?:\+[0-9a-f]{32})*)_([0-9a-f]{32})_([0-9a-f]{64})\.ok$").unwrap());

pub fn historico<'a>(nomes: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Historico, String> {
    let mut versoes: HashMap<String, Versao> = HashMap::new();
    let mut vistos = HashSet::new();
    for (nome, quando) in nomes.filter(|(n, _)| !n.is_empty()) {
        if !vistos.insert(nome) {
            continue;
        }
        let c = NOME.captures(nome).ok_or("Histórico de saves inválido no Drive.")?;
        let antes = if &c[1] == "root" { Vec::new() } else { c[1].split('+').map(String::from).collect() };
        let v = Versao { id: c[2].into(), hash: c[3].into(), antes, quando: Some(quando).filter(|q| !q.is_empty()).map(String::from) };
        if versoes.insert(c[2].into(), v).is_some() {
            return Err("Histórico de saves inválido no Drive.".into());
        }
    }
    // Tira, uma a uma, as que já têm todas as anteriores conferidas. Se sobrar alguma, falta um pedaço ou há uma volta.
    let quebrado = || "O histórico de saves do Drive está incompleto ou corrompido.".to_string();
    let anteriores: HashSet<&String> = versoes.values().flat_map(|v| &v.antes).collect();
    if anteriores.iter().any(|a| !versoes.contains_key(*a)) {
        return Err(quebrado());
    }
    let mut faltam: HashMap<&String, usize> = versoes.values().map(|v| (&v.id, v.antes.iter().collect::<HashSet<_>>().len())).collect();
    let mut depois: HashMap<&String, Vec<&String>> = HashMap::new();
    for v in versoes.values() {
        for a in v.antes.iter().collect::<HashSet<_>>() {
            depois.entry(a).or_default().push(&v.id);
        }
    }
    let mut fila: Vec<&String> = faltam.iter().filter(|(_, n)| **n == 0).map(|(i, _)| *i).collect();
    let mut conferidas = 0;
    while let Some(id) = fila.pop() {
        conferidas += 1;
        for d in depois.get(id).into_iter().flatten() {
            let n = faltam.get_mut(*d).unwrap();
            *n -= 1;
            if *n == 0 {
                fila.push(d);
            }
        }
    }
    if conferidas != versoes.len() {
        return Err(quebrado());
    }
    let mut pontas: Vec<Versao> = versoes.values().filter(|v| !anteriores.contains(&v.id)).cloned().collect();
    pontas.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Historico { versoes, pontas })
}

fn ler_historico(nuvem: &dyn Nuvem, remoto: &str) -> Result<Historico, String> {
    let lista = match nuvem.listar(&format!("{remoto}/commits"), false) {
        Ok(l) => l,
        Err(f) if f.codigo == 3 => Vec::new(),
        Err(f) => return Err(f.into()),
    };
    historico(lista.iter().map(|e| (e.nome.as_str(), e.quando.as_str())))
}

// ---- uma sincronização ----

/// Uma de cada vez por jogo.
static TRANCAS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);

pub fn sincronizar(p: &Pedido) -> Result<&'static str, String> {
    if p.revisao.is_some_and(|r| p.fase != Fase::Restaurar || !e_codigo(r)) {
        return Err("Versão do Drive inválida.".into());
    }
    let tranca = TRANCAS.lock().unwrap().get_or_insert_default().entry(p.guardados.clone()).or_default().clone();
    let _vez = tranca.lock().unwrap_or_else(|e| e.into_inner());
    if !(p.jogo_fechado)()? {
        return Err("Feche o jogo antes de sincronizar o save.".into());
    }
    // Sobras de uma vez em que a Medusa foi derrubada no meio.
    for nome in super::wine::nomes(&p.guardados).iter().filter(|n| n.starts_with("stage-")) {
        let _ = std::fs::remove_dir_all(p.guardados.join(nome));
    }
    let trabalho = p.guardados.join(format!("stage-{}", util::codigo_novo()));
    std::fs::create_dir_all(&trabalho).map_err(|e| format!("Não foi possível criar a pasta de saves: {e}"))?;
    let pacote = trabalho.join("local");
    let mut vez = Vez { p, trabalho: trabalho.clone(), pacote: pacote.clone(), atual: Pacote::default(), conferido_em: 0, baixadas: HashMap::new() };
    let r = vez.fazer();
    // Antes e depois de jogar, o save daqui não foi mexido e a Medusa tenta de novo: uma cópia por tentativa só encheria o disco.
    if r.is_err() && matches!(p.fase, Fase::Manual | Fase::Restaurar) && pacote.exists() {
        let _ = crate::so::renomear(&pacote, p.guardados.join(format!("recovery-{}", util::codigo_novo())));
    }
    let _ = std::fs::remove_dir_all(&trabalho);
    r
}

fn e_codigo(t: &str) -> bool {
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A última versão que este PC e o Drive tiveram em comum.
#[derive(Clone, Default)]
struct Comum {
    id: Option<String>,
    digital: Option<String>,
    arquivos: Option<Vec<String>>,
    chaves: Option<Chaves>,
}

impl Comum {
    fn pendente(&self) -> bool {
        self.digital.as_deref().is_some_and(|d| d.starts_with("pendente:"))
    }
}

struct Baixada {
    pasta: PathBuf,
    pacote: Pacote,
}

struct Vez<'a> {
    p: &'a Pedido<'a>,
    trabalho: PathBuf,
    /// O save deste PC, como estava no começo.
    pacote: PathBuf,
    /// Os arquivos que estão no jogo agora.
    atual: Pacote,
    conferido_em: i64,
    baixadas: HashMap<String, Rc<Baixada>>,
}

fn nomes(p: &Pacote) -> Vec<String> {
    let mut l: Vec<String> = p.arquivos.iter().map(|a| a.original.to_lowercase()).collect();
    l.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    l
}

fn copiar_tudo(de: &Path, para: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(para)?;
    for e in std::fs::read_dir(de)? {
        let e = e?;
        if e.file_type()?.is_dir() { copiar_tudo(&e.path(), &para.join(e.file_name()))? } else { std::fs::copy(e.path(), para.join(e.file_name())).map(|_| ())? }
    }
    Ok(())
}

fn erro(e: std::io::Error) -> String {
    e.to_string()
}

/// O que mudou de um para o outro: chave → como ficou (nada = sumiu).
fn mudancas(de: &Chaves, para: &Chaves) -> BTreeMap<String, Option<String>> {
    let todas: BTreeSet<&String> = de.keys().chain(para.keys()).collect();
    todas.into_iter().filter(|c| de.get(*c) != para.get(*c)).map(|c| (c.clone(), para.get(c).cloned())).collect()
}

impl Vez<'_> {
    fn marca(&self) -> PathBuf {
        self.p.guardados.join("baseline.json")
    }

    fn ler_comum(&mut self) -> Result<Option<Comum>, String> {
        let texto = match std::fs::read_to_string(self.marca()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let v: Value = serde_json::from_str(&texto).map_err(|_| "O registro da última sincronização está ilegível.")?;
        self.conferido_em = v["checkedAt"].as_f64().unwrap_or(0.0) as i64;
        Ok(Some(Comum {
            id: v["id"].as_str().map(String::from),
            digital: v["fingerprint"].as_str().map(String::from),
            arquivos: v["files"].as_array().map(|l| l.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
            chaves: v["keys"].as_object().map(|m| m.iter().filter_map(|(c, h)| Some((c.clone(), h.as_str()?.to_string()))).collect()),
        }))
    }

    fn lembrar(&mut self, id: &str, digital: &str, com: Option<&Chaves>, conferiu: bool) -> Result<(), String> {
        let quando = if conferiu { util::agora_ms() } else { self.conferido_em };
        let daqui = chaves(&self.atual.arquivos, Some(&self.p.raizes));
        let v = json!({ "id": id, "fingerprint": digital, "files": nomes(&self.atual), "keys": com.unwrap_or(&daqui), "version": 2, "checkedAt": quando });
        util::gravar_arquivo(&self.marca(), v.to_string().as_bytes()).map_err(erro)?;
        self.conferido_em = quando;
        Ok(())
    }

    fn fotografar(&self, pasta: &Path, a_mais: &[String]) -> Result<Pacote, String> {
        let a_mais = a_mais.iter().map(|a| (self.p.neste_pc)(a)).collect::<Result<Vec<_>, _>>()?;
        std::fs::create_dir_all(pasta).map_err(erro)?;
        if (self.p.fotografar)(pasta, &a_mais)? { arquivos::ler_pacote(pasta, self.p.titulo) } else { Ok(Pacote::default()) }
    }

    /// Baixa, contando à pessoa que isso está acontecendo.
    fn trazer(&mut self, v: &Versao) -> Result<Rc<Baixada>, String> {
        if !self.baixadas.contains_key(&v.id) {
            (self.p.contar)("download");
        }
        self.baixar(v)
    }

    fn baixar(&mut self, v: &Versao) -> Result<Rc<Baixada>, String> {
        if let Some(b) = self.baixadas.get(&v.id) {
            return Ok(b.clone());
        }
        let pasta = self.trabalho.join(&v.id);
        self.p.nuvem.copiar_pasta(&format!("{}/snapshots/{}", self.p.remoto, v.id), &pasta.to_string_lossy())?;
        if !pasta.is_dir() || hash_da_pasta(&pasta)? != v.hash {
            return Err("Backup remoto incompleto ou corrompido.".into());
        }
        let b = Rc::new(Baixada { pacote: arquivos::ler_pacote(&pasta, self.p.titulo)?, pasta });
        self.baixadas.insert(v.id.clone(), b.clone());
        Ok(b)
    }

    /// Resumo de uma versão, para a tela de escolha.
    fn descrever(&self, id: &str, lista: &[Arquivo], quando: Option<&str>) -> Value {
        let bytes: u64 = lista.iter().filter_map(|a| std::fs::metadata(&a.fonte).ok()).map(|m| m.len()).sum();
        let mais_novo = lista.iter().filter_map(|a| std::fs::metadata((self.p.neste_pc)(&a.original).ok()?).ok()).map(|m| super::localizar::quando(&m)).max();
        let quando = quando.map(String::from).or_else(|| mais_novo.filter(|q| *q > 0).map(util::iso));
        let copias: Vec<(PathBuf, String)> = lista.iter().map(|a| (a.fonte.clone(), a.original.clone())).collect();
        json!({ "id": id, "files": lista.len(), "bytes": bytes, "date": quando, "progress": (self.p.progresso)(&copias) })
    }

    /// Envia como versão nova. Só depois de conferir no Drive que chegou tudo, com o mesmo tamanho, ela entra no histórico.
    fn enviar(&mut self, pasta: &Path, antes: &[Versao], digital: &str) -> Result<(), String> {
        let id = util::codigo_novo().replace('-', "");
        let de_onde = if antes.is_empty() { "root".to_string() } else { antes.iter().map(|v| v.id.as_str()).collect::<Vec<_>>().join("+") };
        let registro = format!("{de_onde}_{id}_{}.ok", hash_da_pasta(pasta)?);
        if registro.len() > 240 {
            return Err("Há muitas versões em conflito para resolver de uma vez.".into());
        }
        let alvo = format!("{}/snapshots/{id}", self.p.remoto);
        (self.p.contar)("upload");
        self.p.nuvem.copiar_pasta(&pasta.to_string_lossy(), &alvo)?;
        (self.p.contar)("verify");
        let mut daqui: BTreeMap<String, i64> = BTreeMap::new();
        fn andar(raiz: &Path, pasta: &Path, daqui: &mut BTreeMap<String, i64>) -> std::io::Result<()> {
            for e in std::fs::read_dir(pasta)? {
                let p = e?.path();
                if p.is_dir() {
                    andar(raiz, &p, daqui)?;
                } else {
                    daqui.insert(crate::nucleo::util::com_barras(p.strip_prefix(raiz).unwrap_or(&p)), p.metadata()?.len() as i64);
                }
            }
            Ok(())
        }
        andar(pasta, pasta, &mut daqui).map_err(erro)?;
        let la = self.p.nuvem.listar(&alvo, true)?;
        let falta = daqui.iter().find(|(nome, bytes)| !la.iter().any(|e| e.caminho == **nome && e.bytes == **bytes));
        if falta.is_some() || la.len() != daqui.len() {
            return Err(format!("O envio ao Google Drive ficou incompleto ({}). Nada foi marcado como enviado.", falta.map_or("arquivos a mais", |(n, _)| n)));
        }
        let vazio = self.trabalho.join(&registro);
        std::fs::write(&vazio, "").map_err(erro)?;
        self.p.nuvem.copiar_arquivo(&vazio.to_string_lossy(), &format!("{}/commits/{registro}", self.p.remoto))?;
        self.lembrar(&id, digital, None, true)
    }

    fn planejar(&self, pacote: &Pacote, existentes: &HashSet<String>) -> Result<Pacote, String> {
        planejar(pacote, &self.p.raizes, self.p.permitir, existentes)
    }

    /// Aplica no jogo e confere que o save lido depois é o que devia. Devolve a digital de como ficou.
    fn aplicar(&mut self, plano: &Pacote, local: &Pacote) -> Result<String, String> {
        (self.p.contar)("apply");
        let guarda = self.p.guardados.join(format!("recovery-{}", util::codigo_novo()));
        if self.pacote.exists() {
            copiar_tudo(&self.pacote, &guarda.join("backup-ludusavi")).map_err(erro)?;
        }
        let conferida = self.trabalho.join("verified");
        let alvos: Vec<String> = plano.arquivos.iter().map(|a| a.destino.clone()).collect();
        let mut depois = None;
        let r = aplicar(
            plano,
            local,
            &guarda,
            self.p.jogo_fechado,
            &mut || {
                let agora = self.fotografar(&conferida, &alvos)?;
                let tem: HashMap<String, &str> = agora.arquivos.iter().map(|a| (a.original.to_lowercase(), a.hash.as_str())).collect();
                if plano.arquivos.iter().any(|a| tem.get(&a.destino.to_lowercase()) != Some(&a.hash.as_str())) {
                    return Err("O save aplicado não foi reconhecido no destino.".into());
                }
                let d = digital(&agora);
                depois = Some(agora);
                Ok(d)
            },
            self.p.neste_pc,
        )?;
        self.atual = depois.unwrap_or_default();
        Ok(r)
    }

    fn fazer(&mut self) -> Result<&'static str, String> {
        let p = self.p;
        let comum = self.ler_comum()?;
        // Antes de jogar, a consulta ao Drive corre junto com a leitura do save daqui.
        let pedir_historico = || {
            let (nuvem, remoto) = (p.nuvem.clone(), p.remoto.clone());
            let (diz, espera) = std::sync::mpsc::channel();
            std::thread::spawn(move || diz.send(ler_historico(&*nuvem, &remoto)));
            espera
        };
        let consulta = (p.fase != Fase::Depois).then(pedir_historico);
        (p.contar)("local");
        let local = self.fotografar(&self.pacote.clone(), &[])?;
        let digital_daqui = digital(&local);
        self.atual = local.clone();
        let tem_save = !local.arquivos.is_empty() || local.registro.is_some();
        if tem_save {
            let raizes: serde_json::Map<String, Value> = p.raizes.iter().map(|(n, c)| (n.clone(), json!(c))).collect();
            let dados = json!({ "version": 1, "title": p.titulo, "roots": raizes });
            std::fs::write(self.pacote.join("hydralivre.json"), dados.to_string()).map_err(erro)?;
        }
        let igual_ao_comum = comum.as_ref().is_some_and(|c| c.digital.as_deref() == Some(&digital_daqui));
        const SUMIU: &str = "O histórico remoto desapareceu. Reconecte a conta que contém o backup.";
        let pacote = self.pacote.clone();

        // ---- ao fechar o jogo: só envia o que mudou neste PC ----
        if p.fase == Fase::Depois {
            if !tem_save {
                return Ok("sem-save");
            }
            if igual_ao_comum {
                return Ok("em-dia");
            }
            if let Some((c, antes)) = comum.as_ref().and_then(|c| Some((c, c.chaves.as_ref()?))).filter(|(c, _)| !c.pendente()) {
                let agora = chaves(&local.arquivos, Some(&p.raizes));
                // Arquivo que sumiu da pasta do jogo (atualização, troca do .exe) não conta como mudança de save.
                if mudancas(antes, &agora).iter().all(|(chave, v)| v.is_none() && chave.starts_with("install:")) {
                    self.lembrar(c.id.as_deref().unwrap_or(""), &digital_daqui, None, false)?;
                    return Ok("em-dia");
                }
            }
            (p.contar)("drive");
            let h = ler_historico(&*p.nuvem, &p.remoto)?;
            if h.pontas.is_empty() {
                if comum.is_some() {
                    return Err(SUMIU.into());
                }
                self.enviar(&pacote, &[], &digital_daqui)?;
                return Ok("enviado");
            }
            // O Drive continua na versão que este PC conhece: envia por cima dela.
            if h.pontas.len() == 1 && comum.as_ref().is_some_and(|c| c.id.as_ref() == Some(&h.pontas[0].id)) {
                self.enviar(&pacote, &h.pontas, &digital_daqui)?;
                return Ok("enviado");
            }
            // Outro PC enviou uma versão enquanto este jogava: o save daqui fica como está, e os dois se juntam na próxima abertura.
            return Ok("remoto-novo");
        }

        // ---- antes de jogar: confirmação rápida ----
        // O save é exatamente o último sincronizado, há pouco. Se outro PC enviou algo nesse intervalo, nada se perde: ao
        // fechar, a versão nova é vista e não é trocada.
        if p.fase == Fase::Antes && tem_save && igual_ao_comum && comum.as_ref().is_some_and(|c| !c.pendente()) && util::agora_ms() - self.conferido_em < p.recente {
            (p.contar)("compare");
            return Ok("em-dia");
        }
        (p.contar)("drive");
        let h = consulta.unwrap().recv().map_err(|_| "A consulta ao Google Drive parou.".to_string())??;
        let escolhida = match p.revisao {
            Some(r) => Some(h.versoes.get(r).cloned().ok_or("Essa versão não existe mais no Google Drive.")?),
            None => None,
        };
        let pontas = h.pontas;
        if pontas.is_empty() {
            return match p.fase {
                Fase::Restaurar => Ok("sem-backup"),
                _ if !tem_save => Ok("sem-save"),
                _ if comum.is_some() => Err(SUMIU.into()),
                Fase::Antes => Ok("local"),
                _ => {
                    self.enviar(&pacote, &[], &digital_daqui)?;
                    Ok("enviado")
                }
            };
        }
        let ponta = if let [v] = &pontas[..] { Some(v.clone()) } else { None };
        let existentes: HashSet<String> = local.arquivos.iter().map(|a| a.original.to_lowercase()).collect();
        let id_comum = comum.as_ref().and_then(|c| c.id.clone());

        // ---- comparação arquivo a arquivo, contra a última versão em comum ----
        // Só há conflito quando o MESMO arquivo mudou de formas diferentes aqui e no Drive.
        if let (Some(ponta), Some(id), true) = (&ponta, &id_comum, tem_save && p.fase != Fase::Restaurar) {
            let mut base = comum.as_ref().and_then(|c| c.chaves.clone());
            if base.is_none() && *id == ponta.id {
                let b = self.trazer(ponta)?;
                base = Some(chaves(&b.pacote.arquivos, b.pacote.raizes.as_ref()));
            }
            if let Some(base) = base {
                let daqui = chaves(&local.arquivos, Some(&p.raizes));
                let mut mudou_aqui = mudancas(&base, &daqui);
                mudou_aqui.retain(|c, v| v.is_some() || !c.starts_with("install:"));
                let (mut la, mut mudou_la) = (base.clone(), BTreeMap::new());
                if ponta.id != *id {
                    let b = self.trazer(ponta)?;
                    la = chaves(&b.pacote.arquivos, b.pacote.raizes.as_ref());
                    mudou_la = mudancas(&base, &la);
                }
                (p.contar)("compare");
                if mudou_aqui.iter().all(|(c, v)| mudou_la.get(c).is_none_or(|x| x == v)) {
                    if !mudou_la.is_empty() {
                        let quais = mudou_la.into_keys().collect();
                        return self.aplicar_so(ponta, quais, if mudou_aqui.is_empty() { "restaurado" } else { "mesclado" }, !mudou_aqui.is_empty(), &local, &existentes, &la, &daqui, &digital_daqui);
                    }
                    if mudou_aqui.is_empty() {
                        self.lembrar(&ponta.id, &digital_daqui, Some(&daqui), true)?;
                        return Ok("em-dia");
                    }
                    if p.fase == Fase::Manual {
                        self.enviar(&pacote, &pontas, &digital_daqui)?;
                        return Ok("enviado");
                    }
                    // Antes de jogar: só volta o que sumiu deste PC.
                    let sumiram: BTreeSet<String> = mudou_aqui.iter().filter(|(_, v)| v.is_none()).map(|(c, _)| c.clone()).collect();
                    if sumiram.is_empty() {
                        return Ok("local-novo");
                    }
                    let sobra = mudou_aqui.len() > sumiram.len();
                    return self.aplicar_so(ponta, sumiram, "restaurado", sobra, &local, &existentes, &la, &daqui, &digital_daqui);
                }
                // Conflito de verdade: segue para a escolha.
            }
        }

        let ponta_comum = ponta.as_ref().is_some_and(|v| Some(&v.id) == id_comum.as_ref());
        if let (true, Some(ponta), Some(c)) = (p.fase != Fase::Restaurar && ponta_comum && tem_save, &ponta, comum.as_ref().filter(|c| c.digital.is_some())) {
            if igual_ao_comum {
                self.lembrar(&ponta.id, &digital_daqui, c.chaves.as_ref(), true)?;
                return Ok("em-dia");
            }
            if p.fase == Fase::Manual {
                self.enviar(&pacote, &pontas, &digital_daqui)?;
                return Ok("enviado");
            }
            // Só o save daqui mudou desde o último envio e nenhum arquivo sumiu: ele é o mais novo.
            let agora = nomes(&local);
            if c.arquivos.as_ref().is_some_and(|l| l.iter().all(|n| agora.contains(n))) {
                return Ok("local-novo");
            }
        }

        let mut chegou = None;
        // Escolhida outra versão, a atual não importa: ela pode até estar corrompida, e é aí que uma antiga faz falta.
        if let (Some(ponta), None) = (&ponta, &escolhida) {
            chegou = Some(self.trazer(ponta)?);
        }
        (p.contar)("compare");
        // Um destino que não vale só importa se for mesmo restaurar.
        let plano = chegou.as_ref().and_then(|b| self.planejar(&b.pacote, &existentes).ok());
        if let (None, Some(ponta), Some(plano)) = (p.revisao, &ponta, &plano) {
            if digital(plano) == digital_daqui {
                self.lembrar(&ponta.id, &digital_daqui, None, true)?;
                return Ok("em-dia");
            }
        }
        let mut igual = igual_ao_comum;
        if let (Some(id), None) = (&id_comum, comum.as_ref().and_then(|c| c.digital.as_ref())) {
            igual = e_codigo(id) && arquivos::ler_pacote(&p.guardados.join("copies").join(id), p.titulo).is_ok_and(|c| digital(&c) == digital_daqui);
            if let (true, true, Some(ponta)) = (igual, p.fase != Fase::Restaurar && ponta_comum, &ponta) {
                self.lembrar(&ponta.id, &digital_daqui, None, true)?;
                return Ok("em-dia");
            }
        }
        // Só faltam arquivos aqui, e os que ficaram são iguais aos do Drive: perda, não escolha.
        let so_faltam = ponta_comum
            && plano.as_ref().is_some_and(|pl| {
                let la: HashMap<String, &str> = pl.arquivos.iter().map(|a| (a.destino.to_lowercase(), a.hash.as_str())).collect();
                local.registro == pl.registro && local.arquivos.len() < la.len() && local.arquivos.iter().all(|a| la.get(&a.original.to_lowercase()) == Some(&a.hash.as_str()))
            });
        let diferentes = ponta.is_none() || tem_save && !igual && !so_faltam;
        let mut vale = escolhida.clone().or(ponta.clone());
        if escolhida.is_none() && if p.fase == Fase::Restaurar { ponta.is_none() } else { diferentes } {
            let daqui = tem_save && p.fase != Fase::Restaurar;
            let mut opcoes = Vec::new();
            if daqui {
                opcoes.push(self.descrever("local", &local.arquivos, None));
            }
            for v in &pontas {
                let b = self.baixar(v)?;
                opcoes.push(self.descrever(&v.id, &b.pacote.arquivos, v.quando.as_deref()));
            }
            let Some(resposta) = (p.escolher)(opcoes) else { return Ok("adiado") };
            let agora = ler_historico(&*p.nuvem, &p.remoto)?;
            if agora.pontas.iter().map(|v| &v.id).ne(pontas.iter().map(|v| &v.id)) {
                return Err("O Drive mudou enquanto a escolha estava aberta. Tente novamente.".into());
            }
            let de_novo = self.fotografar(&self.trabalho.join("confirm"), &[])?;
            if !(p.jogo_fechado)()? || digital(&de_novo) != digital_daqui {
                return Err("O jogo ou o save local mudou enquanto a escolha estava aberta.".into());
            }
            if resposta == "local" {
                if !daqui {
                    return Err("Não há save local para enviar.".into());
                }
                self.enviar(&pacote, &pontas, &digital_daqui)?;
                return Ok("enviado");
            }
            vale = Some(pontas.iter().find(|v| v.id == resposta).cloned().ok_or("Versão do Drive inválida.")?);
        }
        let vale = vale.ok_or("Versão do Drive inválida.")?;
        if Some(&vale.id) != ponta.as_ref().map(|v| &v.id) {
            (p.contar)("download");
        }
        let baixada = self.baixar(&vale)?;
        let plano = self.planejar(&baixada.pacote, &existentes)?;
        let depois = self.aplicar(&plano, &local)?;
        // Uma versão que não é a atual (conflito resolvido, ou uma antiga escolhida) vira a nova atual, sem apagar as outras.
        let vira_atual = if escolhida.is_some() { !(pontas.len() == 1 && pontas[0].id == vale.id) } else { pontas.len() > 1 && p.fase != Fase::Restaurar };
        if vira_atual {
            self.enviar(&baixada.pasta, &pontas, &depois)?;
        } else {
            self.lembrar(&vale.id, &depois, None, true)?;
        }
        Ok(if plano.registro.is_some() { "restaurado-arquivos" } else { "restaurado" })
    }

    /// Aplica do Drive só estes arquivos. Nada deste PC é apagado.
    #[allow(clippy::too_many_arguments)]
    fn aplicar_so(
        &mut self,
        ponta: &Versao,
        quais: BTreeSet<String>,
        situacao: &'static str,
        sobra_daqui: bool,
        local: &Pacote,
        existentes: &HashSet<String>,
        la: &Chaves,
        daqui: &Chaves,
        digital_daqui: &str,
    ) -> Result<&'static str, String> {
        let b = self.trazer(ponta)?;
        let mut parte = b.pacote.clone();
        parte.arquivos.retain(|a| quais.contains(chaves(std::slice::from_ref(a), b.pacote.raizes.as_ref()).keys().next().unwrap()));
        // Com mudanças daqui ainda por enviar, a versão em comum é a do Drive: ao fechar o jogo, o save já juntado é enviado.
        let pendente = format!("pendente:{}", ponta.id);
        if parte.arquivos.is_empty() {
            self.lembrar(&ponta.id, if sobra_daqui { &pendente } else { digital_daqui }, Some(if sobra_daqui { la } else { daqui }), true)?;
            return Ok(if sobra_daqui { "local-novo" } else { "em-dia" });
        }
        let mut plano = self.planejar(&parte, existentes)?;
        plano.registro = None;
        let depois = self.aplicar(&plano, local)?;
        if sobra_daqui {
            self.lembrar(&ponta.id, &pendente, Some(la), true)?;
        } else {
            self.lembrar(&ponta.id, &depois, None, true)?;
        }
        Ok(situacao)
    }
}
