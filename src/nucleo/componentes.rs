//! Os componentes que muitos jogos do Windows pedem: .NET 4, DirectX, OpenAL, Visual C++ e XNA.
//!
//! Vêm do repositório público do Hydra Launcher (hydralauncher/hydra-common-redist), sempre na mesma versão: o SHA-256 de cada
//! arquivo é conferido ao baixar e de novo antes de rodar como administrador. Se o repositório mudar ou sumir, nada diferente é
//! executado: no máximo, o download falha.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::json;

use super::abrir::Janela;
use super::saves::arquivos::hex;
use super::{banco, rede, util};
use crate::motor::{motor, registrar};
use crate::sistema;

const ENDERECO: &str = "https://github.com/hydralauncher/hydra-common-redist/raw/1e1e479301dc476bc52c8fc3c621e53d74390a23";
const ARQUIVOS: [(&str, &str); 6] = [
    ("dotNetFx40_Full_setup.exe", "fa1afff978325f8818ce3a559d67a58297d9154674de7fd8eb03656d93104425"),
    ("directx_Jun2010_redist.exe", "053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b"),
    ("oalinst.exe", "b8f39714d41e009f75efb183c37100f2cbabb71784bbd243be881ac5b42d86fd"),
    ("install.bat", "f1b688ceea493bda09607aa900da335b2911dcab9969f06878ab7534f3567cce"),
    ("xnafx40_redist.msi", "e6c41d692ebcba854dad4b1c52bb7ddd05926bad3105595d6596b8bab01c25e7"),
    ("VisualCppRedist_AIO_x86_x64.exe", "341513a8c49e3780bc01acde9c893e8176072412f042e83f2a9f296e6328eba4"),
];
/// A conferência da Medusa até a 1.4: já deu certo neste PC.
const CERTO: &str = "commonRedistPassed";
/// A pessoa respondeu "Não" ao Windows: não perguntar de novo sozinha.
const RECUSADO: &str = "medusa.componentes.recusado";

fn pasta() -> PathBuf {
    motor().pastas.dados.join("CommonRedist")
}

/// O que ainda falta no Windows.
pub fn faltando() -> Vec<&'static str> {
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
    let ha = |partes: &[&str]| partes.iter().fold(windows.clone(), |p, x| p.join(x)).exists();
    let xna = |onde: &str| ha(&["Microsoft.NET", "assembly", onde, "Microsoft.Xna.Framework"]);
    [
        ("Visual C++", ha(&["System32", "vcruntime140.dll"]) && ha(&["System32", "msvcp140.dll"])),
        ("DirectX", ha(&["System32", "d3dx9_43.dll"])),
        ("OpenAL", ha(&["System32", "OpenAL32.dll"])),
        (".NET 4", ha(&["Microsoft.NET", "Framework", "v4.0.30319", "clr.dll"])),
        ("XNA", xna("GAC_32") || xna("GAC_MSIL")),
    ]
    .into_iter()
    .filter(|c| !c.1)
    .map(|c| c.0)
    .collect()
}

fn confere(arquivo: &Path, certo: &str) -> bool {
    use sha2::Digest;
    let Ok(mut f) = std::fs::File::open(arquivo) else { return false };
    let mut conta = sha2::Sha256::new();
    std::io::copy(&mut f, &mut conta).is_ok() && hex(&conta.finalize()) == certo
}

