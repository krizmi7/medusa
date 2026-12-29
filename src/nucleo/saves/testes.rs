//! Refaz em Rust as situações que o motor antigo já viveu (teste-saves/gerar.cjs) e confere que tudo termina igual.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use super::drive::Falha;
use super::sincronizar::*;
use super::wine::{self, Espaco, Pastas};

const TITULO: &str = "Jogo: O Teste?";
const ARQUIVOS: [&str; 7] = [
    "roaming:Jogo/save1.sav",
    "roaming:Jogo/save2.sav",
    "roaming:Jogo/Sub/Ação.dat",
    "documents:My Games/Jogo/perfil.ini",
    "install:saves/slot.sav",
    "install:jogo.cfg",
    "publicDocuments:Steam/RUNE/10/remote/n.sav",
];
const PCS: [(&str, &str); 3] = [("steamuser", "Jogo"), ("Joao", "Outra Pasta/Jogo"), ("steamuser", "Jogos/Jogo 2")];

fn ler(pasta: &Path) -> BTreeMap<String, String> {
    fn andar(p: &Path, base: &Path, s: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            let c = e.path();
            if c.is_dir() {
                andar(&c, base, s);
            } else {
                s.insert(crate::nucleo::util::com_barras(c.strip_prefix(base).unwrap()), String::from_utf8_lossy(&std::fs::read(&c).unwrap()).into_owned());
            }
        }
    }
    let mut s = BTreeMap::new();
    andar(pasta, pasta, &mut s);
    s
}

/// Um Drive de mentira, numa pasta. Falha no pedido de número `falha`.
struct Mentira {
    pasta: PathBuf,
    pedidos: AtomicUsize,
    falha: usize,
}

impl Mentira {
    fn real(&self, p: &str) -> PathBuf {
        p.strip_prefix("nuvem:").map_or_else(|| p.into(), |r| self.pasta.join(r))
    }
    fn vez(&self) -> Result<(), Falha> {
        if self.pedidos.fetch_add(1, Ordering::SeqCst) + 1 == self.falha { Err(Falha { codigo: 1, texto: "Error 500".into() }) } else { Ok(()) }
    }
}

impl Nuvem for Mentira {
    fn listar(&self, pasta: &str, com_subpastas: bool) -> Result<Vec<Entrada>, Falha> {
        self.vez()?;
        let p = self.real(pasta);
        if !p.is_dir() {
            return Err(Falha { codigo: 3, texto: "directory not found".into() });
        }
        let nomes = if com_subpastas { ler(&p).into_keys().collect() } else { wine::nomes(&p) };
        Ok(nomes
            .into_iter()
            .map(|c| {
                let m = p.join(&c).metadata().unwrap();
                Entrada { nome: c.rsplit('/').next().unwrap().into(), caminho: c, bytes: m.len() as i64, quando: crate::nucleo::util::iso(super::localizar::quando(&m)) }
            })
            .collect())
    }
    fn copiar_pasta(&self, de: &str, para: &str) -> Result<(), Falha> {
        self.vez()?;
        let (de, para) = (self.real(de), self.real(para));
        for c in ler(&de).keys() {
            let alvo = para.join(c);
            std::fs::create_dir_all(alvo.parent().unwrap()).unwrap();
            std::fs::copy(de.join(c), alvo).unwrap();
        }
        Ok(())
    }
    fn copiar_arquivo(&self, de: &str, para: &str) -> Result<(), Falha> {
        self.vez()?;
        let para = self.real(para);
        std::fs::create_dir_all(para.parent().unwrap()).unwrap();
        std::fs::copy(self.real(de), para).unwrap();
        Ok(())
    }
}

/// O que há numa versão do Drive, sem o que muda de um PC para outro.
fn conteudo(drive: &Path, id: &str) -> String {
    let mut l: Vec<String> = ler(&drive.join("x/snapshots").join(id))
        .into_iter()
        .filter(|(c, _)| !c.ends_with("mapping.yaml") && !c.ends_with("hydralivre.json"))
        .map(|(c, t)| {
            let de = ["AppData", "Documents", "saves", "jogo.cfg", "Steam"].iter().filter_map(|m| c.find(m)).min().unwrap_or(0);
            format!("{}={t}", &c[de..])
        })
        .collect();
    l.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    json!(l).to_string()
}

fn commits(drive: &Path) -> Vec<String> {
    wine::nomes(&drive.join("x/commits"))
}

fn id(nome: &str) -> String {
    nome.split('_').nth(1).unwrap().into()
}

