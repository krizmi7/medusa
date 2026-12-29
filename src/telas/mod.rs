//! As telas. O que mais de uma usa fica aqui.

pub mod ajustes;
pub mod assistente;
pub mod baixar;
pub mod cabecalho;
pub mod biblioteca;
pub mod catalogo;
pub mod conquistas;
pub mod downloads;
pub mod inicio;
pub mod jogo;
pub mod lateral;
pub mod midia;
pub mod opcoes;
pub mod pecas;
pub mod perfil;
pub mod saves;
pub mod traducao;
pub mod tv;
pub mod versoes;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::app::{LARGURA_MAXIMA, MARGEM};
use crate::icones::Icone;
use crate::tema::*;
pub use pecas::*;

/// Área que rola, com o conteúdo centralizado. `dentro` recebe a largura útil.
pub fn rolar(ui: &mut Ui, nome: &str, dentro: impl FnOnce(&mut Ui, f32)) {
    let area = ui.max_rect();
    egui::ScrollArea::vertical().id_salt(nome).auto_shrink(false).show(ui, |ui| {
        let largura = area.width().min(LARGURA_MAXIMA) - 2.0 * MARGEM;
        let sobra = (area.width() - largura) / 2.0;
        ui.horizontal(|ui| {
            ui.add_space(sobra);
            ui.vertical(|ui| {
                ui.set_width(largura);
                ui.add_space(20.0);
                dentro(ui, largura);
                ui.add_space(28.0);
            });
        });
    });
}

/// Reserva uma faixa da tela com esta altura.
pub fn faixa(ui: &mut Ui, largura: f32, altura: f32) -> Rect {
    ui.allocate_exact_size(vec2(largura, altura), Sense::hover()).0
}

/// Capa vertical, ou uma provisória com as cores e as iniciais do nome.
pub fn capa(kit: &mut Kit, p: &egui::Painter, lugar: Rect, raio: u8, titulo_do_jogo: &str, origens: &[&str], icone: &str) {
    if !p.clip_rect().intersects(lugar) {
        return;
    }
    for origem in origens.iter().filter(|o| !o.is_empty()) {
        if kit.foto(p, lugar, raio, origem) {
            return;
        }
        // Só passa para a próxima quando esta falhou.
        if !matches!(kit.imagens.pegar(&kit.tela, origem, lugar.size()), crate::imagens::Foto::Falhou) {
            p.rect_filled(lugar, raio, SUPERFICIE_2);
            return;
        }
    }
    let (escura, fim, clara) = cores_do_nome(titulo_do_jogo);
    kit.degrade(p, lugar, raio, escura, fim, Sentido::Baixo);
    let pequena = lugar.width() < 60.0;
    if !pequena && !icone.is_empty() {
        let quadro = Rect::from_center_size(lugar.center() - vec2(0.0, lugar.height() * 0.05), Vec2::splat((lugar.width() * 0.36).min(72.0)));
        if kit.foto(p, quadro, 12, icone) {
            let nome = compor(p, titulo_do_jogo, forte(13.0), TEXTO_SUAVE, lugar.width() - 24.0, 2);
            p.galley(pos2(lugar.center().x - nome.size().x / 2.0, quadro.bottom() + 12.0), nome, TEXTO_SUAVE);
            return;
        }
    }
    let tamanho = if pequena { lugar.width() * 0.42 } else { (lugar.width() * 0.27).clamp(18.0, 44.0) };
    escrever(p, lugar.center() - vec2(0.0, if pequena { 0.0 } else { 8.0 }), Align2::CENTER_CENTER, &iniciais(titulo_do_jogo), negrito(tamanho), clara);
    if !pequena && lugar.width() >= 110.0 {
        let nome = compor(p, titulo_do_jogo, forte(13.0), TEXTO_SUAVE, lugar.width() - 24.0, 2);
        p.galley(pos2(lugar.center().x - nome.size().x / 2.0, lugar.center().y + tamanho * 0.5 + 6.0), nome, TEXTO_SUAVE);
    }
}

/// Botão com uma lista que abre embaixo. Devolve a opção clicada.
pub fn lista(kit: &mut Kit, ui: &mut Ui, lugar: Rect, nome: &str, opcoes: &[&str], atual: usize) -> Option<usize> {
    let r = ui.interact(lugar, ui.scope_id().with(nome), Sense::click());
    let p = ui.painter().clone();
    let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
    p.rect(lugar, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.4), perto)), StrokeKind::Inside);
    caber(&p, lugar.left_center() + vec2(10.0, -9.5), opcoes.get(atual).unwrap_or(&""), corpo(14.0), TEXTO, lugar.width() - 44.0, 1);
    kit.icone(&p, Icone::Baixo, lugar.right_center() - vec2(21.0, 0.0), 16.0, TEXTO);
    mao(&r, true);
    let mut escolhida = None;
    menu(&r, lugar.width(), |ui, largura| {
        for (i, opcao) in opcoes.iter().enumerate() {
            if linha_de_menu(kit, ui, largura, None, opcao, i == atual, TEXTO).clicked() {
                escolhida = Some(i);
            }
        }
    });
    escolhida
}

pub fn menu(r: &Response, largura: f32, dentro: impl FnOnce(&mut Ui, f32)) {
    let moldura = egui::Frame::new().fill(SUPERFICIE_2).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(10).inner_margin(5).shadow(sombra());
    egui::Popup::menu(r).gap(6.0).frame(moldura).show(|ui| {
        ui.set_width(largura - 10.0);
        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| dentro(ui, largura - 10.0));
    });
}

pub fn linha_de_menu(kit: &mut Kit, ui: &mut Ui, largura: f32, icone: Option<Icone>, texto: &str, marcada: bool, cor: Color32) -> Response {
    let (lugar, r) = ui.allocate_exact_size(vec2(largura, 32.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(lugar, 7, branco(16));
    }
    let mut x = lugar.left() + 10.0;
    if let Some(icone) = icone {
        kit.icone(p, icone, pos2(x + 7.0, lugar.center().y), 14.0, if cor == TEXTO { TEXTO_FRACO } else { cor });
        x += 24.0;
    }
    caber(p, pos2(x, lugar.center().y - 9.5), texto, corpo(13.5), cor, lugar.right() - x - 30.0, 1);
    if marcada {
        kit.icone(p, Icone::Visto, lugar.right_center() - vec2(14.0, 0.0), 13.0, VERDE);
    }
    mao(&r, true);
    r
}

/// Nada para mostrar aqui.
pub fn vazio(kit: &mut Kit, ui: &Ui, lugar: Rect, icone: Icone, nome: &str, explicacao: &str) {
    let p = ui.painter();
    let c = lugar.center();
    p.circle_filled(c - vec2(0.0, 60.0), 30.0, branco(12));
    kit.icone(p, icone, c - vec2(0.0, 60.0), 22.0, TEXTO_SUAVE);
    escrever(p, c, Align2::CENTER_CENTER, nome, titulo(21.0), TEXTO);
    let mut texto = egui::text::LayoutJob::simple(tr(explicacao).into_owned(), corpo(14.0), TEXTO_FRACO, 460.0);
    texto.halign = egui::Align::Center;
    p.galley(pos2(c.x, c.y + 20.0), p.layout_job(texto), TEXTO_FRACO);
}
