//! "Gerenciar", aba Saves: onde eles ficam neste PC, o Google Drive e as cópias manuais.

use std::collections::HashMap;

use eframe::egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::App;
use crate::dados::{dia, segundos, tamanho, Jogo};
use crate::motor::{motor, Resposta};

#[derive(Default)]
pub struct Estado {
    pedida: bool,
    info: Option<Resposta>,
    versoes: Option<Resposta>,
    /// O que o Ludusavi copiaria: sem isso não há cópia manual.
    previa: Option<Resposta>,
    /// Últimas respostas boas: ficam na tela enquanto as novas chegam.
    ultima_info: Value,
    ultimas_versoes: Value,
    trabalho: Option<(&'static str, Resposta)>,
    /// Versão do Drive que a pessoa quer usar e ainda não confirmou.
    confirmar: Option<String>,
    resultado: String,
}

impl Estado {
    pub fn comecar(&mut self) {
        if self.trabalho.is_none() {
            *self = Estado::default();
        }
    }
}

pub fn explicar(resposta: &str) -> &'static str {
    match resposta {
        "sem-backup" => "O Google Drive ainda não tem backup deste jogo.",
        "sem-save" => "Nenhum save encontrado neste PC nem no Google Drive.",
        "sem-manifesto" => "A Medusa ainda não achou os saves deste jogo. Jogue e salve uma vez: ao fechar, ela procura os arquivos.",
        "desligado" => "O Google Drive está desligado (Configurações › Salvar no Drive).",
        "enviado" => "Save enviado e conferido no Google Drive.",
        "restaurado" => "Save do Google Drive aplicado neste PC.",
        "restaurado-arquivos" => "Arquivos do Google Drive aplicados (dados do Registro ficam no backup do Ludusavi).",
        "em-dia" => "Tudo certo: este PC e o Google Drive têm o mesmo save.",
        "local" => "Ainda não há cópia no Drive: ela será enviada quando o jogo fechar.",
        "local-novo" => "O save deste PC é o mais novo: será enviado quando o jogo fechar.",
        "mesclado" => "Save do Drive combinado com as mudanças deste PC (arquivos diferentes, sem conflito).",
        "remoto-novo" => "O Drive tem uma versão mais nova: ela será combinada ao abrir o jogo.",
        "conflito" => "Há versões diferentes: escolha qual vale ao abrir o jogo.",
        "adiado" => "Escolha adiada. Nenhum save foi alterado.",
        "nativo" => "Jogo feito para Linux: o save fica só neste PC.",
        _ => "Sincronização interrompida.",
    }
}

fn origem(codigo: &str) -> &'static str {
    match codigo {
        "user" => "Pasta escolhida por você",
        "manifest" => "Reconhecido pelo manifesto do Ludusavi",
        "engine" => "Encontrado pela Medusa",
        "session" => "Aprendido na última partida",
        "emulator" => "Pasta do emulador da Steam",
        "search" => "Pasta com o nome do jogo",
        _ => "Saves ainda não encontrados",
    }
}

fn sem_prefixo(erro: &str) -> String {
    erro.trim_start_matches("Error: ").to_string()
}

/// Um cartão: o fundo é desenhado depois, quando a altura já é conhecida.
fn quadro(ui: &mut Ui, l: f32, dentro: impl FnOnce(&mut Ui, f32)) {
    let fundo = ui.painter().add(eframe::egui::Shape::Noop);
    let comeco = ui.cursor().min;
    ui.horizontal(|ui| {
        ui.add_space(17.0);
        ui.vertical(|ui| {
            ui.set_width(l - 34.0);
            ui.add_space(17.0);
            dentro(ui, l - 34.0);
            ui.add_space(17.0);
        });
    });
    let q = Rect::from_min_max(comeco, pos2(comeco.x + l, ui.cursor().min.y));
    ui.painter().set(fundo, eframe::egui::epaint::RectShape::new(q, 8, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside));
    ui.add_space(16.0);
}

