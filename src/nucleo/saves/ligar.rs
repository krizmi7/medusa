//! Ligar e desligar "Salvar no meu Google Drive", com a chave que a pessoa criou no Google.

use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

use super::drive;
use crate::motor::{motor, registrar};
use crate::nucleo::{banco, conta, leituras, perfil, rede, util};

const PREFERENCIAS: &str = "libre.preferences";

/// O formato da chave "App para computador". Um segredo colado com sobras só falharia no fim, depois do navegador.
fn conferir(id: &str, segredo: &str) -> Result<(), String> {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{6,}-[a-z0-9]{16,}\.apps\.googleusercontent\.com$").unwrap());
    static SEGREDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^GOCSPX-[A-Za-z0-9_-]{20,}$").unwrap());
    if id.is_empty() || segredo.is_empty() {
        return Err("Informe Client ID e Client secret".into());
    }
    if !ID.is_match(id) {
        return Err("O Client ID não está no formato do Google (números-letras.apps.googleusercontent.com). Use o arquivo .json da chave.".into());
    }
    if !SEGREDO.is_match(segredo) {
        return Err("O Client secret não está no formato do Google (começa com GOCSPX-, sem aspas nem vírgulas). Use o arquivo .json da chave.".into());
    }
    Ok(())
}

/// O Rclone esperando a pessoa autorizar no navegador, e o endereço que ele abriu.
static AUTORIZANDO: Mutex<Option<Child>> = Mutex::new(None);
static LINK: Mutex<Option<String>> = Mutex::new(None);

pub fn link_da_autorizacao() -> Option<String> {
    LINK.lock().unwrap().clone()
}

/// A pessoa desistiu, ou a Medusa vai fechar.
pub fn desistir() {
    if let Some(rclone) = AUTORIZANDO.lock().unwrap().as_mut() {
        let _ = rclone.kill();
    }
}

/// A conta ainda sem autorização. A chave vai pelo arquivo, que só a pessoa lê, e não pela linha de comando do Rclone, que
/// qualquer programa do PC consegue ver.
fn conta_nova(outras: &str, id: &str, segredo: &str) -> String {
    let mut fora = false;
    let mut texto = String::new();
    for linha in outras.lines() {
        if linha.trim().starts_with('[') {
            fora = linha.trim() == "[pessoal]";
        }
        if !fora {
            texto += linha;
            texto.push('\n');
        }
    }
    texto + &format!("[pessoal]\ntype = drive\nclient_id = {id}\nclient_secret = {segredo}\nscope = drive.file\n")
}

/// Espera a pessoa autorizar. O Rclone sozinho esperaria para sempre.
fn autorizar(conta: &Path) -> Result<(), &'static str> {
    const FALHOU: &str = "A autorização do Google Drive falhou ou expirou. A conexão anterior foi preservada.";
    let mut c = Command::new(drive::programa());
    c.args(["config", "update", "pessoal", "config_is_local", "true"]).arg("--config").arg(conta);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    crate::sistema::ambiente_original(&mut c);
    let mut rclone = crate::sistema::abrir_junto(c).map_err(|_| FALHOU)?;
    let saida = rclone.stderr.take();
    *AUTORIZANDO.lock().unwrap() = Some(rclone);
    std::thread::spawn(move || {
        for linha in saida.into_iter().flat_map(|s| std::io::BufReader::new(s).lines()).map_while(Result::ok) {
            if let Some(i) = linha.find("http://127.0.0.1:") {
                *LINK.lock().unwrap() = linha[i..].split_whitespace().next().map(String::from);
            }
        }
    });
    let comecou = Instant::now();
    let fim = loop {
        let estado = AUTORIZANDO.lock().unwrap().as_mut().and_then(|r| r.try_wait().transpose());
        match estado {
            Some(Ok(estado)) => break Some(estado),
            Some(Err(_)) => break None,
            None if comecou.elapsed() > Duration::from_secs(600) => desistir(),
            None => {}
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    AUTORIZANDO.lock().unwrap().take();
    LINK.lock().unwrap().take();
    match fim {
        Some(f) if f.success() && std::fs::read_to_string(conta).is_ok_and(|t| t.lines().any(|l| l.trim().starts_with("token ="))) => Ok(()),
        Some(f) if f.code().is_none() && comecou.elapsed() < Duration::from_secs(600) => Err("Conexão cancelada. Nada mudou."),
        _ => Err(FALHOU),
    }
}

/// Troca um código inventado: o Google responde "invalid_grant" se a chave existe e o segredo confere (o código é que é
/// falso), e "invalid_client" se não. Nada é autorizado.
pub fn conferir_com_o_google(p: &Value) -> &'static str {
    let campo = |c: &str| p[c].as_str().unwrap_or("").trim().to_string();
    let (id, segredo) = (campo("clientId"), campo("clientSecret"));
    let resposta = rede::agente()
        .post(&*rede::endereco("https://oauth2.googleapis.com/token"))
        .config()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .send_form([("client_id", id.as_str()), ("client_secret", &segredo), ("code", "medusa_verificacao"), ("redirect_uri", "http://127.0.0.1"), ("grant_type", "authorization_code")]);
    let texto = resposta.ok().and_then(|r| r.into_body().read_to_string().ok()).unwrap_or_default();
    let v: Value = serde_json::from_str(&texto).unwrap_or_default();
    match v["error"].as_str() {
        Some("invalid_grant") => "ok",
        Some("invalid_client") => "recusada",
        Some("unauthorized_client" | "redirect_uri_mismatch") => "tipo",
        _ => "sem-resposta",
    }
}

