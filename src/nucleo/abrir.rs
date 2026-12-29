//! Abrir um jogo: a janelinha de abertura, os saves e as conquistas antes, e o jogo em si, nativo ou pelo Proton.

use std::collections::{HashMap, HashSet};
use std::path::Path;
#[cfg(not(windows))]
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{banco, conquistas, leituras, partidas, saves};
#[cfg(not(windows))]
use super::{processos, proton};
use crate::motor::{registrar, Aviso, Motor};
#[cfg(not(windows))]
use crate::sistema;

#[derive(Clone, Default)]
pub struct Pedido {
    pub loja: String,
    pub objeto: String,
    pub programa: String,
    pub opcoes: Option<String>,
}

impl Pedido {
    /// (loja, código, programa, opções), como a interface manda.
    pub fn da_interface(a: &Value) -> Pedido {
        let t = |i: usize| a[i].as_str().unwrap_or("").to_string();
        Pedido { loja: t(0), objeto: t(1), programa: t(2), opcoes: a[3].as_str().map(String::from) }
    }

    pub fn do_jogo(j: &Value) -> Pedido {
        let t = |c: &str| j[c].as_str().unwrap_or("").to_string();
        Pedido { loja: t("shop"), objeto: t("objectId"), programa: t("executablePath"), opcoes: j["launchOptions"].as_str().map(String::from) }
    }
}

// ---- a linha de comando ----

/// Separa um texto em palavras com as regras do `string-argv`: aspas juntam, e só somem quando envolvem a palavra inteira.
pub fn separar(texto: &str) -> Vec<String> {
    let c: Vec<char> = texto.chars().collect();
    let aspas = |x: char| x == '"' || x == '\'';
    let solto = |x: char| !x.is_whitespace() && !aspas(x);
    let fim_das_aspas = |i: usize| (i + 1..c.len()).find(|j| c[*j] == c[i]);
    let mut lista = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
        } else if aspas(c[i]) {
            match fim_das_aspas(i) {
                Some(j) => {
                    lista.push(c[i + 1..j].iter().collect());
                    i = j + 1;
                }
                None => i += 1,
            }
        } else {
            let comeco = i;
            loop {
                while i < c.len() && solto(c[i]) {
                    i += 1;
                }
                // --nome="com espaço": as aspas fazem parte da palavra.
                match (i < c.len() && aspas(c[i])).then(|| fim_das_aspas(i)).flatten() {
                    Some(j) => i = j + 1,
                    None => break,
                }
            }
            lista.push(c[comeco..i].iter().collect());
        }
    }
    lista
}

#[derive(Debug, PartialEq)]
pub struct Comando {
    pub programa: String,
    pub args: Vec<String>,
    pub ambiente: Vec<(String, String)>,
}

/// Junta o programa, as opções de abertura do jogo (com ou sem %command%) e o que vai na frente (gamemoderun, mangohud).
pub fn montar_comando(programa: &str, args: &[String], opcoes: &str, na_frente: &[&str]) -> Comando {
    const LUGAR: &str = "%command%";
    let opcoes = separar(opcoes);
    let mut ambiente = Vec::new();
    let mut linha: Vec<String> = vec![programa.to_string()];
    linha.extend_from_slice(args);
    if opcoes.iter().any(|o| o == LUGAR) {
        let mut inteira: Vec<String> = opcoes.into_iter().flat_map(|o| if o == LUGAR { linha.clone() } else { vec![o] }).collect();
        let nome_certo = |n: &str| !n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        while let Some((n, v)) = inteira.first().and_then(|p| p.split_once('=')).filter(|(n, _)| nome_certo(n)) {
            ambiente.push((n.to_string(), v.to_string()));
            inteira.remove(0);
        }
        if !inteira.is_empty() {
            linha = inteira;
        }
    } else {
        linha.extend(opcoes);
    }
    for antes in na_frente.iter().rev() {
        let ja = Path::new(&linha[0]).file_name().is_some_and(|n| n.eq_ignore_ascii_case(antes));
        if !ja {
            linha.insert(0, antes.to_string());
        }
    }
    let programa = linha.remove(0);
    Comando { programa, args: linha, ambiente }
}

