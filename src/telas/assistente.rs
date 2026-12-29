//! Assistente do Google Drive: mostra, passo a passo, como criar a chave do Google e conectar a conta. No Windows é um
//! programa separado (`assistente/`, em C#); aqui é uma janela da própria Medusa, com os mesmos passos.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Stroke, StrokeKind, Ui};
use regex::Regex;
use serde_json::{json, Value};

use super::ajustes::{chave_do_arquivo, fileira, texto_corrido};
use super::pecas::{botoes, campo_com_nome, janela_firme, rotulo};
use super::*;
use crate::app::App;
use crate::motor::motor;
use crate::nucleo::saves::ligar;

/// Onde a pessoa parou, no guardado da interface. A chave nunca é guardada ali.
const GUARDADO: &str = "/assistenteDoDrive";
const NOME: &str = "Medusa Saves";
const PAGINA: &str = "https://krizmi7.github.io/medusa/";
const PRIVACIDADE: &str = "https://krizmi7.github.io/medusa/privacidade.html";
const DOMINIO: &str = "krizmi7.github.io";

const PASSOS: [&str; 7] = ["Criar o projeto", "Ativar o Google Drive", "Tela de permissão", "Site e privacidade", "Publicar o app", "Baixar a chave", "Conectar"];
const BAIXAR: usize = 5;
const CONECTAR: usize = 6;

pub struct Chave {
    id: String,
    segredo: String,
    projeto: String,
    arquivo: PathBuf,
}

impl Chave {
    fn ler(arquivo: &Path) -> Result<Chave, &'static str> {
        if std::fs::metadata(arquivo).map_or(0, |m| m.len()) > 256 * 1024 {
            return Err("Este arquivo é grande demais para ser uma chave do Google.");
        }
        let texto = std::fs::read_to_string(arquivo).map_err(|_| "Não consegui ler este arquivo.")?;
        let (id, segredo) = chave_do_arquivo(&texto)?;
        let v: Value = serde_json::from_str(&texto).unwrap_or_default();
        Ok(Chave { id, segredo, projeto: v["installed"]["project_id"].as_str().unwrap_or("").into(), arquivo: arquivo.into() })
    }
}

