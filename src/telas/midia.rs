//! Trailers e imagens do jogo, com as miniaturas embaixo.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::Value;

use super::*;
use crate::app::App;
use crate::motor::motor;
use crate::video::Tocador;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Midia {
    /// Endereço do trailer; vazio numa imagem.
    pub video: String,
    /// A imagem inteira, ou a capa do trailer.
    pub imagem: String,
    pub miniatura: String,
}

impl Midia {
    /// Primeiro os trailers, depois as imagens. Sem imagens, a loja também não mostra a galeria.
    pub fn lista(v: &Value) -> Vec<Midia> {
        let t = |v: &Value| v.as_str().unwrap_or("").to_string();
        let imagens = v["screenshots"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        if imagens.is_empty() {
            return Vec::new();
        }
        let filmes = v["movies"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let filmes = filmes.iter().filter_map(|m| {
            let video = m["hls_h264"].as_str().filter(|t| !t.is_empty())?;
            Some(Midia { video: if video.starts_with("http://127.") { video.into() } else { video.replacen("http://", "https://", 1) }, imagem: t(&m["thumbnail"]), miniatura: t(&m["thumbnail"]) })
        });
        let imagens = imagens.iter().map(|i| Midia { video: String::new(), imagem: t(&i["path_full"]), miniatura: t(&i["path_thumbnail"]) });
        filmes.chain(imagens).collect()
    }
}

#[derive(Default)]
pub struct Estado {
    pub atual: usize,
    grande: bool,
    /// O trailer que está aberto (um só de cada vez).
    pub(super) trailer: Option<Tocador>,
    /// A pessoa mandou tocar, mesmo com o início automático desligado.
    tocar: bool,
    /// Parou por sair da vista: volta sozinho.
    pausado_por_fora: bool,
    /// Trailer na tela inteira.
    cheia: bool,
    mudo: Option<bool>,
    mexeu: Option<std::time::Instant>,
    rolar_ate: Option<usize>,
}

impl Estado {
    pub fn na_tela_cheia(&self) -> bool {
        self.cheia
    }
}

impl App {
    /// `quadro`: o lugar da imagem grande. As miniaturas ficam logo abaixo.
    pub fn galeria(&mut self, ui: &mut Ui, quadro: Rect) {
        let midias = self.jogo.ficha.midias.clone();
        let ultimo = midias.len() - 1;
        self.jogo.midia.atual = self.jogo.midia.atual.min(ultimo);
        let r = ui.interact(quadro, ui.scope_id().with("galeria"), Sense::click());
        let perto = ui.rect_contains_pointer(quadro);
        let p = ui.painter_at(quadro.intersect(ui.clip_rect()));
        p.rect_filled(quadro, 8, FUNDO);
        // A troca desliza, como na página da loja.
        let posicao = ui.ctx().animate_value_with_time(ui.scope_id().with(("posicao", midias.first().map(|m| m.imagem.clone()))), self.jogo.midia.atual as f32, 0.28);
        let mut tocando = false;
        for i in [posicao.floor() as usize, posicao.ceil() as usize] {
            let Some(m) = midias.get(i) else { continue };
            let lugar = quadro.translate(vec2((i as f32 - posicao) * quadro.width(), 0.0));
            if !m.miniatura.is_empty() {
                self.kit.foto(&p, lugar, 8, &m.miniatura);
            }
            self.kit.foto(&p, lugar, 8, &m.imagem);
            if !m.video.is_empty() && i == self.jogo.midia.atual && posicao.fract() == 0.0 {
                tocando = self.trailer(ui, &p, lugar, m, &r, perto);
            }
            if m.video.is_empty() && i == self.jogo.midia.atual {
                self.jogo.midia.trailer = None;
            }
            if posicao.fract() == 0.0 {
                break;
            }
        }
        if !tocando {
            mao(&r, true);
        }
        for (lado, icone) in [(-1i32, Icone::Esquerda), (1, Icone::Direita)] {
            let novo = self.jogo.midia.atual as i32 + lado;
            let existe = novo >= 0 && novo <= ultimo as i32;
            let x = if lado < 0 { quadro.left() + 40.0 } else { quadro.right() - 40.0 };
            let c = Rect::from_center_size(pos2(x, quadro.center().y), vec2(48.0, 48.0));
            let luz = ui.ctx().animate_bool_with_time(ui.scope_id().with(("seta", lado)), perto && existe, 0.2);
            if luz == 0.0 {
                continue;
            }
            let s = ui.interact(c, ui.scope_id().with(("ir", lado)), Sense::click());
            p.circle_filled(c.center(), 24.0, Color32::from_black_alpha(((if s.hovered() { 170.0 } else { 115.0 }) * luz) as u8));
            self.kit.icone(&p, icone, c.center(), 28.0, com(TEXTO, luz));
            mao(&s, true);
            if s.clicked() {
                self.jogo.midia.atual = novo as usize;
                self.jogo.midia.rolar_ate = Some(novo as usize);
            }
        }
        if r.clicked() && !tocando {
            self.jogo.midia.grande = true;
        }

        // Miniaturas pequenas, no meio, como na loja; quando não cabem, rolam.
        let janela = ui.ctx().content_rect().width();
        let (parte, cada) = if janela >= 1536.0 { (0.5, 0.10) } else if janela >= 1280.0 { (0.6, 0.12) } else { (1.0, 0.15) };
        let largura = quadro.width() * parte;
        let lugar = Rect::from_min_size(pos2(quadro.center().x - largura / 2.0, quadro.bottom() + 16.0), vec2(largura, 42.0));
        let l = largura * cada;
        let a = l * 9.0 / 16.0;
        let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(lugar).id_salt("miniaturas"));
        dentro.set_clip_rect(lugar.intersect(ui.clip_rect()));
        egui::ScrollArea::horizontal().id_salt("miniaturas").auto_shrink(false).show(&mut dentro, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            ui.horizontal(|ui| {
                for (i, m) in midias.iter().enumerate() {
                    let (q, r) = ui.allocate_exact_size(vec2(l, a), Sense::click());
                    if self.jogo.midia.rolar_ate == Some(i) {
                        ui.scroll_to_rect(q.expand2(vec2(l * 2.0, 0.0)), None);
                        self.jogo.midia.rolar_ate = None;
                    }
                    if !ui.is_rect_visible(q) {
                        continue;
                    }
                    let aqui = i == self.jogo.midia.atual;
                    let luz = ui.ctx().animate_value_with_time(r.id, if aqui { 1.0 } else if r.hovered() { 0.8 } else { 0.3 }, 0.2);
                    let p = ui.painter().clone();
                    self.kit.foto_com(&p, q, 4, &m.miniatura, luz);
                    p.rect_stroke(q, 4, Stroke::new(1.0, branco((38.0 * luz) as u8)), StrokeKind::Inside);
                    if !m.video.is_empty() {
                        p.rect_filled(q, 4, Color32::from_black_alpha((100.0 * luz) as u8));
                        self.kit.icone(&p, Icone::Jogar, q.center() + vec2(1.0, 0.0), if l < 60.0 { 18.0 } else { 20.0 }, com(Color32::WHITE, luz));
                    }
                    mao(&r, true);
                    if r.clicked() {
                        self.jogo.midia.atual = i;
                        self.jogo.midia.rolar_ate = Some(i);
                    }
                }
            });
        });
    }

