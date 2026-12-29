//! Janelas, campos e menus com o mesmo desenho em todas as telas.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;

/// Janela por cima da tela, com título, descrição e o X. `dentro` devolve true para fechar.
pub fn janela_com_titulo(kit: &mut Kit, tela: &egui::Context, nome: &str, titulo_dela: &str, descricao: &str, largura: f32, dentro: impl FnOnce(&mut Kit, &mut Ui, f32) -> bool) -> bool {
    let (fechar, clicou_fora) = janela_firme(kit, tela, nome, titulo_dela, descricao, largura, dentro);
    fechar || clicou_fora
}

/// Como a de cima, mas diz à parte se a pessoa só clicou fora: serve para as que não devem fechar por isso.
pub fn janela_firme(kit: &mut Kit, tela: &egui::Context, nome: &str, titulo_dela: &str, descricao: &str, largura: f32, dentro: impl FnOnce(&mut Kit, &mut Ui, f32) -> bool) -> (bool, bool) {
    let espaco = tela.content_rect();
    let largura = largura.min(espaco.width() - 48.0);
    let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(16).shadow(egui::epaint::Shadow {
        offset: [0, 24],
        blur: 60,
        spread: 0,
        color: Color32::from_black_alpha(190),
    });
    let mut fechar = false;
    let r = egui::Modal::new(egui::Id::unique(nome)).frame(moldura).backdrop_color(Color32::from_rgba_unmultiplied(3, 6, 5, 168)).show(tela, |ui| {
        ui.set_width(largura);
        // Sem isto, a janela para de crescer antes de caber o que tem dentro.
        ui.set_max_height(espaco.height() - 48.0);
        let p = ui.painter().clone();
        let texto = compor(&p, descricao, corpo(14.0), TEXTO_SUAVE, largura - 72.0, 3);
        let altura = 32.0 + 22.0 + if descricao.is_empty() { 0.0 } else { texto.size().y + 4.0 };
        let topo = faixa(ui, largura, altura);
        caber(&p, topo.min + vec2(16.0, 15.0), titulo_dela, titulo(16.0), TEXTO, largura - 72.0, 1);
        p.galley(topo.min + vec2(16.0, 42.0), texto, TEXTO_SUAVE);
        p.hline(topo.x_range(), topo.bottom() - 0.5, Stroke::new(1.0, LINHA));
        let x = Rect::from_center_size(pos2(topo.right() - 28.0, topo.top() + 28.0), vec2(30.0, 30.0));
        let r = ui.interact(x, ui.scope_id().with("fechar-janela"), Sense::click());
        kit.icone(&p, Icone::Fechar, x.center(), 24.0, if r.hovered() { TEXTO } else { TEXTO_SUAVE });
        mao(&r, true);
        fechar = r.clicked();
        egui::ScrollArea::vertical().id_salt("conteudo").max_height(espaco.height() - altura - 80.0).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 24, bottom: 20 }).show(ui, |ui| {
                ui.set_width(largura - 32.0);
                fechar |= dentro(kit, ui, largura - 32.0);
            });
        });
    });
    let esc = r.is_top_modal && tela.input(|i| i.key_pressed(Key::Escape));
    (fechar || esc, r.should_close())
}

/// Pergunta com Cancelar e uma ação. None enquanto a pessoa não decide.
pub fn confirmar(kit: &mut Kit, tela: &egui::Context, nome: &str, titulo_dela: &str, texto: &str, acao: &str, ligado: bool) -> Option<bool> {
    let mut sim = false;
    let fora = janela_com_titulo(kit, tela, nome, titulo_dela, "", 440.0, |kit, ui, l| {
        let escrito = compor(ui.painter(), texto, corpo(14.0), TEXTO_SUAVE, l, 8);
        let lugar = faixa(ui, l, escrito.size().y);
        ui.painter().galley(lugar.min, escrito, TEXTO_SUAVE);
        match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), (acao, Estilo::Perigo, ligado)]) {
            Some(0) => return true,
            Some(_) => sim = true,
            None => {}
        }
        false
    });
    if sim {
        Some(true)
    } else if fora {
        Some(false)
    } else {
        None
    }
}