pub fn e_do_windows(programa: &str) -> bool {
    Path::new(programa).extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

// ---- abrir ----

/// Um link medusa://run entre os argumentos (é assim que os atalhos abrem os jogos).
pub fn link_de_jogo(args: &[String]) -> Option<String> {
    args.iter().find_map(|a| super::atalhos::jogo_do_link(a))
}

/// Pelo atalho da área de trabalho ou da Steam.
pub fn pelo_atalho(motor: &Arc<Motor>, chave: &str) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let t = |c: &str| jogo[c].as_str().unwrap_or("").to_string();
    if jogo["isDeleted"] == true || t("executablePath").is_empty() {
        registrar(&format!("o atalho aponta para um jogo que não está mais aqui: {chave}"));
        return motor.mostrar();
    }
    if leituras::preferencias()["hideToTrayOnGameStart"] != true {
        motor.mostrar();
    }
    let pedido = Pedido { loja: t("shop"), objeto: t("objectId"), programa: t("executablePath"), opcoes: Some(t("launchOptions")).filter(|o| !o.is_empty()) };
    if let Err(e) = abrir_jogo(motor, &pedido) {
        motor.mostrar_erro("O jogo não abriu", &e);
    }
}

/// Jogos sendo abertos: `None` enquanto abre; depois, quando terminou de abrir.
static ABRINDO: Mutex<Option<HashMap<String, Option<Instant>>>> = Mutex::new(None);
/// O Proton ainda está preparando estes.
static PREPARANDO: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// Depois de abrir, o jogo demora alguns segundos para ser visto: até lá, novos pedidos são ignorados.
const FOLGA: Duration = Duration::from_secs(10);

/// A janelinha "abrindo o jogo", que na interface em Rust é um aviso por cima da tela.
pub struct Janela<'a> {
    motor: &'a Arc<Motor>,
    pagina: String,
}

const NOME_DA_JANELA: &str = "abertura";

impl Janela<'_> {
    pub fn abrir<'a>(motor: &'a Arc<Motor>, loja: &str, objeto: &str, saves: bool) -> Janela<'a> {
        let certo = |t: &str| percent_encoding::utf8_percent_encode(t, percent_encoding::NON_ALPHANUMERIC).to_string();
        let pagina = format!("game-launcher?shop={}&objectId={}&checkSaves={saves}", certo(loja), certo(objeto));
        motor.avisar(Aviso::Auxiliar { janela: NOME_DA_JANELA.into(), pagina: Some(pagina.clone()) });
        Janela { motor, pagina }
    }

    /// A mesma janela, continuada em outra linha.
    pub fn voltar(motor: &Arc<Motor>, pagina: String) -> Janela<'_> {
        Janela { motor, pagina }
    }

    pub fn pagina(&self) -> &str {
        &self.pagina
    }

    pub fn contar(&self, situacao: &str, detalhe: Option<&str>) {
        self.motor.avisar(Aviso::Canal { pagina: self.pagina.clone(), canal: "preflight-progress".into(), args: json!([{ "status": situacao, "detail": detalhe }]) });
    }

    pub fn fechar(&self) {
        self.motor.avisar(Aviso::Auxiliar { janela: NOME_DA_JANELA.into(), pagina: None });
    }
}

/// Texto de uma etapa dos saves.
pub fn passo_dos_saves(motor: &Motor, texto: &str) {
    motor.avisar(Aviso::Canal { pagina: "game-launcher".into(), canal: "preflight-progress".into(), args: json!([{ "status": "saves-step", "detail": texto }]) });
}

pub fn abrir_jogo(motor: &Arc<Motor>, pedido: &Pedido) -> Result<(), String> {
    let chave = format!("{}:{}", pedido.loja, pedido.objeto);
    {
        let mut abrindo = ABRINDO.lock().unwrap();
        let abrindo = abrindo.get_or_insert_default();
        if abrindo.get(&chave).is_some_and(|q| q.is_none_or(|q| q.elapsed() < FOLGA)) {
            return Ok(());
        }
        abrindo.insert(chave.clone(), None);
    }
    let r = fazer(motor, pedido, &chave);
    let mut abrindo = ABRINDO.lock().unwrap();
    let abrindo = abrindo.get_or_insert_default();
    match &r {
        Ok(true) => abrindo.insert(chave, Some(Instant::now())),
        _ => abrindo.remove(&chave),
    };
    r.map(|_| ())
}

