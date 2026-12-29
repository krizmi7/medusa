//! Início: destaque, continuar jogando, resumo da biblioteca e as fileiras de sugestões.

use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::json;

use super::*;
use crate::app::{App, Rota};
use crate::dados::{Item, Jogo};
use crate::imagens::Foto;
use crate::motor::{motor, Resposta};

#[derive(Default)]
struct Lista {
    itens: Vec<Item>,
    pedido: Option<Resposta>,
    /// Mais uma página, da lista completa.
    mais: Option<Resposta>,
    acabou: bool,
    /// O motor não respondeu direito: tenta outra vez.
    de_novo: Option<Instant>,
    velha: bool,
    pedida: bool,
    /// Para onde a fileira está indo e onde está.
    alvo: Option<f32>,
    rolagem: f32,
}

#[derive(Default)]
pub struct Estado {
    listas: [Lista; 4],
    /// "Ver mais": só esta lista, inteira.
    aberta: Option<usize>,
    voltar_a: Option<usize>,
    /// Quantas fontes a pessoa tem.
    fontes: Option<usize>,
    pedido_fontes: Option<Resposta>,
}

const PAGINA: usize = 18;
const LISTAS: [&str; 4] = ["featured", "foryou", "popular", "achievements"];

struct Fileira {
    icone: Icone,
    nome: &'static str,
    explicacao: &'static str,
    vazia: &'static str,
}

const FILEIRAS: [Fileira; 3] = [
    Fileira { icone: Icone::Chama, nome: "Descobertas para você", explicacao: "Parecidos com os jogos que você mais joga — e bem avaliados.", vazia: "Ainda não há sugestões. Elas aparecem conforme você joga." },
    Fileira { icone: Icone::Grafico, nome: "Populares nas suas fontes", explicacao: "Os jogos mais jogados e aprovados na Steam que você pode baixar.", vazia: "As avaliações dos jogos das suas fontes ainda estão sendo carregadas." },
    Fileira { icone: Icone::Trofeu, nome: "Perfeitos para platinar", explicacao: "Platina possível: até a conquista mais rara é desbloqueada por boa parte dos jogadores.", vazia: "Analisando as conquistas dos jogos das suas fontes. Volte em alguns minutos." },
];

impl Estado {
    /// Quantos jogos cada lista tem (para o passeio de teste).
    pub fn quantos(&self) -> [usize; 4] {
        std::array::from_fn(|i| self.listas[i].itens.len())
    }

    pub fn envelheceu(&mut self) {
        self.listas.iter_mut().for_each(|l| l.velha = true);
        self.fontes = None;
    }

    fn atualizar(&mut self) {
        if let Some(v) = self.pedido_fontes.as_ref().and_then(Resposta::chegou) {
            self.fontes = Some(v.as_ref().ok().and_then(|v| v.as_array()).map_or(1, Vec::len));
            self.pedido_fontes = None;
        } else if self.fontes.is_none() && self.pedido_fontes.is_none() {
            self.pedido_fontes = Some(motor().pedir("getDownloadSources", json!([])));
        }
        for (lista, nome) in self.listas.iter_mut().zip(LISTAS) {
            if let Some(resultado) = lista.pedido.as_ref().and_then(|p| p.chegou()) {
                match resultado {
                    Ok(itens) => {
                        lista.itens = Item::lista(itens);
                        lista.acabou = lista.itens.len() < PAGINA;
                    }
                    Err(_) => lista.de_novo = Some(Instant::now() + Duration::from_secs(3)),
                }
                lista.pedido = None;
            }
            if let Some(resultado) = lista.mais.as_ref().and_then(|p| p.chegou()) {
                let novos = resultado.as_ref().map(Item::lista).unwrap_or_default();
                lista.acabou = novos.len() < PAGINA;
                lista.itens.extend(novos);
                lista.mais = None;
            }
            if lista.de_novo.is_some_and(|q| q < Instant::now()) {
                lista.de_novo = None;
                lista.velha = true;
            }
            if (lista.velha || !lista.pedida) && lista.pedido.is_none() {
                lista.pedida = true;
                lista.velha = false;
                let dados = if nome == "featured" { json!({ "language": if crate::ingles::ligado() { "en" } else { "pt" } }) } else { json!({ "take": PAGINA, "skip": 0 }) };
                lista.pedido = Some(motor().api("get", &format!("/catalogue/{nome}"), dados));
            }
        }
    }
}

fn horas(ms: f64) -> String {
    // A soma de nada dá "-0".
    let ms = ms + 0.0;
    let h = ms / 3_600_000.0;
    if h < 1.0 {
        format!("{:.0} min", ms / 60_000.0)
    } else if h < 10.0 {
        crate::ingles::numero(format!("{h:.1} h").replace('.', ",").replace(",0 h", " h"))
    } else {
        format!("{h:.0} h")
    }
}