pub struct Assistente {
    passo: usize,
    projeto: String,
    chave: Option<Chave>,
    erro: String,
    /// A chave baixada antes disto só serve se for deste projeto.
    abriu: SystemTime,
    /// Chaves que o Google recusou: não voltam sozinhas.
    recusadas: Vec<(String, String)>,
    olhou: Option<Instant>,
    copiado: Option<(&'static str, Instant)>,
    /// O que o Google disse da chave.
    pub(super) conferida: Option<Value>,
    pub(super) feito: bool,
    /// Depois de conectar: os arquivos da chave que ficaram no PC. None até procurar.
    sobras: Option<Vec<PathBuf>>,
    na_lixeira: bool,
}

/// Sem letras e números fáceis de confundir. São 32, para todos terem a mesma chance.
fn projeto_novo() -> String {
    const LETRAS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let codigo = crate::nucleo::util::codigo_novo().replace('-', "");
    // Pares do começo e do fim: no meio do código há partes fixas.
    let sorteados = [0, 2, 4, 6, 8, 10, 28, 30].map(|i| u8::from_str_radix(&codigo[i..i + 2], 16).unwrap_or(0));
    format!("medusa-saves-{}", sorteados.map(|n| LETRAS[n as usize % 32] as char).iter().collect::<String>())
}

/// O ID do projeto, puro ou dentro do endereço de uma página do Google Cloud.
fn projeto_do_texto(texto: &str) -> String {
    static NO_ENDERECO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[?&]project=([^&#\s]+)").unwrap());
    let texto = texto.trim();
    NO_ENDERECO.captures(texto).map_or(texto, |c| c.get(1).unwrap().as_str()).to_string()
}

fn projeto_serve(id: &str) -> bool {
    static FORMATO: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[a-z][a-z0-9-]{4,28}[a-z0-9]$").unwrap());
    FORMATO.is_match(id)
}

fn pagina_do_google(pagina: &str, projeto: &str) -> String {
    let base = format!("https://console.cloud.google.com/{pagina}");
    if projeto_serve(projeto) { format!("{base}?project={projeto}") } else { base }
}

/// A chave que acabou de ser baixada: a deste projeto primeiro; de outro, só se chegou com o assistente aberto.
fn chave_baixada(pasta: &Path, projeto: &str, abriu: SystemTime, menos: &[(String, String)]) -> Option<Chave> {
    let mut achados: Vec<_> = std::fs::read_dir(pasta)
        .ok()?
        .flatten()
        .filter(|a| {
            let nome = a.file_name().to_string_lossy().into_owned();
            nome.starts_with("client_secret") && nome.ends_with(".json")
        })
        .filter_map(|a| Some((a.metadata().ok()?.modified().ok()?, a.path())))
        .collect();
    achados.sort_by(|a, b| b.cmp(a));
    let mut outra = None;
    for (quando, caminho) in achados {
        let Ok(chave) = Chave::ler(&caminho) else { continue };
        if menos.iter().any(|(id, segredo)| *id == chave.id && *segredo == chave.segredo) {
            continue;
        }
        if chave.projeto == projeto {
            return Some(chave);
        }
        if outra.is_none() && quando >= abriu {
            outra = Some(chave);
        }
    }
    outra
}

/// O arquivo da chave e as cópias dele em Downloads.
fn soltos(chave: &Chave, pasta: &Path) -> Vec<PathBuf> {
    let em_downloads = std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|a| a.path()).filter(|a| {
        let nome = a.file_name().unwrap_or_default().to_string_lossy();
        nome.starts_with("client_secret") && nome.ends_with(".json") && *a != chave.arquivo
    });
    std::iter::once(chave.arquivo.clone()).chain(em_downloads).filter(|a| Chave::ler(a).is_ok_and(|c| c.id == chave.id)).collect()
}

fn downloads() -> PathBuf {
    motor().pastas.da_pessoa()["downloads"].as_str().unwrap_or("").into()
}

/// "123456789012-ab…xyz": dá para reconhecer sem ocupar a linha toda.
fn curto(id: &str) -> String {
    let id = id.trim_end_matches(".apps.googleusercontent.com");
    if id.chars().count() > 24 { format!("{}…", id.chars().take(20).collect::<String>()) } else { id.into() }
}

fn lista_de_passos(ui: &mut Ui, l: f32, itens: &[&str]) {
    for (i, item) in itens.iter().enumerate() {
        let texto = compor(ui.painter(), item, corpo(14.0), TEXTO, l - 34.0, 6);
        let q = faixa(ui, l, texto.size().y.max(22.0));
        let p = ui.painter();
        let c = q.min + vec2(11.0, 10.5);
        p.circle(c, 10.5, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.45)));
        escrever(p, c, Align2::CENTER_CENTER, &(i + 1).to_string(), negrito(12.0), VERDE);
        p.galley(q.min + vec2(34.0, 0.0), texto, TEXTO);
        ui.add_space(9.0);
    }
    ui.add_space(5.0);
}

fn nota(kit: &mut Kit, ui: &mut Ui, l: f32, icone: Icone, texto: &str, cor: Color32) {
    let t = compor(ui.painter(), texto, corpo(13.0), if cor == VERDE { TEXTO } else { TEXTO_SUAVE }, l - 50.0, 8);
    let q = faixa(ui, l, t.size().y + 20.0);
    let p = ui.painter().clone();
    p.rect(q, 10, com(cor, 0.07), Stroke::new(1.0, com(cor, 0.3)), StrokeKind::Inside);
    kit.icone(&p, icone, q.min + vec2(20.0, 19.0), 16.0, cor);
    p.galley(q.min + vec2(38.0, 10.0), t, TEXTO);
    ui.add_space(12.0);
}

