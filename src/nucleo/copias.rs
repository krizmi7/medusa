//! Cópias de segurança num arquivo só (.tar.gz): os dados da Medusa, as imagens e as cópias locais dos saves.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::{json, Value};

use super::saves::{self, locais};
use super::{banco, tempo, util};
use crate::motor::{motor, perguntar, registrar, Motor};
use crate::sistema;

const BANCO: &str = "hydra-db";
const SAVES: &str = "Backups";
/// O banco que veio de uma cópia entra no lugar do atual quando a Medusa abre, antes de alguém usá-lo.
const A_RESTAURAR: &str = "hydra-db-para-restaurar";

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}
fn dados() -> &'static Path {
    &motor().pastas.dados
}
fn erro(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Uma pasta provisória na pasta de dados, apagada no fim.
struct Etapa(PathBuf);
impl Etapa {
    fn nova(em: &Path) -> Result<Etapa, String> {
        let p = em.join(format!(".copia-{}", util::codigo_novo()));
        std::fs::create_dir_all(&p).map_err(erro)?;
        Ok(Etapa(p))
    }
}
impl Drop for Etapa {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compactar(destino: &Path, partes: &[(PathBuf, String)]) -> Result<(), String> {
    let parcial = destino.with_file_name(format!("{}.parcial", destino.file_name().unwrap_or_default().to_string_lossy()));
    let fazer = || -> std::io::Result<()> {
        let arquivo = std::io::BufWriter::new(std::fs::File::create(&parcial)?);
        let mut tar = tar::Builder::new(GzEncoder::new(arquivo, flate2::Compression::default()));
        tar.follow_symlinks(false);
        for (de, nome) in partes {
            tar.append_dir_all(nome, de)?;
        }
        std::io::Write::flush(&mut tar.into_inner()?.finish()?)?;
        crate::so::renomear(&parcial, destino)
    };
    let r = fazer();
    let _ = std::fs::remove_file(&parcial);
    r.map_err(|e| format!("O arquivo não foi criado: {e}"))
}

fn ler(arquivo: &str) -> Result<tar::Archive<GzDecoder<std::io::BufReader<std::fs::File>>>, String> {
    Ok(tar::Archive::new(GzDecoder::new(std::io::BufReader::new(std::fs::File::open(arquivo).map_err(erro)?))))
}

/// Traz do arquivo só o que `quer` aceitar. O `tar` nunca escreve fora de `para`.
fn extrair(arquivo: &str, para: &Path, quer: impl Fn(&str) -> bool) -> Result<usize, String> {
    let mut quantos = 0;
    for e in ler(arquivo)?.entries().map_err(erro)? {
        let mut e = e.map_err(erro)?;
        let nome = e.path().map_err(erro)?.to_string_lossy().trim_start_matches("./").replace('\\', "/");
        if quer(&nome) && e.unpack_in(para).map_err(erro)? {
            quantos += 1;
        }
    }
    Ok(quantos)
}

fn salvar_como(nome: String) -> Option<PathBuf> {
    let r = sistema::salvar(&json!({ "defaultPath": nome, "filters": [{ "name": "Arquivo", "extensions": ["tar.gz", "tgz"] }] }));
    let p = r["filePath"].as_str().filter(|p| !p.is_empty() && r["canceled"] != true)?.to_string();
    Some(PathBuf::from(if p.ends_with(".gz") || p.ends_with(".tgz") { p } else { format!("{p}.tar.gz") }))
}

fn escolher_arquivo() -> Option<String> {
    let r = sistema::escolher(&json!({ "properties": ["openFile"], "filters": [{ "name": "Arquivo", "extensions": ["tar.gz", "tgz", "gz"] }] }));
    r["filePaths"][0].as_str().filter(|p| !p.is_empty()).map(String::from)
}

// ---- tudo da Medusa ----

/// O que a pessoa marcou, como começo dos caminhos dentro do arquivo.
fn marcados(p: &Value) -> Vec<String> {
    let mut l: Vec<String> = [("database", BANCO), ("themes", "themes"), ("assets", "Assets")].iter().filter(|(c, _)| p[*c] == true).map(|(_, n)| n.to_string()).collect();
    if p["saves"]["all"] == true {
        l.push(SAVES.into());
    } else {
        l.extend(p["saves"]["games"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|n| !n.contains('/') && !n.starts_with('.')).map(|n| format!("{SAVES}/{n}")));
    }
    l
}

pub fn exportar(p: &Value) -> Result<Value, String> {
    let partes: Vec<String> = marcados(p).into_iter().filter(|n| dados().join(n).is_dir()).collect();
    if partes.is_empty() {
        return Err("Não há nada para exportar.".into());
    }
    let so_saves = partes.iter().all(|n| n.starts_with(SAVES));
    let nome = format!("medusa-{}-{}.tar.gz", if so_saves { "saves" } else { "backup" }, &util::agora_iso()[..10]);
    let Some(destino) = salvar_como(nome) else { return Ok(json!({ "canceled": true })) };
    let etapa = Etapa::nova(dados())?;
    let mut lista = Vec::new();
    for n in partes {
        if n == BANCO {
            // Parado durante a cópia: um banco pela metade não abriria depois.
            banco::copiar_para(&dados().join(BANCO), &etapa.0.join(BANCO))?;
            lista.push((etapa.0.join(BANCO), n));
        } else {
            lista.push((dados().join(&n), n));
        }
    }
    compactar(&destino, &lista)?;
    registrar(&format!("cópia de segurança em {}", destino.display()));
    Ok(json!({ "canceled": false, "path": destino.to_string_lossy() }))
}

/// Mostra o que há num arquivo escolhido.
pub fn olhar() -> Result<Value, String> {
    let Some(arquivo) = escolher_arquivo() else { return Ok(json!({ "canceled": true })) };
    let (mut tem, mut de_saves) = ([false; 3], std::collections::BTreeSet::new());
    for e in ler(&arquivo)?.entries().map_err(erro)? {
        let nome = e.map_err(erro)?.path().map_err(erro)?.to_string_lossy().trim_start_matches("./").replace('\\', "/");
        let mut partes = nome.split('/');
        match partes.next().unwrap_or("") {
            BANCO => tem[0] = true,
            "themes" => tem[1] = true,
            "Assets" => tem[2] = true,
            SAVES => de_saves.extend(partes.next().filter(|n| !n.is_empty()).map(String::from)),
            _ => {}
        }
    }
    Ok(json!({ "canceled": false, "path": arquivo, "contents": { "database": tem[0], "themes": tem[1], "assets": tem[2], "saves": de_saves } }))
}

pub fn restaurar(m: &Arc<Motor>, arquivo: &str, p: &Value) -> Result<Value, String> {
    let quer = marcados(p);
    if arquivo.is_empty() || quer.is_empty() {
        return Ok(json!({ "canceled": true }));
    }
    let com_banco = p["database"] == true;
    let texto = if com_banco {
        "Restaurar a biblioteca e as configurações substitui os dados atuais e reinicia o programa. Continuar?"
    } else {
        "Restaurar substitui os dados selecionados. Continuar?"
    };
    let r = perguntar(m, &json!({ "type": "warning", "message": texto, "buttons": ["Cancelar", if com_banco { "Restaurar e reiniciar" } else { "Restaurar" }], "defaultId": 1, "cancelId": 0 }));
    if r["response"] != 1 {
        return Ok(json!({ "canceled": true }));
    }
    let etapa = Etapa::nova(dados())?;
    let dentro = |nome: &str| quer.iter().any(|q| nome == q || nome.strip_prefix(q.as_str()).is_some_and(|r| r.starts_with('/')));
    if extrair(arquivo, &etapa.0, dentro)? == 0 {
        return Err("O arquivo não tem os itens escolhidos.".into());
    }
    // Só depois de tudo extraído é que algo muda na pasta de dados.
    for n in quer.iter().filter(|n| *n != BANCO) {
        let veio = etapa.0.join(n);
        if veio.is_dir() {
            por_por_cima(&veio, &dados().join(n)).map_err(|e| format!("Não foi possível restaurar {n}: {e}"))?;
        }
    }
    registrar(&format!("cópia de segurança restaurada de {arquivo}: {}", quer.join(", ")));
    if com_banco && etapa.0.join(BANCO).is_dir() {
        let alvo = dados().join(A_RESTAURAR);
        let _ = std::fs::remove_dir_all(&alvo);
        crate::so::renomear(etapa.0.join(BANCO), &alvo).map_err(erro)?;
        drop(etapa);
        crate::motor::encerrar(true);
        return Ok(json!({ "canceled": false, "restored": true, "relaunched": true }));
    }
    // As cópias de saves trazem as horas jogadas: juntam-se com as daqui, sem repetir.
    for e in std::fs::read_dir(dados().join(SAVES)).into_iter().flatten().flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        if let Some((loja, id)) = nome.split_once('-').filter(|(l, _)| (*l == "steam" || *l == "custom") && dentro(&format!("{SAVES}/{nome}"))) {
            tempo::do_backup(&format!("{loja}:{id}"), &e.path());
        }
    }
    Ok(json!({ "canceled": false, "restored": true, "relaunched": false }))
}

fn por_por_cima(de: &Path, para: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(para)?;
    for e in std::fs::read_dir(de)? {
        let e = e?;
        let alvo = para.join(e.file_name());
        if e.file_type()?.is_dir() {
            por_por_cima(&e.path(), &alvo)?;
        } else {
            crate::so::renomear(e.path(), &alvo)?;
        }
    }
    Ok(())
}

/// Muda o nome da pasta. Em alguns sistemas de arquivos isso não existe para pastas: aí os arquivos são copiados.
fn mover(de: &Path, para: &Path) -> std::io::Result<()> {
    if crate::so::renomear(de, para).is_ok() {
        return Ok(());
    }
    let copiar = || -> std::io::Result<()> {
        std::fs::create_dir_all(para)?;
        for e in std::fs::read_dir(de)? {
            let e = e?;
            std::fs::copy(e.path(), para.join(e.file_name()))?;
        }
        Ok(())
    };
    copiar().inspect_err(|_| drop(std::fs::remove_dir_all(para)))?;
    std::fs::remove_dir_all(de)
}

/// Antes de abrir o banco: troca pelo que veio de uma cópia, guardando o de antes.
pub fn trocar_banco(dados: &Path) {
    let (novo, atual) = (dados.join(A_RESTAURAR), dados.join(BANCO));
    if !novo.join("CURRENT").is_file() {
        return;
    }
    let guardado = dados.join("hydra-db-antes-da-copia");
    let trocar = || -> std::io::Result<()> {
        if atual.exists() {
            if guardado.exists() {
                std::fs::remove_dir_all(&guardado)?;
            }
            mover(&atual, &guardado)?;
        }
        mover(&novo, &atual).inspect_err(|_| drop(mover(&guardado, &atual)))
    };
    registrar(&match trocar() {
        Ok(()) => "dados trocados pelos da cópia de segurança; os de antes ficaram em hydra-db-antes-da-copia".into(),
        Err(e) => format!("ERRO: os dados da cópia não entraram: {e}"),
    });
}

// ---- o save de um jogo ----

fn pasta_do_save(chave: &str) -> PathBuf {
    dados().join(SAVES).join(chave.replacen(':', "-", 1))
}

pub fn abrir_pasta() -> Result<Value, String> {
    let p = dados().join(SAVES);
    std::fs::create_dir_all(&p).map_err(erro)?;
    sistema::abrir(&p.to_string_lossy()).map(|_| Value::Null)
}

/// Chama o Ludusavi com o título e o prefixo do jogo.
fn ludusavi(chave: &str, pedido: &str, mais: &[&str]) -> Result<Value, String> {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let id = chave.split_once(':').map_or("", |c| c.1);
    // Com um lugar escolhido ou achado pela Medusa, ele está na configuração com o número do jogo.
    let titulo = saves::titulo_no_ludusavi(&jogo).filter(|_| locais::primeiro_guardado(id).is_none()).unwrap_or_else(|| id.into());
    let ajustes = Etapa::nova(&std::env::temp_dir())?;
    locais::configuracao_para(&ajustes.0)?;
    let mut c = Command::new(motor().pastas.ajudante("ludusavi/ludusavi"));
    c.arg("--config").arg(&ajustes.0).args(["--no-manifest-update", pedido, "--api", "--force"]).args(mais);
    // Para devolver, os caminhos já estão completos na cópia.
    if let Some(p) = locais::prefixo(&jogo).filter(|p| pedido == "backup" && !p.as_os_str().is_empty()) {
        c.arg("--wine-prefix").arg(p);
    }
    c.arg("--").arg(titulo).stdin(Stdio::null());
    sistema::ambiente_original(&mut c);
    let r = c.output().map_err(erro)?;
    let v: Value = serde_json::from_slice(&r.stdout).unwrap_or(Value::Null);
    if !r.status.success() && !v["overall"].is_object() {
        return Err(String::from_utf8_lossy(&r.stderr).lines().next().unwrap_or("O Ludusavi não respondeu.").to_string());
    }
    Ok(v)
}

/// O que entraria numa cópia, sem fazê-la.
pub fn previa(chave: &str) -> Result<Value, String> {
    let mut v = ludusavi(chave, "backup", &["--preview"])?;
    if v.is_object() {
        v["customBackupPath"] = json!(locais::primeiro_guardado(chave.split_once(':').map_or("", |c| c.1)));
    }
    Ok(v)
}

/// Uma cópia por jogo: a nova só entra no lugar da antiga depois de pronta.
pub fn copiar_save(chave: &str) -> Result<Value, String> {
    let raiz = dados().join(SAVES);
    let etapa = Etapa::nova(&raiz)?;
    let v = ludusavi(chave, "backup", &["--path", &etapa.0.to_string_lossy()])?;
    if v["games"].as_object().is_none_or(|g| g.is_empty()) {
        return Ok(Value::Null);
    }
    // As horas jogadas vão junto do save.
    tempo::por_no_backup(chave, &etapa.0);
    let (alvo, antiga) = (pasta_do_save(chave), raiz.join(format!(".antiga-{}", util::codigo_novo())));
    let tinha = alvo.exists();
    if tinha {
        crate::so::renomear(&alvo, &antiga).map_err(erro)?;
    }
    if let Err(e) = crate::so::renomear(&etapa.0, &alvo) {
        if tinha {
            let _ = crate::so::renomear(&antiga, &alvo);
        }
        return Err(erro(e));
    }
    let _ = std::fs::remove_dir_all(&antiga);
    Ok(Value::Null)
}

pub fn exportar_save(chave: &str) -> Result<Value, String> {
    let pasta = pasta_do_save(chave);
    if !pasta.is_dir() {
        return Err("Crie uma cópia local primeiro.".into());
    }
    let jogo = banco::pegar(banco::JOGOS, chave);
    let limpo: String = t(&jogo, "title").chars().filter(|c| !"<>:\"/\\|?*".contains(*c) && !c.is_control()).collect();
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    let quando = util::agora_iso()[..19].replace('T', " ").replace(':', "-");
    let nome = format!("{} {quando}.tar.gz", if limpo.is_empty() { chave.replace(':', "-") } else { limpo });
    let Some(destino) = salvar_como(nome) else { return Ok(json!({ "canceled": true })) };
    compactar(&destino, &[(pasta, ".".into())])?;
    Ok(json!({ "canceled": false, "path": destino.to_string_lossy() }))
}

pub fn importar_save(chave: &str) -> Result<Value, String> {
    let Some(arquivo) = escolher_arquivo() else { return Ok(json!({ "canceled": true })) };
    let raiz = dados().join(SAVES);
    let etapa = Etapa::nova(&raiz)?;
    if extrair(&arquivo, &etapa.0, |_| true)? == 0 {
        return Err("O arquivo está vazio.".into());
    }
    let tem_save = |p: &Path| p.join("mapping.yaml").is_file();
    if !std::fs::read_dir(&etapa.0).map_err(erro)?.flatten().any(|e| tem_save(&e.path())) {
        return Err("Este arquivo não é uma cópia de save da Medusa.".into());
    }
    let pasta = pasta_do_save(chave);
    let _ = std::fs::remove_dir_all(&pasta);
    crate::so::renomear(&etapa.0, &pasta).map_err(erro)?;
    ludusavi(chave, "restore", &["--path", &pasta.to_string_lossy()])?;
    tempo::do_backup(chave, &pasta);
    Ok(json!({ "canceled": false, "restored": true }))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta() {
        let raiz = std::env::temp_dir().join(format!("medusa-copias-{}", std::process::id()));
        let por = |a: &str| {
            std::fs::create_dir_all(raiz.join(a).parent().unwrap()).unwrap();
            std::fs::write(raiz.join(a), a).unwrap();
        };
        ["d/Backups/steam-1/a.txt", "d/Backups/steam-2/b.txt", "d/Assets/x.png"].iter().for_each(|a| por(a));
        let arquivo = raiz.join("copia.tar.gz");
        compactar(&arquivo, &[(raiz.join("d/Backups"), "Backups".into()), (raiz.join("d/Assets"), "Assets".into())]).unwrap();
        let quer = marcados(&json!({ "database": false, "assets": true, "saves": { "all": false, "games": ["steam-1", "../fora"] } }));
        assert_eq!(quer, ["Assets", "Backups/steam-1"]);
        let para = raiz.join("volta");
        std::fs::create_dir_all(&para).unwrap();
        extrair(&arquivo.to_string_lossy(), &para, |n| quer.iter().any(|q| n.starts_with(q.as_str()))).unwrap();
        assert!(para.join("Assets/x.png").is_file() && para.join("Backups/steam-1/a.txt").is_file() && !para.join("Backups/steam-2").exists());
        por("junto/Assets/velho.png");
        por_por_cima(&para, &raiz.join("junto")).unwrap();
        assert!(raiz.join("junto/Assets/velho.png").is_file() && raiz.join("junto/Assets/x.png").is_file());
        // O banco que veio de uma cópia.
        por("e/hydra-db/CURRENT");
        por("e/hydra-db-para-restaurar/CURRENT");
        trocar_banco(&raiz.join("e"));
        assert_eq!(std::fs::read_to_string(raiz.join("e/hydra-db/CURRENT")).unwrap(), "e/hydra-db-para-restaurar/CURRENT");
        assert!(raiz.join("e/hydra-db-antes-da-copia/CURRENT").is_file());
        let _ = std::fs::remove_dir_all(raiz);
    }
}
