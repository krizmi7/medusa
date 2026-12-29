//! Instaladores de Windows (repacks): "Instalar" abre o programa de instalação pelo Proton, no mesmo prefixo em que o jogo vai
//! rodar, e no fim acha o jogo instalado e o liga à biblioteca.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;
use serde_json::{json, Value};

use super::saves::localizar::norma;
use super::{abrir, banco, leituras, partidas};
#[cfg(not(windows))]
use super::{processos, proton};
use crate::motor::{motor, registrar, Aviso, Motor};
use crate::sistema;

static INSTALANDO: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// O instalador deste jogo está aberto.
pub fn em_andamento(chave: &str) -> bool {
    INSTALANDO.lock().unwrap().as_ref().is_some_and(|l| l.contains(chave))
}

fn nome(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn dentro(pasta: &Path) -> Vec<(PathBuf, bool)> {
    let mut l: Vec<_> = std::fs::read_dir(pasta).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.file_type().ok()?.is_dir()))).collect();
    l.sort();
    l
}

fn tem_final(p: &Path, final_: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(final_))
}

/// Programas que acompanham jogos e instaladores, mas não são o jogo.
pub fn acompanhante(programa: &str) -> bool {
    static NAO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)unins|uninstall|setup|install|redist|vcredist|dxsetup|directx|dotnet|oalinst|physx|crash|report|handler|quicksfv|verify|md5|updater|update|config|settings|benchmark|editor|server|cheat|trainer|helper|service|register|language").unwrap()
    });
    NAO.is_match(programa)
}

fn pasta_de_extras(pasta: &str) -> bool {
    static NAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(_?(common)?redist.*|_?commonredist|directx|dotnet|support|md5|bonus.*|__installer|soundtrack|ost)$").unwrap());
    NAO.is_match(pasta)
}

pub fn parece_instalador(programa: &Path) -> bool {
    let n = nome(programa).to_lowercase();
    n.contains("setup") || n.contains("install") || n.ends_with(".msi")
}

/// Feito com o Inno Setup? Só ele aceita a pasta sugerida (/DIR).
fn e_inno(arquivo: &Path) -> bool {
    let mut comeco = Vec::new();
    let _ = std::fs::File::open(arquivo).map(|f| f.take(4 * 1024 * 1024).read_to_end(&mut comeco));
    let largo: Vec<u8> = "Inno Setup".encode_utf16().flat_map(u16::to_le_bytes).collect();
    [b"Inno Setup".as_slice(), &largo].iter().any(|t| comeco.windows(t.len()).any(|j| j == *t))
}

/// Pasta sugerida para o jogo: ao lado do download, com o nome do jogo.
fn pasta_sugerida(instalador: &Path, titulo: &str) -> PathBuf {
    let limpo: String = titulo.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    let limpo = limpo.trim_end_matches([' ', '.']);
    let limpo = if limpo.is_empty() { "Jogo" } else { limpo };
    let mut base = instalador.parent().unwrap_or(Path::new("/"));
    // Dentro da pasta do repack não: ela é apagada junto com o download.
    let do_repack = dentro(base).iter().any(|(p, _)| ["bin", "doi", "rar", "zip", "7z", "cab"].iter().any(|f| tem_final(p, f)));
    if do_repack || leituras::achar_instalador(base).as_deref() == Some(instalador) {
        base = base.parent().unwrap_or(base);
    }
    let alvo = base.join(limpo);
    if instalador.starts_with(&alvo) || alvo.is_file() { base.join(format!("{limpo} - jogo")) } else { alvo }
}

// ---- o que foi instalado ----

/// Caminho do Windows → arquivo deste PC. Nada: não existe.
#[cfg(windows)]
fn no_pc(_prefixo: &Path, caminho: &str) -> Option<PathBuf> {
    Some(PathBuf::from(caminho)).filter(|p| p.is_absolute() && p.exists())
}

