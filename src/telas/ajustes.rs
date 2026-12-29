//! Configurações: as mesmas páginas e opções da Medusa.

use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota};
use crate::avisos;
use crate::dados::milhares;
use crate::motor::{motor, Resposta};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Parte {
    #[default]
    Geral,
    Drive,
    Downloads,
    Avisos,
    Conteudo,
    Integracoes,
    Proton,
    Compatibilidade,
    Copia,
    Sobre,
}

const PARTES: [(Parte, Icone, &str); 10] = [
    (Parte::Geral, Icone::Engrenagem, "Geral"),
    (Parte::Drive, Icone::Disco, "Salvar no Drive"),
    (Parte::Downloads, Icone::Baixar, "Downloads"),
    (Parte::Avisos, Icone::Sino, "Notificações"),
    (Parte::Conteudo, Icone::Jogar, "Conteúdo e jogabilidade"),
    (Parte::Integracoes, Icone::Nuvem, "Integrações"),
    (Parte::Proton, Icone::Controle, "Proton"),
    (Parte::Compatibilidade, Icone::ChaveDeBoca, "Compatibilidade"),
    (Parte::Copia, Icone::Arquivo, "Backup"),
    (Parte::Sobre, Icone::Info, "Sobre a Medusa"),
];

#[derive(Clone, Default)]
pub struct Fonte {
    pub(super) id: String,
    pub(super) nome: String,
    pub(super) lugar: String,
    pub(super) marca: String,
    pub(super) situacao: String,
    pub(super) downloads: u64,
    pub(super) fixada: bool,
    /// Os jogos novos vêm do site: sim, não está lá, ou ainda não se sabe.
    pub(super) pelo_site: Option<bool>,
}

/// O que vai na cópia de segurança, para guardar ou para trazer de volta.
#[derive(Clone, Default)]
pub struct Copia {
    /// Vazio: guardar. Com o caminho do arquivo: trazer de volta.
    arquivo: String,
    tem: [bool; 3],
    marcado: [bool; 3],
    saves: bool,
    todos: bool,
    /// Pasta de cada save, o nome do jogo e se está marcado.
    jogos: Vec<(String, String, bool)>,
    busca: String,
}

#[derive(Default)]
pub struct Estado {
    pub parte: Parte,
    pub(super) pedida: bool,
    pub(super) pedidos: Vec<(&'static str, Resposta)>,
    pub(super) pasta_padrao: String,
    /// Sem instalação (portátil) não dá para abrir junto com o sistema.
    pub(super) portatil: bool,
    /// Pasta nova que precisa ocupar o lugar de uma das guardadas.
    pub(super) trocar_pasta: Option<(String, usize)>,

    pub(super) fontes: Vec<Fonte>,
    pub(super) adicionar: bool,
    /// Arquivos de fonte que faltam ler e o que deu errado.
    pub(super) a_ler: Vec<String>,
    pub(super) lendo: Option<(String, Resposta)>,
    pub(super) lidas: usize,
    pub(super) erros_das_fontes: Vec<String>,
    pub(super) apagar_fontes: bool,
    pub(super) reler_em: Option<Instant>,
    pub(super) limite: Option<String>,

    pub(super) volume: Option<(f32, Instant)>,
    pub(super) apagar_colecoes: bool,

    pub(super) drive: Option<bool>,
    pub(super) chave: Value,
    pub(super) situacao: Value,
    pub(super) assistente: Option<super::assistente::Assistente>,
    pub(super) conta: String,
    pub(super) buscando_conta: bool,
    pub(super) recado: Option<(String, bool)>,
    pub(super) digitar: bool,
    pub(super) id: String,
    pub(super) segredo: String,

    pub(super) debrid: Option<bool>,
    pub(super) usar_debrid: Option<bool>,
    pub(super) codigo: Option<String>,

    pub(super) protons: Vec<(String, String)>,
    pub(super) tem: [bool; 2],
    pub(super) dlls: Vec<Value>,
    pub(super) erro_da_dll: String,
    pub(super) copia: Option<Copia>,
}

impl Estado {
    /// Para o passeio de teste.
    pub fn ver_parte(&mut self, i: usize) {
        self.parte = PARTES[i].0;
    }

    pub fn ler_drive(&mut self) {
        if self.pedida {
            self.pedir("situacao", motor().api("post", "/local/drive/state", json!({})));
        }
    }

    pub(crate) fn pedir(&mut self, qual: &'static str, resposta: Resposta) {
        self.pedidos.push((qual, resposta));
    }

    pub(super) fn esperando(&self, qual: &str) -> bool {
        self.pedidos.iter().any(|(q, _)| *q == qual)
    }

    pub(super) fn ler_tudo(&mut self) {
        self.pedida = true;
        for (qual, canal) in [
            ("pasta", "getDefaultDownloadsPath"),
            ("portatil", "isPortableVersion"),
            ("fontes", "getDownloadSources"),
            ("protons", "getInstalledProtonVersions"),
            ("gamemode", "isGamemodeAvailable"),
            ("mangohud", "isMangohudAvailable"),
        ] {
            self.pedir(qual, motor().pedir(canal, json!([])));
        }
        self.pedir("dlls", motor().api("post", "/local/mod-dll", json!({})));
        self.ler_conta();
        self.ler_drive();
    }

    fn ler_conta(&mut self) {
        self.pedir("drive", motor().api("get", "/local/preferences", json!({})));
        self.pedir("chave", motor().api("get", "/local/drive/status", json!({})));
    }
}

const ABRIR_JUNTO: &str = "runAtStartup";
const ESCONDIDA: &str = "startMinimized";
pub(super) const LUGAR_DO_AVISO: &str = "achievementCustomNotificationPosition";
/// No guardado da interface: isto fica fora das preferências.
pub const ANIMAR: &str = "/animacoes";

/// Cartão com um título, da altura do que tiver dentro.
fn quadro<R>(ui: &mut Ui, l: f32, nome: &str, vao: f32, dentro: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let r = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA)).corner_radius(14).inner_margin(20).show(ui, |ui| {
        let l = l - 42.0;
        ui.set_width(l);
        if !nome.is_empty() {
            let t = faixa(ui, l, 20.0);
            escrever(ui.painter(), t.left_center(), Align2::LEFT_CENTER, nome, titulo(15.0), TEXTO);
            ui.add_space(vao);
        }
        dentro(ui, l)
    });
    ui.add_space(16.0);
    r.inner
}

pub(super) fn texto_corrido(ui: &mut Ui, l: f32, texto: &str, tamanho: f32, cor: Color32) {
    let t = compor(ui.painter(), texto, corpo(tamanho), cor, l, 12);
    let q = faixa(ui, l, t.size().y);
    ui.painter().galley(q.min, t, cor);
}

/// Uma opção de ligar e desligar. Devolve true quando clicaram.
fn opcao(kit: &mut Kit, ui: &mut Ui, q: Rect, id: &str, nome: &str, ligada: bool, pode: bool) -> bool {
    let p = ui.painter().clone();
    let cor = if pode { TEXTO_SUAVE } else { com(TEXTO_SUAVE, 0.5) };
    caber(&p, q.left_center() - vec2(0.0, 9.5), nome, corpo(14.0), cor, q.width() - 54.0, 1);
    if pode {
        p.hline(q.x_range(), q.bottom() - 0.5, Stroke::new(1.0, branco(10)));
    }
    // O nome também liga e desliga.
    let r = ui.interact(q.with_max_x(q.right() - 46.0), ui.scope_id().with((id, "nome")), if pode { Sense::click() } else { Sense::hover() });
    mao(&r, pode);
    let c = kit.chave_com(ui, q.right_center(), id, ligada, pode);
    pode && (r.clicked() || c.clicked())
}

/// Campo que só mostra um valor, com um botão ao lado. Devolve true quando clicaram nele.
#[allow(clippy::too_many_arguments)]
fn campo_fixo(kit: &mut Kit, ui: &mut Ui, l: f32, nome: &str, valor: &str, botao: &str, icone: Option<Icone>, ligado: bool) -> bool {
    rotulo(ui, l, nome);
    let q = faixa(ui, l, 40.0);
    let p = ui.painter().clone();
    let w = kit.largura_do_botao(&p, botao, icone.is_some(), 13.0);
    let campo = q.with_max_x(q.right() - w - 8.0);
    p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
    caber(&p, campo.left_center() + vec2(10.0, -9.5), valor, corpo(14.0), TEXTO, campo.width() - 20.0, 1);
    kit.botao(ui, Rect::from_min_size(pos2(campo.right() + 8.0, q.top() + 1.0), vec2(w, 38.0)), ("campo-fixo", nome, valor), botao, icone, Estilo::Contorno, ligado).clicked()
}

/// Botões da esquerda para a direita. Devolve o clicado.
pub(super) fn fileira(kit: &mut Kit, ui: &mut Ui, l: f32, quais: &[(&str, Option<Icone>, Estilo, bool)]) -> Option<usize> {
    let q = faixa(ui, l, 38.0);
    let mut x = q.left();
    let mut clicado = None;
    for (i, (nome, icone, estilo, ligado)) in quais.iter().enumerate() {
        let w = kit.largura_do_botao(ui.painter(), nome, icone.is_some(), 13.0);
        if kit.botao(ui, Rect::from_min_size(pos2(x, q.top()), vec2(w, 38.0)), ("fileira", nome), nome, *icone, *estilo, *ligado).clicked() {
            clicado = Some(i);
        }
        x += w + 8.0;
    }
    clicado
}

fn erro_limpo(e: &str) -> String {
    let mut e = e.trim();
    while let Some((antes, depois)) = e.split_once(": ") {
        if antes.ends_with("Error") || antes.starts_with("Error invoking") { e = depois } else { break }
    }
    e.to_string()
}

/// A chave do Google, do arquivo .json que ele baixa ou do que a Medusa salva.
pub(super) fn chave_do_arquivo(texto: &str) -> Result<(String, String), &'static str> {
    let v: Value = serde_json::from_str(texto).map_err(|_| "O arquivo não é um JSON válido. Escolha o client_secret_….json baixado do Google Cloud.")?;
    if v["web"].is_object() {
        return Err("Esta chave é do tipo “Aplicativo da Web”. No Google Cloud, crie uma do tipo “App para computador”.");
    }
    let campos = if v["installed"].is_object() { &v["installed"] } else { &v };
    match (campos["client_id"].as_str(), campos["client_secret"].as_str()) {
        (Some(id), Some(segredo)) => Ok((id.trim().into(), segredo.trim().into())),
        _ => Err("Este arquivo não tem uma chave do Google (client_id e client_secret)."),
    }
}

