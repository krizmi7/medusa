//! Barra de cima: navegação, a Medusa no meio, busca e menu do perfil.

use std::time::Duration;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Key, Rect, Sense, Stroke, StrokeKind, Ui, ViewportCommand};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota, BARRA};
use crate::dados::Perfil;
use crate::motor::{motor, Resposta};

/// Espaço dos botões da janela.
const JANELA: f32 = 146.0;
const BUSCA: f32 = 220.0;
const BUSCA_ABERTA: f32 = 300.0;

#[derive(Default)]
pub struct Estado {
    pub perfil: Perfil,
    pedido: Option<Resposta>,
    de_novo: f64,
    /// Lista de sugestões aberta embaixo da busca.
    aberta: bool,
    marcada: Option<usize>,
    sugestoes: Vec<Sugestao>,
    pedido_sugestoes: Option<Resposta>,
    pedida: String,
    mudou: f64,
}

#[derive(Clone, Default)]
struct Sugestao {
    titulo: String,
    loja: String,
    objeto: String,
    icone: String,
}

impl Estado {
    /// O perfil mudou (salvo aqui ou baixado do Google Drive).
    pub fn ler_perfil(&mut self) {
        self.pedido = Some(motor().api("get", "/local/profile", json!({})));
    }

    pub fn receber(&mut self, tempo: f64) {
        if self.pedido.is_none() && (self.perfil.nome.is_empty() || tempo > self.de_novo) {
            // O perfil pode chegar do Google Drive um pouco depois de abrir.
            self.de_novo = if self.perfil.nome.is_empty() { tempo + 3.0 } else { f64::INFINITY };
            self.ler_perfil();
        }
        if let Some(resultado) = self.pedido.as_ref().and_then(Resposta::chegou).cloned() {
            self.pedido = None;
            if let Ok(v) = resultado {
                if self.perfil.nome.is_empty() {
                    self.de_novo = tempo + 60.0;
                }
                self.perfil = Perfil::ler(&v);
            } else {
                self.de_novo = tempo + 3.0;
            }
        }
    }
}

impl App {
    fn na_biblioteca(&self) -> bool {
        matches!(self.rota, Rota::Biblioteca | Rota::Colecao(_))
    }

    fn texto_da_busca(&mut self) -> &mut String {
        if self.na_biblioteca() { &mut self.biblioteca.busca } else { &mut self.catalogo.busca }
    }