    /// O trailer, no lugar da capa. Devolve true quando os cliques são dele.
    pub(super) fn trailer(&mut self, ui: &mut Ui, p: &egui::Painter, lugar: Rect, m: &Midia, r: &egui::Response, perto: bool) -> bool {
        let sozinho = self.preferencias["autoplayGameTrailers"] != false;
        let visivel = p.clip_rect().intersects(lugar);
        let e = &mut self.jogo.midia;
        if !(sozinho || e.tocar) {
            // Início automático desligado: só o botão de tocar.
            e.trailer = None;
            p.circle_filled(lugar.center(), 32.0, Color32::from_black_alpha(if r.hovered() { 180 } else { 140 }));
            self.kit.icone(p, Icone::Jogar, lugar.center() + vec2(2.0, 0.0), 28.0, Color32::WHITE);
            mao(r, true);
            if r.clicked() {
                self.jogo.midia.tocar = true;
            }
            return true;
        }
        if e.trailer.as_ref().is_none_or(|t| t.endereco != m.video) {
            if !visivel {
                return true;
            }
            let altura = (lugar.height() * ui.ctx().pixels_per_point()) as u32;
            e.trailer = Some(Tocador::novo(ui.ctx(), &motor().pastas.cache, &m.video, altura, 0.0, false, e.mudo.unwrap_or(true)));
        }
        let cheia = e.cheia;
        let t = e.trailer.as_mut().unwrap();
        // Fora da vista ou com um jogo aberto, não gasta nada.
        let parado = !visivel || !self.rodando.is_empty() || ui.input(|i| i.viewport().minimized == Some(true));
        if parado {
            if !t.pausado() {
                t.pausar(true);
                self.jogo.midia.pausado_por_fora = true;
            }
            return true;
        }
        if std::mem::take(&mut e.pausado_por_fora) {
            t.pausar(false);
        }
        if cheia {
            p.rect_filled(lugar, 8, Color32::BLACK);
            return true;
        }
        if let Some((id, medida)) = t.imagem() {
            p.rect_filled(lugar, 8, Color32::BLACK);
            quadro_do_video(p, lugar, 8, id, medida);
        }
        self.controles_do_trailer(ui, p, lugar, r, perto);
        true
    }