fn jogado(quando: i64) -> String {
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    match (agora - quando).div_euclid(86_400) {
        ..=0 => "Jogado hoje".into(),
        1 => "Jogado ontem".into(),
        d @ 2..=29 => format!("Jogado há {d} dias"),
        d if d / 30 == 1 => "Jogado há 1 mês".into(),
        d if d / 30 < 12 => format!("Jogado há {} meses", d / 30),
        _ => "Jogado há mais de um ano".into(),
    }
}

impl App {
    pub fn tela_inicio(&mut self, ui: &mut Ui) {
        if motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            self.inicio.atualizar();
        }
        if self.inicio.listas.iter().any(|l| l.de_novo.is_some()) {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        if !self.conectado {
            rolar(ui, "sem-internet", |ui, l| self.inicio_sem_internet(ui, l));
            return;
        }
        let nome = if self.inicio.aberta.is_some() { "inicio-aberta" } else { "inicio" };
        rolar(ui, nome, |ui, largura| {
            let lateral = if ui.ctx().content_rect().width() > 1180.0 { 320.0 } else { 280.0 };
            let alto = faixa(ui, largura, 301.0);
            self.destaque(ui, Rect::from_min_size(alto.min, vec2(largura - lateral - 16.0, 301.0)));
            let continuar = Rect::from_min_size(pos2(alto.right() - lateral, alto.top()), vec2(lateral, 190.0));
            self.continuar(ui, continuar);
            self.numeros_do_inicio(ui, Rect::from_min_max(pos2(continuar.left(), continuar.bottom() + 16.0), alto.max));
            ui.add_space(20.0);
            if self.inicio.fontes == Some(0) {
                self.sem_fontes(ui, largura);
            } else if let Some(qual) = self.inicio.aberta {
                self.lista_inteira(ui, largura, qual);
            } else {
                for qual in 1..=3 {
                    self.fileira(ui, largura, qual);
                }
            }
        });
    }

    fn sem_fontes(&mut self, ui: &mut Ui, l: f32) {
        let q = faixa(ui, l, 214.0);
        tracejado(ui.painter(), q, 16.0);
        let p = ui.painter().clone();
        escrever(&p, pos2(q.center().x, q.top() + 58.0), Align2::CENTER_CENTER, "Nenhuma fonte instalada", titulo(16.0), TEXTO);
        let mut texto = egui::text::LayoutJob::simple(tr("As recomendações mostram só jogos que você consegue baixar. Adicione uma fonte (por exemplo, um arquivo .json compatível com a Hydra) para começar.").into_owned(), corpo(13.0), TEXTO_FRACO, 520.0);
        texto.halign = egui::Align::Center;
        p.galley(pos2(q.center().x, q.top() + 78.0), p.layout_job(texto), TEXTO_FRACO);
        let w = self.kit.largura_do_botao(&p, "Adicionar fonte", false, 13.0);
        if self.kit.botao(ui, Rect::from_center_size(pos2(q.center().x, q.bottom() - 58.0), vec2(w, 38.0)), "adicionar-fonte", "Adicionar fonte", None, Estilo::Principal, true).clicked() {
            self.ir(Rota::Ajustes);
        }
    }