fn texto(ui: &mut Ui, l: f32, t: &str, cor: Color32) {
    let g = compor(ui.painter(), t, corpo(13.0), cor, l, 6);
    let q = faixa(ui, l, g.size().y + 10.0);
    ui.painter().galley(q.min, g, cor);
}

/// Nome do cartão e, à direita, "Atualizar". Devolve true quando clicaram.
fn cabeca(kit: &mut Kit, ui: &mut Ui, l: f32, icone: Icone, nome: &str, atualizar: Option<bool>) -> bool {
    let q = faixa(ui, l, if atualizar.is_some() { 38.0 } else { 20.0 });
    let p = ui.painter().clone();
    kit.icone(&p, icone, q.left_center() + vec2(8.0, 0.0), 16.0, TEXTO);
    escrever(&p, q.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, nome, titulo(15.0), TEXTO);
    let mut clicou = false;
    if let Some(ocupado) = atualizar {
        let w = kit.largura_do_botao(&p, "Atualizar", true, 13.0);
        clicou = kit.botao(ui, Rect::from_min_size(pos2(q.right() - w, q.top()), vec2(w, 38.0)), ("atualizar", nome), "Atualizar", Some(Icone::Sincronizar), Estilo::Contorno, !ocupado).clicked();
    }
    ui.add_space(10.0);
    clicou
}