    pub fn barra(&mut self, ui: &mut Ui, lugar: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(lugar, 0, FUNDO);
        p.hline(lugar.x_range(), lugar.bottom() - 0.5, Stroke::new(1.0, LINHA));
        let meio = lugar.top() + (BARRA - 1.0) / 2.0;

        // Arrastar a janela pela barra.
        let arraste = ui.interact(lugar, ui.scope_id().with("barra"), Sense::click_and_drag());
        if arraste.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let maximizada = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if arraste.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximizada));
        }

        // A Medusa fica sempre no meio da janela; quem cede espaço são os lados.
        let meia_faixa = (BARRA - 1.0) * 440.4 / 53.0 / 2.0;
        let limite = (lugar.center().x - meia_faixa - 12.0, lugar.center().x + meia_faixa + 12.0);
        let faixa = self.kit.faixa(&p.with_clip_rect(lugar), pos2(lugar.center().x, meio), BARRA - 1.0);
        let r = ui.interact(faixa, ui.scope_id().with("faixa"), Sense::click()).on_hover_text("Início");
        mao(&r, true);
        if r.clicked() {
            self.ir(Rota::Inicio);
        }

        self.navegacao(ui, lugar, meio, limite.0);
        self.botoes_da_janela(ui, lugar, maximizada);
        let x = self.menu_do_perfil(ui, lugar, meio);
        p.vline((x - 12.0).round() - 0.5, meio - 11.0..=meio + 11.0, Stroke::new(1.0, LINHA_FORTE));
        // O catálogo tem a própria busca, na página.
        if self.rota == Rota::Catalogo {
            self.focar_busca = false;
        } else {
            self.busca(ui, x - 25.0, meio, limite.1);
        }
    }

    fn navegacao(&mut self, ui: &mut Ui, lugar: Rect, meio: f32, limite: f32) {
        let p = ui.painter().clone();
        let mut x = lugar.left() + 12.0;
        let volta = self.da_para_voltar();
        if self.kit.botao(ui, Rect::from_min_size(pos2(x, meio - 17.0), vec2(34.0, 34.0)), "voltar", "", Some(Icone::SetaEsquerda), Estilo::Limpo, volta).clicked() {
            self.voltar();
        }
        x += 42.0;
        let baixando = self.andamento.as_ref().filter(|a| !a.buscando && !a.conferindo).map(|a| a.progresso.clamp(0.0, 1.0));
        let porcento = baixando.map(|q| format!("{}%", (q * 100.0).floor()));
        let mut itens = vec![(Icone::Livro, Rota::Biblioteca, "Biblioteca")];
        if self.conectado {
            itens.push((Icone::Apps, Rota::Catalogo, "Catálogo"));
        }
        itens.push((Icone::Trofeu, Rota::Conquistas, "Conquistas"));
        itens.push((Icone::Baixar, Rota::Downloads, porcento.as_deref().unwrap_or("Downloads")));
        itens.push((Icone::Engrenagem, Rota::Ajustes, "Ajustes"));
        let larguras: Vec<f32> = itens.iter().map(|(_, _, nome)| 48.0 + medir(&p, nome, titulo(13.0)).x).collect();
        let com_nome = lugar.width() > 1480.0 && x + larguras.iter().sum::<f32>() + 2.0 * (itens.len() - 1) as f32 <= limite;

        if com_nome {
            self.migalha(ui, x + larguras.iter().sum::<f32>() + 2.0 * (itens.len() - 1) as f32, meio, limite);
        }

        // O fundo da página atual desliza de um botão para o outro.
        let na_biblioteca = self.na_biblioteca();
        let mut ativo = None;
        let mut lugares = Vec::new();
        let mut a = x;
        for (i, (_, rota, _)) in itens.iter().enumerate() {
            let caixa = Rect::from_min_size(pos2(a, meio - 17.0), vec2(if com_nome { larguras[i] } else { 36.0 }, 34.0));
            if *rota == self.rota || (*rota == Rota::Biblioteca && na_biblioteca) {
                ativo = Some(caixa);
            }
            lugares.push(caixa);
            a += caixa.width() + 2.0;
        }
        let id = Id::unique("aba-ativa");
        let quanto = ui.ctx().animate_bool_with_time(id.with("aparece"), ativo.is_some(), 0.2);
        let alvo = ativo.or_else(|| ui.data(|d| d.get_temp::<Rect>(id)));
        if let Some(alvo) = alvo {
            ui.data_mut(|d| d.insert_temp(id, alvo));
            // Se estava apagado, aparece no lugar, sem vir deslizando.
            let tempo = if quanto <= 0.05 { 0.0 } else { 0.26 };
            let e = ui.ctx().animate_value_with_time(id.with("x"), alvo.left(), tempo);
            let l = ui.ctx().animate_value_with_time(id.with("l"), alvo.width(), tempo);
            let caixa = Rect::from_min_size(pos2(e, alvo.top()), vec2(l, 34.0));
            p.rect(caixa, 8, com(VERDE, 0.12 * quanto), Stroke::new(1.0, com(VERDE, 0.22 * quanto)), StrokeKind::Inside);
        }

        for ((icone, rota, nome), caixa) in itens.into_iter().zip(lugares) {
            let aqui = ativo == Some(caixa);
            let r = ui.interact(caixa, ui.scope_id().with(("nav", icone)), Sense::click());
            let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
            if !aqui {
                p.rect_filled(caixa, 8, com(branco(255), 0.05 * perto));
            }
            let ocupado = rota == Rota::Downloads && baixando.is_some();
            let cor = if aqui { TEXTO } else if ocupado { VERDE_FORTE } else { misturar(TEXTO_FRACO, TEXTO, perto) };
            let x = if com_nome { caixa.left() + 20.0 } else { caixa.center().x };
            self.kit.icone(&p, icone, pos2(x, meio), 16.0, if aqui { VERDE } else { cor });
            if com_nome {
                escrever(&p, pos2(caixa.left() + 36.0, meio), Align2::LEFT_CENTER, nome, titulo(13.0), cor);
            }
            if let Some(q) = baixando.filter(|_| ocupado) {
                let trilho = Rect::from_min_max(pos2(caixa.left() + 10.0, caixa.bottom() - 5.0), pos2(caixa.right() - 10.0, caixa.bottom() - 3.0));
                p.rect_filled(trilho, 1, branco(26));
                p.rect_filled(trilho.with_max_x(trilho.left() + trilho.width() * q), 1, VERDE);
            }
            mao(&r, true);
            let r = if com_nome { r } else { r.on_hover_text(nome) };
            if r.clicked() {
                self.ir(rota);
            }
        }
    }

    /// O nome do jogo ao lado da navegação, na lista de conquistas dele.
    fn migalha(&mut self, ui: &Ui, x: f32, meio: f32, limite: f32) {
        if let Rota::ConquistasDoJogo { titulo: nome, .. } = &self.rota {
            if limite - x > 60.0 {
                let p = ui.painter();
                p.vline(x + 8.5, meio - 9.0..=meio + 9.0, Stroke::new(1.0, LINHA));
                caber(p, pos2(x + 21.0, meio - 8.5), nome, titulo(13.0), TEXTO, limite - x - 24.0, 1);
            }
        }
    }

    fn botoes_da_janela(&mut self, ui: &mut Ui, lugar: Rect, maximizada: bool) {
        let p = ui.painter().clone();
        let mut x = lugar.right();
        for (i, icone) in [Icone::Fechar, if maximizada { Icone::Copias } else { Icone::Quadrado }, Icone::Traco].into_iter().enumerate() {
            x -= 46.0;
            let caixa = Rect::from_min_size(pos2(x, lugar.top()), vec2(46.0, BARRA - 1.0));
            let r = ui.interact(caixa, ui.scope_id().with(("janela", i)), Sense::click());
            if r.hovered() {
                p.rect_filled(caixa, 0, if i == 0 { Color32::from_rgb(0xc4, 0x2b, 0x3c) } else { branco(20) });
            }
            self.kit.icone(&p, icone, caixa.center(), if i == 1 { 12.0 } else { 14.0 }, if r.hovered() { Color32::WHITE } else { TEXTO_SUAVE });
            if r.clicked() {
                match i {
                    0 => motor().pedir_para_fechar(),
                    1 => ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximizada)),
                    _ => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                }
            }
        }
    }

    /// Foto, nome e menu. Devolve onde começa.
    fn menu_do_perfil(&mut self, ui: &mut Ui, lugar: Rect, meio: f32) -> f32 {
        let p = ui.painter().clone();
        let nome = if self.cabecalho.perfil.nome.is_empty() { "Perfil" } else { &self.cabecalho.perfil.nome }.to_string();
        let com_nome = lugar.width() > 1100.0;
        let escrito = compor(&p, &nome, titulo(13.0), TEXTO, 120.0, 1);
        let largura = 2.0 + 28.0 + 8.0 + if com_nome { escrito.size().x + 8.0 } else { 0.0 } + 14.0 + 12.0;
        let caixa = Rect::from_min_size(pos2(lugar.right() - JANELA - largura, meio - 17.0), vec2(largura, 34.0));
        let r = ui.interact(caixa, ui.scope_id().with("perfil"), Sense::click());
        let aberto = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
        let aqui = self.rota == Rota::Perfil;
        if r.hovered() || aqui || aberto {
            p.rect(caixa, 17, SUPERFICIE, Stroke::new(1.0, if aberto { LINHA_FORTE } else { LINHA }), StrokeKind::Inside);
        }
        let centro = pos2(caixa.left() + 17.0, meio);
        p.circle(centro, 16.5, NADA, Stroke::new(1.0, com(VERDE, 0.55)));
        self.avatar(&p, centro, 14.0);
        let mut x = centro.x + 22.0;
        if com_nome {
            p.galley(pos2(x, meio - escrito.size().y / 2.0), escrito.clone(), TEXTO);
            x += escrito.size().x + 8.0;
        }
        self.kit.icone(&p, if aberto { Icone::Cima } else { Icone::Baixo }, pos2(x + 7.0, meio), 14.0, TEXTO_FRACO);
        mao(&r, true);

        let mut vai = None;
        let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(12).inner_margin(6).shadow(sombra());
        egui::Popup::menu(&r).align(egui::RectAlign::BOTTOM_END).gap(8.0).frame(moldura).show(|ui| {
            const L: f32 = 198.0;
            ui.set_width(L);
            let mut linha = |ui: &mut Ui, icone: Icone, texto: &str, etiqueta: &str| {
                let (lugar, r) = ui.allocate_exact_size(vec2(L, 36.0), Sense::click());
                let p = ui.painter().clone();
                if r.hovered() {
                    p.rect_filled(lugar, 8, branco(13));
                }
                self.kit.icone(&p, icone, lugar.left_center() + vec2(18.0, 0.0), 16.0, if r.hovered() { VERDE } else { TEXTO_FRACO });
                escrever(&p, lugar.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, texto, forte(13.0), if r.hovered() { TEXTO } else { TEXTO_SUAVE });
                if !etiqueta.is_empty() {
                    etiquetinha(&p, lugar.right_center() - vec2(10.0, 0.0), etiqueta);
                }
                mao(&r, true);
                r.clicked()
            };
            if linha(ui, Icone::Pessoa, "Ver perfil", "") {
                vai = Some(0);
            }
            let traco = ui.allocate_exact_size(vec2(L, 9.0), Sense::hover()).0;
            ui.painter().hline(traco.x_range().shrink(6.0), traco.center().y, Stroke::new(1.0, LINHA));
            if linha(ui, Icone::Video, "Big Picture", "beta") {
                vai = Some(1);
            }
        });
        match vai {
            Some(0) => self.ir(Rota::Perfil),
            Some(_) => self.pedir_tv = true,
            None => {}
        }
        caixa.left() - 8.0
    }

    /// A foto do perfil, redonda, ou o desenho de uma pessoa.
    pub fn avatar(&mut self, p: &egui::Painter, centro: egui::Pos2, raio: f32) {
        p.circle_filled(centro, raio, SUPERFICIE_3);
        let foto = self.cabecalho.perfil.foto.clone();
        let quadro = Rect::from_center_size(centro, Vec2::splat(raio * 2.0));
        if foto.is_empty() || !self.kit.foto(p, quadro, raio.min(255.0) as u8, &foto) {
            self.kit.icone(p, Icone::Pessoa, centro, raio * 1.15, TEXTO);
        }
    }

    // ---- busca ----

    fn busca(&mut self, ui: &mut Ui, direita: f32, meio: f32, limite: f32) {
        let tela = ui.ctx().clone();
        let chave = Id::unique("busca-de-cima");
        if self.focar_busca {
            self.focar_busca = false;
            tela.memory_mut(|m| m.request_focus(chave));
        }
        let focada = tela.memory(|m| m.has_focus(chave));
        let folga = direita - limite;
        let normal = if folga >= 130.0 { folga.min(BUSCA) } else { 34.0 };
        let largura = tela.animate_value_with_time(chave.with("largura"), if focada { BUSCA_ABERTA } else { normal }, 0.16);
        let caixa = Rect::from_min_max(pos2(direita - largura, meio - 17.0), pos2(direita, meio + 17.0));
        let p = ui.painter().clone();
        let so_lupa = normal < 100.0 && !focada;
        let r = ui.interact(caixa, ui.scope_id().with("busca"), Sense::click());
        let tem_texto = !self.texto_da_busca().is_empty();
        if focada {
            p.rect_stroke(caixa.expand(1.5), 18, Stroke::new(3.0, com(VERDE, 0.10)), StrokeKind::Outside);
        }
        let linha = if focada || (so_lupa && tem_texto) { com(VERDE, 0.38) } else if r.hovered() { LINHA_FORTE } else { LINHA };
        p.rect(caixa, 17, if focada { Color32::from_rgb(0x12, 0x17, 0x16) } else { SUPERFICIE }, Stroke::new(1.0, linha), StrokeKind::Inside);
        let lupa = if so_lupa { caixa.center() } else { caixa.left_center() + vec2(22.0, 0.0) };
        self.kit.icone(&p, Icone::Busca, lupa, 14.0, if so_lupa && tem_texto { VERDE } else if r.hovered() { TEXTO } else { TEXTO_FRACO });
        if r.clicked() && !focada {
            tela.memory_mut(|m| m.request_focus(chave));
        }
        if so_lupa {
            mao(&r, true);
            return;
        }

        // As teclas da lista são lidas antes do campo, que ficaria com elas.
        let (mut subir, mut descer, mut enter, mut esc) = (false, false, false, false);
        if focada {
            ui.input_mut(|i| {
                subir = i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowUp) > 0;
                descer = i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowDown) > 0;
                enter = i.count_and_consume_key(egui::Modifiers::NONE, Key::Enter) > 0;
                esc = i.count_and_consume_key(egui::Modifiers::NONE, Key::Escape) > 0;
            });
        }
        let dica = if self.na_biblioteca() { "Buscar na biblioteca" } else { "Buscar jogos" };
        let dentro = Rect::from_min_max(pos2(caixa.left() + 38.0, caixa.top()), pos2(caixa.right() - if tem_texto { 32.0 } else { 12.0 }, caixa.bottom()));
        let campo = egui::TextEdit::singleline(self.texto_da_busca())
            .id(chave)
            .char_limit(255)
            .font(corpo(13.0))
            .text_color(TEXTO)
            .hint_text(egui::RichText::new(dica).font(corpo(13.0)).color(TEXTO_FRACO))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER);
        let campo = colocar(ui, dentro, campo);
        if tem_texto {
            let b = Rect::from_center_size(caixa.right_center() - vec2(20.0, 0.0), vec2(28.0, 28.0));
            let r = ui.interact(b, ui.scope_id().with("limpar"), Sense::click());
            self.kit.icone(&p, Icone::Fechar, b.center(), 14.0, if r.hovered() { TEXTO } else { TEXTO_FRACO });
            mao(&r, true);
            if r.clicked() {
                self.texto_da_busca().clear();
                tela.memory_mut(|m| m.request_focus(chave));
            }
        }
        if campo.changed() || campo.gained_focus() {
            self.cabecalho.aberta = true;
            self.cabecalho.marcada = None;
            self.cabecalho.mudou = ui.input(|i| i.time);
        }
        if !focada {
            // Um clique na lista tira o foco antes de contar como clique.
            let espera = ui.ctx().animate_bool_with_time(chave.with("fecha"), self.cabecalho.aberta && focada, 0.2);
            if espera <= 0.0 {
                self.cabecalho.aberta = false;
            }
        } else {
            tela.animate_bool_with_time(chave.with("fecha"), true, 0.0);
        }
        if esc {
            self.cabecalho.aberta = false;
            tela.memory_mut(|m| m.surrender_focus(chave));
        }
        self.sugestoes(ui, caixa, chave, subir, descer, enter);
    }

    fn buscas_recentes(&self) -> Vec<String> {
        let onde = if self.na_biblioteca() { "/buscas/biblioteca" } else { "/buscas/catalogo" };
        self.guardado.pegar(onde).as_array().map(|l| l.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default()
    }

    fn guardar_buscas(&mut self, lista: Vec<String>) {
        let mut todas = self.guardado.pegar("/buscas").clone();
        if !todas.is_object() {
            todas = json!({});
        }
        todas[if self.na_biblioteca() { "biblioteca" } else { "catalogo" }] = json!(lista);
        self.guardado.por("buscas", todas);
    }

    fn fazer_busca(&mut self, tela: &egui::Context, chave: Id, texto: String) {
        if !texto.trim().is_empty() {
            let mut lista = self.buscas_recentes();
            lista.retain(|t| !t.eq_ignore_ascii_case(texto.trim()));
            lista.insert(0, texto.trim().to_string());
            lista.truncate(15);
            self.guardar_buscas(lista);
        }
        *self.texto_da_busca() = texto;
        self.cabecalho.aberta = false;
        tela.memory_mut(|m| m.surrender_focus(chave));
        if !self.na_biblioteca() {
            self.ir(Rota::Catalogo);
        }
    }

    fn atualizar_sugestoes(&mut self, tempo: f64) {
        let texto = self.texto_da_busca().trim().to_lowercase();
        if self.na_biblioteca() {
            // Também acha pelas letras na ordem: "hk" acha "Hollow Knight".
            let seguidas = |nome: &str| {
                let mut faltam = texto.chars().peekable();
                nome.chars().for_each(|c| {
                    faltam.next_if_eq(&c);
                });
                faltam.peek().is_none()
            };
            self.cabecalho.sugestoes = if texto.chars().count() < 2 {
                Vec::new()
            } else {
                self.jogos
                    .iter()
                    .filter(|j| {
                        let nome = j.titulo.to_lowercase();
                        nome.contains(&texto) || seguidas(&nome)
                    })
                    .take(3)
                    .map(|j| Sugestao { titulo: j.titulo.clone(), loja: j.loja.clone(), objeto: j.objeto.clone(), icone: j.icone.clone() })
                    .collect()
            };
            return;
        }
        let e = &mut self.cabecalho;
        if let Some(resultado) = e.pedido_sugestoes.as_ref().and_then(Resposta::chegou).cloned() {
            e.pedido_sugestoes = None;
            let t = |v: &Value| v.as_str().unwrap_or("").to_string();
            let lista = resultado.unwrap_or(Value::Null);
            e.sugestoes = lista
                .as_array()
                .map(|l| l.iter().map(|s| Sugestao { titulo: t(&s["title"]), loja: t(&s["shop"]), objeto: t(&s["objectId"]), icone: t(&s["iconUrl"]) }).collect())
                .unwrap_or_default();
        }
        if texto.chars().count() < 2 {
            e.sugestoes.clear();
            e.pedida.clear();
            e.pedido_sugestoes = None;
        } else if e.pedida != texto && tempo - e.mudou > 0.25 {
            e.pedida = texto.clone();
            e.pedido_sugestoes = Some(motor().api("get", "/catalogue/search/suggestions", json!({ "query": texto, "limit": 3 })));
        }
    }

    fn sugestoes(&mut self, ui: &mut Ui, caixa: Rect, chave: Id, subir: bool, descer: bool, enter: bool) {
        let tela = ui.ctx().clone();
        if enter && !self.cabecalho.aberta {
            let texto = self.texto_da_busca().clone();
            return self.fazer_busca(&tela, chave, texto);
        }
        if !self.cabecalho.aberta {
            self.cabecalho.aberta = descer;
            return;
        }
        // No catálogo a própria página já mostra os resultados.
        let mostra_jogos = self.rota != Rota::Catalogo;
        if mostra_jogos {
            self.atualizar_sugestoes(ui.input(|i| i.time));
            let escrito = self.texto_da_busca().trim().to_lowercase();
            if self.cabecalho.pedida != escrito || self.cabecalho.pedido_sugestoes.is_some() {
                tela.request_repaint_after(Duration::from_millis(60));
            }
        } else {
            self.cabecalho.sugestoes.clear();
        }
        let recentes: Vec<String> = self.buscas_recentes().into_iter().take(3).collect();
        let sugestoes = self.cabecalho.sugestoes.clone();
        let total = recentes.len() + sugestoes.len();
        let marcada = self.cabecalho.marcada.filter(|m| *m < total);
        self.cabecalho.marcada = match (subir, descer, marcada) {
            (_, true, m) => Some(m.map_or(0, |m| (m + 1).min(total.saturating_sub(1)))).filter(|_| total > 0),
            (true, _, Some(m)) => m.checked_sub(1),
            (_, _, m) => m,
        };
        let mut escolhida = self.cabecalho.marcada.filter(|_| enter);
        if enter && escolhida.is_none() {
            let texto = self.texto_da_busca().clone();
            return self.fazer_busca(&tela, chave, texto);
        }
        if total == 0 {
            return;
        }
        let (mut tirar, mut limpar) = (None, false);
        let digitado = self.texto_da_busca().trim().to_lowercase();
        let marcada = self.cabecalho.marcada;
        egui::Area::new(chave.with("lista")).order(egui::Order::Foreground).fixed_pos(pos2(caixa.left(), caixa.bottom() + 4.0)).show(&tela, |ui| {
            egui::Frame::new().fill(Color32::from_rgb(0x0b, 0x0f, 0x0e)).stroke(Stroke::new(1.0, LINHA)).corner_radius(8).shadow(sombra()).show(ui, |ui| {
                let l = caixa.width().max(250.0) - 2.0;
                ui.set_width(l);
                let titulo_da_parte = |ui: &mut Ui, nome: &str| {
                    let t = ui.allocate_exact_size(vec2(l, 38.0), Sense::hover()).0;
                    espacado(ui.painter(), pos2(t.left() + 12.0, t.top() + 11.0), nome, medio(12.0), TEXTO, 0.5);
                    t
                };
                let linha = |kit: &mut Kit, ui: &mut Ui, i: usize, texto: &str, icone: &str| {
                    let (t, r) = ui.allocate_exact_size(vec2(l, 35.0), Sense::click());
                    if r.hovered() || marcada == Some(i) {
                        ui.painter().rect_filled(t, 0, SUPERFICIE);
                    }
                    let p = ui.painter().clone();
                    let quadro = Rect::from_center_size(t.left_center() + vec2(20.0, 0.0), Vec2::splat(16.0));
                    if icone.is_empty() || !kit.foto(&p, quadro, 2, icone) {
                        kit.icone(&p, if i < recentes.len() { Icone::Relogio } else { Icone::Busca }, quadro.center(), 16.0, TEXTO);
                    }
                    // O pedaço digitado aparece marcado nas sugestões.
                    let em = if i < recentes.len() || digitado.is_empty() { None } else { texto.to_lowercase().find(&digitado).filter(|a| texto.is_char_boundary(*a) && texto.is_char_boundary(a + digitado.len())) };
                    let mut trabalho = egui::text::LayoutJob::default();
                    let cor = Color32::from_rgb(0xda, 0xdb, 0xe1);
                    let f = |letra, color, background| egui::TextFormat { font_id: letra, color, background, ..Default::default() };
                    match em {
                        Some(a) => {
                            trabalho.append(&texto[..a], 0.0, f(corpo(14.0), cor, NADA));
                            trabalho.append(&texto[a..a + digitado.len()], 0.0, f(forte(14.0), Color32::from_rgb(0xff, 0xa0, 0), Color32::from_rgba_unmultiplied(255, 193, 7, 102)));
                            trabalho.append(&texto[a + digitado.len()..], 0.0, f(corpo(14.0), cor, NADA));
                        }
                        None => trabalho.append(texto, 0.0, f(corpo(14.0), cor, NADA)),
                    }
                    trabalho.wrap = egui::text::TextWrapping { max_width: l - 60.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                    let escrito = p.layout_job(trabalho);
                    p.galley(pos2(t.left() + 36.0, t.center().y - escrito.size().y / 2.0), escrito, cor);
                    mao(&r, true);
                    (t, r)
                };
                if !recentes.is_empty() {
                    ui.add_space(4.0);
                    let t = titulo_da_parte(ui, "Buscas recentes");
                    let b = Rect::from_min_max(pos2(t.right() - 72.0, t.top() + 4.0), pos2(t.right() - 8.0, t.bottom() - 4.0));
                    let r = ui.interact(b, ui.scope_id().with("limpar"), Sense::click());
                    escrever(ui.painter(), pos2(t.right() - 12.0, t.top() + 19.0), Align2::RIGHT_CENTER, "LIMPAR", negrito(11.0), if r.hovered() { Color32::WHITE } else { TEXTO });
                    mao(&r, true);
                    limpar = r.clicked();
                    for (i, texto) in recentes.iter().enumerate() {
                        let (t, r) = linha(&mut self.kit, ui, i, texto, "");
                        let x = Rect::from_center_size(t.right_center() - vec2(18.0, 0.0), Vec2::splat(20.0));
                        let rx = ui.interact(x, ui.scope_id().with(("tirar", i)), Sense::click());
                        if r.hovered() || rx.hovered() {
                            self.kit.icone(&ui.painter().clone(), Icone::Fechar, x.center(), 12.0, if rx.hovered() { PERIGO } else { TEXTO });
                        }
                        if rx.clicked() {
                            tirar = Some(i);
                        } else if r.clicked() {
                            escolhida = Some(i);
                        }
                    }
                    ui.add_space(4.0);
                }
                if !sugestoes.is_empty() {
                    if !recentes.is_empty() {
                        ui.painter().hline(ui.min_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, LINHA));
                    }
                    ui.add_space(4.0);
                    titulo_da_parte(ui, "Sugestões");
                    for (i, s) in sugestoes.iter().enumerate() {
                        if linha(&mut self.kit, ui, recentes.len() + i, &s.titulo, &s.icone).1.clicked() {
                            escolhida = Some(recentes.len() + i);
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        });
        if limpar {
            self.guardar_buscas(Vec::new());
        }
        if let Some(i) = tirar {
            let mut lista = self.buscas_recentes();
            lista.remove(i);
            self.guardar_buscas(lista);
        }
        if limpar || tirar.is_some() {
            tela.memory_mut(|m| m.request_focus(chave));
        }
        if let Some(i) = escolhida {
            if let Some(texto) = recentes.get(i) {
                self.fazer_busca(&tela, chave, texto.clone());
            } else if let Some(s) = sugestoes.get(i - recentes.len()) {
                self.cabecalho.aberta = false;
                tela.memory_mut(|m| m.surrender_focus(chave));
                self.abrir_jogo(&s.loja, &s.objeto, &s.titulo);
            }
        }
    }
}

/// Etiqueta verde pequena, encostada à direita ("beta").
fn etiquetinha(p: &egui::Painter, direita: egui::Pos2, texto: &str) {
    let texto = texto.to_uppercase();
    let l = medir(p, &texto, negrito(10.0)).x + 12.0;
    let caixa = Rect::from_min_size(direita - vec2(l, 8.0), vec2(l, 16.0));
    p.rect_filled(caixa, 8, com(VERDE, 0.12));
    escrever(p, caixa.center(), Align2::CENTER_CENTER, &texto, negrito(10.0), VERDE);
}