impl Assistente {
    pub fn abrir(guardado: &Value) -> Assistente {
        let projeto = guardado["projeto"].as_str().filter(|p| projeto_serve(p)).map_or_else(projeto_novo, String::from);
        Assistente {
            passo: (guardado["passo"].as_u64().unwrap_or(0) as usize).min(BAIXAR),
            projeto,
            chave: None,
            erro: String::new(),
            abriu: SystemTime::now(),
            recusadas: Vec::new(),
            olhou: None,
            copiado: None,
            conferida: None,
            feito: false,
            sobras: None,
            na_lixeira: false,
        }
    }

    pub fn usar_arquivo(&mut self, caminho: &str) {
        match Chave::ler(Path::new(caminho)) {
            Ok(chave) => self.usar(chave),
            Err(e) => self.erro = e.into(),
        }
    }

    fn usar(&mut self, chave: Chave) {
        self.erro.clear();
        self.conferida = None;
        self.chave = Some(chave);
        self.passo = CONECTAR;
    }

    /// Um valor para colar no Google, com o botão de copiar ao lado.
    fn copiar(&mut self, kit: &mut Kit, ui: &mut Ui, l: f32, nome: &'static str, valor: &str) {
        rotulo(ui, l, nome);
        let q = faixa(ui, l, 40.0);
        let p = ui.painter().clone();
        let agora = self.copiado.is_some_and(|(n, q)| n == nome && q.elapsed() < Duration::from_secs(2));
        let w = kit.largura_do_botao(&p, "Copiado!", false, 13.0);
        let campo = q.with_max_x(q.right() - w - 8.0);
        p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
        caber(&p, campo.left_center() + vec2(10.0, -9.5), valor, corpo(14.0), TEXTO, campo.width() - 20.0, 1);
        let lugar = Rect::from_min_size(pos2(campo.right() + 8.0, q.top() + 1.0), vec2(w, 38.0));
        if kit.botao(ui, lugar, ("copiar", nome), if agora { "Copiado!" } else { "Copiar" }, None, if agora { Estilo::Verde } else { Estilo::Contorno }, true).clicked() {
            ui.ctx().copy_text(valor.to_string());
            self.copiado = Some((nome, Instant::now()));
            ui.ctx().request_repaint_after(Duration::from_millis(2050));
        }
        ui.add_space(12.0);
    }

    fn abrir_pagina(&self, kit: &mut Kit, ui: &mut Ui, l: f32, nome: &str, pagina: &str, com_projeto: bool) {
        if fileira(kit, ui, l, &[(nome, Some(Icone::Link), Estilo::Principal, true)]).is_some() {
            let _ = crate::sistema::abrir(&pagina_do_google(pagina, if com_projeto { &self.projeto } else { "" }));
        }
        ui.add_space(14.0);
    }

    fn campo_do_projeto(&mut self, kit: &mut Kit, ui: &mut Ui, l: f32) {
        let erro = if projeto_serve(&self.projeto) { "" } else { "Use de 6 a 30 letras minúsculas, números e hífens." };
        if campo_com_nome(kit, ui, l, "projeto-do-google", "ID do projeto em uso", &mut self.projeto, "", erro, 2000).changed() {
            self.projeto = projeto_do_texto(&self.projeto);
        }
        ui.add_space(12.0);
    }
}

impl App {
    pub(super) fn abrir_assistente(&mut self) {
        self.ajustes.recado = None;
        self.ajustes.assistente = Some(Assistente::abrir(self.guardado.pegar(GUARDADO)));
    }