fn refazer(mundo: &Path, passos: &[Value]) -> Result<usize, String> {
    let _ = std::fs::remove_dir_all(mundo);
    let drive = mundo.join("drive");
    std::fs::create_dir_all(&drive).unwrap();
    let pcs: Vec<(Pastas, PathBuf, PathBuf, PathBuf)> = PCS
        .iter()
        .enumerate()
        .map(|(i, (usuario, jogo))| {
            let pc = mundo.join(format!("pc{i}"));
            let prefixo = pc.join("prefixo");
            std::fs::create_dir_all(prefixo.join("drive_c/users").join(usuario)).unwrap();
            std::fs::create_dir_all(prefixo.join("drive_c/users/Public")).unwrap();
            std::fs::create_dir_all(pc.join(jogo)).unwrap();
            (Pastas::do_prefixo(&prefixo), prefixo, pc.join(jogo), pc.join("saves/jogo-x"))
        })
        .collect();
    let onde = |pc: usize, a: &str| {
        let (tipo, resto) = a.split_once(':').unwrap();
        let p = &pcs[pc].0;
        match tipo {
            "roaming" => p.roaming.join(resto),
            "documents" => p.documentos.join(resto),
            "publicDocuments" => p.publicos.as_ref().unwrap().join(resto),
            _ => pcs[pc].2.join(resto),
        }
    };
    let mut feitos = 0;
    for (n, passo) in passos.iter().enumerate() {
        let pc = passo["pc"].as_u64().unwrap() as usize;
        match passo["faz"].as_str().unwrap() {
            "escreve" => {
                let a = onde(pc, passo["arquivo"].as_str().unwrap());
                std::fs::create_dir_all(a.parent().unwrap()).unwrap();
                std::fs::write(a, passo["texto"].as_str().unwrap()).unwrap();
                continue;
            }
            "apaga" => {
                let _ = std::fs::remove_file(onde(pc, passo["arquivo"].as_str().unwrap()));
                continue;
            }
            _ => {}
        }
        feitos += 1;
        let (pastas, prefixo, jogo, guardados) = &pcs[pc];
        let espaco = Espaco::novo(prefixo);
        let mut raizes = pastas.para_o_pacote(&espaco);
        raizes.push(("install".into(), espaco.no_windows(jogo)));
        let nuvem = Arc::new(Mentira { pasta: drive.clone(), pedidos: AtomicUsize::new(0), falha: passo["falha"].as_u64().unwrap() as usize });
        let (vezes, perguntas) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (etapas, opcoes) = (std::cell::RefCell::new(Vec::new()), std::cell::RefCell::new(Value::Null));
        let revisao = passo["revisao"].as_str().map(|c| commits(&drive).iter().map(|n| id(n)).find(|i| conteudo(&drive, i) == c).ok_or(format!("passo {n}: sem a versão {c}"))).transpose()?;
        let escolha = passo["escolha"].as_str().unwrap();
        let r = sincronizar(&Pedido {
            titulo: TITULO,
            fase: match passo["fase"].as_str().unwrap() {
                "before" => Fase::Antes,
                "after" => Fase::Depois,
                "manual" => Fase::Manual,
                _ => Fase::Restaurar,
            },
            revisao: revisao.as_deref(),
            guardados: guardados.clone(),
            remoto: "nuvem:x".into(),
            nuvem,
            raizes,
            recente: passo["recente"].as_i64().unwrap(),
            fotografar: &|dir, a_mais| {
                let mut l: Vec<PathBuf> = ARQUIVOS.iter().map(|a| onde(pc, a)).filter(|a| a.exists()).collect();
                l.extend(a_mais.iter().cloned());
                wine::escrever_pacote(dir, TITULO, &l, &espaco, None)
            },
            neste_pc: &|c| espaco.neste_pc(c),
            permitir: &|tipo, r| tipo != "install" || r.starts_with("saves"),
            jogo_fechado: &|| Ok(!(passo["abrirNoMeio"] == true && vezes.fetch_add(1, Ordering::SeqCst) >= 1)),
            escolher: &|lista| {
                perguntas.fetch_add(1, Ordering::SeqCst);
                let mut l: Vec<Value> = lista.iter().map(|o| json!([if o["id"] == "local" { "local".into() } else { conteudo(&drive, o["id"].as_str().unwrap()) }, o["files"], o["bytes"]])).collect();
                l.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
                *opcoes.borrow_mut() = json!(l);
                let tem_local = lista.iter().any(|o| o["id"] == "local");
                match escolha {
                    "nada" => None,
                    "local" => tem_local.then(|| "local".into()),
                    e => {
                        let mut ids: Vec<String> = lista.iter().filter(|o| o["id"] != "local").map(|o| o["id"].as_str().unwrap().into()).collect();
                        ids.sort_by_key(|i| conteudo(&drive, i));
                        Some(ids[e[6..].parse::<usize>().unwrap() % ids.len()].clone())
                    }
                }
            },
            progresso: &|_| Value::Null,
            contar: &|e| etapas.borrow_mut().push(e),
        });
        let comparar = |o_que: &str, aqui: Value, la: &Value| if aqui == *la { Ok(()) } else { Err(format!("passo {n} ({} no pc{pc}): {o_que}\n   aqui  {aqui}\n   antes {la}\n   passo {passo}", passo["fase"])) };
        let resultado = match &r {
            Ok(c) => json!(c),
            Err(e) => json!(format!("ERRO {e}")),
        };
        let esperado = if passo["deu"].is_string() { passo["deu"].clone() } else { json!(format!("ERRO {}", passo["erro"].as_str().unwrap())) };
        // As frases dos erros mudaram um pouco; basta que os dois tenham dado erro.
        if r.is_ok() || passo["deu"].is_string() {
            comparar("resultado", resultado, &esperado)?;
        }
        comparar("arquivos do jogo", ARQUIVOS.iter().map(|a| (a.to_string(), std::fs::read_to_string(onde(pc, a)).map_or(Value::Null, Value::String))).collect::<serde_json::Map<_, _>>().into(), &passo["arquivos"])?;
        comparar("perguntas", json!(perguntas.load(Ordering::SeqCst)), &passo["perguntas"])?;
        comparar("opções", opcoes.borrow().clone(), &passo["opcoes"])?;
        // Com uma versão escolhida, o antigo baixava também a atual, sem precisar.
        if r.is_ok() && revisao.is_none() {
            // O antigo às vezes contava duas vezes seguidas a mesma etapa.
            let mut antes: Vec<Value> = passo["etapas"].as_array().unwrap().clone();
            antes.dedup();
            etapas.borrow_mut().dedup();
            comparar("etapas", json!(*etapas.borrow()), &json!(antes))?;
        }
        let nomes = commits(&drive);
        let pais: Vec<&str> = nomes.iter().flat_map(|n| n.split('_').next().unwrap().split('+')).collect();
        let mut pontas: Vec<String> = nomes.iter().map(|n| id(n)).filter(|i| !pais.contains(&i.as_str())).map(|i| conteudo(&drive, &i)).collect();
        pontas.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        comparar("versões no Drive", json!(nomes.len()), &passo["versoes"])?;
        comparar("pontas no Drive", json!(pontas), &passo["pontas"])?;
        let comum = std::fs::read(guardados.join("baseline.json")).map_or(Value::Null, |b| {
            let v: Value = serde_json::from_slice(&b).unwrap();
            json!({ "chaves": v["keys"], "pendente": v["fingerprint"].as_str().unwrap().starts_with("pendente:"), "de": conteudo(&drive, v["id"].as_str().unwrap()), "arquivos": v["files"].as_array().unwrap().len() })
        });
        comparar("última em comum", comum, &passo["comum"])?;
        let restos = wine::nomes(guardados);
        comparar("cópias de recuperação", json!(restos.iter().filter(|n| n.starts_with("recovery-")).count()), &passo["copias"])?;
        if restos.iter().any(|n| n.starts_with("stage-")) {
            return Err(format!("passo {n}: sobrou pasta de trabalho"));
        }
    }
    if std::env::var_os("MEDUSA_GUARDAR").is_none() {
        let _ = std::fs::remove_dir_all(mundo);
    }
    Ok(feitos)
}