/// Caminho do Windows → arquivo do Linux, sem ligar para maiúsculas. Nada: não existe.
#[cfg(not(windows))]
fn no_pc(prefixo: &Path, caminho: &str) -> Option<PathBuf> {
    let caminho = caminho.replace('/', "\\");
    let resto = caminho.get(1..)?.strip_prefix(":\\")?;
    let mut aqui = match caminho.as_bytes()[0].to_ascii_lowercase() {
        b'z' => PathBuf::from("/"),
        b'c' => prefixo.join("drive_c"),
        _ => return None,
    };
    for parte in resto.split('\\').filter(|p| !p.is_empty()) {
        let exato = aqui.join(parte);
        aqui = if exato.exists() { exato } else { dentro(&aqui).into_iter().find(|(p, _)| nome(p).to_lowercase() == parte.to_lowercase())?.0 };
    }
    Some(aqui)
}

/// Pastas que os instaladores anotaram no Registro desde `desde` (segundos).
#[cfg(windows)]
fn pastas_anotadas(_prefixo: &Path, desde: u64) -> Vec<PathBuf> {
    sistema::registro::instalados_desde(desde).into_iter().map(PathBuf::from).filter(|p| p.is_dir()).collect()
}

/// Textos do Registro: "\x00e7" vira "ç", e "\\", "\".
#[cfg(not(windows))]
fn do_registro(texto: &str) -> String {
    static LETRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\\x([0-9a-f]{1,4})").unwrap());
    LETRA.replace_all(texto, |c: &regex::Captures| u32::from_str_radix(&c[1], 16).ok().and_then(char::from_u32).unwrap_or('?').to_string()).replace("\\\\", "\\")
}

/// Pastas que os instaladores anotaram no Registro desde `desde` (segundos).
#[cfg(not(windows))]
fn pastas_anotadas(prefixo: &Path, desde: u64) -> Vec<PathBuf> {
    static CABECA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(.+)\] (\d+)").unwrap());
    static PASTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^"(?:Inno Setup: App Path|InstallLocation)"="((?:[^"\\]|\\.)*)""#).unwrap());
    let mut saida = Vec::new();
    for arquivo in ["system.reg", "user.reg"] {
        let texto = String::from_utf8_lossy(&std::fs::read(prefixo.join(arquivo)).unwrap_or_default()).into_owned();
        for parte in texto.split("\n[") {
            let parte = format!("[{}", parte.trim_start_matches('['));
            let Some(c) = CABECA.captures(&parte) else { continue };
            if !c[1].to_lowercase().contains("\\\\uninstall\\\\") || c[2].parse::<u64>().unwrap_or(0) + 5 < desde {
                continue;
            }
            saida.extend(PASTA.captures_iter(&parte).filter_map(|p| no_pc(prefixo, &do_registro(&p[1]))));
        }
    }
    saida
}

/// O programa para onde um atalho do Windows aponta.
pub fn alvo_do_atalho(prefixo: &Path, dados: &[u8]) -> Option<PathBuf> {
    static ALVO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)[a-z]:\\[^\x00-\x1f"<>|?*]+?\.exe"#).unwrap());
    let largo = |d: &[u8]| String::from_utf16_lossy(&d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>());
    let um_a_um: String = dados.iter().map(|b| *b as char).collect();
    [largo(dados), largo(dados.get(1..).unwrap_or_default()), um_a_um].iter().find_map(|t| no_pc(prefixo, ALVO.find(t)?.as_str()).filter(|p| p.is_file()))
}

/// Programas para onde apontam os atalhos criados desde `desde` (área de trabalho e menu do prefixo).
fn alvos_dos_atalhos(prefixo: &Path, desde: u64) -> Vec<PathBuf> {
    fn visitar(pasta: &Path, fundo: u32, achados: &mut Vec<PathBuf>) {
        for (p, e_pasta) in dentro(pasta) {
            if e_pasta && fundo < 4 {
                visitar(&p, fundo + 1, achados);
            } else if tem_final(&p, "lnk") {
                achados.push(p);
            }
        }
    }
    let mut atalhos = Vec::new();
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop};
        for pasta in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop, &FOLDERID_Programs, &FOLDERID_CommonPrograms].into_iter().filter_map(crate::pastas::do_windows) {
            visitar(&pasta, 0, &mut atalhos);
        }
    }
    #[cfg(not(windows))]
    {
        let c = prefixo.join("drive_c");
        for (pessoa, _) in dentro(&c.join("users")) {
            visitar(&pessoa.join("Desktop"), 0, &mut atalhos);
            visitar(&pessoa.join("AppData/Roaming/Microsoft/Windows/Start Menu"), 0, &mut atalhos);
        }
        visitar(&c.join("ProgramData/Microsoft/Windows/Start Menu"), 0, &mut atalhos);
    }
    let novo = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|q| q.duration_since(SystemTime::UNIX_EPOCH).ok()).is_some_and(|q| q.as_secs() + 5 >= desde);
    atalhos.iter().filter(|p| novo(p)).filter_map(|p| alvo_do_atalho(prefixo, &std::fs::read(p).ok()?)).collect()
}