/// O que foi digitado: aceita o JSON inteiro colado e ignora sobras em volta.
fn chave_digitada(id: &str, segredo: &str) -> Result<(String, String), &'static str> {
    if let Some(tudo) = [id, segredo].into_iter().find(|t| t.trim().starts_with('{')) {
        return chave_do_arquivo(tudo);
    }
    let pedaco = |t: &str, serve: &dyn Fn(&str) -> bool| t.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c))).find(|p| serve(p)).unwrap_or(t.trim()).to_string();
    Ok((pedaco(id, &|p| p.ends_with(".apps.googleusercontent.com")), pedaco(segredo, &|p| p.starts_with("GOCSPX-"))))
}

/// O limite de velocidade, na unidade que a pessoa escolheu.
fn mostrar_limite(bytes: f64, em_mega: bool) -> String {
    let v = if em_mega { bytes / 1_048_576.0 } else { bytes * 8.0 / 1e6 };
    crate::ingles::numero(format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').replace('.', ","))
}

fn ler_limite(texto: &str, em_mega: bool) -> Option<u64> {
    let v = texto.trim().replace(',', ".").parse::<f64>().ok().filter(|v| *v > 0.0 && *v < 1e6)?;
    Some((if em_mega { v * 1_048_576.0 } else { v * 1e6 / 8.0 }) as u64)
}

/// As pastas guardadas (até quatro, além da padrão) depois de escolher uma nova.
fn guardar_pasta(preferencias: &Value, nova: &str, padrao: &str, no_lugar_de: Option<&str>) -> Option<Value> {
    let mut pastas: Vec<Value> = preferencias["downloadDirectories"].as_array().cloned().unwrap_or_else(|| {
        let antigas = preferencias["optionalDownloadsPaths"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let atual = preferencias["downloadsPath"].as_str();
        let mut vistas = Vec::new();
        for c in atual.into_iter().chain(antigas).filter(|c| !c.is_empty() && *c != padrao) {
            if !vistas.contains(&c) {
                vistas.push(c);
            }
        }
        vistas.into_iter().map(|c| json!({ "path": c, "createdAt": crate::dados::agora_iso(), "source": "manual" })).collect()
    });
    let registro = json!({ "path": nova, "createdAt": crate::dados::agora_iso(), "source": "auto" });
    if nova != padrao && !pastas.iter().any(|d| d["path"] == nova) {
        if let Some(velha) = no_lugar_de {
            pastas.retain(|d| d["path"] != velha);
        } else if pastas.first().is_some_and(|d| d["source"] == "auto") {
            pastas.remove(0);
        } else if pastas.len() >= 4 {
            return None;
        }
        pastas.insert(0, registro);
    }
    let caminhos: Vec<Value> = pastas.iter().map(|d| d["path"].clone()).collect();
    Some(json!({ "downloadsPath": if nova == padrao { Value::Null } else { json!(nova) }, "downloadDirectories": pastas, "optionalDownloadsPaths": caminhos }))
}

impl App {
    pub(super) fn receber_ajustes(&mut self) {
        let mut recados: Vec<(String, bool)> = Vec::new();
        let mut mudar_pasta = None;
        let mut chave_lida = None;
        let e = &mut self.ajustes;
        let mut pedidos = std::mem::take(&mut e.pedidos);
        let mut novos: Vec<(&'static str, Resposta)> = Vec::new();
        pedidos.retain(|(qual, resposta)| {
            let Some(r) = resposta.chegou() else { return true };
            let v = r.as_ref().unwrap_or(&Value::Null);
            let arquivo = || v["filePaths"][0].as_str().map(String::from);
            match *qual {
                "pasta" => e.pasta_padrao = v.as_str().unwrap_or("").into(),
                "portatil" => e.portatil = v == true,
                "fontes" => {
                    let t = |f: &Value, c: &str| f[c].as_str().unwrap_or("").to_string();
                    e.fontes = v.as_array().into_iter().flatten().map(|f| Fonte { id: t(f, "id"), nome: t(f, "name"), lugar: t(f, "url"), marca: t(f, "fingerprint"), situacao: t(f, "status"), downloads: f["downloadCount"].as_u64().unwrap_or(0), fixada: f["pinned"] == true, pelo_site: if !t(f, "url").starts_with("file:") { None } else if f["renewUrl"].is_string() { Some(true) } else { f["renewTriedAt"].is_number().then_some(false) } }).collect();
                    let andando = e.fontes.iter().any(|f| ["PENDING_MATCHING", "MATCHING"].contains(&f.situacao.to_uppercase().as_str()));
                    e.reler_em = andando.then(|| Instant::now() + Duration::from_secs(5));
                }
                "mudou-fonte" | "sincronizou" | "removeu" | "removeu-todas" => {
                    novos.push(("fontes", motor().pedir("getDownloadSources", json!([]))));
                    match (*qual, r) {
                        (_, Err(erro)) => recados.push((erro_limpo(erro), true)),
                        ("sincronizou", _) => recados.push(("Fontes de download sincronizadas".into(), false)),
                        ("removeu", _) => recados.push(("Fonte removida".into(), false)),
                        ("removeu-todas", _) => recados.push(("Todas as fontes de download removidas".into(), false)),
                        _ => {}
                    }
                }
                "arquivos-de-fonte" => e.a_ler.extend(v["filePaths"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from))),
                "escolheu-pasta" => mudar_pasta = arquivo(),
                "protons" => e.protons = v.as_array().into_iter().flatten().filter_map(|v| Some((v["name"].as_str()?.to_string(), v["path"].as_str()?.to_string()))).collect(),
                "gamemode" => e.tem[0] = v == true,
                "mangohud" => e.tem[1] = v == true,
                "dlls" => match r {
                    Ok(v) => {
                        e.dlls = v.as_array().cloned().unwrap_or_default();
                        e.erro_da_dll.clear();
                    }
                    Err(erro) => e.erro_da_dll = erro_limpo(erro),
                },
                "arquivo-da-dll" => {
                    if let Some(c) = arquivo() {
                        novos.push(("dlls", motor().api("post", "/local/mod-dll", json!({ "add": c }))));
                    }
                }
                "drive" => {
                    e.drive = Some(v["drive"] == true);
                    e.buscando_conta = v["drive"] == true;
                    if e.buscando_conta {
                        novos.push(("conta", motor().api("get", "/local/drive/account", json!({}))));
                    } else {
                        e.conta.clear();
                    }
                }
                "chave" => e.chave = v.clone(),
                "situacao" => e.situacao = v.clone(),
                "conta" => {
                    e.buscando_conta = false;
                    e.conta = v["email"].as_str().unwrap_or("").into();
                }
                "ligou-drive" | "desligou-drive" | "conectou-drive" => {
                    novos.push(("drive", motor().api("get", "/local/preferences", json!({}))));
                    novos.push(("chave", motor().api("get", "/local/drive/status", json!({}))));
                    novos.push(("situacao", motor().api("post", "/local/drive/state", json!({}))));
                    e.recado = Some(match (r, *qual) {
                        (Err(erro), _) => (erro_limpo(erro), true),
                        (_, "ligou-drive") => ("Google Drive ligado.".into(), false),
                        (_, "desligou-drive") => ("Google Drive desligado. Nada foi apagado do Drive.".into(), false),
                        _ => {
                            (e.id, e.segredo) = Default::default();
                            if let Some(a) = &mut e.assistente {
                                a.feito = true;
                            }
                            ("Pronto! O Google Drive está conectado com a sua chave.".into(), false)
                        }
                    });
                }
                "testou-drive" => {
                    e.recado = Some(match r {
                        Ok(v) => (v["message"].as_str().unwrap_or("").into(), v["ok"] != true),
                        Err(erro) => (erro_limpo(erro), true),
                    })
                }
                "arquivo-da-chave" => chave_lida = arquivo(),
                "conferiu-chave" => {
                    if let Some(a) = &mut e.assistente {
                        a.conferida = Some(v.clone());
                    }
                }
                "debrid" => match r {
                    Ok(v) if v["type"] == "free" => recados.push((format!("A conta \"{}\" é gratuita. O Real-Debrid só funciona com assinatura.", v["username"].as_str().unwrap_or("")), true)),
                    Ok(v) => {
                        if let Some(codigo) = &e.codigo {
                            motor().pedir("updateUserPreferences", json!([{ "realDebridApiToken": codigo.trim() }]));
                        }
                        recados.push((format!("Conta Real-Debrid associada: {}", v["username"].as_str().unwrap_or("")), false));
                    }
                    Err(_) => recados.push(("Token de API inválido".into(), true)),
                },
                "exportou" => match r {
                    Ok(v) if v["path"].is_string() => {
                        e.copia = None;
                        recados.push(("Backup exportado".into(), false));
                        motor().pedir("showItemInFolder", json!([v["path"]]));
                    }
                    Ok(_) => {}
                    Err(_) => recados.push(("Não foi possível exportar o backup".into(), true)),
                },
                "abriu-copia" => match r {
                    Ok(v) if v["path"].is_string() => {
                        let c = &v["contents"];
                        let tem = [c["database"] == true, c["themes"] == true, c["assets"] == true];
                        let saves: Vec<String> = c["saves"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect();
                        if !tem.contains(&true) && saves.is_empty() {
                            recados.push(("Este arquivo não tem dados para restaurar".into(), true));
                        } else {
                            let nome = |pasta: &str| self.jogos.iter().find(|j| format!("{}-{}", j.loja, j.objeto) == pasta).map_or(pasta.to_string(), |j| j.titulo.clone());
                            e.copia = Some(Copia { arquivo: v["path"].as_str().unwrap_or("").into(), tem, marcado: tem, saves: !saves.is_empty(), todos: false, jogos: saves.into_iter().map(|s| (s.clone(), nome(&s), true)).collect(), busca: String::new() });
                        }
                    }
                    Ok(_) => {}
                    Err(_) => recados.push(("Não foi possível restaurar o backup".into(), true)),
                },
                "restaurou" => match r {
                    Ok(v) if v["restored"] == true => {
                        e.copia = None;
                        recados.push(("Backup importado".into(), false));
                    }
                    Ok(_) => {}
                    Err(_) => recados.push(("Não foi possível restaurar o backup".into(), true)),
                },
                _ => {}
            }
            false
        });
        pedidos.append(&mut e.pedidos);
        pedidos.append(&mut novos);
        e.pedidos = pedidos;

        // Fontes novas: uma de cada vez.
        if let Some((arquivo, r)) = e.lendo.as_ref().and_then(|(a, r)| Some((a.clone(), r.chegou()?.clone()))) {
            e.lendo = None;
            match r {
                Ok(_) => e.lidas += 1,
                Err(erro) => {
                    let nome = crate::nucleo::util::ultimo_nome(&arquivo).to_string();
                    let porque = if erro.contains("already exists") { "essa fonte já foi importada.".into() } else { erro_limpo(&erro) };
                    e.erros_das_fontes.push(format!("{nome}: {porque}"));
                }
            }
            if e.a_ler.is_empty() {
                e.pedir("fontes", motor().pedir("getDownloadSources", json!([])));
                if e.erros_das_fontes.is_empty() {
                    e.adicionar = false;
                }
            }
        }
        if e.lendo.is_none() && !e.a_ler.is_empty() {
            let arquivo = e.a_ler.remove(0);
            if arquivo.to_lowercase().ends_with(".json") {
                e.lendo = Some((arquivo.clone(), motor().pedir("addDownloadSource", json!([arquivo]))));
            } else if e.a_ler.is_empty() {
                e.erros_das_fontes.push("Escolha arquivos .json de fonte.".into());
            }
        }
        if e.reler_em.is_some_and(|q| q <= Instant::now()) {
            e.reler_em = None;
            e.pedir("mudou-fonte", motor().pedir("syncDownloadSources", json!([])));
        }
        if let Some((v, _)) = e.volume.filter(|(_, q)| q.elapsed() > Duration::from_millis(300)) {
            e.volume = None;
            self.preferir("achievementSoundVolume", json!((v * 100.0).round() / 100.0));
        }
        if let Some(caminho) = chave_lida {
            match &mut self.ajustes.assistente {
                Some(a) => a.usar_arquivo(&caminho),
                None => self.conectar_com_arquivo(&caminho),
            }
        }
        if let Some(nova) = mudar_pasta {
            self.usar_pasta(&nova, None);
        }
        for (texto, erro) in recados {
            self.recado(texto, erro);
        }
    }

    /// Guarda uma opção e já mostra ela mudada.
    pub(super) fn preferir(&mut self, campo: &str, valor: Value) {
        self.preferencias[campo] = valor.clone();
        self.mandar("updateUserPreferences", json!([{ campo: valor }]), "A opção não foi salva");
    }

    pub(super) fn usar_pasta(&mut self, nova: &str, no_lugar_de: Option<&str>) {
        let padrao = self.ajustes.pasta_padrao.clone();
        let atual = self.preferencias["downloadsPath"].as_str().unwrap_or(&padrao);
        if nova == atual || padrao.is_empty() {
            return;
        }
        match guardar_pasta(&self.preferencias, nova, &padrao, no_lugar_de) {
            Some(mudou) => {
                for (campo, valor) in mudou.as_object().into_iter().flatten() {
                    self.preferencias[campo] = valor.clone();
                }
                self.mandar("updateUserPreferences", json!([mudou]), "A pasta não foi trocada");
            }
            None => self.ajustes.trocar_pasta = Some((nova.to_string(), 0)),
        }
    }

    pub(super) fn ligada(&self, campo: &str, padrao: bool) -> bool {
        self.preferencias[campo].as_bool().unwrap_or(padrao)
    }

    /// Opções de ligar e desligar das preferências, em uma ou duas colunas.
    pub(super) fn opcoes_de_ligar(&mut self, ui: &mut Ui, l: f32, colunas: usize, quais: &[(&str, &str, bool)]) -> Option<String> {
        let colunas = if l > 700.0 { colunas } else { 1 };
        let w = (l - 32.0 * (colunas - 1) as f32) / colunas as f32;
        let mut mudou = None;
        for grupo in quais.chunks(colunas) {
            let q = faixa(ui, l, 40.0);
            for (i, (campo, nome, padrao)) in grupo.iter().enumerate() {
                let lugar = Rect::from_min_size(q.min + vec2(i as f32 * (w + 32.0), 0.0), vec2(w, 40.0));
                let mut ligada = self.ligada(campo, *padrao);
                let pode = *campo != ESCONDIDA || self.ligada(ABRIR_JUNTO, false);
                let pode = pode && (*campo != "achievementCustomNotificationsEnabled" || self.ligada("achievementNotificationsEnabled", true));
                if *campo == ESCONDIDA {
                    ligada &= pode;
                }
                if opcao(&mut self.kit, ui, lugar, campo, nome, ligada, pode) {
                    self.preferir(campo, json!(!ligada));
                    mudou = Some(campo.to_string());
                }
            }
        }
        mudou
    }

    pub fn tela_ajustes(&mut self, ui: &mut Ui) {
        if !motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if self.entrou || !self.ajustes.pedida {
            self.ajustes.ler_tudo();
        }
        self.receber_ajustes();
        let area = ui.max_rect();
        let l = (area.width() - 48.0).min(1392.0);
        let mut mudou_de_parte = false;
        egui::ScrollArea::vertical().id_salt("ajustes").auto_shrink(false).show(ui, |ui| {
            ui.set_width(area.width());
            ui.horizontal_top(|ui| {
                ui.add_space((area.width() - l) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(l);
                    ui.add_space(20.0);
                    let topo = faixa(ui, l, 97.0);
                    cabecalho_dos_ajustes(&mut self.kit, ui, topo);
                    ui.add_space(16.0);
                    let inicio = ui.cursor().min;
                    // A lista da esquerda acompanha a rolagem.
                    let mut lado = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(inicio.x, inicio.y.max(area.top() + 16.0)), vec2(220.0, 376.0))));
                    mudou_de_parte = self.lista_de_ajustes(&mut lado);
                    let w = l - 252.0;
                    ui.horizontal_top(|ui| {
                        ui.add_space(252.0);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            self.parte_dos_ajustes(ui, w);
                            ui.add_space(24.0);
                        });
                    });
                    ui.advance_cursor_after_rect(Rect::from_min_size(inicio, vec2(l, 392.0)));
                });
            });
            if mudou_de_parte {
                ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min, vec2(1.0, 1.0)), Some(egui::Align::TOP));
            }
        });
        self.janelas_dos_ajustes(ui.ctx());
    }

    fn lista_de_ajustes(&mut self, ui: &mut Ui) -> bool {
        let q = ui.max_rect();
        let p = ui.painter().clone();
        cartao(&p, q);
        let mut mudou = false;
        for (i, (parte, icone, nome)) in PARTES.into_iter().filter(|p| p.0 != Parte::Proton || !cfg!(windows)).enumerate() {
            let b = Rect::from_min_size(q.min + vec2(9.0, 9.0 + i as f32 * 36.0), vec2(202.0, 34.0));
            let r = ui.interact(b, ui.scope_id().with(("parte", i)), Sense::click());
            let ativa = self.ajustes.parte == parte;
            if ativa {
                p.rect(b, 8, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.22)), StrokeKind::Inside);
            } else if r.hovered() {
                p.rect_filled(b, 8, branco(11));
            }
            let cor = if ativa || r.hovered() { TEXTO } else { TEXTO_SUAVE };
            self.kit.icone(&p, icone, b.left_center() + vec2(20.0, 0.0), 16.0, if ativa { VERDE } else { cor });
            escrever(&p, b.left_center() + vec2(38.0, 0.0), Align2::LEFT_CENTER, nome, corpo(13.0), cor);
            mao(&r, true);
            if r.clicked() && !ativa {
                self.ajustes.parte = parte;
                mudou = true;
            }
        }
        mudou
    }

    fn parte_dos_ajustes(&mut self, ui: &mut Ui, l: f32) {
        let (_, icone, nome) = PARTES[PARTES.iter().position(|(p, ..)| *p == self.ajustes.parte).unwrap_or(0)];
        let t = faixa(ui, l, 34.0);
        let p = ui.painter().clone();
        let quadrinho = Rect::from_min_size(t.min, vec2(34.0, 34.0));
        p.rect_filled(quadrinho, 8, SUPERFICIE_2);
        self.kit.icone(&p, icone, quadrinho.center(), 16.0, VERDE);
        escrever(&p, pos2(t.left() + 46.0, t.center().y), Align2::LEFT_CENTER, nome, titulo(19.0), TEXTO);
        ui.add_space(36.0);
        match self.ajustes.parte {
            Parte::Geral => self.ajustes_gerais(ui, l),
            Parte::Drive => self.ajustes_do_drive(ui, l),
            Parte::Downloads => self.ajustes_de_downloads(ui, l),
            Parte::Avisos => self.ajustes_de_avisos(ui, l),
            Parte::Conteudo => self.ajustes_de_conteudo(ui, l),
            Parte::Integracoes => self.ajustes_de_integracoes(ui, l),
            Parte::Proton => self.ajustes_do_proton(ui, l),
            Parte::Compatibilidade => self.ajustes_de_compatibilidade(ui, l),
            Parte::Copia => self.ajustes_de_copia(ui, l),
            Parte::Sobre => self.ajustes_sobre(ui, l),
        }
    }

    fn ajustes_gerais(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "Noções básicas do aplicativo", 6.0, |ui, l| {
            // Cada idioma no próprio nome: quem abriu no errado consegue achar o seu.
            const IDIOMAS: [(&str, &str); 2] = [("pt-BR", "Português do Brasil"), ("en", "English")];
            rotulo(ui, l, "Idioma");
            let lugar = faixa(ui, l, 40.0);
            if let Some(i) = lista(&mut self.kit, ui, lugar, "idioma", &IDIOMAS.map(|i| i.1), crate::ingles::ligado() as usize) {
                self.preferir("language", json!(IDIOMAS[i].0));
            }
            ui.add_space(12.0);
            let pasta = self.preferencias["downloadsPath"].as_str().filter(|c| !c.is_empty()).unwrap_or(&self.ajustes.pasta_padrao).to_string();
            if campo_fixo(&mut self.kit, ui, l, "Diretório dos downloads", &pasta, "Explorar...", None, !self.ajustes.esperando("escolheu-pasta")) {
                self.ajustes.pedir("escolheu-pasta", motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"], "defaultPath": pasta }])));
            }
        });
        let mut quais = vec![
            ("preferQuitInsteadOfHiding", "Encerrar a Medusa em vez de apenas minimizá-la ao fechar", true),
            ("hideToTrayOnGameStart", "Ocultar a Medusa na bandeja ao iniciar um jogo", false),
        ];
        if !self.ajustes.portatil {
            quais.push((ABRIR_JUNTO, "Iniciar a Medusa junto com o sistema", false));
            quais.push((ESCONDIDA, "Iniciar a Medusa minimizada", false));
        }
        quais.push(("launchToLibraryPage", "Iniciar a Medusa na página da Biblioteca", false));
        quais.push(("launchInBigPicture", "Iniciar a Medusa no modo Big Picture (experimental)", false));
        quadro(ui, l, "Comportamento na inicialização", 8.0, |ui, l| {
            if self.opcoes_de_ligar(ui, l, 1, &quais).is_some_and(|c| c == ABRIR_JUNTO || c == ESCONDIDA) {
                let pedido = json!([{ "enabled": self.ligada(ABRIR_JUNTO, false), "minimized": self.ligada(ESCONDIDA, false) }]);
                self.mandar("autoLaunch", pedido, "A opção não foi salva");
            }
        });
        quadro(ui, l, "Interface", 16.0, |ui, l| {
            let ligada = self.guardado.pegar(ANIMAR) != &json!(false);
            let q = faixa(ui, l, 40.0);
            if opcao(&mut self.kit, ui, q, ANIMAR, "Animações de transição", ligada, true) {
                self.guardado.por(&ANIMAR[1..], json!(!ligada));
            }
            ui.add_space(6.0);
            texto_corrido(ui, l.min(760.0), "Desliza as páginas ao navegar (para a esquerda ao avançar, para a direita ao voltar). Desligue para trocar de página na hora.", 12.0, TEXTO_FRACO);
        });
    }

    // ---- Google Drive ----

    pub(super) fn pedir_arquivo_da_chave(&mut self) {
        self.ajustes.pedir("arquivo-da-chave", motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": [{ "name": "Chave do Google", "extensions": ["json"] }] }])));
    }

    fn conectar_com_arquivo(&mut self, caminho: &str) {
        let grande = std::fs::metadata(caminho).map_or(0, |m| m.len()) > 256 * 1024;
        let chave = if grande { Err("Este arquivo é grande demais para ser uma chave do Google.") } else { std::fs::read_to_string(caminho).map_err(|_| "Não consegui ler este arquivo.").and_then(|t| chave_do_arquivo(&t)) };
        self.conectar_drive(chave);
    }

    pub(super) fn conectar_drive(&mut self, chave: Result<(String, String), &'static str>) {
        match chave {
            Ok((id, segredo)) => {
                self.ajustes.recado = Some(("Conectando… entre na sua conta Google no navegador que abriu e clique em “Permitir”.".into(), false));
                self.ajustes.pedir("conectou-drive", motor().api("post", "/local/drive/credentials", json!({ "clientId": id, "clientSecret": segredo })));
            }
            Err(erro) => self.ajustes.recado = Some((erro.into(), true)),
        }
    }

    fn ajustes_do_drive(&mut self, ui: &mut Ui, l: f32) {
        let ocupado = ["ligou-drive", "desligou-drive", "conectou-drive", "testou-drive"].iter().any(|q| self.ajustes.esperando(q));
        let tem_chave = self.ajustes.chave["configured"] == true;
        let emprestada = self.ajustes.chave["sharedClient"] == true;
        let propria = tem_chave && !emprestada;
        let ligado = self.ajustes.drive.unwrap_or(false);
        quadro(ui, l, "Google Drive", 11.0, |ui, l| {
            texto_corrido(ui, l, "Guarda no seu Google Drive os saves dos jogos, o perfil e a biblioteca. Tudo fica primeiro neste PC: sem internet, a Medusa continua funcionando e envia depois.", 13.0, TEXTO_FRACO);
            ui.add_space(12.0);
            let q = faixa(ui, l, 40.0);
            if opcao(&mut self.kit, ui, q, "drive", "Salvar no meu Google Drive", ligado, !ocupado && (tem_chave || ligado)) {
                let (qual, texto) = if ligado { ("desligou-drive", "Aguarde…") } else { ("ligou-drive", "Ligando… se o navegador abrir, autorize o acesso.") };
                self.ajustes.recado = Some((texto.into(), false));
                self.ajustes.drive = Some(!ligado);
                self.ajustes.pedir(qual, motor().api("post", "/local/drive", json!({ "enabled": !ligado })));
            }
            ui.add_space(12.0);
            let s = self.ajustes.situacao.clone();
            let aviso = |kit: &mut Kit, ui: &mut Ui, icone: Icone, texto: &str, cor: Color32| {
                let t = compor(ui.painter(), texto, corpo(13.0), cor, l - 22.0, 4);
                let q = faixa(ui, l, t.size().y.max(18.0));
                kit.icone(ui.painter(), icone, q.min + vec2(8.0, 9.0), 16.0, cor);
                ui.painter().galley(q.min + vec2(22.0, 0.0), t, cor);
                ui.add_space(12.0);
            };
            if ligado && s["online"] == true && s["status"] == "erro" {
                aviso(&mut self.kit, ui, Icone::Alerta, s["message"].as_str().unwrap_or("O Google Drive não respondeu."), PERIGO);
            } else if ligado && s["status"] != "ok" {
                texto_corrido(ui, l, if s["online"] == false { "Sem internet: a Medusa envia tudo quando a conexão voltar." } else { "Conferindo a conexão…" }, 13.0, TEXTO_FRACO);
                ui.add_space(12.0);
            } else if ligado {
                let conta = match (self.ajustes.buscando_conta, self.ajustes.conta.as_str()) {
                    (true, _) => " · buscando a conta…".to_string(),
                    (_, "") => String::new(),
                    (_, email) => format!(" · {email}"),
                };
                aviso(&mut self.kit, ui, Icone::VistoCirculo, &format!("Conectado{conta}"), VERDE);
            } else if self.ajustes.chave.is_object() && !tem_chave {
                texto_corrido(ui, l, "Para ligar, primeiro conecte com a sua chave do Google abaixo.", 13.0, TEXTO_FRACO);
                ui.add_space(12.0);
            }
            if emprestada {
                aviso(&mut self.kit, ui, Icone::Alerta, "Esta conexão usa a credencial compartilhada do Rclone, que é lenta e está sendo desativada pelo Google. Conecte com a sua própria chave abaixo.", PERIGO);
            }
            if ligado && fileira(&mut self.kit, ui, l, &[("Testar conexão", None, Estilo::Contorno, !ocupado)]).is_some() {
                self.ajustes.recado = Some(("Testando…".into(), false));
                self.ajustes.pedir("testou-drive", motor().api("post", "/local/drive/test", json!({})));
            }
        });

        quadro(ui, l, "Chave do Google", 11.0, |ui, l| {
            if let Some(id) = self.ajustes.chave["clientId"].as_str().filter(|c| !c.is_empty()) {
                texto_corrido(ui, l, &format!("Chave em uso: {id}"), 13.0, TEXTO_FRACO);
                ui.add_space(12.0);
            }
            let texto = if propria {
                "Para trocar a chave, escolha o arquivo .json da nova. O navegador abre para você autorizar o acesso."
            } else {
                "A conexão usa uma chave do Google só sua, de graça. O assistente mostra cada passo e conecta a conta no final. Se já tem a chave, escolha o arquivo client_secret_….json."
            };
            texto_corrido(ui, l, texto, 13.0, TEXTO_FRACO);
            ui.add_space(12.0);
            let livre = !ocupado && !self.ajustes.esperando("arquivo-da-chave");
            let quais = if propria {
                [("Trocar a chave (arquivo .json)", Some(Icone::Arquivinho), Estilo::Contorno, livre), ("Criar outra com o assistente", None, Estilo::Limpo, livre)]
            } else {
                [("Já tenho a chave (.json)", Some(Icone::Arquivinho), Estilo::Contorno, livre), ("Criar a minha chave com o assistente", None, Estilo::Principal, livre)]
            };
            match fileira(&mut self.kit, ui, l, &quais) {
                Some(0) => self.pedir_arquivo_da_chave(),
                Some(_) => self.abrir_assistente(),
                None => {}
            }
            ui.add_space(12.0);
            let q = faixa(ui, l, 20.0);
            let r = ui.interact(q.with_max_x(q.left() + 300.0), ui.scope_id().with("digitar-chave"), Sense::click());
            let cor = if r.hovered() { TEXTO } else { branco(153) };
            self.kit.icone(ui.painter(), if self.ajustes.digitar { Icone::Baixo } else { Icone::Direita }, q.left_center() + vec2(6.0, 0.0), 12.0, cor);
            escrever(ui.painter(), q.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "Prefiro digitar o Client ID e o Client secret", corpo(13.0), cor);
            mao(&r, true);
            if r.clicked() {
                self.ajustes.digitar = !self.ajustes.digitar;
            }
            if self.ajustes.digitar {
                ui.add_space(10.0);
                campo_com_nome(&mut self.kit, ui, l, "client-id", "Client ID", &mut self.ajustes.id, "", "", 4000);
                ui.add_space(10.0);
                campo_secreto(&mut self.kit, ui, l, "client-secret", "Client secret", &mut self.ajustes.segredo, "");
                ui.add_space(10.0);
                let pode = !ocupado && !self.ajustes.id.trim().is_empty() && !self.ajustes.segredo.trim().is_empty();
                if fileira(&mut self.kit, ui, l, &[("Conectar com esta chave", None, Estilo::Contorno, pode)]).is_some() {
                    self.conectar_drive(chave_digitada(&self.ajustes.id, &self.ajustes.segredo));
                }
            }
            if let Some((texto, erro)) = self.ajustes.recado.clone() {
                ui.add_space(12.0);
                texto_corrido(ui, l, &texto, 13.0, if erro { PERIGO } else { TEXTO_FRACO });
            }
            if self.ajustes.esperando("conectou-drive") {
                ui.add_space(12.0);
                if fileira(&mut self.kit, ui, l, &[("Cancelar", None, Estilo::Contorno, true)]).is_some() {
                    crate::nucleo::saves::ligar::desistir();
                }
            }
        });
    }

    // ---- downloads e fontes ----

    fn ajustes_de_downloads(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "Comportamento de download", 6.0, |ui, l| {
            let em_mega = self.ligada("showDownloadSpeedInMegabytes", false);
            let unidade = if em_mega { "MB/s" } else { "Mbps" };
            rotulo(ui, l, &format!("Velocidade máxima de download ({unidade})"));
            let guardado = self.preferencias["maxDownloadSpeedBytesPerSecond"].as_f64().filter(|v| *v > 0.0).map_or(String::new(), |v| mostrar_limite(v, em_mega));
            let mut texto = self.ajustes.limite.clone().unwrap_or_else(|| guardado.clone());
            let lugar = faixa(ui, l, 40.0);
            let r = self.kit.campo(ui, lugar, "limite", &mut texto, "Ilimitada", None);
            if r.has_focus() {
                self.ajustes.limite = Some(texto);
            } else if r.lost_focus() {
                self.ajustes.limite = None;
                if texto != guardado {
                    self.preferir("maxDownloadSpeedBytesPerSecond", json!(ler_limite(&texto, em_mega)));
                }
            }
            ui.add_space(6.0);
            texto_corrido(ui, l, &format!("Defina 0 ou deixe em branco para velocidade de download ilimitada em {unidade}."), 12.0, TEXTO_SUAVE);
            self.opcoes_de_ligar(ui, l, 2, &[
                ("seedAfterDownloadComplete", "Semear após a conclusão do download", false),
                ("extractFilesByDefault", "Extrair arquivos automaticamente após o download", true),
                ("showDownloadSpeedInMegabytes", "Exibir taxas de download em megabytes por segundo", false),
                ("deleteArchiveFilesAfterExtractionByDefault", "Sempre deletar os arquivos compactados após a extração", false),
            ]);
            #[cfg(windows)]
            self.opcoes_de_ligar(ui, l, 5, &[("createStartMenuShortcut", "Criar atalhos na Área de Trabalho e no Menu Iniciar quando o jogo terminar de baixar", true)]);
        });
        quadro(ui, l, "Fontes de download", 16.0, |ui, l| self.fontes_dos_ajustes(ui, l));
    }

    fn fontes_dos_ajustes(&mut self, ui: &mut Ui, l: f32) {
        texto_corrido(ui, l, "A Medusa procura os downloads nas fontes importadas. Importe o arquivo .json de cada fonte (formato da Hydra Library). As que estão no site ganham os jogos novos sozinhas.", 14.0, TEXTO_SUAVE);
        ui.add_space(8.0);
        let fontes = self.ajustes.fontes.clone();
        let (lendo, saindo) = (self.ajustes.esperando("sincronizou"), self.ajustes.esperando("removeu") || self.ajustes.esperando("removeu-todas"));
        let livre = !lendo && !saindo;
        let q = faixa(ui, l, 38.0);
        let p = ui.painter().clone();
        let w = self.kit.largura_do_botao(&p, "Sincronizar", true, 13.0);
        if self.kit.botao(ui, Rect::from_min_size(q.min, vec2(w, 38.0)), "sincronizar", "Sincronizar", Some(Icone::Sincronizar), Estilo::Contorno, livre && !fontes.is_empty()).clicked() {
            self.ajustes.pedir("sincronizou", motor().pedir("syncDownloadSources", json!([])));
        }
        let mut x = q.right();
        for (nome, icone, estilo, pode) in [("Adicionar fonte", Icone::MaisCirculo, Estilo::Contorno, livre), ("Remover todas", Icone::Lixeira, Estilo::Perigo, livre && !fontes.is_empty())] {
            let w = self.kit.largura_do_botao(&p, nome, true, 13.0);
            x -= w;
            if self.kit.botao(ui, Rect::from_min_size(pos2(x, q.top()), vec2(w, 38.0)), nome, nome, Some(icone), estilo, pode).clicked() {
                if estilo == Estilo::Perigo {
                    self.ajustes.apagar_fontes = true;
                } else {
                    self.ajustes.adicionar = true;
                    self.ajustes.lidas = 0;
                    self.ajustes.erros_das_fontes.clear();
                }
            }
            x -= 8.0;
        }
        for (i, f) in fontes.iter().enumerate() {
            ui.add_space(if i == 0 { 8.0 } else { 16.0 });
            let chegando = ["PENDING_MATCHING", "MATCHING"].contains(&f.situacao.to_uppercase().as_str());
            egui::Frame::new().fill(Color32::from_rgb(0x0c, 0x10, 0x0f)).stroke(Stroke::new(1.0, LINHA)).corner_radius(8).inner_margin(16).show(ui, |ui| {
                let l = l - 34.0;
                ui.set_width(l);
                if lendo || chegando {
                    ui.set_opacity(0.6);
                }
                let p = ui.painter().clone();
                let t = faixa(ui, l, 28.0);
                caber(&p, t.left_center() - vec2(0.0, 14.0), &f.nome, titulo(21.0), TEXTO, l, 1);
                ui.add_space(8.0);
                let q = faixa(ui, l, 28.0);
                for (j, (icone, dica, pode)) in [(Icone::Alfinete, "Fixar fonte (mostrar primeiro)", true), (Icone::Cima, "Mover para cima", i > 0), (Icone::Baixo, "Mover para baixo", i + 1 < fontes.len())].into_iter().enumerate() {
                    let b = Rect::from_min_size(q.min + vec2(j as f32 * 32.0, 0.0), vec2(28.0, 28.0));
                    let r = ui.interact(b, ui.scope_id().with(("fonte", i, j)), if pode { Sense::click() } else { Sense::hover() });
                    let cor = if j == 0 && f.fixada { VERDE } else if !pode { branco(54) } else if r.hovered() { Color32::WHITE } else { branco(153) };
                    if r.hovered() && pode {
                        p.rect_filled(b, 4, branco(20));
                    }
                    self.kit.icone(&p, icone, b.center(), 16.0, cor);
                    mao(&r, pode);
                    if r.dica(dica).clicked() {
                        let pedido = if j == 0 {
                            motor().pedir("updateDownloadSource", json!([f.id, { "pinned": !f.fixada }]))
                        } else {
                            let outra = if j == 1 { i - 1 } else { i + 1 };
                            self.ajustes.fontes.swap(i, outra);
                            motor().pedir("reorderDownloadSources", json!([self.ajustes.fontes.iter().map(|f| f.id.clone()).collect::<Vec<_>>()]))
                        };
                        self.ajustes.pedir("mudou-fonte", pedido);
                    }
                }
                ui.add_space(8.0);
                let q = faixa(ui, l, 24.0);
                let nome = match f.situacao.to_uppercase().as_str() {
                    "PENDING_MATCHING" => "Importando em breve",
                    "MATCHING" => "Sincronizando",
                    "FAILED" => "Erro",
                    _ => "Sincronizada",
                };
                super::downloads::etiqueta_do_meio(&p, q.min, nome);
                ui.add_space(8.0);
                let q = faixa(ui, l, 17.0);
                let texto = match f.downloads {
                    _ if chegando => "Sem informações".into(),
                    0 => "Sem downloads na lista".into(),
                    1 => "1 download na lista".into(),
                    n => format!("{} downloads na lista", milhares(n)),
                };
                let t = escrever(&p, q.left_center(), Align2::LEFT_CENTER, &texto, medio(12.0), TEXTO);
                let r = ui.interact(t, ui.scope_id().with(("ver-fonte", i)), Sense::click());
                if !f.marca.is_empty() {
                    p.hline(t.x_range(), t.bottom() - 1.0, Stroke::new(1.0, TEXTO));
                    mao(&r, true);
                    if r.clicked() {
                        self.catalogo.so_desta_fonte(&f.marca, &f.nome);
                        self.ir(Rota::Catalogo);
                    }
                }
                if let Some(sim) = f.pelo_site {
                    ui.add_space(6.0);
                    texto_corrido(ui, l, if sim { "Atualizada sozinha pela Hydra Library" } else { "Não está na Hydra Library: para atualizar, troque o arquivo" }, 12.0, TEXTO_SUAVE);
                }
                ui.add_space(16.0);
                let arquivo = crate::sistema::do_endereco(&f.lugar);
                let lugar = arquivo.clone().unwrap_or(f.lugar.clone());
                if campo_fixo(&mut self.kit, ui, l, if arquivo.is_some() { "Arquivo" } else { "URL da fonte" }, &lugar, "Remover", Some(Icone::Remover), livre) {
                    // O primeiro argumento é "todas": aqui só pode ser falso.
                    self.ajustes.pedir("removeu", motor().pedir("removeDownloadSource", json!([false, f.id])));
                }
            });
        }
    }

    // ---- avisos, conteúdo e integrações ----

    fn ajustes_de_avisos(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "Notificações da biblioteca", 8.0, |ui, l| {
            self.opcoes_de_ligar(ui, l, 2, &[
                ("downloadNotificationsEnabled", "Quando um download for concluído", false),
                ("repackUpdatesNotificationsEnabled", "Quando a lista de repacks for atualizada", false),
            ]);
        });
        quadro(ui, l, "Notificações de conquistas", 8.0, |ui, l| {
            self.opcoes_de_ligar(ui, l, 1, &[
                ("achievementNotificationsEnabled", "Quando uma conquista é desbloqueada", true),
                ("achievementCustomNotificationsEnabled", "Usar o aviso da Medusa, que aparece por cima do jogo", true),
            ]);
            if !self.ligada("achievementNotificationsEnabled", true) {
                return;
            }
            ui.add_space(12.0);
            if self.ligada("achievementCustomNotificationsEnabled", true) {
                rotulo(ui, l, "Lugar do aviso na tela");
                let q = faixa(ui, l, 40.0);
                let atual = avisos::qual_lugar(self.preferencias[LUGAR_DO_AVISO].as_str().unwrap_or(""));
                if let Some(i) = super::lista(&mut self.kit, ui, q.with_max_x(q.left() + l.min(320.0)), LUGAR_DO_AVISO, &avisos::LUGARES.map(|l| l.1), atual) {
                    self.preferir(LUGAR_DO_AVISO, json!(avisos::LUGARES[i].0));
                }
                ui.add_space(12.0);
            }
            if fileira(&mut self.kit, ui, l, &[("Testar notificação", None, Estilo::Principal, true)]).is_some() {
                self.mandar("showAchievementTestNotification", json!([]), "O aviso de teste não apareceu");
            }
            ui.add_space(12.0);
            rotulo(ui, l, "Volume do som de conquista");
            let q = faixa(ui, l, 24.0);
            let p = ui.painter().clone();
            let atual = self.ajustes.volume.map_or_else(|| self.preferencias["achievementSoundVolume"].as_f64().unwrap_or(0.15) as f32, |v| v.0).clamp(0.0, 1.0);
            self.kit.icone(&p, Icone::Som, q.left_center() + vec2(8.0, 0.0), 16.0, TEXTO);
            let trilho = Rect::from_min_size(pos2(q.left() + 26.0, q.center().y - 3.0), vec2(130.0, 6.0));
            let r = ui.interact(trilho.expand2(vec2(9.0, 9.0)), ui.scope_id().with("volume"), Sense::click_and_drag());
            p.rect_filled(trilho, 3, Color32::from_rgb(0x0c, 0x10, 0x0f));
            let x = trilho.left() + 8.0 + (trilho.width() - 16.0) * atual;
            p.rect_filled(trilho.with_max_x(x), 3, TEXTO);
            p.circle(pos2(x, trilho.center().y), if r.hovered() || r.dragged() { 9.0 } else { 8.0 }, TEXTO, Stroke::new(2.0, FUNDO));
            escrever(&p, pos2(trilho.right() + 22.0, q.center().y), Align2::LEFT_CENTER, &format!("{:.0}%", atual * 100.0), medio(14.0), TEXTO_SUAVE);
            mao(&r, true);
            if let Some(m) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
                let v = ((m.x - trilho.left() - 8.0) / (trilho.width() - 16.0)).clamp(0.0, 1.0);
                self.ajustes.volume = Some(((v * 100.0).round() / 100.0, Instant::now()));
                ui.ctx().request_repaint_after(Duration::from_millis(350));
            }
        });
    }

    fn ajustes_de_conteudo(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "Preferências de conteúdo", 8.0, |ui, l| {
            self.opcoes_de_ligar(ui, l, 2, &[
                ("autoplayGameTrailers", "Reproduzir trailers automaticamente na página do jogo", true),
                ("disableNsfwAlert", "Desativar alerta de conteúdo inapropriado", false),
                ("showHiddenAchievementsDescription", "Mostrar descrição de conquistas ocultas antes de desbloqueá-las", false),
            ]);
        });
        quadro(ui, l, "Metadados de gameplay", 8.0, |ui, l| {
            self.opcoes_de_ligar(ui, l, 2, &[
                ("enableSteamAchievements", "Habilitar busca por conquistas da Steam", false),
                ("enableNewDownloadOptionsBadges", "Mostrar marcas de novas opções de download", true),
            ]);
        });
        if self.guardado.pegar("/pin").is_string() {
            quadro(ui, l, "Bloqueio de coleções", 16.0, |ui, l| {
                texto_corrido(ui, l, "Se você esqueceu o PIN, pode redefini-lo. Isso apaga para sempre todas as coleções bloqueadas, remove da biblioteca os jogos que estão nelas e apaga o PIN.", 13.0, TEXTO_FRACO);
                ui.add_space(12.0);
                if fileira(&mut self.kit, ui, l, &[("Redefinir PIN e apagar coleções bloqueadas", None, Estilo::Perigo, true)]).is_some() {
                    self.ajustes.apagar_colecoes = true;
                }
            });
        }
    }

    fn ajustes_de_integracoes(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "Serviços Debrid", 16.0, |ui, l| {
            texto_corrido(ui, l, "Serviços Debrid são downloaders premium sem restrições que permitem baixar rapidamente arquivos hospedados em vários serviços de hospedagem de arquivos, limitados apenas pela sua velocidade de internet.", 14.0, TEXTO_SUAVE);
            ui.add_space(32.0);
            let guardado = self.preferencias["realDebridApiToken"].as_str().filter(|c| !c.is_empty()).map(String::from);
            let aberto = self.ajustes.debrid.unwrap_or(guardado.is_some());
            let q = faixa(ui, l, 26.0);
            let p = ui.painter().clone();
            let r = ui.interact(q.with_max_x(q.left() + 200.0), ui.scope_id().with("real-debrid"), Sense::click());
            self.kit.icone(&p, if aberto { Icone::Baixo } else { Icone::Direita }, q.left_center() + vec2(12.0, 0.0), 16.0, branco(if r.hovered() { 230 } else { 179 }));
            let t = escrever(&p, q.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, "Real-Debrid", titulo(18.0), TEXTO_SUAVE);
            if guardado.is_some() {
                self.kit.icone(&p, Icone::VistoCheio, pos2(t.right() + 16.0, q.center().y), 16.0, Color32::WHITE);
            }
            mao(&r, true);
            if r.clicked() {
                self.ajustes.debrid = Some(!aberto);
            }
            ui.add_space(16.0);
            if !aberto {
                return;
            }
            texto_corrido(ui, l, "O Real-Debrid é um downloader sem restrições que permite baixar arquivos instantaneamente e com a melhor velocidade da sua Internet.", 14.0, TEXTO_SUAVE);
            ui.add_space(8.0);
            self.elo_dos_ajustes(ui, l, "Clique aqui se você ainda não tem uma conta do Real-Debrid", "https://real-debrid.com");
            ui.add_space(8.0);
            let usar = self.ajustes.usar_debrid.unwrap_or(guardado.is_some());
            let q = faixa(ui, l, 40.0);
            if opcao(&mut self.kit, ui, q, "usar-debrid", "Habilitar Real-Debrid", usar, true) {
                self.ajustes.usar_debrid = Some(!usar);
                if usar && guardado.is_some() {
                    self.ajustes.codigo = None;
                    self.preferir("realDebridApiToken", Value::Null);
                }
            }
            if !usar {
                return;
            }
            ui.add_space(12.0);
            rotulo(ui, l, "Token de API");
            let q = faixa(ui, l, 40.0);
            let w = self.kit.largura_do_botao(&p, "Salvar mudanças", false, 13.0);
            let mut codigo = self.ajustes.codigo.clone().or(guardado).unwrap_or_default();
            let r = self.kit.campo_com(ui, q.with_max_x(q.right() - w - 8.0), "codigo-debrid", &mut codigo, "Token de API", None, true);
            if r.changed() {
                self.ajustes.codigo = Some(codigo.clone());
            }
            let pode = !codigo.trim().is_empty() && !self.ajustes.esperando("debrid");
            let b = Rect::from_min_size(pos2(q.right() - w, q.top() + 1.0), vec2(w, 38.0));
            if self.kit.botao(ui, b, "salvar-debrid", "Salvar mudanças", None, Estilo::Principal, pode).clicked() || (pode && apertou_enter(ui, &r)) {
                self.ajustes.codigo = Some(codigo.clone());
                self.ajustes.pedir("debrid", motor().pedir("authenticateRealDebrid", json!([codigo.trim()])));
            }
            ui.add_space(8.0);
            self.elo_dos_ajustes(ui, l, "Pegar o seu token de API", "https://real-debrid.com/apitoken");
        });
    }

    fn elo_dos_ajustes(&mut self, ui: &mut Ui, l: f32, texto: &str, endereco: &str) {
        let q = faixa(ui, l, 20.0);
        let p = ui.painter().clone();
        let w = medir(&p, texto, corpo(13.0)).x;
        let r = ui.interact(q.with_max_x(q.left() + w + 22.0), ui.scope_id().with(endereco), Sense::click());
        let cor = if r.hovered() { VERDE_FORTE } else { VERDE };
        self.kit.icone(&p, Icone::Link, q.left_center() + vec2(7.0, 0.0), 14.0, cor);
        escrever(&p, q.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, texto, corpo(13.0), cor);
        mao(&r, true);
        if r.clicked() {
            let _ = crate::sistema::abrir(endereco);
        }
    }

    // ---- Proton, compatibilidade, cópia e sobre ----

    fn ajustes_do_proton(&mut self, ui: &mut Ui, l: f32) {
        quadro(ui, l, "", 0.0, |ui, l| {
            grupo(ui, l, "Geral");
            let linha = linha_de_opcao(ui, l, "Executar jogos com", "Vale para todos os jogos de Windows.", true, true, true);
            let mut nomes = vec!["Automático (recomendado)".to_string()];
            nomes.extend(self.ajustes.protons.iter().map(|(n, _)| if n == "Latest GE-Proton" { "GE-Proton mais recente".into() } else { n.clone() }));
            let atual = self.preferencias["defaultProtonPath"].as_str().and_then(|c| self.ajustes.protons.iter().position(|(_, p)| p == c)).map_or(0, |i| i + 1);
            let textos: Vec<&str> = nomes.iter().map(String::as_str).collect();
            let lugar = Rect::from_min_size(pos2(linha.right() - 18.0 - 260.0, linha.center().y - 19.0), vec2(260.0, 38.0));
            if let Some(i) = lista(&mut self.kit, ui, lugar, "proton-padrao", &textos, atual) {
                let caminho = if i == 0 { Value::Null } else { json!(self.ajustes.protons[i - 1].1) };
                self.preferir("defaultProtonPath", caminho);
            }
            ui.add_space(38.0);
            grupo(ui, l, "Desempenho");
            for (i, (nome, texto, campo)) in [
                ("GameMode", "Deixa o PC mais rápido enquanto você joga.", "autoRunGamemode"),
                ("MangoHud", "Mostra FPS e temperatura por cima do jogo.", "autoRunMangohud"),
            ]
            .into_iter()
            .enumerate()
            {
                let tem = self.ajustes.tem[i];
                let ligada = tem && self.ligada(campo, false);
                let linha = linha_de_opcao(ui, l, nome, if tem { texto } else { "Não instalado." }, tem, i == 0, i == 1);
                if self.kit.chave_com(ui, linha.right_center() - vec2(18.0, 0.0), campo, ligada, tem).clicked() && tem {
                    self.preferir(campo, json!(!ligada));
                }
            }
        });
    }

    fn ajustes_de_compatibilidade(&mut self, ui: &mut Ui, l: f32) {
        #[cfg(windows)]
        {
            use crate::nucleo::componentes;
            quadro(ui, l, "Componentes", 15.0, |ui, l| {
                let s = componentes::situacao();
                let q = faixa(ui, l, 42.0);
                let p = ui.painter().clone();
                escrever(&p, q.left_top() + vec2(0.0, 11.0), Align2::LEFT_CENTER, "Componentes para jogos", titulo(14.0), TEXTO);
                let texto = if s.texto.is_empty() { ".NET 4, DirectX, OpenAL, Visual C++ e XNA." } else { s.texto.as_str() };
                escrever(&p, q.left_top() + vec2(0.0, 32.0), Align2::LEFT_CENTER, texto, corpo(12.0), if s.erro { LARANJA } else { TEXTO_FRACO });
                let nome = if s.andando { "Instalando" } else { "Instalar" };
                let w = self.kit.largura_do_botao(&p, nome, false, 13.0);
                if self.kit.botao(ui, Rect::from_min_size(pos2(q.right() - w, q.center().y - 19.0), vec2(w, 38.0)), "componentes", nome, None, Estilo::Contorno, !s.andando).clicked() {
                    componentes::pelo_botao();
                }
            });
            ui.add_space(24.0);
        }
        quadro(ui, l, "Conquistas", 15.0, |ui, l| {
            let t = faixa(ui, l, 20.0);
            escrever(ui.painter(), t.left_center(), Align2::LEFT_CENTER, "DLL mod", titulo(14.0), TEXTO);
            ui.add_space(4.0);
            texto_corrido(ui, l, "Guarde aqui a steam_api do Goldberg. A Medusa usa sozinha nos jogos que precisam dela para gravar conquistas, e deixa a original guardada na pasta do jogo.", 14.0, TEXTO_FRACO);
            let livre = !self.ajustes.esperando("dlls") && !self.ajustes.esperando("arquivo-da-dll");
            for d in self.ajustes.dlls.clone() {
                ui.add_space(8.0);
                let q = faixa(ui, l, 60.0);
                let p = ui.painter().clone();
                p.rect(q, 8, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                let guardada = d["isStored"] == true;
                self.kit.icone(&p, if guardada { Icone::VistoCirculo } else { Icone::Arquivinho }, q.left_center() + vec2(24.0, 0.0), 18.0, if guardada { VERDE } else { TEXTO_FRACO });
                escrever(&p, q.left_top() + vec2(45.0, 21.0), Align2::LEFT_CENTER, d["name"].as_str().unwrap_or(""), forte(14.0), TEXTO_SUAVE);
                escrever(&p, q.left_top() + vec2(45.0, 40.0), Align2::LEFT_CENTER, &format!("Jogos de {} bits · {}", d["bits"], if guardada { "Guardada" } else { "Vazio" }), corpo(12.0), TEXTO_FRACO);
                let mut x = q.right() - 15.0;
                let quais: &[(&str, Estilo)] = if guardada { &[("Trocar", Estilo::Contorno), ("Remover", Estilo::Contorno)] } else { &[("Colocar DLL", Estilo::Principal)] };
                for (nome, estilo) in quais {
                    let w = self.kit.largura_do_botao(&p, nome, false, 13.0);
                    x -= w;
                    if self.kit.botao(ui, Rect::from_min_size(pos2(x, q.center().y - 19.0), vec2(w, 38.0)), ("dll", nome, d["bits"].as_u64()), nome, None, *estilo, livre).clicked() {
                        if *nome == "Remover" {
                            self.ajustes.pedir("dlls", motor().api("post", "/local/mod-dll", json!({ "remove": d["bits"] })));
                        } else {
                            self.ajustes.pedir("arquivo-da-dll", motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": [{ "name": "steam_api", "extensions": ["dll"] }] }])));
                        }
                    }
                    x -= 12.0;
                }
            }
            if !self.ajustes.erro_da_dll.is_empty() {
                ui.add_space(8.0);
                texto_corrido(ui, l, &self.ajustes.erro_da_dll.clone(), 14.0, LARANJA);
            }
        });
    }

    fn ajustes_de_copia(&mut self, ui: &mut Ui, l: f32) {
        for (i, (icone, nome, texto)) in [
            (Icone::Enviar, "Exportar dados", "Junte os dados que você escolher em um arquivo para guardar onde quiser."),
            (Icone::Baixar, "Importar dados", "Restaure de um arquivo os dados e backups de saves que você escolher."),
            (Icone::Pasta, "Abrir pasta de backups", ""),
        ]
        .into_iter()
        .enumerate()
        {
            let q = faixa(ui, l, if texto.is_empty() { 72.0 } else { 76.0 });
            let p = ui.painter().clone();
            p.rect(q, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
            self.kit.icone(&p, icone, q.left_center() + vec2(27.0, 0.0), 20.0, TEXTO);
            let y = if texto.is_empty() { q.center().y } else { q.top() + 27.0 };
            escrever(&p, pos2(q.left() + 49.0, y), Align2::LEFT_CENTER, nome, titulo(14.0), TEXTO);
            escrever(&p, pos2(q.left() + 49.0, q.top() + 49.0), Align2::LEFT_CENTER, texto, corpo(12.0), TEXTO);
            let w = self.kit.largura_do_botao(&p, nome, false, 13.0);
            let livre = i != 1 || !self.ajustes.esperando("abriu-copia");
            if self.kit.botao(ui, Rect::from_min_size(pos2(q.right() - 17.0 - w, q.center().y - 19.0), vec2(w, 38.0)), ("copia", i), nome, None, Estilo::Contorno, livre).clicked() {
                match i {
                    0 => {
                        let trancado = |j: &crate::dados::Jogo| self.jogo_trancado(j);
                        let mut jogos: Vec<_> = self.jogos.iter().filter(|j| !trancado(j)).map(|j| (format!("{}-{}", j.loja, j.objeto), j.titulo.clone(), false)).collect();
                        jogos.sort_by_key(|j| j.1.to_lowercase());
                        self.ajustes.copia = Some(Copia { tem: [true, false, true], marcado: [true, false, false], saves: true, todos: true, jogos, ..Default::default() });
                    }
                    1 => self.ajustes.pedir("abriu-copia", motor().pedir("openBackupArchive", json!([]))),
                    _ => {
                        self.mandar("openBackupsFolder", json!([]), "A pasta não abriu");
                    }
                }
            }
            ui.add_space(16.0);
        }
    }

    fn ajustes_sobre(&mut self, ui: &mut Ui, l: f32) {
        let t = faixa(ui, l, 28.0);
        let p = ui.painter().clone();
        escrever(&p, t.left_center(), Align2::LEFT_CENTER, "Medusa", titulo(21.0), TEXTO);
        ui.add_space(4.0);
        texto_corrido(ui, l, concat!("v", env!("CARGO_PKG_VERSION")), 12.0, TEXTO);
        ui.add_space(16.0);
        texto_corrido(ui, l, "A Medusa é um launcher de jogos local e sem contas, derivado do Hydra Launcher. Biblioteca, conquistas e saves ficam no seu PC, com cópia opcional no seu próprio Google Drive.", 14.0, TEXTO_SUAVE);
        ui.add_space(16.0);
        let q = faixa(ui, l, 37.0);
        let mut x = q.left();
        let registros = motor().pastas.registros().to_string_lossy().into_owned();
        for (icone, nome, alvo) in [
            (Icone::Github, "Repositório da Medusa (base Orthrus)", "https://github.com/mentalblank/orthrus"),
            (Icone::Github, "Hydra (projeto original) no GitHub", "https://github.com/hydralauncher/hydra"),
            (Icone::Link, "Site do Hydra Launcher", "https://hydralauncher.gg"),
            (Icone::Pasta, "Ver registros", registros.as_str()),
        ] {
            let w = medir(&p, nome, corpo(14.0)).x + 50.0;
            let b = Rect::from_min_size(pos2(x, q.top()), vec2(w, 37.0));
            let r = ui.interact(b, ui.scope_id().with(nome), Sense::click());
            p.rect(b, 6, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, if r.hovered() { VERDE } else { LINHA }), StrokeKind::Inside);
            self.kit.icone(&p, icone, b.left_center() + vec2(21.0, 0.0), 16.0, TEXTO_SUAVE);
            escrever(&p, b.left_center() + vec2(37.0, 0.0), Align2::LEFT_CENTER, nome, corpo(14.0), TEXTO_SUAVE);
            mao(&r, true);
            if r.clicked() {
                let _ = crate::sistema::abrir(alvo);
            }
            x += w + 8.0;
        }
        ui.add_space(16.0);
        texto_corrido(ui, l, "Todo o crédito pelo aplicativo original é da equipe do Hydra Launcher (licença MIT). Considere apoiar o projeto original.", 12.0, TEXTO);
    }

    // ---- janelas ----

    fn janelas_dos_ajustes(&mut self, tela: &egui::Context) {
        if self.ajustes.apagar_fontes {
            if let Some(sim) = confirmar(&mut self.kit, tela, "apagar-fontes", "Remover todas as fontes de download", "Você irá remover todas as fontes de download. Deseja prosseguir?", "Sim, excluir tudo", true) {
                self.ajustes.apagar_fontes = false;
                if sim {
                    self.ajustes.pedir("removeu-todas", motor().pedir("removeDownloadSource", json!([true])));
                }
            }
        }
        if self.ajustes.apagar_colecoes {
            if let Some(sim) = confirmar(&mut self.kit, tela, "apagar-colecoes", "Redefinir PIN e coleções bloqueadas?", "Esta ação é permanente. Todas as coleções bloqueadas serão apagadas, e os jogos dentro delas serão removidos da sua biblioteca.", "Sim, redefinir tudo", true) {
                self.ajustes.apagar_colecoes = false;
                if sim {
                    self.apagar_colecoes_trancadas();
                }
            }
        }
        if let Some((nova, mut qual)) = self.ajustes.trocar_pasta.clone() {
            let pastas: Vec<String> = self.preferencias["downloadDirectories"].as_array().into_iter().flatten().filter_map(|d| d["path"].as_str().map(String::from)).collect();
            let mut resposta = None;
            let fora = janela_com_titulo(&mut self.kit, tela, "trocar-pasta", "Trocar uma pasta de downloads", "A lista de pastas está cheia. Escolha qual delas dá lugar à nova. Nenhum arquivo é apagado.", 520.0, |kit, ui, l| {
                rotulo(ui, l, "Pasta nova");
                texto_corrido(ui, l, &nova, 14.0, TEXTO);
                ui.add_space(12.0);
                rotulo(ui, l, "Sai da lista");
                let nomes: Vec<&str> = pastas.iter().map(String::as_str).collect();
                let lugar = faixa(ui, l, 40.0);
                if let Some(i) = lista(kit, ui, lugar, "pasta-que-sai", &nomes, qual) {
                    qual = i;
                }
                resposta = botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), ("Trocar", Estilo::Principal, true)]);
                resposta.is_some()
            });
            self.ajustes.trocar_pasta = if fora { None } else { Some((nova.clone(), qual)) };
            if let Some(velha) = pastas.get(qual).filter(|_| resposta == Some(1)) {
                self.usar_pasta(&nova, Some(velha));
            }
        }
        self.janela_do_assistente(tela);
        if self.ajustes.adicionar {
            self.janela_de_fontes(tela);
        }
        if let Some(copia) = self.ajustes.copia.take() {
            self.ajustes.copia = self.janela_da_copia(tela, copia);
        }
    }

    fn janela_de_fontes(&mut self, tela: &egui::Context) {
        let lendo = self.ajustes.lendo.is_some();
        let mut escolher = false;
        let (lidas, erros) = (self.ajustes.lidas, self.ajustes.erros_das_fontes.clone());
        let fora = janela_com_titulo(&mut self.kit, tela, "adicionar-fonte", "Adicionar fonte", "Importe o arquivo .json da fonte (formato da Hydra Library).", 500.0, |kit, ui, l| {
            let (q, r) = ui.allocate_exact_size(vec2(l, 150.0), if lendo { Sense::hover() } else { Sense::click() });
            let p = ui.painter().clone();
            let por_cima = ui.input(|i| !i.raw.hovered_files.is_empty());
            p.rect_filled(q, 10, if r.hovered() || por_cima { com(VERDE, 0.08) } else { branco(6) });
            tracejado(&p, q, 10.0);
            let c = q.center();
            if lendo {
                crate::app::girar(ui.ctx(), &p, c - vec2(0.0, 32.0), 12.0);
            } else {
                kit.icone(&p, Icone::Arquivinho, c - vec2(0.0, 32.0), 28.0, TEXTO_SUAVE);
            }
            escrever(&p, c + vec2(0.0, 8.0), Align2::CENTER_CENTER, if lendo { "Adicionando…" } else { "Clique para escolher os arquivos .json" }, forte(14.0), TEXTO);
            escrever(&p, c + vec2(0.0, 32.0), Align2::CENTER_CENTER, "Dá para importar várias fontes de uma vez", corpo(13.0), TEXTO_FRACO);
            mao(&r, !lendo);
            escolher = r.clicked();
            if lidas > 0 && !erros.is_empty() {
                ui.add_space(12.0);
                texto_corrido(ui, l, &if lidas == 1 { "1 fonte importada.".into() } else { format!("{lidas} fontes importadas.") }, 13.0, VERDE);
            }
            if !erros.is_empty() {
                ui.add_space(12.0);
                texto_corrido(ui, l, &erros.join("\n"), 13.0, PERIGO);
            }
            match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, !lendo), ("Escolher arquivos .json", Estilo::Principal, !lendo)]) {
                Some(0) => return true,
                Some(_) => escolher = true,
                None => {}
            }
            false
        });
        let soltos: Vec<String> = tela.input(|i| i.raw.dropped_files.iter().map(|a| a.path().to_string_lossy().into_owned()).filter(|c| std::path::Path::new(c).is_absolute()).collect());
        if !soltos.is_empty() && !lendo {
            self.ajustes.erros_das_fontes.clear();
            self.ajustes.a_ler.extend(soltos);
        }
        if escolher && !self.ajustes.esperando("arquivos-de-fonte") {
            self.ajustes.erros_das_fontes.clear();
            self.ajustes.lidas = 0;
            self.ajustes.pedir("arquivos-de-fonte", motor().pedir("showOpenDialog", json!([{ "properties": ["openFile", "multiSelections"], "filters": [{ "name": "Fonte (.json)", "extensions": ["json"] }] }])));
        }
        if fora && !lendo {
            self.ajustes.adicionar = false;
        }
    }

    fn janela_da_copia(&mut self, tela: &egui::Context, mut c: Copia) -> Option<Copia> {
        let guardar = c.arquivo.is_empty();
        let ocupado = self.ajustes.esperando("exportou") || self.ajustes.esperando("restaurou");
        let (nome, texto) = if guardar { ("Exportar dados", "Junte os dados que você escolher em um arquivo para guardar onde quiser.") } else { ("Importar dados", "Restaure de um arquivo os dados e backups de saves que você escolher.") };
        let mut feito = false;
        let fora = janela_com_titulo(&mut self.kit, tela, "copia", nome, texto, 480.0, |kit, ui, l| {
            let t = faixa(ui, l, 24.0);
            espacado(ui.painter(), t.min, "DADOS", forte(12.0), TEXTO_SUAVE, 0.5);
            for (i, nome) in ["Biblioteca e configurações", "Temas", "Imagens personalizadas"].into_iter().enumerate() {
                if c.tem[i] && caixinha(kit, ui, l, 28.0, nome, c.marcado[i]) {
                    c.marcado[i] = !c.marcado[i];
                }
            }
            if !c.jogos.is_empty() {
                ui.add_space(16.0);
                if caixinha(kit, ui, l, 28.0, "Backups de saves dos jogos", c.saves) {
                    c.saves = !c.saves;
                }
            }
            if c.saves && !c.jogos.is_empty() {
                egui::Frame::new().inner_margin(egui::Margin { left: 24, top: 4, ..Default::default() }).show(ui, |ui| {
                    let l = l - 24.0;
                    ui.set_width(l);
                    if guardar && caixinha(kit, ui, l, 28.0, "Saves de todos os jogos", c.todos) {
                        c.todos = !c.todos;
                    }
                    if c.todos {
                        return;
                    }
                    if guardar {
                        let lugar = faixa(ui, l, 40.0);
                        kit.campo(ui, lugar, "busca-da-copia", &mut c.busca, "Filtrar", Some(Icone::Busca));
                        ui.add_space(6.0);
                    }
                    let busca = c.busca.to_lowercase();
                    egui::ScrollArea::vertical().id_salt("jogos-da-copia").max_height(220.0).show(ui, |ui| {
                        for (_, nome, marcado) in c.jogos.iter_mut().filter(|j| busca.is_empty() || j.1.to_lowercase().contains(&busca)) {
                            if caixinha(kit, ui, l - 10.0, 28.0, nome, *marcado) {
                                *marcado = !*marcado;
                            }
                        }
                    });
                });
            }
            let acao = match (guardar, ocupado, c.marcado[0]) {
                (true, true, _) => "Exportando...",
                (true, ..) => "Exportar",
                (_, _, true) => "Restaurar e reiniciar",
                _ => "Restaurar",
            };
            match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, !ocupado), (acao, Estilo::Principal, !ocupado)]) {
                Some(0) => return true,
                Some(_) => feito = true,
                None => {}
            }
            false
        });
        if feito {
            let escolhidos: Vec<&String> = c.jogos.iter().filter(|j| j.2).map(|j| &j.0).collect();
            let com_saves = c.saves && !c.jogos.is_empty();
            if (!c.marcado.contains(&true) && !com_saves) || (com_saves && !c.todos && escolhidos.is_empty()) {
                self.recado("Escolha pelo menos um item", true);
                return Some(c);
            }
            // Jogos de coleções trancadas ficam de fora, então "todos" pode virar uma lista.
            let tudo = if guardar { c.todos && c.jogos.len() == self.jogos.len() } else { escolhidos.len() == c.jogos.len() };
            let quais: Vec<&String> = if c.todos { c.jogos.iter().map(|j| &j.0).collect() } else { escolhidos };
            let saves = if com_saves { json!({ "all": tudo, "games": if tudo { Value::Null } else { json!(quais) } }) } else { Value::Null };
            let pedido = json!({ "database": c.marcado[0], "themes": c.marcado[1], "assets": c.marcado[2], "saves": saves });
            if guardar {
                self.ajustes.pedir("exportou", motor().pedir("exportBackup", json!([pedido])));
            } else {
                self.ajustes.pedir("restaurou", motor().pedir("restoreBackup", json!([c.arquivo, pedido])));
            }
        }
        (!fora || ocupado).then_some(c)
    }
}