/// Baixa o que falta e confere tudo.
fn baixar(contar: &dyn Fn(String)) -> Result<(), String> {
    use sha2::Digest;
    const FALHOU: &str = "Não foi possível baixar os componentes. Verifique a internet e tente de novo.";
    std::fs::create_dir_all(pasta()).map_err(|e| e.to_string())?;
    for (i, (nome, certo)) in ARQUIVOS.iter().enumerate() {
        let arquivo = pasta().join(nome);
        if confere(&arquivo, certo) {
            continue;
        }
        contar(format!("Baixando ({}/{})", i + 1, ARQUIVOS.len()));
        let dados = rede::bytes(&format!("{ENDERECO}/{nome}"), 900, 300 * 1024 * 1024).map_err(|e| {
            registrar(&format!("componentes: {nome}: {e}"));
            FALHOU
        })?;
        if hex(&sha2::Sha256::digest(&dados)) != *certo {
            registrar(&format!("componentes: {nome} diferente da versão conferida"));
            return Err("Um arquivo baixado não confere com a versão verificada. Nada foi instalado.".into());
        }
        util::gravar_arquivo(&arquivo, &dados).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(PartialEq, Debug)]
enum Falha {
    Recusado,
    Outra(String),
}

/// Roda o instalador como administrador e espera terminar.
fn instalar(contar: &dyn Fn(String)) -> Result<(), Falha> {
    if ARQUIVOS.iter().any(|(nome, certo)| !confere(&pasta().join(nome), certo)) {
        return Err(Falha::Outra("Os arquivos dos componentes não conferem. Tente de novo para baixá-los outra vez.".into()));
    }
    let registro = std::env::temp_dir().join("common_redist_install.log");
    let _ = std::fs::write(&registro, "");
    contar("Esperando a permissão do Windows".into());
    // Dentro do cmd, o caminho precisa de um par de aspas a mais.
    let args = format!("/d /c \"\"{}\"\"", util::como_texto(&pasta().join("install.bat")));
    let aberto = match sistema::executar_e_seguir(&crate::pastas::do_sistema("cmd.exe"), &args, Some(&pasta()), true, true) {
        Ok(a) => a,
        Err(sistema::RECUSADO) => return Err(Falha::Recusado),
        Err(e) => return Err(Falha::Outra(std::io::Error::from_raw_os_error(e).to_string())),
    };
    let ultima = || std::fs::read(&registro).ok().and_then(|b| String::from_utf8_lossy(&b).lines().map(str::trim).rfind(|l| !l.is_empty()).map(String::from)).unwrap_or_default();
    let (inicio, mut dita) = (Instant::now(), String::new());
    while !aberto.fechou() {
        if inicio.elapsed() > Duration::from_secs(10 * 60) {
            return Err(Falha::Outra("A instalação demorou demais. Reinicie o PC e tente de novo.".into()));
        }
        let linha = ultima();
        if linha != dita {
            if let Some(nome) = linha.strip_prefix("Installing ") {
                contar(format!("Instalando {}", nome.trim_end_matches('.')));
            }
            dita = linha;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if ultima().contains("Installation complete") { Ok(()) } else { Err(Falha::Outra("O instalador dos componentes terminou com erro.".into())) }
}

// ---- pelos Ajustes ----

#[derive(Clone, Default)]
pub struct Situacao {
    pub andando: bool,
    pub texto: String,
    pub erro: bool,
}

static SITUACAO: Mutex<Option<Situacao>> = Mutex::new(None);
static ANDANDO: AtomicBool = AtomicBool::new(false);

pub fn situacao() -> Situacao {
    SITUACAO.lock().unwrap().clone().unwrap_or_default()
}

fn dizer(andando: bool, texto: impl Into<String>, erro: bool) {
    *SITUACAO.lock().unwrap() = Some(Situacao { andando, texto: texto.into(), erro });
    motor().acordar();
}

pub fn pelo_botao() {
    if ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    dizer(true, "Preparando", false);
    std::thread::spawn(|| {
        let contar = |t: String| dizer(true, t, false);
        match baixar(&contar).map_err(Falha::Outra).and_then(|_| instalar(&contar)) {
            Ok(()) => {
                let falta = faltando();
                if falta.is_empty() {
                    let _ = banco::por("", CERTO, &json!(true));
                    dizer(false, "Componentes instalados.", false);
                } else {
                    dizer(false, format!("Ainda falta: {}. Reinicie o PC e tente de novo.", falta.join(", ")), true);
                }
            }
            Err(Falha::Recusado) => dizer(false, "O Windows não recebeu a permissão.", true),
            Err(Falha::Outra(e)) => dizer(false, e, true),
        }
        ANDANDO.store(false, Ordering::SeqCst);
    });
}

// ---- antes de um jogo ----

/// Na primeira vez, instala o que falta. Nunca impede o jogo de abrir, e não insiste com quem recusou.
pub fn antes_de_jogar(janela: &Janela) {
    if banco::pegar("", CERTO) == true || banco::pegar("", RECUSADO) == true || ANDANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    let falta = faltando();
    if falta.is_empty() {
        let _ = banco::por("", CERTO, &json!(true));
    } else {
        registrar(&format!("componentes que faltam: {}", falta.join(", ")));
        let contar = |t: String| janela.contar("proton", Some(&t));
        match baixar(&contar).map_err(Falha::Outra).and_then(|_| instalar(&contar)) {
            // O que ainda falta depois disto não vai entrar tentando de novo a cada jogo.
            Ok(()) => drop(banco::por("", CERTO, &json!(true))),
            Err(Falha::Recusado) => drop(banco::por("", RECUSADO, &json!(true))),
            Err(Falha::Outra(e)) => registrar(&format!("componentes não instalados: {e}")),
        }
    }
    ANDANDO.store(false, Ordering::SeqCst);
}