type Acao = (&'static str, String, Icone, Estilo, bool, String);

/// Botões que passam para a linha de baixo quando não cabem. Devolve a posição do clicado.
fn acoes(kit: &mut Kit, ui: &mut Ui, l: f32, quais: &[Acao]) -> Option<usize> {
    let mut linha = faixa(ui, l, 38.0);
    let mut x = linha.left();
    let mut clicado = None;
    for (i, (id, nome, icone, estilo, ligado, dica)) in quais.iter().enumerate() {
        let w = kit.largura_do_botao(ui.painter(), nome, true, 13.0).min(l);
        if x + w > linha.right() + 0.5 {
            ui.add_space(8.0);
            linha = faixa(ui, l, 38.0);
            x = linha.left();
        }
        let r = kit.botao(ui, Rect::from_min_size(pos2(x, linha.top()), vec2(w, 38.0)), (*id, i), nome, Some(*icone), *estilo, *ligado);
        if r.clicked() {
            clicado = Some(i);
        }
        if !dica.is_empty() {
            r.on_hover_text(dica);
        }
        x += w + 8.0;
    }
    clicado
}

fn etiqueta(p: &eframe::egui::Painter, onde: eframe::egui::Pos2, t: &str, cor: Color32) -> f32 {
    let l = medir(p, t, forte(11.0)).x + 14.0;
    let q = Rect::from_min_size(onde - vec2(0.0, 9.0), vec2(l, 18.0));
    p.rect_filled(q, 9, com(cor, 0.14));
    escrever(p, q.center(), Align2::CENTER_CENTER, t, forte(11.0), cor);
    q.right() + 6.0
}

impl App {
    fn receber_saves(&mut self, alvo: &Value) {
        let e = &mut self.jogo.saves;
        if !e.pedida {
            e.pedida = true;
            e.info = Some(motor().api("post", "/local/saves/info", alvo.clone()));
            e.versoes = Some(motor().api("post", "/local/saves/versions", alvo.clone()));
            e.previa = Some(motor().pedir("getGameBackupPreview", json!([alvo["objectId"], alvo["shop"]])));
        }
        if let Some(r) = e.info.as_ref().and_then(Resposta::chegou) {
            match r {
                Ok(v) => e.ultima_info = v.clone(),
                Err(erro) => e.resultado = sem_prefixo(erro),
            }
        }
        if let Some(Ok(v)) = e.versoes.as_ref().and_then(Resposta::chegou) {
            e.ultimas_versoes = v.clone();
        }
        let Some((qual, chegou)) = e.trabalho.as_ref().and_then(|(q, r)| r.chegou().map(|r| (*q, r.clone()))) else { return };
        e.trabalho = None;
        let mut recado = None;
        match (qual, chegou) {
            ("drive", Ok(v)) => e.resultado = explicar(v.as_str().unwrap_or("")).into(),
            ("procurar", Ok(v)) => e.ultima_info = v,
            ("exportar", Ok(v)) if v["canceled"] != true && v["path"].is_string() => {
                recado = Some(("Save exportado com sucesso", false));
                motor().pedir("showItemInFolder", json!([v["path"]]));
            }
            ("importar", Ok(v)) if v["canceled"] != true && v["restored"] == true => recado = Some(("Save importado com sucesso", false)),
            ("exportar", Err(_)) => recado = Some(("Não foi possível exportar o save", true)),
            ("importar", Err(_)) => recado = Some(("Não foi possível importar o save", true)),
            ("pasta", Ok(v)) => {
                if let Some(c) = v["filePaths"][0].as_str() {
                    e.trabalho = Some(("pasta-guardada", motor().pedir("selectGameBackupPath", json!([alvo["shop"], alvo["objectId"], c]))));
                }
            }
            ("pasta-guardada", Ok(_)) => recado = Some(("Local de backup personalizado definido", false)),
            ("copiar", Ok(_)) => recado = Some(("Cópia local criada", false)),
            (_, Err(erro)) => e.resultado = sem_prefixo(&erro),
            _ => {}
        }
        // Tudo pode ter mudado: ler de novo, mantendo a mensagem.
        if e.trabalho.is_none() {
            e.pedida = false;
        }
        if let Some((t, ruim)) = recado {
            self.recado(t, ruim);
        }
    }

    pub fn opcoes_de_saves(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        let alvo = json!({ "shop": jogo.loja, "objectId": jogo.objeto });
        self.receber_saves(&alvo);
        let q = faixa(ui, l, 60.0);
        escrever(ui.painter(), q.min + vec2(0.0, 13.0), Align2::LEFT_CENTER, "Saves", titulo(21.0), TEXTO);
        escrever(ui.painter(), q.min + vec2(0.0, 39.0), Align2::LEFT_CENTER, "Onde ficam os saves deste jogo e a cópia deles no Google Drive.", corpo(14.0), TEXTO_SUAVE);
        ui.add_space(6.0);

        let info = self.jogo.saves.ultima_info.clone();
        let lendo = self.jogo.saves.info.as_ref().is_some_and(|r| r.chegou().is_none());
        let consultando = self.jogo.saves.versoes.as_ref().is_some_and(|r| r.chegou().is_none());
        let erro_das_versoes = self.jogo.saves.versoes.as_ref().and_then(Resposta::chegou).and_then(|r| r.as_ref().err()).map(|e| sem_prefixo(e));
        let ocupado = self.jogo.saves.trabalho.as_ref().map(|t| t.0).unwrap_or("");
        let sabe = !info.is_null();

        if info["steamOriginal"] == true {
            let t = compor(ui.painter(), "Este jogo usa a steam_api legítima, por isso o Goldberg não funciona nele: conquistas e Steam Cloud ficam com a sua conta Steam. O backup dos saves no Google Drive pela Medusa continua funcionando.", corpo(12.5), TEXTO_SUAVE, l - 64.0, 6);
            let q = faixa(ui, l, t.size().y + 50.0);
            ui.painter().rect(q, 8, com(PERIGO, 0.08), Stroke::new(1.0, com(PERIGO, 0.35)), StrokeKind::Inside);
            self.kit.icone(ui.painter(), Icone::FecharCirculo, q.min + vec2(26.0, 26.0), 20.0, PERIGO);
            escrever(ui.painter(), q.min + vec2(48.0, 14.0), Align2::LEFT_TOP, "Jogo original da Steam (não desbloqueado)", forte(13.5), TEXTO);
            ui.painter().galley(q.min + vec2(48.0, 35.0), t, TEXTO_SUAVE);
            ui.add_space(16.0);
        }

        // ---- neste PC ----
        quadro(ui, l, |ui, l| {
            if cabeca(&mut self.kit, ui, l, Icone::Pasta, "Arquivos de save neste PC", Some(lendo)) {
                self.jogo.saves.info = Some(motor().api("post", "/local/saves/info", alvo.clone()));
            }
            let arquivos = info["files"].as_array().cloned().unwrap_or_default();
            let fonte = info["source"].as_str().unwrap_or("none");
            if !sabe && (lendo || ocupado == "procurar") {
                texto(ui, l, "Procurando os saves…", TEXTO_FRACO);
            } else if !sabe || fonte == "none" {
                if let Some(motivo) = info["reason"].as_str().filter(|m| !m.is_empty() && *m != "Ainda não encontrado") {
                    texto(ui, l, motivo, TEXTO_FRACO);
                }
                let t = if sabe && info["hasExecutable"] == false {
                    "Escolha o executável do jogo (aba Localizações): é por ele que a Medusa descobre onde o jogo salva."
                } else {
                    "A Medusa ainda não achou os saves deste jogo. Jogue e salve uma vez pela Medusa: quando o jogo fechar, ela procura os arquivos que ele gravou. Se preferir, escolha a pasta."
                };
                texto(ui, l, t, LARANJA);
            } else {
                let mut t = origem(fonte).to_string();
                if let Some(motor_do_jogo) = info["engine"].as_str().filter(|e| !e.is_empty() && fonte != "user") {
                    t += &format!(" · {motor_do_jogo}");
                }
                let q = faixa(ui, l, 27.0);
                let r = caber(ui.painter(), q.min, &t, negrito(13.0), TEXTO_SUAVE, l, 1);
                if !arquivos.is_empty() {
                    let t = format!(" · {} {} · {}", arquivos.len(), if arquivos.len() == 1 { "arquivo" } else { "arquivos" }, tamanho(info["totalBytes"].as_f64().unwrap_or(0.0)));
                    caber(ui.painter(), pos2(r.right(), q.top()), &t, corpo(13.0), TEXTO_FRACO, q.right() - r.right(), 1);
                }
                if let Some(nota) = info["note"].as_str().filter(|n| !n.is_empty()) {
                    texto(ui, l, nota, LARANJA);
                }
                for padrao in info["patterns"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let q = faixa(ui, l, 20.0);
                    self.kit.icone(ui.painter(), Icone::Busca, q.left_center() + vec2(6.0, 0.0), 11.0, TEXTO_FRACO);
                    caber(ui.painter(), q.min + vec2(18.0, 2.0), padrao, corpo(12.0), TEXTO_FRACO, l - 18.0, 1);
                }
                ui.add_space(8.0);
                if let Some(erro) = info["error"].as_str().filter(|n| !n.is_empty()) {
                    texto(ui, l, &format!("Erro ao procurar: {erro}"), LARANJA);
                } else if arquivos.is_empty() {
                    texto(ui, l, "O jogo ainda não gravou nenhum save neste lugar.", TEXTO_FRACO);
                }
                if !arquivos.is_empty() {
                    eframe::egui::ScrollArea::vertical().id_salt("arquivos").max_height(220.0).show(ui, |ui| {
                        for a in arquivos.iter().take(50) {
                            let caminho = a["path"].as_str().unwrap_or("");
                            let (pasta, nome) = caminho.rsplit_once(['/', '\\']).unwrap_or(("", caminho));
                            let q = faixa(ui, l, 42.0);
                            let p = ui.painter().clone();
                            self.kit.icone(&p, Icone::Arquivinho, q.left_center() + vec2(8.0, 0.0), 14.0, TEXTO_FRACO);
                            caber(&p, q.min + vec2(24.0, 4.0), nome, corpo(13.0), TEXTO, l - 150.0, 1);
                            caber(&p, q.min + vec2(24.0, 22.0), pasta, corpo(11.0), TEXTO_FRACO, l - 150.0, 1);
                            escrever(&p, q.right_center() - vec2(44.0, 0.0), Align2::RIGHT_CENTER, &tamanho(a["bytes"].as_f64().unwrap_or(0.0)), corpo(12.0), TEXTO_FRACO);
                            let b = Rect::from_center_size(q.right_center() - vec2(22.0, 0.0), vec2(28.0, 28.0));
                            if self.kit.botao(ui, b, ("mostrar", caminho), "", Some(Icone::Link), Estilo::Limpo, true).on_hover_text("Mostrar na pasta").clicked() {
                                self.mandar("showItemInFolder", json!([caminho]), "A pasta não abriu");
                            }
                        }
                        if arquivos.len() > 50 {
                            texto(ui, l, &format!("…e mais {} arquivos.", arquivos.len() - 50), TEXTO_FRACO);
                        }
                    });
                    ui.add_space(8.0);
                }
            }
            // As pastas com mais arquivos primeiro: é onde fica o save de verdade.
            let mut contas: HashMap<String, usize> = HashMap::new();
            for a in &arquivos {
                if let Some((pasta, _)) = a["path"].as_str().and_then(|c| c.rsplit_once(['/', '\\'])) {
                    *contas.entry(pasta.to_string()).or_default() += 1;
                }
            }
            let mut pastas: Vec<(String, usize)> = contas.into_iter().collect();
            pastas.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            if pastas.is_empty() {
                pastas = info["folders"].as_array().into_iter().flatten().filter_map(|f| Some((f.as_str()?.to_string(), 0))).collect();
            }
            pastas.truncate(3);
            let mut quais: Vec<Acao> = pastas
                .iter()
                .map(|(pasta, _)| {
                    let partes: Vec<&str> = pasta.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
                    ("abrir", format!("Abrir {}", partes[partes.len().saturating_sub(2)..].join("/")), Icone::Pasta, Estilo::Contorno, true, pasta.clone())
                })
                .collect();
            let livre = ocupado.is_empty();
            quais.push(("procurar", "Procurar de novo".into(), Icone::Busca, Estilo::Contorno, livre && !lendo, String::new()));
            quais.push(("escolher", "Escolher pasta dos saves".into(), Icone::Pasta, Estilo::Contorno, livre, String::new()));
            if info["customFolder"].as_str().is_some_and(|c| !c.is_empty()) || info["customFolder"] == true {
                quais.push(("automatica", "Usar detecção automática".into(), Icone::Sincronizar, Estilo::Contorno, livre, String::new()));
            }
            if let Some(i) = acoes(&mut self.kit, ui, l, &quais) {
                let mandar = |modo: &str| {
                    let mut dados = alvo.clone();
                    dados["mode"] = json!(modo);
                    motor().api("post", "/local/saves/relocate", dados)
                };
                match quais[i].0 {
                    "abrir" => {
                        self.mandar("openGameSaveFolder", json!([jogo.loja, jogo.objeto, quais[i].5]), "A pasta não existe mais.");
                    }
                    "procurar" => self.jogo.saves.trabalho = Some(("procurar", mandar("search"))),
                    "automatica" => self.jogo.saves.trabalho = Some(("procurar", mandar("auto"))),
                    _ => self.jogo.saves.trabalho = Some(("pasta", motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"] }])))),
                }
            }
        });

        // ---- Google Drive ----
        let nativo = info["linuxNative"] == true;
        let ligado = info["driveEnabled"] == true;
        quadro(ui, l, |ui, l| {
            let atualizar = if ligado { Some(consultando) } else { None };
            if cabeca(&mut self.kit, ui, l, Icone::Enviar, "Google Drive", atualizar) {
                self.jogo.saves.versoes = Some(motor().api("post", "/local/saves/versions", alvo.clone()));
            }
            if info["driveEnabled"] != false {
                texto(ui, l, "Automático: confere e baixa o save do Drive antes do jogo abrir, e envia quando o jogo fecha.", TEXTO_FRACO);
            }
            let versoes = self.jogo.saves.ultimas_versoes.clone();
            let lista: Vec<Value> = versoes["versions"].as_array().cloned().unwrap_or_default();
            let ultima = lista.iter().find(|v| v["latest"] == true);
            if nativo {
                texto(ui, l, explicar("nativo"), TEXTO_FRACO);
            } else if sabe && !ligado {
                texto(ui, l, "Desligado. Ligue em Configurações › Salvar no Drive.", LARANJA);
            } else if consultando && versoes.is_null() {
                let q = faixa(ui, l, 30.0);
                crate::app::girar(ui.ctx(), ui.painter(), q.min + vec2(8.0, 9.0), 7.0);
                escrever(ui.painter(), q.min + vec2(24.0, 0.0), Align2::LEFT_TOP, "Consultando o Google Drive (pode levar alguns segundos)…", corpo(13.0), TEXTO_FRACO);
            } else if let Some(erro) = &erro_das_versoes {
                texto(ui, l, erro, LARANJA);
            } else if versoes["total"] == 0 {
                texto(ui, l, "Ainda não há nenhuma cópia deste jogo no Drive.", TEXTO_FRACO);
            } else if let Some(ultima) = ultima {
                let varias = versoes["conflicts"].as_u64().unwrap_or(1);
                if ultima["thisPc"] == true && varias == 1 {
                    let q = faixa(ui, l, 28.0);
                    self.kit.icone(ui.painter(), Icone::VistoCirculo, q.min + vec2(8.0, 9.0), 15.0, VERDE);
                    escrever(ui.painter(), q.min + vec2(24.0, 0.0), Align2::LEFT_TOP, "Este PC está em dia com o Google Drive.", corpo(13.0), VERDE);
                } else if varias > 1 {
                    texto(ui, l, "Há versões vindas de PCs diferentes: escolha qual vale ao abrir o jogo.", TEXTO_FRACO);
                } else {
                    texto(ui, l, "O Drive tem uma versão que este PC ainda não usou: ela será aplicada ao abrir o jogo.", TEXTO_FRACO);
                }
                for (i, v) in lista.iter().enumerate() {
                    let q = faixa(ui, l, 36.0);
                    let p = ui.painter().clone();
                    p.hline(q.x_range(), q.top(), Stroke::new(1.0, LINHA));
                    self.kit.icone(&p, Icone::Historico, q.left_center() + vec2(8.0, 0.0), 13.0, TEXTO_FRACO);
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    let r = escrever(&p, q.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, &dia(segundos(v["date"].as_str().unwrap_or(""))), corpo(13.0), TEXTO_SUAVE);
                    let mut x = r.right() + 10.0;
                    if v["latest"] == true {
                        x = etiqueta(&p, pos2(x, q.center().y), "mais recente", TEXTO_SUAVE);
                    }
                    if v["thisPc"] == true {
                        etiqueta(&p, pos2(x, q.center().y), "usada neste PC", VERDE);
                        continue;
                    }
                    let certeza = self.jogo.saves.confirmar.as_deref() == Some(&id);
                    let nome = if certeza { "Confirmar: trocar o save deste PC" } else { "Usar esta versão" };
                    let w = medir(&p, nome, forte(12.0)).x + 20.0;
                    let b = Rect::from_min_size(pos2(q.right() - w, q.center().y - 13.0), vec2(w, 26.0));
                    let pode = ocupado.is_empty();
                    let r = ui.interact(b, ui.scope_id().with(("usar", i)), if pode { Sense::click() } else { Sense::hover() });
                    let cor = if certeza { PERIGO } else { TEXTO_SUAVE };
                    p.rect(b, 6, if r.hovered() && pode { com(cor, 0.12) } else { Color32::TRANSPARENT }, Stroke::new(1.0, com(cor, if certeza { 0.5 } else { 0.25 })), StrokeKind::Inside);
                    escrever(&p, b.center(), Align2::CENTER_CENTER, nome, forte(12.0), cor);
                    mao(&r, pode);
                    if r.clicked() {
                        if certeza {
                            let mut pedido = alvo.clone();
                            pedido["revision"] = json!(id);
                            self.jogo.saves.confirmar = None;
                            self.jogo.saves.resultado = "Importando do Google Drive…".into();
                            self.jogo.saves.trabalho = Some(("drive", motor().api("post", "/local/drive/restore", pedido)));
                        } else {
                            self.jogo.saves.confirmar = Some(id);
                        }
                    }
                }
                ui.add_space(8.0);
                let n = versoes["total"].as_u64().unwrap_or(0);
                texto(ui, l, &format!("{n} {}. Versões antigas nunca são apagadas. Ao usar uma versão do Drive, o save atual deste PC vira uma cópia de recuperação.", if n == 1 { "versão guardada" } else { "versões guardadas" }), TEXTO_FRACO);
            }
            let pode = ocupado.is_empty() && ligado && !nativo;
            let mut quais: Vec<Acao> = vec![
                ("sincronizar", "Sincronizar agora".into(), Icone::Sincronizar, Estilo::Principal, pode, String::new()),
                ("importar", "Importar do Google Drive".into(), Icone::Baixar, Estilo::Contorno, pode, String::new()),
            ];
            let recuperacoes = info["recoveries"].as_u64().unwrap_or(0);
            if recuperacoes > 0 {
                quais.push(("recuperacao", format!("Cópias de recuperação ({recuperacoes})"), Icone::Historico, Estilo::Contorno, true, String::new()));
            }
            if let Some(i) = acoes(&mut self.kit, ui, l, &quais) {
                match quais[i].0 {
                    "sincronizar" => {
                        self.jogo.saves.resultado = "Sincronizando com o Google Drive…".into();
                        self.jogo.saves.trabalho = Some(("drive", motor().api("post", "/local/drive/sync", alvo.clone())));
                    }
                    "importar" => {
                        self.jogo.saves.resultado = "Importando do Google Drive…".into();
                        self.jogo.saves.trabalho = Some(("drive", motor().api("post", "/local/drive/restore", alvo.clone())));
                    }
                    _ => {
                        self.mandar("openGameSaveFolder", json!([jogo.loja, jogo.objeto, info["storage"]]), "A pasta não existe mais.");
                    }
                }
            }
            if !self.jogo.saves.resultado.is_empty() {
                ui.add_space(10.0);
                let t = self.jogo.saves.resultado.clone();
                texto(ui, l, &t, TEXTO_SUAVE);
            }
        });

        // ---- cópias manuais ----
        quadro(ui, l, |ui, l| {
            cabeca(&mut self.kit, ui, l, Icone::Historico, "Cópias manuais", None);
            texto(ui, l, "Cópias guardadas só neste PC, ou num arquivo para levar para outro lugar.", TEXTO_FRACO);
            let automatica = self.jogo.opcoes_do_jogo.automatica();
            if caixinha(&mut self.kit, ui, l, 30.0, "Fazer uma cópia local automática depois de jogar", automatica) && !jogo.programa.is_empty() {
                self.jogo.opcoes_do_jogo.marcar_automatica(!automatica);
                self.mandar("toggleAutomaticCloudSync", json!([jogo.loja, jogo.objeto, !automatica]), "A opção não foi salva");
            }
            ui.add_space(8.0);
            let previa = self.jogo.saves.previa.as_ref().and_then(Resposta::valor);
            let tem = previa.is_some_and(|v| v["overall"]["totalGames"].as_u64().unwrap_or(0) > 0);
            let livre = ocupado.is_empty();
            let quais: Vec<Acao> = vec![
                ("copiar", "Criar cópia local agora".into(), Icone::Enviar, Estilo::Contorno, livre && tem, String::new()),
                ("exportar", "Exportar save (arquivo)".into(), Icone::Enviar, Estilo::Contorno, livre && tem, String::new()),
                ("importar-save", "Importar save".into(), Icone::Baixar, Estilo::Contorno, livre, String::new()),
            ];
            match acoes(&mut self.kit, ui, l, &quais) {
                Some(0) => {
                    self.jogo.saves.trabalho = Some(("copiar", motor().pedir("uploadSaveGame", json!([jogo.objeto, jogo.loja, null]))));
                }
                Some(1) => self.jogo.saves.trabalho = Some(("exportar", motor().pedir("exportGameSave", json!([jogo.loja, jogo.objeto])))),
                Some(_) => self.jogo.saves.trabalho = Some(("importar", motor().pedir("importGameSave", json!([jogo.loja, jogo.objeto])))),
                None => {}
            }
        });
    }
}
