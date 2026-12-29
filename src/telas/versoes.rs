//! O menu da seta ao lado do Jogar: as versões do mesmo jogo.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota};
use crate::dados::Jogo;
use crate::motor::{motor, Resposta};

const L: f32 = 360.0;

#[derive(Default)]
pub struct Estado {
    aberto: bool,
    dados: Value,
    pedido: Option<Resposta>,
    /// Este pedido muda o jogo da biblioteca.
    muda: bool,
    erro: String,
    renomeando: Option<(String, String)>,
    tirando: Option<String>,
    /// Programa escolhido para uma versão nova: (caminho, nome, copiar os saves).
    nova: Option<(String, String, bool)>,
    /// Janela de escolher arquivo: o código do download pronto, ou nada para uma versão nova.
    escolhendo: Option<(Option<String>, Resposta)>,
    relido: Option<std::time::Instant>,
}

/// A pasta do jogo, sem as que não dizem nada ("bin", "x64"…).
fn nome_pela_pasta(caminho: &str) -> String {
    let partes: Vec<&str> = caminho.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let comuns = ["bin", "binaries", "win64", "win32", "x64", "x86", "game", "release", "shipping", "retail"];
    partes.iter().rev().skip(1).find(|p| !comuns.contains(&p.to_lowercase().as_str())).copied().unwrap_or("").chars().take(60).collect()
}

/// Do caminho, o fim é o que interessa: corta o começo.
fn fim_do_caminho(p: &egui::Painter, texto: &str, largura: f32, tamanho: f32) -> String {
    if medir(p, texto, corpo(tamanho)).x <= largura {
        return texto.to_string();
    }
    let letras: Vec<char> = texto.chars().collect();
    let (mut a, mut b) = (0, letras.len());
    while a < b {
        let meio = (a + b) / 2;
        let t: String = std::iter::once('…').chain(letras[meio..].iter().copied()).collect();
        if medir(p, &t, corpo(tamanho)).x > largura { a = meio + 1 } else { b = meio }
    }
    std::iter::once('…').chain(letras[a..].iter().copied()).collect()
}

fn icone_clicavel(kit: &mut Kit, ui: &mut Ui, centro: egui::Pos2, id: impl std::hash::Hash + std::fmt::Debug, icone: Icone, dica: &str) -> bool {
    let q = Rect::from_center_size(centro, vec2(28.0, 28.0));
    let r = ui.interact(q, ui.scope_id().with(id), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(q, 6, branco(15));
    }
    kit.icone(ui.painter(), icone, centro, 14.0, if r.hovered() { TEXTO } else { TEXTO_FRACO });
    mao(&r, true);
    let clicou = r.clicked();
    r.on_hover_text(dica);
    clicou
}

fn pequeno(ui: &mut Ui, canto: egui::Pos2, id: impl std::hash::Hash + std::fmt::Debug, texto: &str, cheio: bool) -> (bool, f32) {
    let p = ui.painter().clone();
    let l = medir(&p, texto, forte(12.0)).x + 18.0;
    let q = Rect::from_min_size(canto, vec2(l, 26.0));
    let r = ui.interact(q, ui.scope_id().with(id), Sense::click());
    if cheio {
        p.rect_filled(q, 6, if r.hovered() { VERDE_FORTE } else { VERDE });
    } else {
        p.rect(q, 6, if r.hovered() { branco(14) } else { Color32::TRANSPARENT }, Stroke::new(1.0, LINHA_FORTE), StrokeKind::Inside);
    }
    escrever(&p, q.center(), Align2::CENTER_CENTER, texto, forte(12.0), if cheio { VERDE_TINTA } else { TEXTO_SUAVE });
    mao(&r, true);
    (r.clicked(), q.right() + 6.0)
}