    /// A barra de baixo e o botão de tela cheia, como no trailer da Medusa.
    fn controles_do_trailer(&mut self, ui: &mut Ui, p: &egui::Painter, lugar: Rect, r: &egui::Response, perto: bool) {
        let cheia = self.jogo.midia.cheia;
        let Some(t) = self.jogo.midia.trailer.as_mut() else { return };
        if t.falhou() {
            let q = Rect::from_center_size(lugar.center(), vec2(260.0, 40.0));
            p.rect_filled(q, 8, Color32::from_black_alpha(190));
            escrever(p, q.center(), Align2::CENTER_CENTER, "O trailer não carregou.", corpo(13.5), TEXTO);
            return;
        }
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) && perto {
            self.jogo.midia.mexeu = Some(std::time::Instant::now());
        }
        let recente = self.jogo.midia.mexeu.is_some_and(|m| m.elapsed().as_secs_f32() < 2.5);
        let mostrar = t.pausado() || (perto && recente);
        let luz = ui.ctx().animate_bool_with_time(ui.scope_id().with(("controles", cheia)), mostrar, 0.2);
        if t.esperando() {
            crate::app::girar(ui.ctx(), p, lugar.center(), 16.0);
        }
        if luz == 0.0 {
            // Um clique no meio pausa.
            if r.clicked() {
                t.pausar(true);
            }
            return;
        }
        let fundo = Color32::from_rgba_unmultiplied(30, 32, 31, (225.0 * luz) as u8);
        let tinta = com(Color32::from_rgb(0xd6, 0xd9, 0xd8), luz);
        let botao = |ui: &mut Ui, c: egui::Pos2, nome: &str| {
            let b = ui.interact(Rect::from_center_size(c, vec2(28.0, 28.0)), ui.scope_id().with(("trailer", nome, cheia)), Sense::click());
            mao(&b, true);
            (b.clicked(), if b.hovered() { com(Color32::WHITE, luz) } else { tinta })
        };
        let mut mudar_a_tela = false;
        // Tela cheia, em cima à esquerda.
        let topo = Rect::from_min_size(lugar.min + vec2(6.0, 6.0), vec2(48.0, 31.0));
        p.rect_filled(topo, 6, fundo);
        let (clicou, cor) = botao(ui, topo.center(), "cheia");
        for s in [-1.0f32, 1.0] {
            let c = topo.center();
            let ponta = c + vec2(6.5 * s, 6.5 * s);
            let (de, volta) = if cheia { (c + vec2(2.0 * s, 2.0 * s), c + vec2(2.0 * s, 2.0 * s)) } else { (ponta, ponta) };
            let sentido = if cheia { s } else { -s };
            p.line_segment([c + vec2(1.8 * s, 1.8 * s), ponta], Stroke::new(1.6, cor));
            p.line_segment([de, volta + vec2(4.5 * sentido, 0.0)], Stroke::new(1.6, cor));
            p.line_segment([de, volta + vec2(0.0, 4.5 * sentido)], Stroke::new(1.6, cor));
        }
        mudar_a_tela |= clicou;