/// Os programas da pasta que podem ser o jogo, do mais provável ao menos: nome parecido com o título, perto da raiz, e o maior
/// deles. O segundo valor é quanto o nome se parece.
fn candidatos(pasta: &Path, titulo: &str) -> Vec<(PathBuf, u32)> {
    fn visitar(pasta: &Path, fundo: u32, achados: &mut Vec<(PathBuf, u32)>) {
        for (p, e_pasta) in dentro(pasta) {
            let n = nome(&p);
            if e_pasta {
                if fundo < 4 && !pasta_de_extras(&n) {
                    visitar(&p, fundo + 1, achados);
                }
            } else if tem_final(&p, "exe") && !acompanhante(&n) {
                achados.push((p, fundo));
            }
        }
    }
    let mut programas = Vec::new();
    visitar(pasta, 0, &mut programas);
    let procurado = norma(titulo);
    let iniciais = norma(&titulo.split_whitespace().filter_map(|p| p.chars().next()).collect::<String>());
    let mut lista: Vec<(PathBuf, u32, f64)> = programas
        .into_iter()
        .map(|(p, fundo)| {
            let n = norma(&p.file_stem().unwrap_or_default().to_string_lossy());
            let parecido = match () {
                _ if n == procurado => 60,
                _ if n.len() >= 4 && (procurado.contains(&n) || n.contains(&procurado)) => 40,
                _ if n.len() >= 2 && n == iniciais => 25,
                _ => 0,
            };
            let mega = std::fs::metadata(&p).map_or(0.0, |m| m.len() as f64 / (1024.0 * 1024.0));
            (p, parecido, parecido as f64 - fundo as f64 * 10.0 + mega.min(60.0) / 10.0)
        })
        .collect();
    lista.sort_by(|a, b| b.2.total_cmp(&a.2));
    lista.into_iter().map(|(p, parecido, _)| (p, parecido)).collect()
}

/// O programa do jogo, só quando ele tem mesmo o nome do jogo.
pub fn programa_com_o_nome(pasta: &Path, titulo: &str) -> Option<PathBuf> {
    if norma(titulo).len() < 3 {
        return None;
    }
    candidatos(pasta, titulo).into_iter().next().filter(|(_, parecido)| *parecido >= 40).map(|(p, _)| p)
}

/// O que a instalação deixou: (pasta, programa). Nada: a pessoa cancelou, ou nada novo apareceu.
fn o_que_ficou(prefixo: &Path, alvo: &Path, desde: u64, titulo: &str) -> Option<(PathBuf, PathBuf)> {
    let mut pastas = pastas_anotadas(prefixo, desde);
    if !dentro(alvo).is_empty() {
        pastas.push(alvo.to_path_buf());
    }
    let atalhos: Vec<PathBuf> = alvos_dos_atalhos(prefixo, desde).into_iter().filter(|p| !acompanhante(&nome(p))).collect();
    for pasta in pastas {
        let programa = atalhos.iter().find(|p| p.starts_with(&pasta)).cloned().or_else(|| candidatos(&pasta, titulo).into_iter().next().map(|c| c.0));
        if let Some(p) = programa {
            return Some((pasta, p));
        }
    }
    atalhos.first().map(|p| (p.parent().unwrap_or(Path::new("/")).to_path_buf(), p.clone()))
}

// ---- instalar ----