    fn inicio_sem_internet(&mut self, ui: &mut Ui, l: f32) {
        let q = faixa(ui, l, 84.0);
        let p = ui.painter().clone();
        escrever(&p, q.min, Align2::LEFT_TOP, "Continue jogando", titulo(21.0), TEXTO);
        let t = compor(&p, "Você está sem internet. Tudo o que é local continua aqui: biblioteca, jogos instalados, perfil e conquistas. As recomendações e o catálogo voltam sozinhos com a conexão.", corpo(13.0), TEXTO_FRACO, 640.0, 3);
        p.galley(q.min + vec2(0.0, 34.0), t, TEXTO_FRACO);
        ui.add_space(20.0);
        let mut jogos: Vec<Jogo> = self.jogos.to_vec();
        jogos.sort_by_key(|j| -j.ultima);
        jogos.truncate(12);
        let (n, w) = super::conquistas::colunas(l, 150.0, 16.0);
        let a = w * 1.5;
        for linha in jogos.chunks(n) {
            let q = faixa(ui, l, a);
            ui.add_space(16.0);
            for (i, jogo) in linha.iter().enumerate() {
                let c = Rect::from_min_size(q.min + vec2(i as f32 * (w + 16.0), 0.0), vec2(w, a));
                let r = ui.interact(c, ui.scope_id().with(("sem-internet", &jogo.id)), Sense::click());
                let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.14);
                let c = c.translate(vec2(0.0, -2.0 * perto));
                let p = ui.painter().clone();
                capa(&mut self.kit, &p, c, 12, &jogo.titulo, &[&jogo.capa, &jogo.larga], &jogo.icone);
                self.kit.degrade(&p, c.with_min_y(c.bottom() - 56.0), CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }, NADA, Color32::from_rgba_unmultiplied(4, 8, 7, 235), Sentido::Baixo);
                caber(&p, pos2(c.left() + 10.0, c.bottom() - 26.0), &jogo.titulo, forte(12.0), Color32::WHITE, w - 20.0, 1);
                p.rect_stroke(c, 12, Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.38), perto)), StrokeKind::Inside);
                mao(&r, true);
                if r.clicked() {
                    self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
                }
            }
        }
    }

    fn destaque(&mut self, ui: &mut Ui, lugar: Rect) {
        let p = ui.painter().clone();
        let Some(item) = self.inicio.listas[0].itens.first().cloned() else {
            cartao(&p, lugar);
            return;
        };
        let r = ui.interact(lugar, ui.scope_id().with("destaque"), Sense::click());
        p.add(sombra().as_shape(lugar, 16));
        p.rect_filled(lugar, 16, SUPERFICIE);
        self.kit.foto(&p, lugar, 16, if item.heroi.is_empty() { &item.cartao } else { &item.heroi });
        // Escuro embaixo, onde fica o texto.
        let tom = |a: f32| Color32::from_rgba_unmultiplied(6, 9, 8, (a * 255.0) as u8);
        let meio = lugar.bottom() - lugar.height() * 0.55;
        self.kit.degrade_reto(&p, lugar.with_max_y(meio), CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, tom(0.0), tom(0.25), Sentido::Baixo);
        self.kit.degrade_reto(&p, lugar.with_min_y(meio), CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 }, tom(0.25), tom(0.92), Sentido::Baixo);
        p.rect_stroke(lugar, 16, Stroke::new(1.0, LINHA), StrokeKind::Inside);

        let mut texto = egui::text::LayoutJob::default();
        texto.append(&item.descricao, 0.0, egui::TextFormat { font_id: corpo(14.0), color: TEXTO, line_height: Some(20.0), valign: egui::Align::Center, ..Default::default() });
        texto.wrap.max_width = 700.0f32.min(lugar.width() - 50.0);
        texto.wrap.max_rows = 5;
        let texto = p.layout_job(texto);
        let base = pos2(lugar.left() + 25.0, lugar.bottom() - 33.0 - texto.size().y);
        p.galley(base, texto, TEXTO);
        // O logo tem 250 de largura e a altura que precisar.
        let logo = Rect::from_min_max(pos2(base.x, lugar.top() + 16.0), pos2(base.x + 250.0, base.y - 32.0));
        if item.logo.is_empty() || matches!(self.kit.logo(&p, logo, Align2::LEFT_BOTTOM, &item.logo), Foto::Falhou) {
            caber(&p, pos2(base.x, base.y - 66.0), &item.titulo, titulo_forte(28.0), TEXTO, lugar.width() - 60.0, 1);
        }
        mao(&r, true);
        if r.clicked() {
            self.abrir_jogo(&item.loja, &item.objeto, &item.titulo);
        }
    }

    fn continuar(&mut self, ui: &mut Ui, lugar: Rect) {
        let p = ui.painter().clone();
        cartao(&p, lugar);
        let mut jogados: Vec<&Jogo> = self.jogos.iter().filter(|j| j.ultima > 0).collect();
        jogados.sort_by_key(|j| -j.ultima);
        let jogados: Vec<Jogo> = jogados.into_iter().take(4).cloned().collect();
        let Some(jogo) = jogados.first() else {
            espacado(&p, lugar.min + vec2(17.0, 17.0), "Continue jogando", titulo(11.0), VERDE, 0.88);
            caber(&p, lugar.min + vec2(17.0, 40.0), "Os jogos que você abrir pela Medusa aparecem aqui, com o tempo de jogo de cada um.", corpo(13.0), TEXTO_FRACO, lugar.width() - 34.0, 4);
            return;
        };
        let arte = [&jogo.heroi, &jogo.capa].into_iter().find(|a| !a.is_empty()).cloned().unwrap_or_default();
        self.kit.foto_com(&p, lugar.shrink(1.0), 13, &arte, 0.55);
        // A arte some para baixo, até a superfície do cartão.
        self.kit.degrade(&p, lugar.shrink(1.0), 13, com(SUPERFICIE, 0.0), com(SUPERFICIE, 0.95), Sentido::Baixo);
        let corpo_dele = lugar.with_min_y(lugar.bottom() - 146.0).shrink(1.0);
        let tom = |a: f32| Color32::from_rgba_unmultiplied(10, 14, 13, (a * 255.0) as u8);
        let meio = corpo_dele.bottom() - corpo_dele.height() * 0.35;
        self.kit.degrade_reto(&p, corpo_dele.with_max_y(meio), 0, tom(0.0), tom(if arte.is_empty() { 0.3 } else { 0.96 }), Sentido::Baixo);
        self.kit.degrade_reto(&p, corpo_dele.with_min_y(meio), CornerRadius { nw: 0, ne: 0, sw: 13, se: 13 }, tom(if arte.is_empty() { 0.3 } else { 0.96 }), tom(if arte.is_empty() { 0.3 } else { 0.96 }), Sentido::Baixo);
        p.rect_stroke(lugar, 14, Stroke::new(1.0, LINHA), StrokeKind::Inside);

        let e = lugar.left() + 17.0;
        espacado(&p, pos2(e, lugar.top() + 61.0), "Continue jogando", titulo(11.0), VERDE, 0.88);
        caber(&p, pos2(e, lugar.top() + 80.0), &jogo.titulo, titulo(17.0), TEXTO, lugar.width() - 34.0, 1);
        self.kit.icone(&p, Icone::Relogio, pos2(e + 6.0, lugar.top() + 118.5), 12.0, TEXTO_FRACO);
        escrever(&p, pos2(e + 18.0, lugar.top() + 118.5), Align2::LEFT_CENTER, &format!("{} · {}", jogado(jogo.ultima), horas(jogo.tempo)), corpo(12.0), TEXTO_FRACO);

        let b = Rect::from_min_size(pos2(e, lugar.top() + 139.0), vec2(118.0, 34.0));
        let r = ui.interact(b, ui.scope_id().with("continuar"), Sense::click());
        if r.hovered() {
            brilho(&p, b, 17, com(VERDE, 0.35), 18);
        }
        p.rect_filled(b, 17, if r.hovered() { VERDE_FORTE } else { VERDE });
        self.kit.icone(&p, Icone::Jogar, pos2(b.left() + 20.0, b.center().y), 14.0, VERDE_TINTA);
        escrever(&p, pos2(b.left() + 34.0, b.center().y), Align2::LEFT_CENTER, "Continuar", negrito(13.0), VERDE_TINTA);
        mao(&r, true);
        let mut abrir = r.clicked().then(|| jogo.clone());
        let resto = &jogados[1..];
        for (i, outro) in resto.iter().enumerate() {
            let quadro = Rect::from_min_size(pos2(lugar.right() - 17.0 - 36.0 * (resto.len() - i) as f32 + 6.0, b.top() + 2.0), vec2(30.0, 30.0));
            let ro = ui.interact(quadro, ui.scope_id().with(&outro.id), Sense::click());
            p.rect_filled(quadro, 8, SUPERFICIE_2);
            if outro.icone.is_empty() || !self.kit.foto(&p, quadro, 8, &outro.icone) {
                escrever(&p, quadro.center(), Align2::CENTER_CENTER, &outro.titulo.chars().take(1).collect::<String>(), negrito(12.0), TEXTO_FRACO);
            }
            p.rect_stroke(quadro, 8, Stroke::new(1.0, if ro.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
            mao(&ro, true);
            if ro.dica(&outro.titulo).clicked() {
                abrir = Some(outro.clone());
            }
        }
        if let Some(j) = abrir {
            self.abrir_jogo(&j.loja, &j.objeto, &j.titulo);
        }
    }

    fn numeros_do_inicio(&mut self, ui: &mut Ui, lugar: Rect) {
        let p = ui.painter().clone();
        cartao(&p, lugar);
        let r = ui.interact(lugar, ui.scope_id().with("numeros"), Sense::click());
        if r.hovered() {
            p.rect_stroke(lugar, 14, Stroke::new(1.0, com(VERDE, 0.38)), StrokeKind::Inside);
        }
        mao(&r, true);
        if r.dica("Abrir biblioteca").clicked() {
            self.ir(Rota::Biblioteca);
        }
        espacado(&p, lugar.min + vec2(17.0, 17.0), "Sua biblioteca", titulo(11.0), VERDE, 0.88);
        let prontos = self.jogos.iter().filter(|j| !j.programa.is_empty()).count();
        let tempo = horas(self.jogos.iter().map(|j| j.tempo).sum::<f64>());
        let numeros = [(Icone::Pilha, self.jogos.len().to_string(), "jogos"), (Icone::Baixar, prontos.to_string(), "prontos"), (Icone::Relogio, tempo, "jogadas")];
        // Cada coluna tem a largura do que mostra; a sobra fica entre elas.
        let l: Vec<f32> = numeros.iter().map(|(_, v, n)| 32.0 + medir(&p, v, titulo(18.0)).x.max(medir(&p, n, corpo(11.0)).x)).collect();
        let vao = (lugar.width() - 34.0 - l.iter().sum::<f32>()) / 2.0;
        let mut x = lugar.left() + 17.0;
        for ((icone, valor, nome), l) in numeros.into_iter().zip(l) {
            let quadro = Rect::from_min_size(pos2(x, lugar.top() + 48.0), vec2(26.0, 26.0));
            p.rect_filled(quadro, 8, com(VERDE, 0.12));
            self.kit.icone(&p, icone, quadro.center(), 14.0, VERDE);
            escrever(&p, pos2(x + 32.0, lugar.top() + 53.0), Align2::LEFT_CENTER, &valor, titulo(18.0), TEXTO);
            escrever(&p, pos2(x + 32.0, lugar.top() + 71.5), Align2::LEFT_CENTER, nome, corpo(11.0), TEXTO_FRACO);
            x += l + vao;
        }
    }

    /// Ícone, nome e explicação de uma fileira. Devolve o lugar dela.
    fn nome_da_fileira(&mut self, ui: &mut Ui, l: f32, f: &Fileira, recuo: f32) -> Rect {
        let q = faixa(ui, l, 45.0);
        let p = ui.painter();
        let quadro = Rect::from_center_size(pos2(q.left() + recuo + 15.0, q.center().y), vec2(30.0, 30.0));
        p.rect_filled(quadro, 8, com(VERDE, 0.12));
        self.kit.icone(p, f.icone, quadro.center(), 15.0, VERDE);
        escrever(p, pos2(quadro.right() + 10.0, q.top() + 12.0), Align2::LEFT_CENTER, f.nome, titulo(18.0), TEXTO);
        caber(p, pos2(quadro.right() + 10.0, q.top() + 25.5), f.explicacao, corpo(12.5), TEXTO_FRACO, l - recuo - 260.0, 1);
        q
    }

    fn redondo(&mut self, ui: &mut Ui, centro: egui::Pos2, id: impl std::hash::Hash + std::fmt::Debug, icone: Icone, ligado: bool) -> egui::Response {
        let r = ui.interact(Rect::from_center_size(centro, vec2(32.0, 32.0)), ui.scope_id().with(id), if ligado { Sense::click() } else { Sense::hover() });
        let luz = if ligado { 1.0 } else { 0.35 };
        let aceso = ligado && r.hovered();
        let p = ui.painter();
        p.circle(centro, 15.5, com(SUPERFICIE, luz), Stroke::new(1.0, if aceso { com(VERDE, 0.38) } else { com(LINHA, luz) }));
        self.kit.icone(p, icone, centro, 16.0, if aceso { TEXTO } else { com(TEXTO_SUAVE, luz) });
        mao(&r, ligado);
        r
    }

    fn fileira(&mut self, ui: &mut Ui, largura: f32, qual: usize) {
        let f = &FILEIRAS[qual - 1];
        let topo = self.nome_da_fileira(ui, largura, f, 0.0);
        if self.inicio.voltar_a == Some(qual) {
            self.inicio.voltar_a = None;
            ui.scroll_to_rect(topo, Some(egui::Align::Min));
        }
        let lista = &self.inicio.listas[qual];
        let total = lista.itens.len();
        let carregando = total == 0 && (lista.pedido.is_some() || lista.de_novo.is_some() || !lista.pedida);
        if total == 0 && !carregando {
            ui.add_space(12.0);
            let q = faixa(ui, largura, 60.0);
            tracejado(ui.painter(), q, 16.0);
            escrever(ui.painter(), q.center(), Align2::CENTER_CENTER, f.vazia, corpo(13.0), TEXTO_FRACO);
            ui.add_space(20.0);
            return;
        }
        let janela = ui.ctx().content_rect().width();
        let por_pagina = if janela <= 1000.0 { 2 } else if janela <= 1440.0 { 3 } else { 4 };
        let l = (largura - 16.0 * (por_pagina - 1) as f32) / por_pagina as f32;
        let paginas = total.div_ceil(por_pagina).max(1);
        let pagina = ((self.inicio.listas[qual].rolagem / (largura + 16.0)).round() as usize).min(paginas - 1);
        let y = topo.bottom() - 16.0;
        let mut ir = None;
        let mut x = topo.right() - 16.0;
        if paginas > 1 {
            if self.redondo(ui, pos2(x, y), (qual, ">"), Icone::Direita, pagina + 1 < paginas).clicked() {
                ir = Some(pagina + 1);
            }
            if self.redondo(ui, pos2(x - 38.0, y), (qual, "<"), Icone::Esquerda, pagina > 0).clicked() {
                ir = Some(pagina.saturating_sub(1));
            }
            x -= 38.0 + 16.0 + 10.0;
        } else {
            x += 12.0;
        }
        if total > 0 {
            let p = ui.painter().clone();
            let w = medir(&p, "Ver mais", titulo(13.0)).x + 40.0;
            let b = Rect::from_min_size(pos2(x - w, y - 16.0), vec2(w, 32.0));
            let r = ui.interact(b, ui.scope_id().with(("ver-mais", qual)), Sense::click());
            let cor = if r.hovered() { VERDE_FORTE } else { VERDE };
            if r.hovered() {
                p.rect_filled(b, 8, com(VERDE, 0.12));
            }
            escrever(&p, b.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Ver mais", titulo(13.0), cor);
            self.kit.icone(&p, Icone::SetaDireita, b.right_center() - vec2(17.0, 0.0), 14.0, cor);
            mao(&r, true);
            if r.clicked() {
                self.inicio.aberta = Some(qual);
            }
        }
        ui.add_space(14.0);
        let linha = faixa(ui, largura, 128.0);
        if carregando {
            // Lugar guardado, com um brilho calmo, enquanto a lista chega.
            let t = (ui.input(|i| i.time) * 2.2).sin() as f32 * 0.5 + 0.5;
            for i in 0..por_pagina {
                ui.painter().rect_filled(Rect::from_min_size(linha.min + vec2(i as f32 * (l + 16.0), 0.0), vec2(l, 128.0)), 12, misturar(Color32::from_rgb(0x14, 0x1a, 0x18), Color32::from_rgb(0x1f, 0x29, 0x25), t));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        } else {
            let itens = std::mem::take(&mut self.inicio.listas[qual].itens);
            if let Some(n) = ir {
                self.inicio.listas[qual].alvo = Some(n as f32 * (largura + 16.0));
            }
            // Uma folga em cima e embaixo, para o cartão levantado não ser cortado.
            let area = linha.expand2(vec2(0.0, 4.0));
            let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(area).id_salt(("fileira", qual)));
            dentro.set_clip_rect(area.expand2(vec2(1.0, 12.0)).intersect(ui.clip_rect()));
            let mut rolagem = egui::ScrollArea::horizontal().id_salt(("fileira", qual)).auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let Some(alvo) = self.inicio.listas[qual].alvo {
                let agora = self.inicio.listas[qual].rolagem;
                let passo = 1.0 - (-ui.input(|i| i.stable_dt).min(0.05) * 14.0).exp();
                let novo = agora + (alvo - agora) * passo;
                let chegou = (alvo - novo).abs() < 0.5;
                rolagem = rolagem.horizontal_scroll_offset(if chegou { alvo } else { novo });
                if chegou {
                    self.inicio.listas[qual].alvo = None;
                } else {
                    ui.ctx().request_repaint();
                }
            }
            let saida = rolagem.show(&mut dentro, |ui| {
                let tudo = ui.allocate_exact_size(vec2(total as f32 * (l + 16.0) - 16.0, 136.0), Sense::hover()).0;
                for (i, item) in itens.iter().enumerate() {
                    let c = Rect::from_min_size(tudo.min + vec2(i as f32 * (l + 16.0), 4.0), vec2(l, 128.0));
                    if ui.is_rect_visible(c) {
                        self.cartao_do_item(ui, c, item, (qual, i));
                    }
                }
            });
            self.inicio.listas[qual].rolagem = saida.state.clamped_offset().x;
            self.inicio.listas[qual].itens = itens;
        }
        ui.add_space(4.0);
        if paginas > 1 {
            ui.add_space(12.0);
            let q = faixa(ui, largura, 6.0);
            let total = 18.0 + 12.0 * (paginas - 1) as f32;
            let mut x = q.center().x - total / 2.0;
            for i in 0..paginas {
                let w = 6.0 + 12.0 * ui.ctx().animate_bool_with_time(ui.scope_id().with(("ponto", qual, i)), i == pagina, 0.16);
                ui.painter().rect_filled(Rect::from_min_size(pos2(x, q.top()), vec2(w, 6.0)), 3, if i == pagina { VERDE } else { branco(41) });
                x += w + 6.0;
            }
        }
        ui.add_space(20.0);
    }

    fn lista_inteira(&mut self, ui: &mut Ui, largura: f32, qual: usize) {
        let topo = self.nome_da_fileira(ui, largura, &FILEIRAS[qual - 1], 42.0);
        if self.redondo(ui, pos2(topo.left() + 16.0, topo.center().y), "voltar", Icone::SetaEsquerda, true).dica("Voltar").clicked() {
            self.inicio.aberta = None;
            self.inicio.voltar_a = Some(qual);
        }
        ui.add_space(16.0);
        let (n, l) = super::conquistas::colunas(largura, 360.0, 16.0);
        let itens = std::mem::take(&mut self.inicio.listas[qual].itens);
        for (k, linha) in itens.chunks(n).enumerate() {
            let q = faixa(ui, largura, 128.0);
            ui.add_space(16.0);
            if !ui.is_rect_visible(q) {
                continue;
            }
            for (i, item) in linha.iter().enumerate() {
                self.cartao_do_item(ui, Rect::from_min_size(q.min + vec2(i as f32 * (l + 16.0), 0.0), vec2(l, 128.0)), item, (qual, k * n + i));
            }
        }
        let quantos = itens.len();
        self.inicio.listas[qual].itens = itens;
        let lista = &mut self.inicio.listas[qual];
        if !lista.acabou && quantos > 0 {
            let q = faixa(ui, largura, 38.0);
            let esperando = lista.mais.is_some();
            let texto = if esperando { "Carregando…" } else { "Mostrar mais" };
            let w = self.kit.largura_do_botao(ui.painter(), texto, false, 13.0);
            if self.kit.botao(ui, Rect::from_center_size(q.center(), vec2(w, 38.0)), "mais", texto, None, Estilo::Contorno, !esperando).clicked() {
                lista.mais = Some(motor().api("get", &format!("/catalogue/{}", LISTAS[qual]), json!({ "take": PAGINA, "skip": quantos })));
            }
        }
    }

    /// Imagem à esquerda, informações à direita.
    fn cartao_do_item(&mut self, ui: &mut Ui, caixa: Rect, item: &Item, chave: (usize, usize)) {
        let r = ui.interact(caixa, ui.scope_id().with(("item", chave)), Sense::click());
        let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.16);
        let caixa = caixa.translate(vec2(0.0, -3.0 * perto));
        let p = ui.painter().clone();
        if perto > 0.0 {
            p.add(egui::epaint::Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha((110.0 * perto) as u8) }.as_shape(caixa, 12));
        }
        p.rect(caixa, 12, SUPERFICIE, Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.38), perto)), StrokeKind::Inside);
        let foto = Rect::from_min_size(caixa.min + vec2(1.0, 1.0), vec2((caixa.width() - 2.0) * 0.52, caixa.height() - 2.0));
        let raio = CornerRadius { nw: 11, sw: 11, ne: 0, se: 0 };
        self.imagem_do_item(&p, foto, raio, item);
        let (e, l) = (foto.right() + 12.0, caixa.right() - foto.right() - 25.0);
        let t = compor(&p, &item.titulo, titulo(14.0), TEXTO, l, 2);
        let mut y = caixa.top() + 10.5;
        let a = t.size().y;
        p.galley(pos2(e, y), t, TEXTO);
        y += a + 3.0;
        if let Some((n, rara)) = item.platina {
            self.kit.icone(&p, Icone::Trofeu, pos2(e + 6.5, y + 8.5), 13.0, Color32::from_rgb(0xe8, 0xc4, 0x6a));
            let q = escrever(&p, pos2(e + 18.0, y + 8.5), Align2::LEFT_CENTER, &n.to_string(), forte(12.0), Color32::from_rgb(0xe8, 0xc4, 0x6a));
            if let Some(v) = rara {
                let v = if v < 10.0 { crate::ingles::numero(format!("{v:.1}").replace('.', ",").trim_end_matches(",0").to_string()) } else { format!("{v:.0}") };
                caber(&p, pos2(q.right() + 6.0, y), &format!("· a mais rara: {v}%"), corpo(12.0), branco(184), caixa.right() - 12.0 - q.right() - 6.0, 1);
            }
        } else {
            let mut partes: Vec<&str> = item.marcas.iter().take(2).map(String::as_str).collect();
            if !item.ano.is_empty() {
                partes.push(&item.ano);
            }
            caber(&p, pos2(e, y), &partes.join(" · "), corpo(12.0), branco(140), l, 1);
        }
        let mut base = caixa.bottom() - 11.0;
        if let Some((nota, _, pontos)) = item.analises {
            let cor = match pontos {
                0 | 6.. => AZUL,
                5 => Color32::from_rgb(0xd7, 0xb6, 0x5a),
                _ => Color32::from_rgb(0xe0, 0x7a, 0x68),
            };
            self.kit.icone(&p, Icone::Joinha, pos2(e + 6.0, base - 9.5), 12.0, cor);
            escrever(&p, pos2(e + 17.0, base - 9.5), Align2::LEFT_CENTER, &format!("{nota}%"), negrito(12.0), cor);
            base -= 26.0;
        }
        if item.fontes.is_empty() {
            caber(&p, pos2(e, base - 17.0), "Sem download nas suas fontes", corpo(11.5), branco(110), l, 1);
        } else {
            let fim = caixa.right() - 12.0;
            let mut x = e;
            let recorte = p.with_clip_rect(Rect::from_min_max(pos2(e, caixa.top()), pos2(fim, caixa.bottom())).intersect(p.clip_rect()));
            for fonte in item.fontes.iter().take(2) {
                let w = medir(&p, fonte, corpo(10.0)).x + 18.0;
                let q = Rect::from_min_size(pos2(x, base - 24.0), vec2(w, 24.0));
                recorte.rect(q, 6, branco(26), Stroke::new(1.0, branco(51)), StrokeKind::Inside);
                escrever(&recorte, q.center(), Align2::CENTER_CENTER, fonte, corpo(10.0), TEXTO);
                x = q.right() + 6.0;
            }
            if item.fontes.len() > 2 {
                escrever(&recorte, pos2(x, base - 12.0), Align2::LEFT_CENTER, &format!("+{}", item.fontes.len() - 2), corpo(11.0), branco(140));
            }
        }
        mao(&r, true);
        if r.clicked() {
            self.abrir_jogo(&item.loja, &item.objeto, &item.titulo);
        }
    }

    /// A imagem deitada de um jogo da loja. Sem nenhuma, uma capa feita do nome.
    pub fn imagem_do_item(&mut self, p: &egui::Painter, lugar: Rect, raio: CornerRadius, item: &Item) {
        if !p.clip_rect().intersects(lugar) {
            return;
        }
        for origem in [&item.cartao, &item.larga] {
            if origem.is_empty() {
                continue;
            }
            if item.em_pe {
                self.kit.foto_borrada(p, lugar, raio, origem, 0.5);
                if !matches!(self.kit.logo(p, lugar, Align2::CENTER_CENTER, origem), Foto::Falhou) {
                    return;
                }
                continue;
            }
            if self.kit.foto(p, lugar, raio, origem) {
                return;
            }
            if !matches!(self.kit.imagens.pegar(&self.kit.tela.clone(), origem, lugar.size()), Foto::Falhou) {
                p.rect_filled(lugar, raio, Color32::from_rgb(0x18, 0x1a, 0x19));
                return;
            }
        }
        capa_do_nome(&mut self.kit, p, lugar, raio, item);
    }
}