/// Deixa o save pronto para a partida. Devolve se é para abrir o jogo e o resultado em uma frase.
fn saves_antes(motor: &Arc<Motor>, p: &Pedido, jogo: &Value, com_drive: bool, varias_versoes: bool) -> Result<(bool, Option<String>), String> {
    let chave = format!("{}:{}", p.loja, p.objeto);
    if saves::enviando(&chave) {
        passo_dos_saves(motor, "Terminando de enviar o save anterior");
        saves::esperar_envio(&chave);
    }
    let mut texto = None;
    if varias_versoes {
        super::versoes::antes_de_abrir(&chave, &p.programa);
    }
    if com_drive {
        let mut jogo = jogo.clone();
        jogo["executablePath"] = json!(p.programa);
        let como = saves::sincronizar_jogo(&jogo, saves::sincronizar::Fase::Antes, None, false, &|t| passo_dos_saves(motor, t))?;
        if como == "adiado" || como == "conflito" {
            return Ok((false, None));
        }
        texto = saves::texto_do_resultado(como).map(String::from).or(texto);
    }
    Ok((true, texto))
}

/// O Proton ainda está preparando este jogo.
pub fn preparando(chave: &str) -> bool {
    PREPARANDO.lock().unwrap().as_ref().is_some_and(|l| l.contains(chave))
}

/// Devolve se o jogo foi iniciado.
fn fazer(motor: &Arc<Motor>, p: &Pedido, chave: &str) -> Result<bool, String> {
    // Já em execução: não abre outra janela nem outra instância.
    if partidas::aberto(chave) || preparando(chave) {
        return Ok(false);
    }
    if super::jogos::mudando(chave) {
        return Err("Este jogo está sendo transferido para outra pasta.".into());
    }
    let do_windows = e_do_windows(&p.programa);
    let jogo = banco::pegar(banco::JOGOS, chave);
    let na_biblioteca = jogo.is_object();

    let com_drive = na_biblioteca && (do_windows || cfg!(windows)) && leituras::ajustes_da_medusa()["drive"] == true;
    let varias_versoes = na_biblioteca && banco::pegar("", &format!("medusa.versions:{chave}"))["versions"].as_array().is_some_and(|v| v.len() > 1);
    let conferir = com_drive || varias_versoes || saves::enviando(chave);
    let janela = Janela::abrir(motor, &p.loja, &p.objeto, conferir);
    if conferir {
        match saves_antes(motor, p, &jogo, com_drive, varias_versoes) {
            Ok((true, texto)) => janela.contar("saves-ready", texto.as_deref()),
            Ok((false, _)) => {
                janela.fechar();
                return Ok(false);
            }
            Err(e) => {
                registrar(&format!("ERRO: saves de {chave} antes de jogar: {e}"));
                let r = crate::motor::perguntar(motor, &json!({
                    "title": "Google Drive", "message": "A verificação dos saves não terminou.", "detail": e.trim_start_matches("Error: "),
                    "buttons": ["Cancelar", "Jogar com o save local"], "defaultId": 0, "cancelId": 0,
                }));
                if r["response"] != 1 {
                    janela.fechar();
                    return Ok(false);
                }
                janela.contar("saves-ready", None);
            }
        }
    }

    #[cfg(not(windows))]
    let preferencias = banco::pegar("", "userPreferences");
    #[cfg(not(windows))]
    let quer = |campo: &str| preferencias[campo] == true || jogo[campo] == true;
    #[cfg(not(windows))]
    let mangohud = quer("autoRunMangohud") && proton::tem_mangohud();
    #[cfg(not(windows))]
    let gamemode = quer("autoRunGamemode") && proton::tem_gamemode();

    if na_biblioteca {
        partidas::mudar_jogo(chave, |j| {
            j["executablePath"] = json!(p.programa);
            j["launchOptions"] = json!(p.opcoes);
        });
        // A DLL do Goldberg e a configuração do emulador entram antes. Nunca impede o jogo de abrir.
        let jogo = banco::pegar(banco::JOGOS, chave);
        let (pronto, espera) = std::sync::mpsc::channel();
        let chave = chave.to_string();
        std::thread::spawn(move || {
            conquistas::dll::preparar(&chave, &jogo);
            // Jogo da GOG: a Medusa já precisa estar atendendo quando ele procurar o Galaxy.
            #[cfg(windows)]
            conquistas::galaxy::esperar(&chave, &jogo, false);
            let _ = pronto.send(());
        });
        let _ = espera.recv_timeout(Duration::from_secs(16));
    }

    // Os componentes que os jogos costumam pedir (Visual C++, DirectX…), só na primeira vez.
    #[cfg(windows)]
    super::componentes::antes_de_jogar(&janela);

    // A janela (e o resultado dos saves) fica à vista por um instante antes do jogo abrir.
    std::thread::sleep(Duration::from_millis(if conferir { 1000 } else { 1500 }));
    janela.contar("launching", None);

    let opcoes = p.opcoes.as_deref().unwrap_or("");
    #[cfg(windows)]
    {
        if let Err(e) = super::nativo::abrir(chave, &p.programa, opcoes, na_biblioteca) {
            janela.fechar();
            return Err(e);
        }
        terminar(motor, janela);
        Ok(true)
    }
    #[cfg(not(windows))]
    abrir_no_linux(motor, janela, p, chave, &jogo, opcoes, (mangohud, gamemode), &preferencias)
}