/// O botão "Instalar" (ou "Abrir pasta") de um download terminado.
pub fn abrir_o_baixado(m: &Arc<Motor>, chave: &str) -> Result<bool, String> {
    let d = banco::pegar(leituras::DOWNLOADS, chave);
    let baixado = d["folderName"].as_str().unwrap_or("");
    if baixado.is_empty() {
        return Ok(true);
    }
    let pasta = d["downloadPath"].as_str().map_or_else(leituras::pasta_de_downloads, String::from);
    let baixado = Path::new(&pasta).join(baixado);
    if !baixado.exists() {
        return Ok(true);
    }
    let jogo = banco::pegar(banco::JOGOS, chave);
    if let Some(instalador) = leituras::achar_instalador(&baixado).filter(|_| jogo.is_object()) {
        instalar(m, chave, &jogo, &instalador);
        return Ok(true);
    }
    let texto = baixado.to_string_lossy();
    if baixado.is_dir() { sistema::abrir(&texto) } else { sistema::mostrar_na_pasta(&texto) }.map(|_| true)
}

#[cfg(not(windows))]
fn nao_abriu(m: &Arc<Motor>, rede: bool) {
    let motivo = match proton::motivo(rede) {
        _ if !rede && proton::python().is_some() => "Confira se o download está completo ou tente outra versão do Proton.",
        m => m,
    };
    m.mostrar_erro("O instalador não abriu", motivo);
}

fn instalar(m: &Arc<Motor>, chave: &str, jogo: &Value, instalador: &Path) {
    let (dela, titulo) = (chave.to_string(), jogo["title"].as_str().unwrap_or("").to_string());
    abrir_instalador(m, chave, jogo, instalador, move |achado| ligar(&dela, &titulo, achado));
}

/// Uma versão a mais do jogo: quem a põe na lista é o menu de versões.
pub fn instalar_versao(m: &Arc<Motor>, chave: &str, jogo: &Value, instalador: &Path, pronta: impl FnOnce(&Path) + Send + 'static) {
    let titulo = jogo["title"].as_str().unwrap_or("").to_string();
    abrir_instalador(m, chave, jogo, instalador, move |(_, programa)| {
        pronta(&programa);
        sistema::notificar(motor().clone(), &json!({ "title": titulo, "body": "Versão instalada." }));
    });
}

/// Abre o instalador. A instalação segue em segundo plano; se algo der errado, a pessoa já foi avisada. No fim, `pronto`
/// recebe a pasta e o programa que ficaram.
#[cfg(windows)]
fn abrir_instalador(m: &Arc<Motor>, chave: &str, jogo: &Value, instalador: &Path, pronto: impl FnOnce((PathBuf, PathBuf)) + Send + 'static) {
    if abrir::preparando(chave) || !INSTALANDO.lock().unwrap().get_or_insert_default().insert(chave.into()) {
        return;
    }
    let t = |c: &str| jogo[c].as_str().unwrap_or("").to_string();
    let titulo = t("title");
    let janela = abrir::Janela::abrir(m, &t("shop"), &t("objectId"), false);
    janela.contar("proton", Some("Abrindo o instalador"));
    let (m, chave, pagina, instalador) = (m.clone(), chave.to_string(), janela.pagina().to_string(), instalador.to_path_buf());
    std::thread::spawn(move || {
        let janela = abrir::Janela::voltar(&m, pagina);
        let alvo = pasta_sugerida(&instalador, &titulo);
        let arquivo = instalador.to_string_lossy().into_owned();
        let (programa, parametros) = match () {
            _ if tem_final(&instalador, "msi") => (crate::pastas::do_sistema("msiexec.exe"), vec!["/i".to_string(), arquivo.clone()]),
            // Sugere uma pasta ao lado do download, no mesmo disco. A pessoa pode trocar.
            _ if e_inno(&instalador) => (instalador.clone(), vec![format!("/DIR={}", crate::nucleo::util::como_texto(&alvo))]),
            _ => (instalador.clone(), Vec::new()),
        };
        let desde = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        registrar(&format!("abrindo o instalador de {titulo}: {arquivo}"));
        match sistema::abrir_e_seguir(&programa, &parametros, &[], instalador.parent()) {
            Err(e) => {
                registrar(&format!("ERRO: o instalador não abriu: {e}"));
                janela.fechar();
                m.mostrar_erro("O instalador não abriu", &e);
            }
            Ok(aberto) => {
                abrir::terminar(&m, janela);
                aberto.esperar();
                match o_que_ficou(Path::new(""), &alvo, desde, &titulo) {
                    Some(achado) => {
                        registrar(&format!("instalador de {titulo} encerrado: {}", achado.1.display()));
                        pronto(achado);
                    }
                    None => registrar(&format!("instalador de {titulo} encerrado: nada instalado")),
                }
            }
        }
        INSTALANDO.lock().unwrap().get_or_insert_default().remove(&chave);
    });
}