#[test]
fn igual_ao_motor_antigo() {
    let raiz = std::env::var("MEDUSA_CASOS").unwrap_or_else(|_| "/saida/casos".into());
    let Ok(casos) = std::fs::read(Path::new(&raiz).join("casos.json")) else {
        eprintln!("sem casos: rode teste-saves/gerar.sh");
        return;
    };
    let casos: Vec<Vec<Value>> = serde_json::from_slice(&casos).unwrap();
    let (mut feitos, mut errados) = (0, 0);
    for (n, passos) in casos.iter().enumerate() {
        match refazer(&Path::new(&raiz).join("rs").join(n.to_string()), passos) {
            Ok(f) => feitos += f,
            Err(e) => {
                errados += 1;
                if errados <= 4 {
                    eprintln!("CASO {n}: {e}");
                }
            }
        }
    }
    eprintln!("{} casos, {feitos} sincronizações iguais, {errados} casos diferentes", casos.len());
    assert_eq!(errados, 0);
}

#[test]
fn acha_os_mesmos_lugares() {
    use super::localizar::{self as l, Jogo, Resultado};
    let raiz = PathBuf::from(std::env::var("MEDUSA_CASOS").unwrap_or_else(|_| "/saida/casos".into()));
    let Ok(casos) = std::fs::read(raiz.join("lugares.json")) else {
        eprintln!("sem casos: rode teste-saves/gerar.sh");
        return;
    };
    let casos: Vec<Value> = serde_json::from_slice(&casos).unwrap();
    let (mut errados, mut agora) = (0, 0);
    for c in &casos {
        let mundo = raiz.join("lugares").join(c["n"].to_string());
        let m = mundo.to_string_lossy().into_owned();
        let certo = |t: &str| t.replace(&m, "@");
        let cortar = |r: Option<Resultado>| {
            r.map_or(Value::Null, |r| {
                json!({
                    "source": r.fonte, "engine": r.motor, "reason": certo(&r.motivo),
                    "specs": r.lugares.iter().map(|x| json!([certo(&x.pasta.to_string_lossy()), x.padrao])).collect::<Vec<_>>(),
                    "files": r.arquivos.iter().map(|a| certo(&a.arquivo.to_string_lossy())).collect::<Vec<_>>(),
                    "globs": l::para_o_ludusavi(&r.lugares).iter().map(|g| certo(g)).collect::<Vec<_>>(),
                })
            })
        };
        let pastas = Pastas::do_prefixo(&mundo.join("prefixo"));
        let jogo = Jogo {
            titulo: c["title"].as_str().unwrap().into(),
            programa: Some(c["exe"].as_str().unwrap().replace('@', &m).into()),
            appids: c["appIds"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().into()).collect(),
        };
        let mut comparar = |o_que: &str, aqui: Value, la: &Value| {
            agora += 1;
            if aqui != *la {
                errados += 1;
                if errados <= 6 {
                    eprintln!("CASO {} ({} em {}): {o_que}\n   aqui  {aqui}\n   antes {la}", c["n"], c["title"], c["exe"]);
                }
            }
        };
        comparar("nomes", json!(l::nomes_do_jogo(&jogo)), &c["nomes"]);
        comparar("detecta", cortar(l::detectar(&jogo, &pastas)), &c["detecta"]);
        comparar("partida", cortar(l::da_partida(&jogo, c["desde"].as_i64().unwrap(), c["ate"].as_i64().unwrap(), &[], &pastas)), &c["partida"]);
        for r in c["refina"].as_array().unwrap() {
            comparar("refina", cortar(l::refinar(Path::new(&r[0].as_str().unwrap().replace('@', &m)), &jogo, &pastas)), &r[1]);
        }
    }
    eprintln!("{} instalações, {agora} respostas, {errados} diferentes", casos.len());
    assert_eq!(errados, 0);
}