/// Abre o navegador para a pessoa autorizar. A conta de antes só é trocada se a nova funcionar.
fn conectar(id: &str, segredo: &str) -> Result<(), String> {
    struct Apagar(std::path::PathBuf);
    impl Drop for Apagar {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let conta = drive::conta();
    let nova = Apagar(conta.with_file_name(format!("rclone-{}.conf", util::codigo_novo())));
    let antes = match std::fs::read_to_string(&conta) {
        Ok(texto) => texto,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err("Não consegui ler a conexão que já existe. Por segurança, nada mudou.".into()),
    };
    if antes.contains("RCLONE_ENCRYPT_V") {
        return Err("A conexão que já existe está protegida por senha. Por segurança, nada mudou.".into());
    }
    std::fs::create_dir_all(conta.parent().unwrap()).map_err(|e| e.to_string())?;
    drive::gravar_so_minha(&nova.0, conta_nova(&antes, id, segredo).as_bytes()).map_err(|e| e.to_string())?;
    let com = |args: &[&str]| drive::linha_com(&nova.0, &args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    autorizar(&nova.0)?;
    // Confere o acesso sem criar nada.
    com(&["lsf", "pessoal:", "--dirs-only"]).map_err(String::from)?;
    drive::parar();
    crate::so::renomear(&nova.0, &conta).map_err(|e| e.to_string())
}

fn mudar(ligado: bool) -> Result<(), String> {
    let mut p = leituras::ajustes_da_medusa();
    p["drive"] = json!(ligado);
    banco::por("", PREFERENCIAS, &p)?;
    let _ = std::fs::remove_file(recado("drive-ligar.json"));
    avisar_o_assistente();
    Ok(())
}

fn ligar(chave: Option<(&str, &str)>) -> Result<Value, String> {
    match chave {
        Some((id, segredo)) => {
            conectar(id, segredo)?;
            drive::conta_mudou();
        }
        None if leituras::chave_do_drive()["configured"] != true => return Err("Configure seu próprio Client ID do Google Drive nas opções abaixo.".into()),
        None => {}
    }
    drive::preparar_pasta()?;
    drive::da_linha(&["mkdir".into(), drive::SAVES.into()]).map_err(String::from)?;
    mudar(true)?;
    if chave.is_some() {
        perfil::esquecer_conta();
    }
    // O perfil, a biblioteca, as conquistas e as fontes de lá se juntam com os daqui.
    if let Err(e) = perfil::baixar(false) {
        registrar(&format!("ERRO: perfil, ao conectar o Google Drive: {e}"));
    }
    conta::sincronizar(true);
    super::enviar_pendentes();
    Ok(leituras::ajustes_da_medusa())
}

pub fn pelos_ajustes(p: &Value) -> Result<Value, String> {
    match p["enabled"].as_bool() {
        Some(true) => ligar(None),
        Some(false) => {
            mudar(false)?;
            drive::esquecer();
            Ok(leituras::ajustes_da_medusa())
        }
        None => Err("Opção inválida".into()),
    }
}

pub fn com_a_chave(p: &Value) -> Result<Value, String> {
    let campo = |c: &str| p[c].as_str().unwrap_or("").trim().to_string();
    let (id, segredo) = (campo("clientId"), campo("clientSecret"));
    conferir(&id, &segredo)?;
    ligar(Some((&id, &segredo)))
}

// ---- recados com o Assistente do Google Drive, um programa separado ----

fn recado(nome: &str) -> std::path::PathBuf {
    motor().pastas.dados.join("libre").join(nome)
}

fn ler(arquivo: &Path) -> Value {
    std::fs::read_to_string(arquivo).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null)
}

/// O assistente só precisa saber se a opção está ligada.
pub fn avisar_o_assistente() {
    let (arquivo, ligado) = (recado("drive-estado.json"), leituras::ajustes_da_medusa()["drive"] == true);
    if ler(&arquivo)["ligado"] != ligado {
        let _ = util::gravar_arquivo(&arquivo, json!({ "versao": 1, "ligado": ligado, "atualizadoEm": util::agora_iso() }).to_string().as_bytes());
    }
}

/// Uma conta conectada pelo assistente com a Medusa fechada: liga a opção.
pub fn pedido_do_assistente() {
    avisar_o_assistente();
    if ler(&recado("drive-ligar.json"))["ligar"] != true {
        return;
    }
    if leituras::chave_do_drive()["configured"] != true {
        let _ = std::fs::remove_file(recado("drive-ligar.json"));
        return;
    }
    if !crate::nucleo::rede::conectado() {
        return;
    }
    perfil::esquecer_conta();
    drive::conta_mudou();
    match ligar(None) {
        Ok(_) => drive::notificar("Google Drive conectado", "Os saves agora são guardados no seu Google Drive."),
        Err(e) => registrar(&format!("ERRO: pedido do assistente do Drive: {e}")),
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn troca_so_a_conta_pessoal() {
        let antes = "[outra]\ntype = x\n\n[pessoal]\ntype = drive\ntoken = velho\n[mais]\na = b\n";
        assert_eq!(super::conta_nova(antes, "I", "S"), "[outra]\ntype = x\n\n[mais]\na = b\n[pessoal]\ntype = drive\nclient_id = I\nclient_secret = S\nscope = drive.file\n");
        assert!(super::conta_nova("", "I", "S").starts_with("[pessoal]\n"));
    }

    #[test]
    fn formato_da_chave() {
        let id = "123456789012-abcdefghijklmnop1234.apps.googleusercontent.com";
        assert!(super::conferir(id, "GOCSPX-abcdefghijklmnopqrstuvwx").is_ok());
        assert!(super::conferir(id, "\"GOCSPX-abcdefghijklmnopqrstuvwx\"").is_err());
        assert!(super::conferir("abc", "GOCSPX-abcdefghijklmnopqrstuvwx").is_err());
        assert!(super::conferir("", "").is_err());
    }
}