/// Abre o instalador. A instalação segue em segundo plano; se algo der errado, a pessoa já foi avisada. No fim, `pronto`
/// recebe a pasta e o programa que ficaram.
#[cfg(not(windows))]
fn abrir_instalador(m: &Arc<Motor>, chave: &str, jogo: &Value, instalador: &Path, pronto: impl FnOnce((PathBuf, PathBuf)) + Send + 'static) {
    if abrir::preparando(chave) || !INSTALANDO.lock().unwrap().get_or_insert_default().insert(chave.into()) {
        return;
    }
    let acabou = |chave: &str| INSTALANDO.lock().unwrap().get_or_insert_default().remove(chave);
    let t = |c: &str| jogo[c].as_str().unwrap_or("").to_string();
    let (objeto, titulo) = (t("objectId"), t("title"));
    let prefixo = PathBuf::from(proton::prefixo_do_jogo(&m.pastas, &t("winePrefixPath"), &objeto));
    let _ = std::fs::create_dir_all(&prefixo);
    let janela = abrir::Janela::abrir(m, &t("shop"), &objeto, false);
    janela.contar("proton", Some("Abrindo o instalador"));

    let msi = tem_final(instalador, "msi");
    let alvo = pasta_sugerida(instalador, &titulo);
    let arquivo = instalador.to_string_lossy().into_owned();
    let parametros = match () {
        _ if msi => vec!["/i".to_string(), arquivo.clone()],
        // Sugere uma pasta ao lado do download, no mesmo disco, e não dentro do prefixo. A pessoa pode trocar.
        _ if e_inno(instalador) => vec![format!("/DIR=Z:{}", alvo.to_string_lossy().replace('/', "\\"))],
        _ => Vec::new(),
    };
    let desde = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let como = proton::ComoAbrir {
        proton: proton::para_abrir(&t("protonPath"), &leituras::preferencias()),
        prefixo: Some(prefixo.to_string_lossy().into_owned()),
        objeto: &objeto,
        opcoes: "",
        mangohud: false,
        gamemode: false,
        pasta: instalador.parent().map(Path::to_path_buf),
    };
    registrar(&format!("abrindo o instalador de {titulo}: {arquivo}"));
    let umu = match proton::abrir_pelo_umu(&m.pastas, if msi { "msiexec" } else { &arquivo }, &parametros, &como) {
        Ok(umu) => umu,
        Err(e) => {
            registrar(&format!("ERRO: o instalador não abriu: {e}"));
            janela.fechar();
            acabou(chave);
            return nao_abriu(m, false);
        }
    };
    let (m, chave, pagina) = (m.clone(), chave.to_string(), janela.pagina().to_string());
    std::thread::spawn(move || {
        let janela = abrir::Janela::voltar(&m, pagina);
        let prefixo_texto = prefixo.to_string_lossy().into_owned();
        let como_jogo = json!({ "objectId": objeto, "winePrefixPath": prefixo_texto, "executablePath": arquivo });
        let aberto = || {
            if msi {
                processos::abertos().iter().any(|p| p.nome.eq_ignore_ascii_case("msiexec.exe") && p.prefixo.as_deref() == Some(&prefixo_texto))
            } else {
                partidas::rodando(&como_jogo)
            }
        };
        let fim = proton::acompanhar(&umu, aberto, |texto| janela.contar("proton", Some(if texto == "Iniciando" { "Abrindo o instalador" } else { texto })));
        match fim {
            proton::Fim::Falhou(rede) => {
                janela.fechar();
                nao_abriu(&m, rede);
            }
            proton::Fim::Abriu => {
                abrir::terminar(&m, janela);
                umu.esperar();
                match o_que_ficou(&prefixo, &alvo, desde, &titulo) {
                    Some(achado) => {
                        registrar(&format!("instalador de {titulo} encerrado: {}", achado.1.display()));
                        pronto(achado);
                    }
                    None => registrar(&format!("instalador de {titulo} encerrado: nada instalado")),
                }
            }
        }
        INSTALANDO.lock().unwrap().get_or_insert_default().remove(&chave);
    });
}