        let barra = Rect::from_min_max(pos2(lugar.left() + 6.0, lugar.bottom() - 37.0), lugar.max - vec2(6.0, 6.0));
        p.rect_filled(barra, 6, fundo);
        let y = barra.center().y;
        let (agora, total) = (t.posicao(), t.duracao());
        let mut ir = None;
        for (x, passo, nome) in [(24.0, -15.0, "volta"), (88.0, 15.0, "avanca")] {
            let c = pos2(barra.left() + x, y);
            let (clicou, cor) = botao(ui, c, nome);
            // Uma volta quase inteira, com a seta no alto e o 15 dentro.
            let s = if passo < 0.0 { 1.0 } else { -1.0 };
            let pontos: Vec<_> = (0..=20).map(|i| (-90.0 + s * i as f32 * 14.0f32).to_radians()).map(|a| c + vec2(a.cos(), a.sin()) * 8.0).collect();
            p.add(egui::Shape::line(pontos, Stroke::new(1.5, cor)));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-4.0 * s, -8.0), c + vec2(1.0 * s, -11.5), c + vec2(1.0 * s, -4.5)], cor, Stroke::NONE));
            escrever(p, c + vec2(0.0, 0.5), Align2::CENTER_CENTER, "15", negrito(7.5), cor);
            if clicou {
                ir = Some(agora + passo);
            }
        }
        let c = pos2(barra.left() + 56.0, y);
        let (mut alternar, cor) = botao(ui, c, "tocar");
        if t.pausado() {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -7.0), c + vec2(7.0, 0.0), c + vec2(-5.0, 7.0)], cor, Stroke::NONE));
        } else {
            for x in [-3.5, 3.5] {
                p.rect_filled(Rect::from_center_size(c + vec2(x, 0.0), vec2(4.0, 13.0)), 0, cor);
            }
        }
        // Som.
        let mut direita = barra.right() - 24.0;
        if t.tem_som() {
            let c = pos2(direita, y);
            let (clicou, cor) = botao(ui, c, "som");
            let mudo = t.mudo();
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-8.0, -2.8), c + vec2(-5.0, -2.8), c + vec2(-5.0, 2.8), c + vec2(-8.0, 2.8)], cor, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -2.8), c + vec2(0.0, -6.5), c + vec2(0.0, 6.5), c + vec2(-5.0, 2.8)], cor, Stroke::NONE));
            if mudo {
                p.line_segment([c + vec2(3.0, -3.0), c + vec2(9.0, 3.0)], Stroke::new(1.6, cor));
                p.line_segment([c + vec2(9.0, -3.0), c + vec2(3.0, 3.0)], Stroke::new(1.6, cor));
            } else {
                for raio in [4.0, 7.5] {
                    let arco: Vec<_> = (-4..=4).map(|i| (i as f32 * 12.0).to_radians()).map(|a| c + vec2(a.cos() * raio, a.sin() * raio)).collect();
                    p.add(egui::Shape::line(arco, Stroke::new(1.5, cor)));
                }
            }
            if clicou {
                t.emudecer(!mudo);
                self.jogo.midia.mudo = Some(!mudo);
            }
            direita -= 24.0;
        }
        let Some(t) = self.jogo.midia.trailer.as_mut() else { return };
        // Tempo e trilho.
        let relogio = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
        escrever(p, pos2(barra.left() + 114.0, y), Align2::LEFT_CENTER, &relogio(agora), corpo(12.5), tinta);
        if total > 0.0 {
            escrever(p, pos2(direita, y), Align2::RIGHT_CENTER, &relogio(total), corpo(12.5), tinta);
        }
        let trilho = Rect::from_min_max(pos2(barra.left() + 146.0, y - 2.5), pos2(direita - 34.0, y + 2.5));
        if trilho.width() > 20.0 && total > 0.0 {
            let b = ui.interact(trilho.expand2(vec2(4.0, 10.0)), ui.scope_id().with(("trilho", cheia)), Sense::click_and_drag());
            let mut parte = (agora / total) as f32;
            if let Some(m) = b.interact_pointer_pos() {
                parte = ((m.x - trilho.left()) / trilho.width()).clamp(0.0, 1.0);
                if b.drag_stopped() || b.clicked() {
                    ir = Some(parte as f64 * total);
                }
            }
            p.rect_filled(trilho, 2, com(branco(60), luz));
            let x = trilho.left() + trilho.width() * parte;
            p.rect_filled(trilho.with_max_x(x), 2, com(Color32::from_rgb(0x9a, 0x9e, 0x9c), luz));
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(4.0, 16.0)), 2, com(Color32::WHITE, luz));
            mao(&b, true);
        }
        if let Some(para) = ir {
            t.pular(para);
        }
        if r.double_clicked() {
            mudar_a_tela = true;
        } else if r.clicked() {
            let onde = r.interact_pointer_pos().unwrap_or_default();
            alternar |= !barra.contains(onde) && !topo.contains(onde);
        }
        if alternar {
            t.pausar(!t.pausado());
        }
        if mudar_a_tela {
            self.trailer_na_tela_cheia(ui.ctx(), !cheia);
        }
    }

    fn trailer_na_tela_cheia(&mut self, tela: &egui::Context, sim: bool) {
        let e = &mut self.jogo.midia;
        e.cheia = sim;
        tela.send_viewport_cmd(egui::ViewportCommand::Fullscreen(sim));
        // Na tela inteira vale a pena a imagem maior, do mesmo ponto.
        if let Some(t) = e.trailer.as_ref().filter(|t| sim && t.altura < 1000) {
            e.trailer = Some(Tocador::novo(tela, &motor().pastas.cache, &t.endereco, 1080, t.posicao(), t.pausado(), t.mudo()));
        }
    }

    fn trailer_cheio(&mut self, tela: &egui::Context) {
        if tela.input(|i| i.key_pressed(Key::Escape)) || self.jogo.midia.trailer.is_none() {
            self.trailer_na_tela_cheia(tela, false);
            return;
        }
        if tela.input(|i| i.key_pressed(Key::Space)) {
            if let Some(t) = &mut self.jogo.midia.trailer {
                t.pausar(!t.pausado());
            }
        }
        let espaco = tela.content_rect();
        egui::Area::new(egui::Id::unique("trailer-cheio")).order(egui::Order::Foreground).fixed_pos(espaco.min).constrain(false).show(tela, |ui| {
            let (lugar, r) = ui.allocate_exact_size(espaco.size(), Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(lugar, 0, Color32::BLACK);
            if let Some((id, medida)) = self.jogo.midia.trailer.as_mut().and_then(Tocador::imagem) {
                quadro_do_video(&p, lugar, 0, id, medida);
            }
            self.controles_do_trailer(ui, &p, lugar, &r, true);
        });
    }

    /// A imagem na tela toda. Setas trocam; clique ou Esc fecham.
    pub fn midia_ampliada(&mut self, tela: &egui::Context) {
        if self.jogo.midia.cheia {
            self.trailer_cheio(tela);
            return;
        }
        if !self.jogo.midia.grande {
            return;
        }
        let midias = self.jogo.ficha.midias.clone();
        let atual = self.jogo.midia.atual;
        let Some(m) = midias.get(atual) else {
            self.jogo.midia.grande = false;
            return;
        };
        let espaco = tela.content_rect();
        let r = egui::Modal::new(egui::Id::unique("imagem-grande")).frame(egui::Frame::NONE).backdrop_color(Color32::from_black_alpha(225)).show(tela, |ui| {
            let (q, r) = ui.allocate_exact_size(espaco.size() - vec2(120.0, 90.0), Sense::click());
            self.kit.logo(ui.painter(), q, Align2::CENTER_CENTER, &m.imagem);
            r.clicked()
        });
        let passo = tela.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
        if passo != 0 {
            // Só entre as imagens: o trailer toca na página.
            let mut i = atual as i32 + passo;
            while midias.get(i.max(0) as usize).is_some_and(|m| !m.video.is_empty()) && i >= 0 {
                i += passo;
            }
            if i >= 0 && (i as usize) < midias.len() {
                self.jogo.midia.atual = i as usize;
            }
        }
        if r.should_close() || r.inner {
            self.jogo.midia.grande = false;
        }
    }
}

/// O vídeo inteiro dentro do espaço, com faixas pretas se a forma for outra.
fn quadro_do_video(p: &egui::Painter, lugar: Rect, raio: u8, id: egui::TextureId, medida: egui::Vec2) {
    let escala = (lugar.width() / medida.x).min(lugar.height() / medida.y);
    let q = Rect::from_center_size(lugar.center(), medida * escala);
    p.add(egui::epaint::RectShape::filled(q, raio, Color32::WHITE).with_texture(id, INTEIRA));
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    #[test]
    fn trailers_antes_das_imagens() {
        let l = super::Midia::lista(&json!({
            "movies": [{ "thumbnail": "t", "hls_h264": "http://v/master.m3u8" }, { "thumbnail": "sem video" }],
            "screenshots": [{ "path_full": "g", "path_thumbnail": "p" }]
        }));
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].video.as_str(), l[1].imagem.as_str()), ("https://v/master.m3u8", "g"));
        assert!(super::Midia::lista(&json!({ "movies": [{ "hls_h264": "x" }] })).is_empty());
    }
}