/// Com a versão atual do Drive corrompida, uma antiga ainda pode voltar.
#[test]
fn versao_antiga_com_a_atual_corrompida() {
    let mundo = std::env::temp_dir().join(format!("medusa-corrompida-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&mundo);
    let (drive, prefixo) = (mundo.join("drive"), mundo.join("prefixo"));
    let pastas = Pastas::do_prefixo(&prefixo);
    let save = pastas.roaming.join("Jogo/1.sav");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&drive).unwrap();
    let espaco = Espaco::novo(&prefixo);
    let vez = |fase: Fase, revisao: Option<&str>| {
        sincronizar(&Pedido {
            titulo: TITULO,
            fase,
            revisao,
            guardados: mundo.join("guardados"),
            remoto: "nuvem:x".into(),
            nuvem: Arc::new(Mentira { pasta: drive.clone(), pedidos: AtomicUsize::new(0), falha: 0 }),
            raizes: pastas.para_o_pacote(&espaco),
            recente: 0,
            fotografar: &|dir, _| wine::escrever_pacote(dir, TITULO, &[save.clone()], &espaco, None),
            neste_pc: &|c| espaco.neste_pc(c),
            permitir: &|_, _| true,
            jogo_fechado: &|| Ok(true),
            escolher: &|_| None,
            progresso: &|_| Value::Null,
            contar: &|_| (),
        })
    };
    std::fs::write(&save, "um").unwrap();
    assert_eq!(vez(Fase::Depois, None), Ok("enviado"));
    let primeira = id(&commits(&drive)[0]);
    std::fs::write(&save, "dois").unwrap();
    assert_eq!(vez(Fase::Depois, None), Ok("enviado"));
    let atual = commits(&drive).iter().map(|n| id(n)).find(|i| *i != primeira).unwrap();
    let estragado = ler(&drive.join("x/snapshots").join(&atual)).into_keys().find(|c| c.ends_with("1.sav")).unwrap();
    std::fs::write(drive.join("x/snapshots").join(&atual).join(estragado), "").unwrap();
    // A corrompida nunca é aplicada; a antiga volta e vira a atual.
    assert!(vez(Fase::Restaurar, None).is_err());
    assert_eq!(std::fs::read_to_string(&save).unwrap(), "dois");
    assert_eq!(vez(Fase::Restaurar, Some(&primeira)), Ok("restaurado"));
    assert_eq!(std::fs::read_to_string(&save).unwrap(), "um");
    assert_eq!((commits(&drive).len(), vez(Fase::Antes, None)), (3, Ok("em-dia")));
    let _ = std::fs::remove_dir_all(mundo);
}