    pub(super) fn janela_do_assistente(&mut self, tela: &egui::Context) {
        let Some(mut a) = self.ajustes.assistente.take() else { return };
        let conectando = self.ajustes.esperando("conectou-drive");
        // A chave baixada aparece sozinha.
        if a.passo == BAIXAR && a.olhou.is_none_or(|q| q.elapsed() >= Duration::from_secs(1)) {
            a.olhou = Some(Instant::now());
            if let Some(chave) = chave_baixada(&downloads(), &a.projeto, a.abriu, &a.recusadas) {
                a.usar(chave);
            }
            tela.request_repaint_after(Duration::from_secs(1));
        }
        if let Some(chave) = a.chave.as_ref().filter(|_| a.passo == CONECTAR && a.conferida.is_none() && !self.ajustes.esperando("conferiu-chave")) {
            self.ajustes.pedir("conferiu-chave", motor().api("post", "/local/drive/check-key", json!({ "clientId": chave.id, "clientSecret": chave.segredo })));
        }

        let (antes, projeto_antes) = (a.passo, a.projeto.clone());
        let (mut escolher, mut conectar, mut cancelar) = (false, false, false);
        let escolhendo = self.ajustes.esperando("arquivo-da-chave");
        let recado = self.ajustes.recado.clone();
        let trocando = self.ajustes.chave["configured"] == true && self.ajustes.chave["sharedClient"] != true;
        let texto = if a.feito { "Tudo pronto".to_string() } else { format!("Passo {} de {}: {}", a.passo + 1, PASSOS.len(), PASSOS[a.passo]) };
        let (fechou, _) = janela_firme(&mut self.kit, tela, "assistente-do-drive", "Assistente do Google Drive", &texto, 620.0, |kit, ui, l| {
            // Quanto já foi.
            let q = faixa(ui, l, 4.0);
            let w = (l - 6.0 * (PASSOS.len() - 1) as f32) / PASSOS.len() as f32;
            for i in 0..PASSOS.len() {
                let parte = Rect::from_min_size(pos2(q.left() + i as f32 * (w + 6.0), q.top()), vec2(w, 4.0));
                ui.painter().rect_filled(parte, 2, if i <= a.passo || a.feito { VERDE } else { branco(22) });
            }
            ui.add_space(20.0);

            if a.feito {
                nota(kit, ui, l, Icone::VistoCirculo, "O Google Drive está conectado. Os saves, o perfil e a biblioteca agora vão para lá sozinhos.", VERDE);
                let chave = &a.chave;
                let sobras = a.sobras.get_or_insert_with(|| chave.as_ref().map(|c| soltos(c, &downloads())).unwrap_or_default());
                if a.na_lixeira {
                    texto_corrido(ui, l, "O arquivo da chave foi para a Lixeira.", 13.0, TEXTO_SUAVE);
                } else if !sobras.is_empty() {
                    texto_corrido(ui, l, "O arquivo da chave ainda está neste PC, e é melhor não deixá-lo solto. Se vai usar a Medusa em outro PC, guarde-o antes em um lugar seguro: lá, use a mesma chave, senão a Medusa não enxerga estes saves.", 13.0, TEXTO_SUAVE);
                    ui.add_space(12.0);
                    if fileira(kit, ui, l, &[("Mover o arquivo para a Lixeira", Some(Icone::Lixeira), Estilo::Contorno, true)]).is_some() {
                        a.erro = sobras.iter().find_map(|s| crate::sistema::para_a_lixeira(s).err()).map_or(String::new(), |_| "Não consegui mover o arquivo. Apague-o pela pasta Downloads.".into());
                        a.na_lixeira = a.erro.is_empty();
                    }
                    if !a.erro.is_empty() {
                        ui.add_space(12.0);
                        texto_corrido(ui, l, &a.erro, 13.0, PERIGO);
                    }
                }
                return botoes(kit, ui, l, &[("Concluir", Estilo::Principal, true)]).is_some();
            }
            match a.passo {
                0 => {
                    texto_corrido(ui, l, "Você vai criar uma chave do Google só sua. Leva uns 5 minutos, é de graça, não pede cartão e só precisa ser feito uma vez. A conta Google precisa ser de maior de 18 anos.", 13.0, TEXTO_SUAVE);
                    ui.add_space(16.0);
                    lista_de_passos(ui, l, &[
                        "Clique em “Abrir o Google Cloud” e entre com a conta onde os saves vão ficar. Na primeira vez, aceite os termos.",
                        "Em “Nome do projeto”, cole o nome abaixo.",
                        "Em “ID do projeto”, clique em “Editar” e cole o ID abaixo. Depois ele não muda mais.",
                        "Clique em “Criar” e espere alguns segundos.",
                    ]);
                    a.abrir_pagina(kit, ui, l, "Abrir o Google Cloud", "projectcreate", false);
                    nota(kit, ui, l, Icone::Alerta, "Ignore o botão “Comece gratuitamente”, no alto da página: ele é de outro serviço, pede cartão e não é preciso.", AMARELO);
                    a.copiar(kit, ui, l, "Nome do projeto", NOME);
                    let id = a.projeto.clone();
                    a.copiar(kit, ui, l, "ID do projeto", &id);
                    if fileira(kit, ui, l, &[("O Google disse que o ID já existe? Gerar outro", None, Estilo::Limpo, true)]).is_some() {
                        a.projeto = projeto_novo();
                    }
                }
                1 => {
                    lista_de_passos(ui, l, &[
                        "Clique em “Abrir a API do Drive”.",
                        "Confira se no topo da página aparece o projeto “Medusa Saves”.",
                        "Clique em “Ativar” e espere terminar. Se aparecer “Gerenciar”, já está ativada.",
                    ]);
                    a.abrir_pagina(kit, ui, l, "Abrir a API do Drive", "apis/library/drive.googleapis.com", true);
                    texto_corrido(ui, l, "O Google abriu outro projeto? Escolha o “Medusa Saves” no topo da página dele, copie o endereço e cole aqui:", 13.0, TEXTO_SUAVE);
                    ui.add_space(8.0);
                    a.campo_do_projeto(kit, ui, l);
                }
                2 => {
                    texto_corrido(ui, l, "É a tela que aparece quando você autoriza a Medusa. Só você vai vê-la.", 13.0, TEXTO_SUAVE);
                    ui.add_space(16.0);
                    lista_de_passos(ui, l, &[
                        "Clique em “Abrir a configuração” e depois em “Começar”.",
                        "Informações do app: cole o nome abaixo e escolha o seu e-mail em “E-mail para suporte”. Clique em “Próxima”.",
                        "Público-alvo: escolha “Externo” e clique em “Próxima”.",
                        "Dados de contato: digite o seu e-mail e clique em “Próxima”.",
                        "Aceite a política de dados do Google e clique em “Criar”.",
                    ]);
                    a.abrir_pagina(kit, ui, l, "Abrir a configuração", "auth/overview", true);
                    a.copiar(kit, ui, l, "Nome do app", NOME);
                }
                3 => {
                    lista_de_passos(ui, l, &[
                        "Clique em “Abrir Branding”.",
                        "Em “Domínio do app”, cole a página inicial e o link da política de privacidade.",
                        "Em “Domínios autorizados”, clique em “Adicionar domínio” e cole o domínio.",
                        "Clique em “Salvar”, no fim da página.",
                    ]);
                    a.abrir_pagina(kit, ui, l, "Abrir Branding", "auth/branding", true);
                    a.copiar(kit, ui, l, "Página inicial do aplicativo", PAGINA);
                    a.copiar(kit, ui, l, "Link da política de privacidade", PRIVACIDADE);
                    a.copiar(kit, ui, l, "Domínio autorizado", DOMINIO);
                    nota(kit, ui, l, Icone::Alerta, "Deixe o logotipo em branco. Com ele, o Google passa a exigir uma verificação do app.", AMARELO);
                }
                4 => {
                    lista_de_passos(ui, l, &["Clique em “Abrir Público-alvo”.", "Em “Status de publicação”, clique em “Publicar app” e confirme.", "O status deve mudar para “Em produção”."]);
                    a.abrir_pagina(kit, ui, l, "Abrir Público-alvo", "auth/audience", true);
                    nota(kit, ui, l, Icone::Alerta, "Não pule este passo: sem publicar, o Google desconecta o Drive a cada 7 dias.", AMARELO);
                    texto_corrido(ui, l, "O botão “Publicar app” está cinza? Falta algo no passo 4: volte e confira os três campos.", 13.0, TEXTO_SUAVE);
                }
                BAIXAR => {
                    lista_de_passos(ui, l, &[
                        "Clique em “Abrir a criação da chave”.",
                        "Em “Tipo de aplicativo”, escolha “App para computador” e clique em “Criar”.",
                        "Na janela que abrir, clique em “Baixar JSON”. O Google só mostra essa janela uma vez.",
                    ]);
                    a.abrir_pagina(kit, ui, l, "Abrir a criação da chave", "auth/clients/create", true);
                    let q = faixa(ui, l, 24.0);
                    crate::app::girar(ui.ctx(), ui.painter(), q.left_center() + vec2(9.0, 0.0), 7.0);
                    escrever(ui.painter(), q.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, "Esperando o arquivo na pasta Downloads. Ele aparece aqui sozinho.", corpo(13.0), TEXTO_SUAVE);
                    ui.add_space(12.0);
                    escolher = fileira(kit, ui, l, &[("Salvei em outro lugar: escolher o arquivo", Some(Icone::Arquivinho), Estilo::Contorno, !escolhendo)]).is_some();
                    if !a.erro.is_empty() {
                        ui.add_space(12.0);
                        texto_corrido(ui, l, &a.erro, 13.0, PERIGO);
                    }
                }
                _ => {
                    let resposta = a.conferida.as_ref().map(|v| v["result"].as_str().unwrap_or("").to_string());
                    let id = a.chave.as_ref().map_or(String::new(), |c| curto(&c.id));
                    match resposta.as_deref() {
                        None => nota(kit, ui, l, Icone::Arquivinho, &format!("Conferindo a chave {id} com o Google…"), VERDE),
                        Some("ok") => nota(kit, ui, l, Icone::VistoCirculo, &format!("O Google reconheceu a chave {id}."), VERDE),
                        Some("recusada") => nota(kit, ui, l, Icone::Alerta, "O Google recusou esta chave. Volte e baixe o arquivo de novo.", PERIGO),
                        Some("tipo") => nota(kit, ui, l, Icone::Alerta, "Esta chave não é do tipo “App para computador”. Volte e crie uma desse tipo.", PERIGO),
                        Some(_) => nota(kit, ui, l, Icone::Alerta, "Não consegui conferir a chave agora. Você pode tentar conectar mesmo assim.", AMARELO),
                    }
                    if conectando {
                        texto_corrido(ui, l, "No navegador: escolha a sua conta Google e clique em “Continuar” ou “Permitir”. Depois volte para cá.", 14.0, TEXTO);
                        ui.add_space(12.0);
                        if let Some(link) = ligar::link_da_autorizacao() {
                            if fileira(kit, ui, l, &[("O navegador não abriu? Clique aqui", Some(Icone::Link), Estilo::Contorno, true)]).is_some() {
                                let _ = crate::sistema::abrir(&link);
                            }
                            ui.add_space(12.0);
                        }
                        ui.ctx().request_repaint_after(Duration::from_millis(500));
                    } else {
                        texto_corrido(ui, l, "Ao clicar em “Conectar”, o navegador abre para você entrar na conta Google e permitir o acesso. A Medusa só enxerga os arquivos que ela mesma cria no seu Drive.", 13.0, TEXTO_SUAVE);
                        ui.add_space(12.0);
                    }
                    nota(kit, ui, l, Icone::Info, "Se aparecer “O Google não verificou este app”, clique em “Avançado” e depois em “Acessar Medusa Saves”. O app é seu: você acabou de criar.", VERDE);
                    if trocando {
                        nota(kit, ui, l, Icone::Alerta, "Esta Medusa já tem uma chave. A nova não enxerga os saves que a antiga enviou; a Medusa envia de novo os que estão neste PC.", AMARELO);
                    }
                    if let Some((texto, _)) = recado.as_ref().filter(|(_, erro)| *erro && !conectando) {
                        texto_corrido(ui, l, texto, 13.0, PERIGO);
                    }
                    let pode = !matches!(resposta.as_deref(), None | Some("recusada" | "tipo"));
                    if conectando {
                        cancelar = botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true)]).is_some();
                    } else {
                        match botoes(kit, ui, l, &[("Voltar", Estilo::Contorno, true), ("Conectar", Estilo::Principal, pode)]) {
                            Some(0) => {
                                // Recusada: baixar outra. Se não, um passo a mais, porque a mesma chave voltaria sozinha.
                                a.passo = if pode { BAIXAR - 1 } else { BAIXAR };
                                a.recusadas.extend(a.chave.take().filter(|_| !pode).map(|c| (c.id, c.segredo)));
                            }
                            Some(_) => conectar = true,
                            None => {}
                        }
                    }
                    return false;
                }
            }
            let seguinte = if a.passo == BAIXAR { None } else { Some(("Próximo", Estilo::Principal, a.passo != 1 || projeto_serve(&a.projeto))) };
            let quais: Vec<_> = std::iter::once(("Voltar", Estilo::Contorno, a.passo > 0)).chain(seguinte).collect();
            match botoes(kit, ui, l, &quais) {
                Some(0) => a.passo -= 1,
                Some(_) => a.passo += 1,
                None => {}
            }
            false
        });
        if a.passo != antes || a.projeto != projeto_antes {
            a.olhou = None;
            self.guardado.por(&GUARDADO[1..], json!({ "passo": a.passo.min(BAIXAR), "projeto": a.projeto }));
        }
        if escolher {
            self.pedir_arquivo_da_chave();
        }
        if cancelar {
            ligar::desistir();
        }
        if let Some(chave) = a.chave.as_ref().filter(|_| conectar) {
            self.conectar_drive(Ok((chave.id.clone(), chave.segredo.clone())));
        }
        // Autorizando no navegador, só o botão Cancelar desiste.
        if !fechou || conectando {
            self.ajustes.assistente = Some(a);
        } else if a.feito {
            // Da próxima vez, começa do começo.
            self.guardado.por(&GUARDADO[1..], Value::Null);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn projeto_do_google() {
        for _ in 0..50 {
            let p = projeto_novo();
            assert!(projeto_serve(&p) && p.starts_with("medusa-saves-") && p.len() == 21, "{p}");
        }
        assert_ne!(projeto_novo(), projeto_novo());
        assert_eq!(projeto_do_texto(" https://console.cloud.google.com/auth/overview?hl=pt&project=medusa-saves-ab23cd45#x "), "medusa-saves-ab23cd45");
        assert_eq!(projeto_do_texto(" medusa-saves-ab23cd45 "), "medusa-saves-ab23cd45");
        assert!(!projeto_serve("Medusa Saves") && !projeto_serve("abc") && !projeto_serve("medusa-"));
        assert_eq!(pagina_do_google("auth/overview", "medusa-x1"), "https://console.cloud.google.com/auth/overview?project=medusa-x1");
        assert_eq!(pagina_do_google("projectcreate", ""), "https://console.cloud.google.com/projectcreate");
    }

    #[test]
    fn acha_a_chave_baixada() {
        let pasta = std::env::temp_dir().join(format!("medusa-chave-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let gravar = |nome: &str, projeto: &str, tipo: &str| std::fs::write(pasta.join(nome), json!({ tipo: { "client_id": format!("1-{projeto}"), "client_secret": "s", "project_id": projeto } }).to_string()).unwrap();
        let (antes, depois) = (SystemTime::now() - Duration::from_secs(60), SystemTime::now() + Duration::from_secs(60));
        assert!(chave_baixada(&pasta, "meu", antes, &[]).is_none());
        gravar("outra-coisa.json", "meu", "installed");
        gravar("client_secret_1.json", "outro", "installed");
        gravar("client_secret_2.json", "meu", "web");
        // De outro projeto, só a que chegou com o assistente aberto. A do tipo errado nunca.
        assert!(chave_baixada(&pasta, "meu", depois, &[]).is_none());
        assert_eq!(chave_baixada(&pasta, "meu", antes, &[]).unwrap().id, "1-outro");
        gravar("client_secret_3.json", "meu", "installed");
        assert_eq!(chave_baixada(&pasta, "meu", depois, &[]).unwrap().id, "1-meu");
        assert_eq!(chave_baixada(&pasta, "meu", antes, &[("1-meu".into(), "s".into())]).unwrap().id, "1-outro");
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