/// Capa gerada: a arte de um jogo parecido, tingida, com o nome; ou só cores e iniciais.
fn capa_do_nome(kit: &mut Kit, p: &egui::Painter, lugar: Rect, raio: CornerRadius, item: &Item) {
    let (escura, fim, clara) = cores_do_nome(&item.titulo);
    let marcas = item.marcas.iter().take(2).map(|t| t.to_uppercase()).collect::<Vec<_>>().join(" · ");
    if !item.arte.is_empty() && !matches!(kit.imagens.pegar(&kit.tela.clone(), &item.arte, lugar.size()), Foto::Falhou) {
        p.rect_filled(lugar, raio, Color32::from_rgb(0x0b, 0x0f, 0x0e));
        kit.foto_com(p, lugar, raio, &item.arte, 0.42);
        kit.degrade(p, lugar, raio, com(escura, 0.8), NADA, Sentido::Direita);
        kit.degrade(p, lugar, raio, NADA, Color32::from_rgba_unmultiplied(6, 9, 8, 225), Sentido::Baixo);
        let (nome, resto) = item.titulo.split_once(':').or(item.titulo.split_once(" - ")).map_or((item.titulo.as_str(), ""), |(a, b)| (a.trim(), b.trim()));
        let l = lugar.width() - 24.0;
        let mut y = lugar.bottom() - 10.0;
        for (t, letra, cor, linhas) in [(marcas.as_str(), forte(9.5), branco(153), 1), (resto, forte(11.5), clara, 1), (nome, titulo_forte(15.0), Color32::WHITE, 2)] {
            if !t.is_empty() {
                let g = compor(p, t, letra, cor, l, linhas);
                y -= g.size().y;
                p.galley(pos2(lugar.left() + 12.0, y), g, cor);
                y -= 3.0;
            }
        }
        return;
    }
    kit.degrade(p, lugar, raio, escura, fim, Sentido::Baixo);
    let nome = compor(p, &item.titulo, forte(13.0), branco(217), lugar.width() - 32.0, 3);
    let altura = 44.0 + 10.0 + nome.size().y + if marcas.is_empty() { 0.0 } else { 24.0 };
    let mut y = lugar.center().y - altura / 2.0;
    escrever(p, pos2(lugar.center().x, y + 22.0), Align2::CENTER_CENTER, &iniciais(&item.titulo), negrito(44.0), clara);
    y += 54.0;
    let a = nome.size();
    p.galley(pos2(lugar.center().x - a.x / 2.0, y), nome, TEXTO);
    if !marcas.is_empty() {
        escrever(p, pos2(lugar.center().x, y + a.y + 17.0), Align2::CENTER_CENTER, &marcas, forte(10.5), branco(153));
    }
}