/// Abre um programa e espera ele fechar. false: não abriu.
#[cfg(windows)]
pub fn abrir_e_esperar(_jogo: &Value, programa: &Path, parametros: &[String]) -> bool {
    match sistema::abrir_e_seguir(programa, parametros, &[], programa.parent()) {
        Ok(aberto) => {
            aberto.esperar();
            true
        }
        Err(e) => {
            registrar(&format!("ERRO: {} não abriu: {e}", programa.display()));
            false
        }
    }
}

/// Abre um programa de Windows no prefixo deste jogo e espera ele fechar. false: não abriu.
#[cfg(not(windows))]
pub fn abrir_e_esperar(jogo: &Value, programa: &Path, parametros: &[String]) -> bool {
    let t = |c: &str| jogo[c].as_str().unwrap_or("");
    let m = motor();
    let prefixo = proton::prefixo_do_jogo(&m.pastas, t("winePrefixPath"), t("objectId"));
    let _ = std::fs::create_dir_all(&prefixo);
    let arquivo = programa.to_string_lossy().into_owned();
    let como = proton::ComoAbrir {
        proton: proton::para_abrir(t("protonPath"), &leituras::preferencias()),
        prefixo: Some(prefixo.clone()),
        objeto: t("objectId"),
        opcoes: "",
        mangohud: false,
        gamemode: false,
        pasta: programa.parent().map(Path::to_path_buf),
    };
    let umu = match proton::abrir_pelo_umu(&m.pastas, &arquivo, parametros, &como) {
        Ok(umu) => umu,
        Err(e) => {
            registrar(&format!("ERRO: {arquivo} não abriu: {e}"));
            return false;
        }
    };
    let este = json!({ "objectId": t("objectId"), "winePrefixPath": prefixo, "executablePath": arquivo });
    match proton::acompanhar(&umu, || partidas::rodando(&este), |_| {}) {
        proton::Fim::Falhou(_) => false,
        proton::Fim::Abriu => {
            umu.esperar();
            true
        }
    }
}