impl App {
    pub fn menu_de_versoes(&mut self, seta: &Response, ancora: Rect, jogo: &Jogo) {
        let mut e = std::mem::take(&mut self.jogo.versoes);
        let pedir = |e: &mut Estado, rota: &str, mais: Value, muda: bool| {
            let mut dados = json!({ "shop": jogo.loja, "objectId": jogo.objeto });
            for (c, v) in mais.as_object().into_iter().flatten() {
                dados[c] = v.clone();
            }
            e.erro.clear();
            e.muda = muda;
            e.pedido = Some(motor().api("post", &format!("/local/versions{rota}"), dados));
        };
        let acabou_de_abrir = seta.clicked() && !e.aberto;
        if seta.clicked() {
            e.aberto = !e.aberto;
            if e.aberto {
                pedir(&mut e, "", json!({}), false);
            }
        }
        if let Some(chegou) = e.pedido.as_ref().and_then(Resposta::chegou).cloned() {
            e.pedido = None;
            match chegou {
                Ok(v) => {
                    let mudou = e.muda || v["versions"].as_array().map(Vec::len) != e.dados["versions"].as_array().map(Vec::len) && !e.dados.is_null();
                    if v["versions"].is_array() {
                        e.dados = v;
                    }
                    if std::mem::take(&mut e.muda) {
                        (e.renomeando, e.nova, e.tirando) = (None, None, None);
                    }
                    if mudou {
                        self.atualizar_jogos();
                    }
                }
                Err(erro) => e.erro = erro.trim_start_matches("Error: ").to_string(),
            }
        }
        if let Some((qual, r)) = &e.escolhendo {
            if let Some(chegou) = r.chegou() {
                let caminho = chegou.as_ref().ok().and_then(|v| v["filePaths"][0].as_str()).map(String::from);
                let qual = qual.clone();
                e.escolhendo = None;
                match (caminho, qual) {
                    (Some(c), Some(id)) => pedir(&mut e, "/download/finish", json!({ "id": id, "executablePath": c }), true),
                    (Some(c), None) => e.nova = Some((c.clone(), nome_pela_pasta(&c), true)),
                    _ => {}
                }
            }
        }
        if !e.aberto {
            self.jogo.versoes = e;
            return;
        }
        // Enquanto uma versão baixa, o menu acompanha.
        let baixando = e.dados["downloads"].as_array().is_some_and(|l| l.iter().any(|d| d["status"] == "baixando" || d["status"] == "extraindo"));
        if baixando && e.pedido.is_none() && e.relido.is_none_or(|t| t.elapsed().as_millis() > 2500) {
            e.relido = Some(std::time::Instant::now());
            pedir(&mut e, "", json!({}), false);
            seta.ctx.request_repaint_after(std::time::Duration::from_millis(2600));
        }

        let tela = seta.ctx.clone();
        let espaco = tela.content_rect();
        let canto = pos2(ancora.left().min(espaco.right() - 388.0).max(8.0), ancora.bottom() + 8.0);
        let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(12).inner_margin(10).shadow(sombra());
        let livre = e.pedido.is_none();
        let mut fechar = false;
        let mut ver_downloads = false;
        let area = egui::Area::new(egui::Id::unique("versoes-do-jogo")).order(egui::Order::Foreground).fixed_pos(canto).constrain(false).show(&tela, |ui| {
            moldura.show(ui, |ui| {
                ui.set_width(L);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let kit = &mut self.kit;
                let p = ui.painter().clone();
                let topo = faixa(ui, L, 46.0);
                escrever(&p, topo.min + vec2(4.0, 2.0), Align2::LEFT_TOP, "Versões do jogo", titulo(13.5), TEXTO);
                escrever(&p, topo.min + vec2(4.0, 21.0), Align2::LEFT_TOP, "O botão Jogar inicia a versão marcada", corpo(12.0), TEXTO_FRACO);
                p.hline(topo.x_range(), topo.bottom(), Stroke::new(1.0, LINHA));
                ui.add_space(8.0);
                if e.dados.is_null() && e.erro.is_empty() {
                    let q = faixa(ui, L, 26.0);
                    escrever(&p, q.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, "Carregando…", corpo(12.5), TEXTO_FRACO);
                }
                let versoes: Vec<Value> = e.dados["versions"].as_array().cloned().unwrap_or_default();
                let ativa = e.dados["activeId"].as_str().unwrap_or("").to_string();
                egui::ScrollArea::vertical().id_salt("lista-de-versoes").max_height(280.0).show(ui, |ui| {
                    for v in &versoes {
                        let id = v["id"].as_str().unwrap_or("").to_string();
                        let nome = v["name"].as_str().unwrap_or("");
                        let nome = if nome.is_empty() { "Versão atual" } else { nome };
                        let marcada = id == ativa;
                        let q = faixa(ui, L, 52.0);
                        ui.add_space(2.0);
                        let p = ui.painter().clone();
                        let perto = ui.rect_contains_pointer(q);
                        if marcada {
                            p.rect(q, 8, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.25)), StrokeKind::Inside);
                        } else if perto {
                            p.rect_filled(q, 8, branco(10));
                        }
                        if e.renomeando.as_ref().is_some_and(|r| r.0 == id) {
                            let mut novo = e.renomeando.take().unwrap();
                            let r = kit.campo(ui, Rect::from_min_size(q.min + vec2(7.0, 9.0), vec2(L - 76.0, 34.0)), "nome-da-versao", &mut novo.1, "Nome da versão", None);
                            if !r.has_focus() && !r.lost_focus() {
                                r.request_focus();
                            }
                            let salvar = icone_clicavel(kit, ui, pos2(q.right() - 48.0, q.center().y), ("salvar", &id), Icone::Visto, "Salvar nome") || apertou_enter(ui, &r);
                            let cancelar = icone_clicavel(kit, ui, pos2(q.right() - 20.0, q.center().y), ("cancelar", &id), Icone::Fechar, "Cancelar") || ui.input(|i| i.key_pressed(egui::Key::Escape));
                            if salvar && livre {
                                pedir(&mut e, "/rename", json!({ "id": id, "name": novo.1.chars().take(60).collect::<String>() }), true);
                            }
                            if !cancelar {
                                e.renomeando = Some(novo);
                            }
                            continue;
                        }
                        let confirmando = e.tirando.as_deref() == Some(&id);
                        let sobra = if confirmando { 160.0 } else if versoes.len() > 1 { 64.0 } else { 36.0 };
                        let b = q.with_max_x(q.right() - sobra);
                        let r = ui.interact(b, ui.scope_id().with(("usar", &id)), if marcada || !livre { Sense::hover() } else { Sense::click() });
                        mao(&r, !marcada && livre);
                        bolinha(&p, q.left_center() + vec2(17.0, 0.0), marcada);
                        let x = q.left() + 35.0;
                        let escrito = caber(&p, pos2(x, q.top() + 8.0), nome, forte(13.0), TEXTO, b.right() - x - if v["primary"] == true { 66.0 } else { 4.0 }, 1);
                        if v["primary"] == true {
                            let l = medir(&p, "PRINCIPAL", negrito(10.0)).x + 12.0;
                            let e = Rect::from_min_size(pos2(escrito.right() + 6.0, escrito.center().y - 8.0), vec2(l, 16.0));
                            p.rect_filled(e, 8, SUPERFICIE_3);
                            escrever(&p, e.center(), Align2::CENTER_CENTER, "PRINCIPAL", negrito(10.0), TEXTO_FRACO);
                        }
                        let caminho = v["executablePath"].as_str().unwrap_or("");
                        escrever(&p, pos2(x, q.top() + 28.0), Align2::LEFT_TOP, &fim_do_caminho(&p, caminho, b.right() - x - 4.0, 11.0), corpo(11.0), TEXTO_FRACO);
                        if r.clicked() {
                            pedir(&mut e, "/select", json!({ "id": id }), true);
                        }
                        r.on_hover_text(caminho);
                        if confirmando {
                            escrever(&p, pos2(b.right() + 4.0, q.center().y), Align2::LEFT_CENTER, "Remover?", corpo(12.0), TEXTO_SUAVE);
                            let (sim, x) = pequeno(ui, pos2(b.right() + 62.0, q.center().y - 13.0), ("sim", &id), "Sim", false);
                            let (nao, _) = pequeno(ui, pos2(x, q.center().y - 13.0), ("nao", &id), "Não", false);
                            if sim && livre {
                                pedir(&mut e, "/remove", json!({ "id": id }), true);
                            }
                            if nao {
                                e.tirando = None;
                            }
                        } else {
                            let mut d = q.right() - 20.0;
                            if versoes.len() > 1 {
                                if icone_clicavel(kit, ui, pos2(d, q.center().y), ("tirar", &id), Icone::Lixeira, "Remover da lista (os arquivos do jogo e os saves ficam guardados)") {
                                    e.tirando = Some(id.clone());
                                }
                                d -= 28.0;
                            }
                            if icone_clicavel(kit, ui, pos2(d, q.center().y), ("renomear", &id), Icone::Lapis, "Renomear") {
                                e.renomeando = Some((id.clone(), nome.to_string()));
                            }
                        }
                    }
                });
                // Versões que ainda estão chegando.
                for d in e.dados["downloads"].as_array().cloned().unwrap_or_default() {
                    let id = d["id"].as_str().unwrap_or("").to_string();
                    let estado = d["status"].as_str().unwrap_or("");
                    let parte = d["progress"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
                    let andando = estado == "baixando" || estado == "extraindo";
                    let acoes = ["instalar", "baixando", "erro"].contains(&estado);
                    ui.add_space(6.0);
                    let q = faixa(ui, L, 50.0 + if andando { 10.0 } else { 0.0 } + if acoes { 32.0 } else { 0.0 });
                    let p = ui.painter().clone();
                    p.rect(q, 8, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                    kit.icone(&p, Icone::Baixar, q.min + vec2(18.0, 24.0), 14.0, VERDE);
                    caber(&p, q.min + vec2(35.0, 8.0), d["name"].as_str().unwrap_or(""), forte(13.0), TEXTO, L - 80.0, 1);
                    let texto = match estado {
                        "baixando" if d["paused"] == true => format!("Pausado em {:.0}%", (parte * 100.0).floor()),
                        "baixando" => format!("Baixando · {:.0}%", (parte * 100.0).floor()),
                        "extraindo" => "Extraindo arquivos…".into(),
                        "instalar" => "Baixada — falta instalar".into(),
                        "erro" => "O download falhou — veja em Downloads".into(),
                        _ => "Download interrompido".into(),
                    };
                    escrever(&p, q.min + vec2(35.0, 27.0), Align2::LEFT_TOP, &texto, corpo(11.5), if estado == "erro" { PERIGO } else { TEXTO_FRACO });
                    let mut y = q.top() + 48.0;
                    if andando {
                        let t = Rect::from_min_size(pos2(q.left() + 35.0, y), vec2(L - 80.0, 4.0));
                        p.rect_filled(t, 2, SUPERFICIE_3);
                        p.rect_filled(t.with_max_x(t.left() + t.width() * (parte as f32).max(0.03)), 2, VERDE);
                        y += 12.0;
                    }
                    if estado == "instalar" {
                        let (instalar, x) = pequeno(ui, pos2(q.left() + 35.0, y), ("instalar", &id), "Instalar", true);
                        let (ja, _) = pequeno(ui, pos2(x, y), ("ja", &id), "Já instalei — escolher executável", false);
                        if instalar && livre {
                            pedir(&mut e, "/download/install", json!({ "id": id }), false);
                        }
                        if ja {
                            e.escolhendo = Some((Some(id.clone()), motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "title": "Executável da versão instalada", "defaultPath": d["folder"], "filters": programas() }]))));
                        }
                    } else if acoes && pequeno(ui, pos2(q.left() + 35.0, y), ("ver", &id), "Ver em Downloads", false).0 {
                        fechar = true;
                        ver_downloads = true;
                    }
                    if icone_clicavel(kit, ui, pos2(q.right() - 20.0, q.top() + 22.0), ("descartar", &id), Icone::Fechar, "Tirar da lista (o download e os arquivos continuam onde estão)") && livre {
                        pedir(&mut e, "/download/discard", json!({ "id": id }), false);
                    }
                }
                ui.add_space(8.0);
                if let Some((caminho, mut nome, mut copiar)) = e.nova.take() {
                    let isolados = e.dados["savesIsolated"] == true;
                    let q = faixa(ui, L, 122.0 + if isolados { 28.0 } else { 0.0 });
                    let p = ui.painter().clone();
                    p.rect_filled(q, 8, SUPERFICIE_2);
                    espacado(&p, q.min + vec2(10.0, 10.0), "Nova versão", forte(11.0), TEXTO_FRACO, 0.6);
                    escrever(&p, q.min + vec2(10.0, 28.0), Align2::LEFT_TOP, &fim_do_caminho(&p, &caminho, L - 20.0, 11.0), corpo(11.0), TEXTO_FRACO);
                    let r = kit.campo(ui, Rect::from_min_size(q.min + vec2(10.0, 48.0), vec2(L - 20.0, 32.0)), "nova-versao", &mut nome, "Nome da versão (ex.: 1.1.5 — antiga)", None);
                    let mut y = q.top() + 88.0;
                    if isolados {
                        let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(q.left() + 10.0, y - 4.0), vec2(L - 20.0, 26.0))));
                        if caixinha(kit, &mut dentro, L - 20.0, 26.0, "Começar com uma cópia dos saves atuais", copiar) {
                            copiar = !copiar;
                        }
                        y += 28.0;
                    }
                    let texto = if livre { "Adicionar" } else { "Adicionando…" };
                    let l = kit.largura_do_botao(&p, texto, false, 12.5);
                    let sim = kit.botao(ui, Rect::from_min_size(pos2(q.left() + 10.0, y - 6.0), vec2(l, 32.0)), "adicionar", texto, None, Estilo::Principal, livre).clicked() || apertou_enter(ui, &r);
                    let nao = kit.botao(ui, Rect::from_min_size(pos2(q.left() + 16.0 + l, y - 6.0), vec2(92.0, 32.0)), "desistir", "Cancelar", None, Estilo::Contorno, true).clicked();
                    if sim && livre {
                        pedir(&mut e, "/add", json!({ "name": nome, "copySaves": copiar, "executablePath": caminho }), true);
                    }
                    if !nao {
                        e.nova = Some((caminho, nome.chars().take(60).collect(), copiar));
                    }
                } else {
                    let q = faixa(ui, L, 32.0);
                    let pronto = !e.dados.is_null() && livre && e.escolhendo.is_none();
                    let l = (L - 6.0) / 2.0;
                    if kit.botao(ui, Rect::from_min_size(q.min, vec2(l, 32.0)), "mais-versao", "Adicionar versão", Some(Icone::Mais), Estilo::Contorno, pronto).clicked() {
                        e.escolhendo = Some((None, motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "title": "Executável da versão", "filters": programas() }]))));
                    }
                    if kit.botao(ui, Rect::from_min_size(pos2(q.left() + l + 6.0, q.top()), vec2(l, 32.0)), "baixar-versao", "Baixar nova versão", Some(Icone::Baixar), Estilo::Verde, pronto).clicked() {
                        fechar = true;
                        self.jogo.ao_chegar = "baixar-versao";
                    }
                }
                if !e.dados.is_null() {
                    let isolados = e.dados["savesIsolated"] == true;
                    let texto = if isolados { "Cada versão guarda os próprios saves. A troca é feita ao abrir o jogo." } else { e.dados["savesNote"].as_str().unwrap_or("") };
                    if !texto.is_empty() {
                        let cor = if isolados { TEXTO_FRACO } else { LARANJA };
                        let t = compor(&p, texto, corpo(11.5), cor, L - 26.0, 4);
                        ui.add_space(8.0);
                        let q = faixa(ui, L, t.size().y);
                        kit.icone(ui.painter(), if isolados { Icone::Escudo } else { Icone::Alerta }, q.min + vec2(10.0, 8.0), 12.0, cor);
                        ui.painter().galley(q.min + vec2(22.0, 0.0), t, cor);
                    }
                }
                if !e.erro.is_empty() {
                    let t = compor(&p, &e.erro, corpo(12.0), PERIGO, L - 8.0, 4);
                    ui.add_space(8.0);
                    let q = faixa(ui, L, t.size().y);
                    ui.painter().galley(q.min + vec2(4.0, 0.0), t, PERIGO);
                }
            });
        });
        let esc = tela.input(|i| i.key_pressed(egui::Key::Escape));
        let ocupado = e.renomeando.is_some() || e.nova.is_some() || e.tirando.is_some() || e.escolhendo.is_some();
        if esc && ocupado {
            (e.renomeando, e.nova, e.tirando) = (None, None, None);
        } else if fechar || esc || (!acabou_de_abrir && area.response.clicked_elsewhere() && !seta.clicked() && e.escolhendo.is_none()) {
            e.aberto = false;
        }
        self.jogo.versoes = e;
        if ver_downloads {
            self.ir(Rota::Downloads);
        }
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn nome_da_versao_vem_da_pasta() {
        assert_eq!(super::nome_pela_pasta("/jogos/Elden Ring/Game/eldenring.exe"), "Elden Ring");
        assert_eq!(super::nome_pela_pasta("D:\\Jogos\\Celeste\\Celeste.exe"), "Celeste");
    }
}