/// O cabeçalho, com os círculos finos do lado direito.
fn cabecalho_dos_ajustes(kit: &mut Kit, ui: &mut Ui, q: Rect) {
    super::catalogo::cabecalho_da_pagina(kit, ui, q, Icone::Engrenagem, "Configurações", "Personalize a Medusa do seu jeito.", vec2(420.0, 160.0));
    let p = ui.painter().with_clip_rect(q.shrink(1.0).intersect(ui.clip_rect()));
    // Desenho de 360×120 encostado à direita, cortado em cima e embaixo.
    let c = pos2(q.right() - 42.0, q.center().y);
    for i in 0..8 {
        let raio = 28.0 + 24.0 * i as f32;
        let (risco, forca) = if i == 2 { (1.25, 0.38) } else { (0.75, 0.2 - i as f32 * 0.015) };
        // Somem para a esquerda, por isso vão em pedacinhos.
        let ponto = |k: usize| c + raio * egui::Vec2::angled(k as f32 / 96.0 * std::f32::consts::TAU);
        for k in 0..96 {
            let (a, b) = (ponto(k), ponto(k + 1));
            if a.x > q.right() || (a.y < q.top() && b.y < q.top()) || (a.y > q.bottom() && b.y > q.bottom()) {
                continue;
            }
            let t = ((a.x - (q.right() - 360.0)) / 360.0).clamp(0.0, 1.0);
            let some = if t < 0.55 { t / 0.55 * 0.7 } else { 0.7 + (t - 0.55) / 0.45 * 0.3 };
            p.line_segment([a, b], Stroke::new(risco, com(VERDE, forca * some)));
        }
    }
    let a = std::f32::consts::PI / 5.0;
    p.circle_filled(c - 76.0 * vec2(a.cos(), a.sin()), 2.5, com(VERDE, 0.85));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chave_do_google() {
        let certo = r#"{"installed":{"client_id":" 1-a.apps.googleusercontent.com ","client_secret":"GOCSPX-x"}}"#;
        let ok = ("1-a.apps.googleusercontent.com".to_string(), "GOCSPX-x".to_string());
        assert_eq!(chave_do_arquivo(certo), Ok(ok.clone()));
        assert_eq!(chave_digitada(certo, ""), Ok(ok.clone()));
        assert_eq!(chave_digitada("\"client_id\":\"1-a.apps.googleusercontent.com\",", " GOCSPX-x\","), Ok(ok));
        assert!(chave_do_arquivo(r#"{"web":{"client_id":"a","client_secret":"b"}}"#).is_err());
        assert!(chave_do_arquivo("nada").is_err() && chave_do_arquivo("{}").is_err());
    }

    #[test]
    fn limite_de_velocidade() {
        assert_eq!(ler_limite("10", false), Some(1_250_000));
        assert_eq!(ler_limite("1,5", true), Some(1_572_864));
        assert_eq!([ler_limite("0", true), ler_limite("", true), ler_limite("abc", false)], [None; 3]);
        assert_eq!(mostrar_limite(1_250_000.0, false), "10");
        assert_eq!(mostrar_limite(1_572_864.0, true), "1,5");
    }

    #[test]
    fn pastas_de_downloads() {
        let d = |c: &str, de: &str| json!({ "path": c, "createdAt": "2026-01-01T00:00:00.000Z", "source": de });
        let caminhos = |v: &Value| v["optionalDownloadsPaths"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect::<Vec<_>>();
        // A que entrou sozinha dá lugar; as que a pessoa guardou ficam.
        let v = guardar_pasta(&json!({ "downloadDirectories": [d("/a", "auto"), d("/b", "manual")] }), "/c", "/p", None).unwrap();
        assert_eq!(caminhos(&v), ["/c", "/b"]);
        assert_eq!(v["downloadsPath"], "/c");
        // Voltar para a padrão não perde nenhuma.
        let v = guardar_pasta(&json!({ "downloadsPath": "/a", "downloadDirectories": [d("/a", "auto")] }), "/p", "/p", None).unwrap();
        assert!(v["downloadsPath"].is_null() && caminhos(&v) == ["/a"]);
        // Cheia: pergunta qual sai.
        let cheia = json!({ "downloadDirectories": [d("/a", "manual"), d("/b", "manual"), d("/c", "manual"), d("/d", "manual")] });
        assert!(guardar_pasta(&cheia, "/e", "/p", None).is_none());
        assert_eq!(caminhos(&guardar_pasta(&cheia, "/e", "/p", Some("/c")).unwrap()), ["/e", "/a", "/b", "/d"]);
        // Preferências antigas, sem a lista nova.
        let v = guardar_pasta(&json!({ "downloadsPath": "/a", "optionalDownloadsPaths": ["/b", "/a"] }), "/c", "/p", None).unwrap();
        assert_eq!(caminhos(&v), ["/c", "/a", "/b"]);
    }
}