/// Botões no fim da janela, encostados à direita. Devolve o clicado.
pub fn botoes(kit: &mut Kit, ui: &mut Ui, l: f32, quais: &[(&str, Estilo, bool)]) -> Option<usize> {
    ui.add_space(20.0);
    let linha = faixa(ui, l, 38.0);
    let p = ui.painter().clone();
    let mut x = linha.right();
    let mut clicado = None;
    for (i, (nome, estilo, ligado)) in quais.iter().enumerate().rev() {
        let largura = kit.largura_do_botao(&p, nome, false, 13.0);
        x -= largura;
        if kit.botao(ui, Rect::from_min_size(pos2(x, linha.top()), vec2(largura, 38.0)), ("botao-da-janela", i), nome, None, *estilo, *ligado).clicked() {
            clicado = Some(i);
        }
        x -= 8.0;
    }
    clicado
}

pub fn rotulo(ui: &mut Ui, l: f32, texto: &str) {
    let lugar = faixa(ui, l, 26.0);
    escrever(ui.painter(), lugar.min, Align2::LEFT_TOP, texto, corpo(13.5), TEXTO_SUAVE);
}

fn erro_do_campo(ui: &mut Ui, l: f32, erro: &str) {
    if !erro.is_empty() {
        let lugar = faixa(ui, l, 24.0);
        escrever(ui.painter(), lugar.min + vec2(0.0, 5.0), Align2::LEFT_TOP, erro, corpo(12.5), PERIGO);
    }
}

/// Campo de texto com o nome em cima e o erro embaixo.
#[allow(clippy::too_many_arguments)]
pub fn campo_com_nome(kit: &mut Kit, ui: &mut Ui, l: f32, id: &str, nome: &str, valor: &mut String, dica: &str, erro: &str, maximo: usize) -> Response {
    rotulo(ui, l, nome);
    let lugar = faixa(ui, l, 40.0);
    let r = kit.campo(ui, lugar, id, valor, dica, None);
    if valor.chars().count() > maximo {
        *valor = valor.chars().take(maximo).collect();
    }
    erro_do_campo(ui, l, erro);
    r
}

/// Senhas e códigos: o que é digitado aparece como pontos.
pub fn campo_secreto(kit: &mut Kit, ui: &mut Ui, l: f32, id: &str, nome: &str, valor: &mut String, erro: &str) -> Response {
    rotulo(ui, l, nome);
    let lugar = faixa(ui, l, 40.0);
    let r = kit.campo_com(ui, lugar, id, valor, "", None, true);
    erro_do_campo(ui, l, erro);
    r
}

/// Caminho escolhido numa janela do sistema. Devolve true quando clicaram no botão.
#[allow(clippy::too_many_arguments)]
pub fn campo_de_arquivo(kit: &mut Kit, ui: &mut Ui, l: f32, nome: &str, valor: &str, dica: &str, botao: &str, ligado: bool) -> bool {
    if !nome.is_empty() {
        rotulo(ui, l, nome);
    }
    let linha = faixa(ui, l, 40.0);
    let p = ui.painter().clone();
    let b = kit.largura_do_botao(&p, botao, true, 13.0);
    let campo = linha.with_max_x(linha.right() - b - 8.0);
    p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
    let (texto, cor) = if valor.is_empty() { (dica, TEXTO_FRACO) } else { (valor, TEXTO) };
    caber(&p, campo.left_center() + vec2(10.0, -9.5), texto, corpo(14.0), cor, campo.width() - 20.0, 1);
    kit.botao(ui, Rect::from_min_size(pos2(campo.right() + 8.0, linha.top()), vec2(b, 40.0)), ("arquivo", nome, dica), botao, Some(Icone::Pasta), Estilo::Contorno, ligado).clicked()
}