/// Um jogo do Linux abre direto; um do Windows, pelo Proton.
#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
fn abrir_no_linux(motor: &Arc<Motor>, janela: Janela, p: &Pedido, chave: &str, jogo: &Value, opcoes: &str, (mangohud, gamemode): (bool, bool), preferencias: &Value) -> Result<bool, String> {
    if !e_do_windows(&p.programa) {
        if let Err(e) = abrir_nativo(&p.programa, opcoes, mangohud, gamemode) {
            janela.fechar();
            return Err(e);
        }
        terminar(motor, janela);
        return Ok(true);
    }

    let prefixo = proton::prefixo_do_jogo(&motor.pastas, jogo["winePrefixPath"].as_str().unwrap_or(""), &p.objeto);
    limpar_sobras(motor, &p.objeto, &prefixo);
    let como = proton::ComoAbrir {
        proton: proton::para_abrir(jogo["protonPath"].as_str().unwrap_or(""), preferencias),
        prefixo: Some(prefixo),
        objeto: &p.objeto,
        opcoes,
        mangohud,
        gamemode,
        pasta: None,
    };
    match proton::abrir_pelo_umu(&motor.pastas, &p.programa, &[], &como) {
        Ok(umu) => {
            partidas::com_proton(chave);
            PREPARANDO.lock().unwrap().get_or_insert_default().insert(chave.to_string());
            let (motor, chave, pagina) = (motor.clone(), chave.to_string(), janela.pagina.clone());
            std::thread::spawn(move || {
                let janela = Janela { motor: &motor, pagina };
                let fim = proton::acompanhar(&umu, || partidas::aberto(&chave), |texto| janela.contar("proton", Some(texto)));
                PREPARANDO.lock().unwrap().get_or_insert_default().remove(&chave);
                match fim {
                    proton::Fim::Abriu => terminar(&motor, janela),
                    proton::Fim::Falhou(rede) => {
                        janela.fechar();
                        ABRINDO.lock().unwrap().get_or_insert_default().remove(&chave);
                        nao_abriu(&motor, rede);
                    }
                }
            });
            Ok(true)
        }
        Err(e) => {
            registrar(&format!("umu-run não abriu, tentando pelo Wine: {e}"));
            let na_frente: Vec<&str> = [(gamemode, "gamemoderun"), (mangohud, "mangohud")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
            let c = montar_comando("wine", &[p.programa.clone()], opcoes, &na_frente);
            if soltar(c, &p.programa).is_ok() {
                partidas::com_proton(chave);
                terminar(motor, janela);
                return Ok(true);
            }
            // Sem Proton nem Wine não há como abrir um .exe.
            janela.fechar();
            nao_abriu(motor, false);
            Ok(false)
        }
    }
}

/// Mostra que abriu e tira a janela da frente um segundo depois.
pub fn terminar(motor: &Arc<Motor>, janela: Janela) {
    janela.contar("complete", None);
    let (motor, pagina) = (motor.clone(), janela.pagina);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        Janela { motor: &motor, pagina }.fechar();
    });
}

