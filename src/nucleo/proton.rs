//! Proton: as versões do PC, o umu-run (que abre os jogos por ele) e o acompanhamento da abertura.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::util::{agora_iso, natural};
use crate::motor::registrar;
use crate::pastas::Pastas;
use crate::sistema;

/// O nome que faz o umu baixar o GE-Proton mais recente e mantê-lo atualizado.
pub const MAIS_RECENTE: &str = "GE-Proton";

fn e_um_proton(pasta: &Path) -> bool {
    pasta.join("proton").exists() && pasta.join("toolmanifest.vdf").exists()
}

pub fn vale(caminho: &str) -> bool {
    caminho == MAIS_RECENTE || !caminho.is_empty() && e_um_proton(Path::new(caminho))
}

/// O Proton deste jogo: o escolhido nele, o dos Ajustes, ou nenhum (o umu decide).
pub fn para_abrir(do_jogo: &str, preferencias: &Value) -> Option<String> {
    let padrao = preferencias["defaultProtonPath"].as_str().unwrap_or("");
    [do_jogo, padrao].into_iter().find(|c| vale(c)).map(String::from)
}

fn variavel(nome: &str, padrao: PathBuf) -> PathBuf {
    std::env::var_os(nome).filter(|v| !v.is_empty()).map_or(padrao, PathBuf::from)
}

/// Todos os Protons do PC, os mais novos primeiro. O primeiro da lista é o que o umu baixa quando for preciso.
pub fn instalados(pastas: &Pastas) -> Value {
    let casa = &pastas.casa;
    let dados = variavel("XDG_DATA_HOME", casa.join(".local/share"));
    let config = variavel("XDG_CONFIG_HOME", casa.join(".config"));
    let steam = [dados.join("Steam"), casa.join(".steam/steam"), casa.join(".steam/root"), casa.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"), casa.join("snap/steam/common/.local/share/Steam")];
    let mut lugares: Vec<(PathBuf, bool)> = Vec::new();
    // Bibliotecas da Steam em outros discos.
    let mut bibliotecas: Vec<PathBuf> = steam.to_vec();
    for pasta in &steam {
        for outra in bibliotecas_da_steam(&fs::read_to_string(pasta.join("steamapps/libraryfolders.vdf")).unwrap_or_default()) {
            if !bibliotecas.contains(&outra) {
                bibliotecas.push(outra);
            }
        }
    }
    lugares.extend(bibliotecas.iter().map(|b| (b.join("steamapps/common"), true)));
    lugares.extend(steam.iter().map(|s| (s.join("compatibilitytools.d"), false)));
    for outro in [dados.join("umu/compatibilitytools"), dados.join("lutris/runners/proton"), config.join("heroic/tools/proton"), "/usr/share/steam/compatibilitytools.d".into(), "/usr/local/share/steam/compatibilitytools.d".into()] {
        lugares.push((outro, false));
    }
    let mut ja: BTreeSet<PathBuf> = BTreeSet::new();
    let mut lista: Vec<(String, PathBuf, &str)> = Vec::new();
    for (lugar, da_steam) in lugares {
        for item in fs::read_dir(lugar).into_iter().flatten().flatten() {
            let candidato = item.path();
            if da_steam && !item.file_name().to_string_lossy().starts_with("Proton") || !e_um_proton(&candidato) {
                continue;
            }
            let real = fs::canonicalize(&candidato).unwrap_or(candidato);
            if ja.insert(real.clone()) {
                let nome = real.file_name().unwrap_or_default().to_string_lossy().trim_end_matches("-x86_64").to_string();
                lista.push((nome, real, if da_steam { "steam" } else { "compatibility_tools" }));
            }
        }
    }
    lista.sort_by(|a, b| natural(&b.0, &a.0));
    let mut saida = vec![json!({ "name": "GE-Proton mais recente", "path": MAIS_RECENTE, "source": "download" })];
    saida.extend(lista.into_iter().map(|(n, c, o)| json!({ "name": n, "path": c.to_string_lossy(), "source": o })));
    Value::Array(saida)
}

fn bibliotecas_da_steam(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| {
            let resto = l.trim().strip_prefix("\"path\"")?.trim_start().strip_prefix('"')?;
            Some(PathBuf::from(resto.split('"').next()?.replace("\\\\", "\\")))
        })
        .collect()
}