/// Busca em forma de cápsula, com a lupa e o X de limpar.
pub fn campo_redondo(kit: &mut Kit, ui: &mut Ui, lugar: Rect, id: &str, valor: &mut String, dica: &str) -> Response {
    let chave = egui::Id::unique(id);
    let focado = ui.memory(|m| m.has_focus(chave));
    let p = ui.painter().clone();
    p.rect(lugar, (lugar.height() / 2.0) as u8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, if focado { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
    kit.icone(&p, Icone::Busca, lugar.left_center() + vec2(20.0, 0.0), 15.0, if focado { VERDE } else { TEXTO_FRACO });
    let mut dentro = Rect::from_min_max(lugar.min + vec2(36.0, 0.0), lugar.max - vec2(12.0, 0.0));
    if !valor.is_empty() {
        dentro.max.x -= 22.0;
        let x = Rect::from_center_size(lugar.right_center() - vec2(20.0, 0.0), vec2(22.0, 22.0));
        let r = ui.interact(x, ui.scope_id().with((id, "limpar")), Sense::click());
        kit.icone(&p, Icone::Fechar, x.center(), 13.0, if r.hovered() { TEXTO } else { TEXTO_FRACO });
        mao(&r, true);
        if r.clicked() {
            valor.clear();
        }
    }
    let campo = egui::TextEdit::singleline(valor)
        .id(chave)
        .font(corpo(13.0))
        .text_color(TEXTO)
        .hint_text(egui::RichText::new(tr(dica)).font(corpo(13.0)).color(TEXTO_FRACO))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .align(Align2::LEFT_CENTER);
    colocar(ui, dentro, campo)
}

pub fn apertou_enter(ui: &Ui, r: &Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// Caixinha de marcar com um nome. Devolve true quando clicaram.
pub fn caixinha(kit: &mut Kit, ui: &mut Ui, l: f32, altura: f32, nome: &str, marcada: bool) -> bool {
    let (linha, r) = ui.allocate_exact_size(vec2(l, altura), Sense::click());
    let p = ui.painter().clone();
    let quadro = Rect::from_center_size(linha.left_center() + vec2(10.0, 0.0), vec2(20.0, 20.0));
    if marcada {
        p.rect_filled(quadro, 5, VERDE);
        kit.icone(&p, Icone::Visto, quadro.center(), 13.0, VERDE_TINTA);
    } else {
        p.rect(quadro, 5, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, if r.hovered() { com(VERDE, 0.6) } else { LINHA_FORTE }), StrokeKind::Inside);
    }
    caber(&p, linha.left_center() + vec2(30.0, -9.5), nome, corpo(14.0), if marcada || r.hovered() { TEXTO } else { TEXTO_SUAVE }, l - 34.0, 1);
    mao(&r, true);
    r.clicked()
}

/// Marca de escolha única.
pub fn bolinha(p: &egui::Painter, centro: egui::Pos2, marcada: bool) {
    p.circle_stroke(centro, 7.25, Stroke::new(1.5, if marcada { VERDE } else { TEXTO_FRACO }));
    if marcada {
        p.circle_filled(centro, 4.0, VERDE);
    }
}

/// Tipos de arquivo que abrem um jogo.
pub fn programas() -> Value {
    json!([{ "name": "Jogos", "extensions": ["exe", "lnk", "bat", "sh", "x86_64", "AppImage"] }, { "name": "Todos os arquivos", "extensions": ["*"] }])
}

// ---- menus ---------------------------------------------------------------------------------------

fn moldura_do_menu() -> egui::Frame {
    egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(6).inner_margin(egui::Margin::symmetric(0, 4)).shadow(sombra())
}

/// Menu do botão direito.
pub fn menu_de_contexto(r: &Response, largura: f32, dentro: impl FnOnce(&mut Ui, f32)) {
    egui::Popup::context_menu(r).frame(moldura_do_menu()).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(largura);
        dentro(ui, largura);
    });
}

fn linha_do_menu(kit: &mut Kit, ui: &mut Ui, l: f32, icone: Icone, nome: &str, fim: Option<Icone>, ligado: bool, perigo: bool) -> Response {
    let (linha, r) = ui.allocate_exact_size(vec2(l, 35.0), if ligado { Sense::click() } else { Sense::hover() });
    let p = ui.painter().clone();
    if r.hovered() && ligado {
        p.rect_filled(linha, 0, if perigo { com(PERIGO, 0.18) } else { branco(24) });
    }
    let cor = if perigo { PERIGO } else { TEXTO_SUAVE };
    let cor = if ligado { cor } else { com(cor, 0.5) };
    kit.icone(&p, icone, linha.left_center() + vec2(20.0, 0.0), 16.0, cor);
    caber(&p, linha.left_center() + vec2(40.0, -9.5), nome, corpo(14.0), cor, l - 40.0 - if fim.is_some() { 34.0 } else { 12.0 }, 1);
    if let Some(fim) = fim {
        kit.icone(&p, fim, linha.right_center() - vec2(20.0, 0.0), 14.0, cor);
    }
    mao(&r, ligado);
    r
}