/// O botão Jogar passa a abrir o jogo instalado.
fn ligar(chave: &str, titulo: &str, (pasta, programa): (PathBuf, PathBuf)) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() || jogo["isDeleted"] == true {
        return;
    }
    let tamanho = super::downloads::http::tamanho_da_pasta(&pasta);
    partidas::mudar_jogo(chave, |j| {
        j["executablePath"] = json!(programa.to_string_lossy());
        j["missingExecutablePath"] = Value::Null;
        j["installedSizeInBytes"] = json!(tamanho);
    });
    let m = motor();
    m.avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
    sistema::notificar(m.clone(), &json!({ "title": titulo, "body": "Instalado. É só jogar." }));
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("medusa-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    fn criar(p: &Path, tamanho: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0u8; tamanho]).unwrap();
    }

    #[test]
    fn escolhe_o_programa_do_jogo() {
        let p = pasta_de_teste("programa");
        criar(&p.join("Jogo Legal/bin/JogoLegal.exe"), 10);
        criar(&p.join("Jogo Legal/UnityCrashHandler64.exe"), 5000);
        criar(&p.join("Jogo Legal/Ferramenta.exe"), 5000);
        criar(&p.join("_Redist/JogoLegal.exe"), 10);
        assert_eq!(programa_com_o_nome(&p, "Jogo Legal™"), Some(p.join("Jogo Legal/bin/JogoLegal.exe")));
        assert_eq!(programa_com_o_nome(&p, "Outra Coisa"), None);
        let _ = std::fs::remove_dir_all(p);
    }

    #[test]
    #[cfg(windows)]
    fn acha_o_que_foi_instalado() {
        use sistema::registro::{apagar_valor, gravar, PESSOA};
        const LUGAR: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MedusaTesteDeInstalador";
        let p = pasta_de_teste("instalado");
        let jogo = p.join("Coração");
        criar(&jogo.join("Game.exe"), 10);
        criar(&jogo.join("unins000.exe"), 10);
        gravar(PESSOA, LUGAR, "Inno Setup: App Path", &jogo.to_string_lossy()).unwrap();
        let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let achado = o_que_ficou(Path::new(""), &p.join("nada"), agora - 60, "Coração");
        let depois = pastas_anotadas(Path::new(""), agora + 600);
        apagar_valor(PESSOA, LUGAR, "Inno Setup: App Path").unwrap();
        assert_eq!(achado, Some((jogo.clone(), jogo.join("Game.exe"))));
        assert!(depois.is_empty());
        // Um atalho novo também conta de onde o jogo ficou.
        let atalho = p.join("Jogo.lnk");
        sistema::atalho::criar(&atalho, &jogo.join("Game.exe"), "", "Jogo", &jogo.join("Game.exe")).unwrap();
        assert_eq!(alvo_do_atalho(Path::new(""), &std::fs::read(&atalho).unwrap()), Some(jogo.join("Game.exe")));
        let _ = std::fs::remove_dir_all(p);
    }

    #[test]
    #[cfg(not(windows))]
    fn acha_o_que_foi_instalado() {
        let p = pasta_de_teste("instalado");
        let (prefixo, jogos) = (p.join("prefixo"), p.join("Jogos"));
        criar(&jogos.join("Coração/Game.exe"), 10);
        criar(&jogos.join("Coração/unins000.exe"), 10);
        std::fs::create_dir_all(prefixo.join("drive_c")).unwrap();
        let caminho = jogos.join("Coração").to_string_lossy().replace('/', "\\\\").replace('ç', "\\x00e7").replace('ã', "\\x00e3");
        let registro = |quando: u64| format!("WINE REGISTRY Version 2\n\n[Software\\\\Wow6432Node\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\Uninstall\\\\Jogo_is1] {quando}\n#time=1\n\"Inno Setup: App Path\"=\"Z:{caminho}\"\n\n[Software\\\\Outra] 5\n\"InstallLocation\"=\"Z:\\\\\"\n");
        std::fs::write(prefixo.join("system.reg"), registro(1000)).unwrap();
        let certo = Some((jogos.join("Coração"), jogos.join("Coração/Game.exe")));
        assert_eq!(o_que_ficou(&prefixo, &p.join("nada"), 1000, "Coração"), certo);
        // Anotado antes de o instalador abrir: não conta.
        assert_eq!(o_que_ficou(&prefixo, &p.join("nada"), 2000, "Coração"), None);
        assert_eq!(o_que_ficou(&prefixo, &jogos.join("Coração"), 2000, "Coração"), certo);
        let _ = std::fs::remove_dir_all(p);
    }

    #[test]
    fn sugere_a_pasta() {
        let p = pasta_de_teste("sugerida");
        criar(&p.join("Jogo [Repack]/setup.exe"), 10);
        criar(&p.join("Jogo [Repack]/a.bin"), 10);
        assert_eq!(pasta_sugerida(&p.join("Jogo [Repack]/setup.exe"), "Jogo: Dois."), p.join("Jogo Dois"));
        assert_eq!(pasta_sugerida(&p.join("Jogo [Repack]/setup.exe"), "Jogo [Repack]"), p.join("Jogo [Repack] - jogo"));
        let _ = std::fs::remove_dir_all(p);
    }

    #[test]
    #[cfg(not(windows))]
    fn le_o_atalho() {
        let p = pasta_de_teste("atalho");
        criar(&p.join("drive_c/Games/Jogo/Jogo.exe"), 10);
        let mut dados = b"L\0\0\0lixo\0".to_vec();
        dados.extend("C:\\games\\JOGO\\jogo.exe\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(alvo_do_atalho(&p, &dados), Some(p.join("drive_c/Games/Jogo/Jogo.exe")));
        dados.insert(0, 1);
        assert_eq!(alvo_do_atalho(&p, &dados), Some(p.join("drive_c/Games/Jogo/Jogo.exe")));
        let _ = std::fs::remove_dir_all(p);
    }
}