fn responde(comando: &mut Command) -> bool {
    sistema::ambiente_original(comando);
    comando.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn tem_gamemode() -> bool {
    if !responde(Command::new("/bin/sh").args(["-c", "command -v gamemoderun"])) {
        return false;
    }
    let bibliotecas = Command::new("ldconfig").arg("-p").stdin(Stdio::null()).stderr(Stdio::null()).output();
    let texto = bibliotecas.map(|s| String::from_utf8_lossy(&s.stdout).into_owned()).unwrap_or_default();
    texto.contains("libgamemode.so") && texto.contains("libgamemodeauto.so") && responde(Command::new("gamemoderun").args(["/bin/sh", "-c", "exit 0"]))
}

pub fn tem_mangohud() -> bool {
    responde(Command::new("mangohud").arg("--version"))
}

/// O umu-run é um programa em Python, e precisa do 3.10 ou mais novo.
pub fn python() -> Option<String> {
    let escolhido = std::env::var("HYDRA_UMU_PYTHON").ok().filter(|v| !v.is_empty());
    escolhido.into_iter().chain(["/usr/bin/python3".into(), "python3".into()]).find(|p| {
        let mut c = Command::new(p);
        sistema::ambiente_original(&mut c);
        let saida = c.args(["-c", "import sys; print(sys.version_info >= (3, 10))"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        saida.is_ok_and(|s| s.status.success() && s.stdout.starts_with(b"True"))
    })
}

/// O umu-run continua em uso enquanto o jogo está aberto, e o conteúdo do AppImage some quando a Medusa fecha. Por isso
/// ele roda de uma cópia na pasta de dados, refeita quando a versão que vem com a Medusa muda.
fn umu_run(pastas: &Pastas) -> PathBuf {
    let origem = pastas.recursos.join("umu-run");
    let copia = pastas.dados.join("umu/umu-run");
    let copiar = || -> std::io::Result<()> {
        let conteudo = fs::read(&origem)?;
        if fs::read(&copia).ok().as_ref() != Some(&conteudo) {
            fs::create_dir_all(copia.parent().unwrap())?;
            // Grava ao lado e troca: um jogo aberto continua com o arquivo que já estava usando.
            let nova = copia.with_extension("novo");
            fs::write(&nova, conteudo)?;
            fs::set_permissions(&nova, fs::Permissions::from_mode(0o755))?;
            crate::so::renomear(&nova, &copia)?;
        }
        Ok(())
    };
    match copiar() {
        Ok(()) => copia,
        Err(e) => {
            registrar(&format!("umu-run: não foi possível copiar para a pasta de dados: {e}"));
            origem
        }
    }
}

fn aspas(texto: &str) -> String {
    format!("'{}'", texto.replace('\'', "'\\''"))
}

/// Um umu em andamento.
pub struct Umu {
    registro: PathBuf,
    comeco: u64,
    /// Com que código ele terminou.
    saida: Arc<OnceLock<i32>>,
}

impl Umu {
    /// Espera o programa aberto por ele terminar.
    pub fn esperar(&self) {
        while self.saida.get().is_none() {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

pub struct ComoAbrir<'a> {
    pub prefixo: Option<String>,
    pub proton: Option<String>,
    pub objeto: &'a str,
    pub opcoes: &'a str,
    pub mangohud: bool,
    pub gamemode: bool,
    pub pasta: Option<PathBuf>,
}

pub fn abrir_pelo_umu(pastas: &Pastas, programa: &str, parametros: &[String], como: &ComoAbrir) -> Result<Umu, String> {
    let pasta = como.pasta.clone().unwrap_or_else(|| Path::new(programa).parent().unwrap_or(Path::new("/")).to_path_buf());
    let umu = umu_run(pastas);
    let mut args = vec![umu.to_string_lossy().into_owned(), programa.to_string()];
    args.extend_from_slice(parametros);
    let base = match python() {
        Some(p) => p,
        None => args.remove(0),
    };
    let comando = super::abrir::montar_comando(&base, &args, como.opcoes, if como.gamemode { &["gamemoderun"] } else { &[] });

    let mut ambiente: Vec<(String, String)> = Vec::new();
    // Registro completo do Wine em ~/steam-*.log: cresce sem limite e deixa o jogo mais lento. Só para investigar.
    if std::env::var_os("MEDUSA_PROTON_LOG").is_some() {
        ambiente.push(("PROTON_LOG".into(), "1".into()));
    }
    ambiente.push(("GAMEID".into(), format!("umu-{}", como.objeto)));
    ambiente.extend(como.prefixo.iter().map(|p| ("WINEPREFIX".into(), p.clone())));
    ambiente.extend(como.proton.iter().map(|p| ("PROTONPATH".into(), p.clone())));
    if como.mangohud {
        ambiente.push(("MANGOHUD".into(), "1".into()));
    }
    ambiente.extend(comando.ambiente.iter().cloned());

    let registro = pastas.registros().join("umu.log");
    let _ = fs::create_dir_all(pastas.registros());
    if fs::metadata(&registro).is_ok_and(|m| m.len() > 4 * 1024 * 1024) {
        let _ = crate::so::renomear(&registro, pastas.registros().join("umu.old.log"));
    }
    let anotar = {
        let registro = registro.clone();
        move |texto: String| {
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&registro) {
                let _ = f.write_all(texto.as_bytes());
            }
        }
    };
    let escrito = ambiente.iter().map(|(n, v)| format!("{n}={}", aspas(v))).chain([aspas(&comando.programa)]).chain(comando.args.iter().map(|a| aspas(a))).collect::<Vec<_>>().join(" ");
    anotar(format!("\n[{}] Launching with umu-run\nCommand: {escrito}\n", agora_iso()));
    let comeco = fs::metadata(&registro).map_or(0, |m| m.len());
    let arquivo = fs::OpenOptions::new().append(true).open(&registro).map_err(|e| e.to_string())?;

    let mut c = Command::new(&comando.programa);
    c.args(&comando.args).current_dir(pasta).envs(ambiente);
    let mut filho = sistema::abrir_programa(c, Some(arquivo)).inspect_err(|e| anotar(format!("[{}] Failed to spawn umu-run ({}): {e}\n", agora_iso(), comando.programa)))?;
    let saida = Arc::new(OnceLock::new());
    let quem_espera = saida.clone();
    std::thread::spawn(move || {
        let codigo = filho.wait().ok().and_then(|s| s.code());
        anotar(format!("[{}] umu-run exited with code={}\n", agora_iso(), codigo.map_or("null".into(), |c| c.to_string())));
        let _ = quem_espera.set(codigo.unwrap_or(1));
    });
    Ok(Umu { registro, comeco, saida })
}

/// O que uma linha do registro do umu quer dizer para a pessoa, e se é demorado. Nada: não muda a tela.
fn explicar(linha: &str) -> Option<(String, bool)> {
    let info = &linha[linha.find("INFO: ")? + 6..];
    if let Some(resto) = info.strip_prefix("Downloading ") {
        let arquivo = resto.split(char::is_whitespace).next().unwrap_or("").trim_end_matches("...");
        let nome = arquivo.split(".tar").next().unwrap_or(arquivo);
        return Some(if nome.to_lowercase().contains("proton") { (format!("Baixando {}", nome.trim_end_matches("-x86_64")), true) } else { ("Baixando componentes".into(), true) });
    }
    if info.starts_with("Extracting") || info.contains(" -> ") {
        return Some(("Instalando Proton".into(), true));
    }
    if ["Updating", "Restoring", "Verifying"].iter().any(|p| info.starts_with(p)) {
        return Some(("Atualizando Proton".into(), true));
    }
    ["Using ", "Running "].iter().any(|p| info.starts_with(p)).then(|| ("Iniciando".into(), false))
}

fn sem_internet(linha: &str) -> bool {
    let l = linha.to_lowercase();
    ["network error", "failed to acquire release", "nameresolution", "max retries", "protonpath"].iter().any(|t| l.contains(t))
}

#[derive(Debug, PartialEq)]
pub enum Fim {
    Abriu,
    /// O umu desistiu; `true` quando foi falta de internet.
    Falhou(bool),
}

/// Sem jogo nem download por este tempo, a janela sai da frente: o jogo pode estar num processo desconhecido.
const QUIETO: Duration = Duration::from_secs(45);
const DEPOIS_DE_SAIR: Duration = Duration::from_secs(5);
const DESISTIR: Duration = Duration::from_secs(40 * 60);

/// O umu continua trabalhando depois que o jogo é "aberto" (na primeira vez baixa o Proton, que tem centenas de MB). Conta
/// o que ele está fazendo e termina quando o jogo aparece, ou quando ele desiste.
pub fn acompanhar(umu: &Umu, aberto: impl Fn() -> bool, mut contar: impl FnMut(&str)) -> Fim {
    let inicio = Instant::now();
    let (mut lido, mut resto) = (umu.comeco, String::new());
    let (mut rede, mut ocupado, mut mudou) = (false, false, Instant::now());
    let mut saiu: Option<Instant> = None;
    while inicio.elapsed() < DESISTIR {
        std::thread::sleep(Duration::from_millis(500));
        let mut novo = Vec::new();
        if let Ok(mut f) = fs::File::open(&umu.registro) {
            if f.seek(SeekFrom::Start(lido)).is_ok() {
                lido += f.take(1 << 20).read_to_end(&mut novo).unwrap_or(0) as u64;
            }
        }
        resto.push_str(&String::from_utf8_lossy(&novo));
        while let Some(i) = resto.find(['\r', '\n']) {
            let linha: String = resto.drain(..=i).collect();
            // A nossa própria linha, com PROTONPATH=…
            if linha.starts_with("Command:") {
                continue;
            }
            rede |= sem_internet(&linha);
            // Chegou a rodar: o Proton está aqui, e o que vier depois não é falta de internet.
            if linha.contains("INFO: Running ") {
                rede = false;
            }
            if let Some((texto, demora)) = explicar(&linha) {
                (ocupado, mudou) = (demora, Instant::now());
                contar(&texto);
            }
        }
        if aberto() {
            return Fim::Abriu;
        }
        if let Some(codigo) = umu.saida.get() {
            if *codigo == 0 {
                return Fim::Abriu;
            }
            // Alguns jogos abrem por um programa que fecha logo (às vezes com "erro") e deixa o jogo: espera um pouco.
            let quando = *saiu.get_or_insert_with(Instant::now);
            if rede || quando.elapsed() >= DEPOIS_DE_SAIR {
                registrar(&format!("Proton: o umu terminou sem abrir o jogo (código {codigo})"));
                return Fim::Falhou(rede);
            }
            continue;
        }
        if !ocupado && mudou.elapsed() > QUIETO {
            return Fim::Abriu;
        }
    }
    Fim::Abriu
}

/// Por que não abriu, em uma frase.
pub fn motivo(rede: bool) -> &'static str {
    if python().is_none() {
        "Falta o Python 3.10 ou mais novo. Instale pelo gerenciador de programas do sistema."
    } else if rede {
        "Não foi possível baixar o Proton. Confira a internet e tente de novo."
    } else {
        "Tente outra versão do Proton nas opções do jogo."
    }
}

// ---- prefixos ----

pub fn prefixo_padrao(pastas: &Pastas, objeto: &str) -> PathBuf {
    pastas.dados.join("wine-prefixes").join(objeto)
}

/// A "pasta do Windows" em que o jogo roda.
pub fn prefixo_do_jogo(pastas: &Pastas, escolhido: &str, objeto: &str) -> String {
    if escolhido.is_empty() { prefixo_padrao(pastas, objeto).to_string_lossy().into_owned() } else { escolhido.to_string() }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn linhas_do_umu() {
        let e = |l: &str| explicar(l);
        assert_eq!(e("INFO: Downloading GE-Proton10-26-x86_64.tar.gz (430 MiB)"), Some(("Baixando GE-Proton10-26".into(), true)));
        assert_eq!(e("[umu] INFO: Downloading SteamLinuxRuntime_sniper.tar.xz..."), Some(("Baixando componentes".into(), true)));
        assert_eq!(e("INFO: /tmp/x -> /home/y"), Some(("Instalando Proton".into(), true)));
        assert_eq!(e("INFO: Running umu-run"), Some(("Iniciando".into(), false)));
        assert_eq!(e("fixme:ntdll coisa"), None);
        assert!(sem_internet("ERROR: Max retries exceeded"));
    }

    #[test]
    fn discos_da_steam() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/mnt/jogos/Steam\"\n\t\t\"label\"\t\t\"\"\n";
        assert_eq!(bibliotecas_da_steam(vdf), [PathBuf::from("/mnt/jogos/Steam")]);
    }

    fn umu_de_mentira(linhas: &str, codigo: Option<i32>) -> Umu {
        let registro = std::env::temp_dir().join(format!("umu-teste-{}-{:?}.log", std::process::id(), std::thread::current().id()));
        fs::write(&registro, format!("antigo: PROTONPATH\n{linhas}")).unwrap();
        let saida = Arc::new(OnceLock::new());
        if let Some(c) = codigo {
            let _ = saida.set(c);
        }
        Umu { registro, comeco: "antigo: PROTONPATH\n".len() as u64, saida }
    }

    #[test]
    fn fim_da_abertura() {
        let mut textos = Vec::new();
        let umu = umu_de_mentira("INFO: Downloading GE-Proton10-1.tar.gz...\nINFO: Running x\n", Some(0));
        assert_eq!(acompanhar(&umu, || false, |t| textos.push(t.to_string())), Fim::Abriu);
        assert_eq!(textos, ["Baixando GE-Proton10-1", "Iniciando"]);
        let umu = umu_de_mentira("Failed to acquire release\n", Some(1));
        assert_eq!(acompanhar(&umu, || false, |_| ()), Fim::Falhou(true));
        // O jogo já apareceu: não importa como o umu terminou.
        let umu = umu_de_mentira("", Some(1));
        assert_eq!(acompanhar(&umu, || true, |_| ()), Fim::Abriu);
    }
}