/// Uma opção do menu. Devolve true quando clicaram.
#[allow(clippy::too_many_arguments)]
pub fn item(kit: &mut Kit, ui: &mut Ui, l: f32, icone: Icone, nome: &str, fim: Option<Icone>, ligado: bool, perigo: bool) -> bool {
    linha_do_menu(kit, ui, l, icone, nome, fim, ligado, perigo).clicked()
}

pub fn submenu(kit: &mut Kit, ui: &mut Ui, l: f32, icone: Icone, nome: &str, largura: f32, dentro: impl FnOnce(&mut Kit, &mut Ui, f32)) {
    let r = linha_do_menu(kit, ui, l, icone, nome, Some(Icone::Direita), true, false);
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::SubMenu::new().config(config).show(ui, &r, |ui| {
        ui.set_width(largura);
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6).show(ui, |ui| dentro(kit, ui, largura));
    });
}

pub fn risco(ui: &mut Ui, l: f32) {
    let linha = faixa(ui, l, 9.0);
    ui.painter().hline(linha.x_range().shrink(8.0), linha.center().y, Stroke::new(1.0, LINHA));
}

// ---- linhas de opções ----------------------------------------------------------------------------

/// Nome de um grupo de opções, em maiúsculas pequenas.
pub fn grupo(ui: &mut Ui, l: f32, nome: &str) {
    let t = faixa(ui, l, 23.0);
    espacado(ui.painter(), t.min, nome, titulo(11.0), TEXTO_FRACO, 0.9);
}

/// Uma linha de um grupo: nome, explicação e, à direita, o controle. Devolve o lugar dela.
pub fn linha_de_opcao(ui: &mut Ui, l: f32, nome: &str, texto: &str, ligada: bool, primeira: bool, ultima: bool) -> Rect {
    let q = faixa(ui, l, 60.0);
    let p = ui.painter();
    let (a, b) = (if primeira { 6 } else { 0 }, if ultima { 6 } else { 0 });
    p.rect_filled(q, egui::CornerRadius { nw: a, ne: a, sw: b, se: b }, branco(9));
    if !ultima {
        p.hline(q.x_range(), q.bottom() + 1.0, Stroke::new(2.0, SUPERFICIE));
        ui.add_space(2.0);
    }
    let cor = if ligada { TEXTO } else { TEXTO_FRACO };
    let largura = l * 0.66;
    if texto.is_empty() {
        caber(ui.painter(), q.left_center() + vec2(18.0, -9.5), nome, corpo(14.0), cor, largura, 1);
    } else {
        caber(ui.painter(), q.min + vec2(18.0, 10.0), nome, corpo(14.0), cor, largura, 1);
        caber(ui.painter(), q.min + vec2(18.0, 31.0), texto, corpo(12.0), TEXTO_FRACO, largura, 1);
    }
    q
}

/// Moldura de traços, para lugares vazios.
pub fn tracejado(p: &egui::Painter, q: Rect, raio: f32) {
    let risco = Stroke::new(1.0, LINHA_FORTE);
    let q = q.shrink(0.5);
    let mut pontos = Vec::new();
    for (centro, de) in [
        (q.right_top() + vec2(-raio, raio), -90.0f32),
        (q.right_bottom() + vec2(-raio, -raio), 0.0),
        (q.left_bottom() + vec2(raio, -raio), 90.0),
        (q.left_top() + vec2(raio, raio), 180.0),
    ] {
        for i in 0..=8 {
            let a = (de + i as f32 * 11.25).to_radians();
            pontos.push(centro + vec2(a.cos(), a.sin()) * raio);
        }
    }
    pontos.push(pontos[0]);
    p.extend(egui::Shape::dashed_line(&pontos, risco, 4.0, 3.0));
}