#[cfg(not(windows))]
fn nao_abriu(motor: &Arc<Motor>, rede: bool) {
    motor.mostrar_erro("O jogo não abriu", proton::motivo(rede));
}

#[cfg(not(windows))]
fn soltar(c: Comando, programa: &str) -> Result<(), String> {
    let mut comando = Command::new(&c.programa);
    comando.args(&c.args).envs(c.ambiente).current_dir(Path::new(programa).parent().unwrap_or(Path::new("/")));
    let mut filho = sistema::abrir_programa(comando, None)?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

#[cfg(not(windows))]
fn abrir_nativo(programa: &str, opcoes: &str, mangohud: bool, gamemode: bool) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let na_frente: Vec<&str> = [(gamemode, "gamemoderun"), (mangohud, "mangohud")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
    let c = montar_comando(programa, &[], opcoes, &na_frente);
    // Um atalho do sistema (.desktop) é aberto por quem cuida deles; o resto, direto. A permissão de execução se perde em
    // arquivos .zip e em discos do Windows.
    if Path::new(programa).extension().is_some_and(|e| e.eq_ignore_ascii_case("desktop")) {
        if c.programa == programa && c.args.is_empty() && c.ambiente.is_empty() {
            return sistema::abrir(programa);
        }
    } else if let Ok(m) = std::fs::metadata(programa) {
        if m.permissions().mode() & 0o100 == 0 {
            let _ = std::fs::set_permissions(programa, std::fs::Permissions::from_mode(m.permissions().mode() | 0o111));
        }
    }
    soltar(c, programa)
}

/// Programas do Wine que sobraram da última vez neste prefixo travam a abertura.
#[cfg(not(windows))]
fn limpar_sobras(motor: &Motor, objeto: &str, prefixo: &str) {
    if Path::new(prefixo) != proton::prefixo_padrao(&motor.pastas, objeto) {
        return;
    }
    let mut sobras: Vec<u32> = processos::abertos()
        .into_iter()
        .filter(|x| x.prefixo.as_deref() == Some(prefixo))
        .filter(|x| {
            let nome = x.nome.to_lowercase();
            x.programa.as_deref().is_some_and(|e| e.to_lowercase().contains("wine")) || nome.ends_with(".exe") || nome == "wineserver"
        })
        .map(|x| x.pid)
        .collect();
    sobras.dedup();
    if !sobras.is_empty() {
        registrar(&format!("encerrando sobras do Wine antes de abrir {objeto}: {sobras:?}"));
    }
    for pid in sobras {
        crate::so::matar(pid);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn textos(v: &[&str]) -> Vec<String> {
        v.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn separa_as_opcoes() {
        assert_eq!(separar("-a  -b"), ["-a", "-b"]);
        assert_eq!(separar("\"um dois\" 'x y'"), ["um dois", "x y"]);
        assert_eq!(separar("--nome=\"um dois\" fim"), ["--nome=\"um dois\"", "fim"]);
        assert_eq!(separar("solta\" x"), ["solta", "x"]);
        assert_eq!(separar("a \"\" b"), ["a", "", "b"]);
        assert!(separar("  ").is_empty());
    }

    #[test]
    fn monta_o_comando() {
        let args = textos(&["jogo.exe"]);
        let c = montar_comando("umu", &args, "-dx11", &["gamemoderun"]);
        assert_eq!((c.programa.as_str(), c.args), ("gamemoderun", textos(&["umu", "jogo.exe", "-dx11"])));
        let c = montar_comando("umu", &args, "DXVK_HUD=1 mangohud %command% -x", &[]);
        assert_eq!(c, Comando { programa: "mangohud".into(), args: textos(&["umu", "jogo.exe", "-x"]), ambiente: vec![("DXVK_HUD".into(), "1".into())] });
        // Quem já está na frente não entra duas vezes.
        let c = montar_comando("umu", &[], "mangohud %command%", &["gamemoderun", "mangohud"]);
        assert_eq!((c.programa.as_str(), c.args), ("gamemoderun", textos(&["mangohud", "umu"])));
        let c = montar_comando("umu", &[], "A=1 %command%", &[]);
        assert_eq!(c.programa, "umu");
    }
}
