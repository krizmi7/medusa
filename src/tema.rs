//! O visual da Medusa: cores, letras e as peças que se repetem nas telas (botões, etiquetas, cartões).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Galley, Id, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use egui::emath::GuiRounding as _;
use egui::epaint::{RectShape, TextShape};
pub use crate::ingles::tr;
use egui::text::{LayoutJob, TextFormat, TextWrapping};

use crate::icones::Icone;
use crate::imagens::{desenhar_svg, Foto, Imagens};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
/// Branco com transparência (as linhas e realces da Medusa).
pub const fn branco(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}
pub const FUNDO: Color32 = rgb(0x09, 0x0c, 0x0b);
pub const SUPERFICIE: Color32 = rgb(0x11, 0x16, 0x14);
pub const SUPERFICIE_2: Color32 = rgb(0x16, 0x1d, 0x1a);
pub const SUPERFICIE_3: Color32 = rgb(0x1c, 0x25, 0x21);
pub const LINHA: Color32 = branco(18);
pub const LINHA_FORTE: Color32 = branco(31);
pub const TEXTO: Color32 = rgb(0xe8, 0xef, 0xec);
pub const TEXTO_SUAVE: Color32 = rgb(0xb6, 0xc3, 0xbe);
pub const TEXTO_FRACO: Color32 = rgb(0x82, 0x91, 0x8b);
pub const VERDE: Color32 = rgb(0x2f, 0xd3, 0x9a);
pub const VERDE_FORTE: Color32 = rgb(0x5f, 0xf0, 0xbd);
pub const VERDE_TINTA: Color32 = rgb(0x04, 0x12, 0x0d);
pub const AMARELO: Color32 = rgb(0xe3, 0xbf, 0x62);
pub const LARANJA: Color32 = rgb(0xf2, 0xb8, 0x4b);
pub const PERIGO: Color32 = rgb(0xf0, 0x56, 0x6a);
pub const AZUL: Color32 = rgb(0x6f, 0xb7, 0xe8);
pub const NADA: Color32 = Color32::TRANSPARENT;

/// A mesma cor, mais transparente (0 a 1).
pub fn com(cor: Color32, quanto: f32) -> Color32 {
    cor.gamma_multiply(quanto)
}
/// Cor por tom (graus), força e luz, como no CSS.
pub fn hsl(tom: f32, forca: f32, luz: f32) -> Color32 {
    let c = (1.0 - (2.0 * luz - 1.0).abs()) * forca;
    let x = c * (1.0 - ((tom / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (tom / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = luz - c / 2.0;
    let v = |t: f32| ((t + m) * 255.0).round() as u8;
    Color32::from_rgb(v(r), v(g), v(b))
}
pub fn misturar(a: Color32, b: Color32, quanto: f32) -> Color32 {
    a.lerp_to_gamma(b, quanto.clamp(0.0, 1.0))
}

// ---- letras --------------------------------------------------------------------------------------

fn familia(nome: &'static str) -> FontFamily {
    FontFamily::Name(nome.into())
}
pub fn corpo(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Proportional)
}
pub fn medio(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("n5"))
}
pub fn forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("n6"))
}
pub fn negrito(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("n7"))
}
pub fn titulo(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("t6"))
}
/// Texto na letra dos títulos.
pub fn titulo_medio(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("t5"))
}
/// Números grandes e finos.
pub fn titulo_fino(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("t3"))
}
pub fn titulo_forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("t7"))
}

pub fn preparar(tela: &egui::Context) {
    let mut letras = FontDefinitions::empty();
    macro_rules! letra {
        ($nome:literal, $arquivo:literal) => {
            letras.font_data.insert($nome.into(), Arc::new(FontData::from_static(include_bytes!(concat!("../recursos/fontes/", $arquivo)))));
        };
    }
    letra!("n4", "NotoSans-400.ttf");
    letra!("n5", "NotoSans-500.ttf");
    letra!("n6", "NotoSans-700.ttf");
    letra!("n7", "NotoSans-700.ttf");
    letra!("t3", "SpaceGrotesk-300.ttf");
    letra!("t5", "SpaceGrotesk-500.ttf");
    letra!("t6", "SpaceGrotesk-600.ttf");
    letra!("t7", "SpaceGrotesk-700.ttf");
    letras.families.insert(FontFamily::Proportional, vec!["n4".into()]);
    letras.families.insert(FontFamily::Monospace, vec!["n4".into()]);
    for (nome, reserva) in [("n5", "n4"), ("n6", "n4"), ("n7", "n4"), ("t3", "n4"), ("t5", "n5"), ("t6", "n6"), ("t7", "n7")] {
        letras.families.insert(familia(nome), vec![nome.into(), reserva.into()]);
    }
    tela.set_fonts(letras);

    tela.set_theme(egui::Theme::Dark);
    tela.all_styles_mut(|estilo| {
        estilo.interaction.selectable_labels = false;
        estilo.spacing.item_spacing = Vec2::ZERO;
        estilo.spacing.scroll = egui::style::ScrollStyle::thin();
        estilo.spacing.scroll.floating = true;
        estilo.spacing.scroll.bar_width = 8.0;
        estilo.spacing.scroll.floating_width = 5.0;
        estilo.spacing.scroll.floating_allocated_width = 0.0;
        estilo.spacing.scroll.dormant_background_opacity = 0.0;
        estilo.spacing.scroll.dormant_handle_opacity = 0.35;
        estilo.spacing.scroll.active_background_opacity = 0.0;
        estilo.spacing.scroll.interact_background_opacity = 0.0;
        estilo.spacing.menu_margin = egui::Margin::symmetric(0, 4);
        let v = &mut estilo.visuals;
        v.panel_fill = FUNDO;
        v.window_fill = SUPERFICIE;
        v.window_stroke = Stroke::new(1.0, LINHA_FORTE);
        v.menu_corner_radius = CornerRadius::same(6);
        v.popup_shadow = sombra();
        v.extreme_bg_color = rgb(0x0b, 0x0f, 0x0e);
        v.override_text_color = Some(TEXTO);
        v.selection.bg_fill = com(VERDE, 0.35);
        v.selection.stroke = Stroke::new(1.0, VERDE_FORTE);
        v.text_cursor.stroke = Stroke::new(2.0, VERDE);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke.color = TEXTO_FRACO;
        }
    });
}

// ---- peças ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sentido {
    Baixo,
    Direita,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Estilo {
    /// Verde cheio: a ação principal.
    Principal,
    /// Só o contorno.
    Contorno,
    /// Contorno verde.
    Verde,
    /// Contorno vermelho, para apagar.
    Perigo,
    /// Sem contorno, aparece ao passar o mouse.
    Limpo,
}

pub struct Kit {
    pub tela: egui::Context,
    pub imagens: Imagens,
    icones: HashMap<(Icone, u32), TextureHandle>,
    degrades: HashMap<(Color32, Color32, Sentido, bool), TextureHandle>,
    faixa: Option<(u32, TextureHandle)>,
}

pub const INTEIRA: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

impl Kit {
    pub fn novo(tela: &egui::Context, cache: PathBuf) -> Kit {
        Kit { tela: tela.clone(), imagens: Imagens::nova(tela, cache), icones: HashMap::new(), degrades: HashMap::new(), faixa: None }
    }

    pub fn icone(&mut self, p: &Painter, qual: Icone, centro: Pos2, tamanho: f32, cor: Color32) {
        let pixels = (tamanho * self.tela.pixels_per_point()).round().max(1.0) as u32;
        let textura = self.icones.entry((qual, pixels)).or_insert_with(|| self.tela.load_texture("icone", desenhar_svg(qual.svg(), pixels, pixels), TextureOptions::LINEAR));
        let lado = pixels as f32 / self.tela.pixels_per_point();
        let canto = centro - Vec2::splat(lado / 2.0);
        let canto = canto.round_to_pixels(p.pixels_per_point());
        p.image(textura.id(), Rect::from_min_size(canto, Vec2::splat(lado)), INTEIRA, cor);
    }

    /// O desenho da Medusa no alto da janela.
    pub fn faixa(&mut self, p: &Painter, centro: Pos2, altura: f32) -> Rect {
        let pixels = (altura * self.tela.pixels_per_point()).round() as u32;
        if self.faixa.as_ref().is_none_or(|(feita, _)| *feita != pixels) {
            let largura = (pixels as f32 * 440.4 / 53.0).round() as u32;
            let desenho = desenhar_svg(include_str!("../recursos/medusa-banner.svg"), largura, pixels);
            self.faixa = Some((pixels, self.tela.load_texture("faixa", desenho, TextureOptions::LINEAR)));
        }
        let textura = &self.faixa.as_ref().unwrap().1;
        let lugar = Rect::from_center_size(centro, textura.resolution_vec2() / self.tela.pixels_per_point());
        p.image(textura.id(), lugar, INTEIRA, Color32::WHITE);
        lugar
    }

    /// Degradê com cantos arredondados.
    pub fn degrade(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, de: Color32, para: Color32, sentido: Sentido) {
        self.degrade_com(p, lugar, raio, de, para, sentido, true);
    }

    /// Degradê que muda por igual do começo ao fim.
    pub fn degrade_reto(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, de: Color32, para: Color32, sentido: Sentido) {
        self.degrade_com(p, lugar, raio, de, para, sentido, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn degrade_com(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, de: Color32, para: Color32, sentido: Sentido, suave: bool) {
        const PASSOS: usize = 128;
        let textura = self.degrades.entry((de, para, sentido, suave)).or_insert_with(|| {
            let cores: Vec<Color32> = (0..PASSOS)
                .map(|i| {
                    // Um pouco de suavidade nas pontas, para não aparecer onde começa.
                    let t = i as f32 / (PASSOS - 1) as f32;
                    misturar(de, para, if suave { t * t * (3.0 - 2.0 * t) } else { t })
                })
                .collect();
            let medida = if sentido == Sentido::Baixo { [1, PASSOS] } else { [PASSOS, 1] };
            self.tela.load_texture("degrade", ColorImage::new(medida, cores), TextureOptions::LINEAR)
        });
        p.add(RectShape::filled(lugar, raio, Color32::WHITE).with_texture(textura.id(), INTEIRA));
    }

    /// Imagem que preenche o espaço, com cantos arredondados. Devolve false se ainda não há o que mostrar.
    pub fn foto(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, origem: &str) -> bool {
        self.foto_com(p, lugar, raio, origem, 1.0)
    }

    pub fn foto_com(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, origem: &str, opacidade: f32) -> bool {
        if origem.is_empty() || !p.clip_rect().intersects(lugar) {
            return false;
        }
        match self.imagens.pegar(&self.tela, origem, lugar.size()) {
            Foto::Pronta(id, medida, quanto) => {
                p.add(RectShape::filled(lugar, raio, com(Color32::WHITE, quanto * opacidade)).with_texture(id, cobrir(medida, lugar.size())));
                true
            }
            _ => false,
        }
    }

    /// Imagem que preenche o espaço, escolhendo a parte que fica: 0 mostra o alto dela, 50 o meio.
    #[allow(clippy::too_many_arguments)]
    pub fn foto_com_corte(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, origem: &str, opacidade: f32, corte: u8) -> bool {
        if origem.is_empty() || !p.clip_rect().intersects(lugar) {
            return false;
        }
        let Foto::Pronta(id, medida, quanto) = self.imagens.pegar_com_corte(&self.tela, origem, lugar.size(), corte) else { return false };
        p.add(RectShape::filled(lugar, raio, com(Color32::WHITE, quanto * opacidade)).with_texture(id, cobrir(medida, lugar.size())));
        true
    }

    /// A imagem como fundo desfocado: vem minúscula e é esticada, o que não custa nada. `luz` escurece (0 a 1).
    pub fn foto_borrada(&mut self, p: &Painter, lugar: Rect, raio: impl Into<CornerRadius>, origem: &str, luz: f32) {
        let raio = raio.into();
        p.rect_filled(lugar, raio, rgb(0x10, 0x13, 0x12));
        let pequena = vec2(lugar.width() / lugar.height().max(1.0), 1.0) * 10.0 / self.tela.pixels_per_point();
        if let Foto::Pronta(id, medida, quanto) = self.imagens.pegar(&self.tela, origem, pequena) {
            let tom = (255.0 * luz) as u8;
            let parte = cobrir(medida, lugar.size());
            p.add(RectShape::filled(lugar, raio, com(rgb(tom, tom, tom), quanto)).with_texture(id, parte.shrink2(parte.size() * 0.1)));
        }
    }

    /// Imagem inteira dentro do espaço (logotipos), encostada no canto pedido.
    pub fn logo(&mut self, p: &Painter, lugar: Rect, alinhar: Align2, origem: &str) -> Foto {
        let foto = self.imagens.inteira(&self.tela, origem, lugar.size());
        if let Foto::Pronta(id, medida, quanto) = foto {
            let escala = (lugar.width() / medida.x).min(lugar.height() / medida.y).min(1.0 / self.tela.pixels_per_point().min(1.0));
            let lugar = alinhar.align_size_within_rect(medida * escala, lugar);
            p.image(id, lugar, INTEIRA, com(Color32::WHITE, quanto));
        }
        foto
    }

    // ---- botões ----

    pub fn largura_do_botao(&self, p: &Painter, texto: &str, icone: bool, letra: f32) -> f32 {
        let texto = if texto.is_empty() { 0.0 } else { medir(p, texto, forte(letra)).x + 32.0 };
        texto + if icone { if texto > 0.0 { letra + 11.0 } else { 38.0 } } else { 0.0 }
    }

    pub fn botao(&mut self, ui: &mut Ui, lugar: Rect, chave: impl std::hash::Hash + std::fmt::Debug, texto: &str, icone: Option<Icone>, estilo: Estilo, ligado: bool) -> Response {
        let r = ui.interact(lugar, ui.scope_id().with(chave), if ligado { Sense::click() } else { Sense::hover() });
        let perto = self.tela.animate_bool_with_time(r.id, ligado && r.hovered(), 0.12);
        let p = ui.painter().clone();
        let grande = lugar.height() >= 44.0;
        let raio = if grande { 12 } else { 8 };
        let (fundo, linha, tinta) = match estilo {
            Estilo::Principal if ligado => (misturar(VERDE, VERDE_FORTE, perto * 0.6), NADA, VERDE_TINTA),
            Estilo::Principal => (SUPERFICIE_2, LINHA, TEXTO_FRACO),
            Estilo::Contorno => (com(branco(255), perto * 0.05), misturar(LINHA_FORTE, com(VERDE, 0.6), perto), TEXTO_SUAVE),
            Estilo::Verde => (com(VERDE, 0.03 + perto * 0.10), com(VERDE, 0.45 + perto * 0.3), VERDE),
            Estilo::Perigo => (com(PERIGO, 0.14 + perto * 0.10), com(PERIGO, 0.35), rgb(0xff, 0xb3, 0xbd)),
            Estilo::Limpo => (com(branco(255), perto * 0.07), NADA, misturar(TEXTO_FRACO, TEXTO, perto)),
        };
        let tinta = if ligado { tinta } else { com(TEXTO_FRACO, 0.7) };
        if estilo == Estilo::Principal && ligado {
            brilho(&p, lugar, raio, com(VERDE, 0.22 + perto * 0.12), 18);
        }
        p.rect(lugar, raio, fundo, Stroke::new(if linha == NADA { 0.0 } else { 1.0 }, linha), StrokeKind::Inside);
        let letra = if grande { 15.0 } else { 13.0 };
        let medida_icone = if grande { 16.0 } else { 15.0 };
        if texto.is_empty() {
            if let Some(icone) = icone {
                self.icone(&p, icone, lugar.center(), medida_icone, tinta);
            }
        } else {
            let escrito = p.layout_no_wrap(tr(texto).into_owned(), if grande { negrito(letra) } else { forte(letra) }, tinta);
            let vao = if icone.is_some() { medida_icone + 9.0 } else { 0.0 };
            let mut x = lugar.center().x - (escrito.size().x + vao) / 2.0;
            if let Some(icone) = icone {
                self.icone(&p, icone, pos2(x + medida_icone / 2.0, lugar.center().y), medida_icone, tinta);
                x += vao;
            }
            p.galley(pos2(x, lugar.center().y - escrito.size().y / 2.0), escrito, tinta);
        }
        mao(&r, ligado);
        r
    }

    /// Chave liga/desliga, encostada à direita da linha.
    pub fn chave(&mut self, ui: &mut Ui, direita: Pos2, id: impl std::hash::Hash + std::fmt::Debug, ligada: bool) -> Response {
        self.chave_com(ui, direita, id, ligada, true)
    }

    /// `pode`: false deixa a chave apagada e sem efeito.
    pub fn chave_com(&mut self, ui: &mut Ui, direita: Pos2, id: impl std::hash::Hash + std::fmt::Debug, ligada: bool, pode: bool) -> Response {
        let lugar = Rect::from_min_size(direita - vec2(38.0, 11.0), vec2(38.0, 22.0));
        let r = ui.interact(lugar, ui.scope_id().with(id), if pode { Sense::click() } else { Sense::hover() });
        let quanto = self.tela.animate_bool_with_time(r.id, ligada, 0.15);
        let luz = if pode { 1.0 } else { 0.45 };
        let p = ui.painter();
        p.rect(lugar, 11, com(misturar(SUPERFICIE_3, com(VERDE, 0.32), quanto), luz), Stroke::new(1.0, com(misturar(LINHA_FORTE, VERDE, quanto), luz)), StrokeKind::Inside);
        let centro = pos2(lugar.left() + 11.0 + 16.0 * quanto, lugar.center().y);
        if quanto > 0.5 && pode {
            p.add(egui::epaint::Shadow { offset: [0, 0], blur: 8, spread: 0, color: com(VERDE, 0.6) }.as_shape(Rect::from_center_size(centro, vec2(14.0, 14.0)), 7));
        }
        p.circle_filled(centro, 8.0, com(misturar(rgb(0x9a, 0xa8, 0xa2), VERDE_FORTE, quanto), luz));
        mao(&r, pode);
        r
    }

    /// Etiqueta com luz: quem avaliou e o resultado. Devolve a largura usada.
    pub fn luz(&mut self, p: &Painter, meio_esquerda: Pos2, de: &str, resultado: &str, cor: Color32, caixa_alta: bool) -> f32 {
        let centro = meio_esquerda + vec2(4.0, 0.0);
        p.add(egui::epaint::Shadow { offset: [0, 0], blur: 8, spread: 0, color: com(cor, 0.7) }.as_shape(Rect::from_center_size(centro, vec2(8.0, 8.0)), 4));
        p.circle_filled(centro, 4.0, cor);
        let a = escrever(p, meio_esquerda + vec2(16.0, 0.0), Align2::LEFT_CENTER, de, medio(12.0), TEXTO);
        let resultado = if caixa_alta { resultado.to_uppercase() } else { resultado.to_string() };
        let b = escrever(p, pos2(a.right() + 7.0, meio_esquerda.y), Align2::LEFT_CENTER, &resultado, negrito(12.0), cor);
        b.right() - meio_esquerda.x
    }

    /// Campo de texto, com ou sem ícone. Devolve a resposta do campo (changed, lost_focus…).
    pub fn campo(&mut self, ui: &mut Ui, lugar: Rect, id: &str, valor: &mut String, dica: &str, icone: Option<Icone>) -> Response {
        self.campo_com(ui, lugar, id, valor, dica, icone, false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn campo_com(&mut self, ui: &mut Ui, lugar: Rect, id: &str, valor: &mut String, dica: &str, icone: Option<Icone>, secreto: bool) -> Response {
        let chave = Id::unique(id);
        let focado = self.tela.memory(|m| m.has_focus(chave));
        let quanto = self.tela.animate_bool_with_time(chave.with("foco"), focado, 0.12);
        let perto = ui.rect_contains_pointer(lugar);
        if quanto > 0.0 {
            ui.painter().rect_stroke(lugar.expand(1.5), 9, Stroke::new(3.0, com(VERDE, 0.10 * quanto)), StrokeKind::Outside);
        }
        ui.painter().rect(lugar, 8, rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, misturar(if perto { LINHA_FORTE } else { LINHA }, com(VERDE, 0.38), quanto)), StrokeKind::Inside);
        let mut dentro = lugar.shrink2(vec2(9.0, 0.0));
        if let Some(icone) = icone {
            self.icone(&ui.painter().clone(), icone, pos2(lugar.left() + 20.0, lugar.center().y), 15.0, TEXTO_FRACO);
            dentro.min.x += 25.0;
        }
        let campo = egui::TextEdit::singleline(valor)
            .id(chave)
            .font(corpo(14.0))
            .text_color(TEXTO)
            .password(secreto)
            .hint_text(egui::RichText::new(tr(dica)).font(corpo(14.0)).color(TEXTO_FRACO))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER);
        colocar(ui, dentro, campo)
    }
}

/// Que parte da imagem mostrar para ela preencher o espaço sem esticar.
pub fn cobrir(imagem: Vec2, espaco: Vec2) -> Rect {
    let (de, para) = (imagem.x / imagem.y, espaco.x / espaco.y);
    let parte = if de > para { vec2(para / de, 1.0) } else { vec2(1.0, de / para) };
    Rect::from_center_size(pos2(0.5, 0.5), parte)
}

/// Sombra de menus e listas que abrem por cima.
pub fn sombra() -> egui::epaint::Shadow {
    egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) }
}

/// Cobre as pontas de um retângulo com a cor de fora: para o que foi desenhado reto parecer arredondado.
pub fn arredondar(p: &Painter, q: Rect, raio: f32, fora: Color32) {
    for (canto, sx, sy) in [(q.left_top(), 1.0, 1.0), (q.right_top(), -1.0, 1.0), (q.right_bottom(), -1.0, -1.0), (q.left_bottom(), 1.0, -1.0)] {
        let centro = canto + egui::vec2(sx * raio, sy * raio);
        let mut m = egui::Mesh::default();
        m.colored_vertex(canto, fora);
        for i in 0..=12u32 {
            let a = i as f32 / 12.0 * std::f32::consts::FRAC_PI_2;
            m.colored_vertex(centro - egui::vec2(sx * a.cos() * raio, sy * a.sin() * raio), fora);
            if i > 0 {
                m.add_triangle(0, i, i + 1);
            }
        }
        p.add(m);
    }
}

/// Brilho em elipse que some até a borda.
pub fn clarao(p: &Painter, centro: Pos2, raio: Vec2, cor: Color32) {
    let mut luz = egui::Mesh::default();
    luz.colored_vertex(centro, cor);
    for i in 0..=64u32 {
        let a = i as f32 / 64.0 * std::f32::consts::TAU;
        luz.colored_vertex(centro + egui::vec2(a.cos() * raio.x, a.sin() * raio.y), Color32::TRANSPARENT);
        if i > 0 {
            luz.add_triangle(0, i, i + 1);
        }
    }
    p.add(luz);
}

pub fn brilho(p: &Painter, lugar: Rect, raio: u8, cor: Color32, tamanho: u8) {
    p.add(egui::epaint::Shadow { offset: [0, 6], blur: tamanho, spread: 0, color: cor }.as_shape(lugar, raio));
}

pub fn cartao(p: &Painter, lugar: Rect) {
    p.rect(lugar, 14, SUPERFICIE, Stroke::new(1.0, LINHA), StrokeKind::Inside);
}

/// Como `Ui::put`, sem mexer em onde a página continua.
pub fn colocar(ui: &mut Ui, lugar: Rect, peca: impl egui::Widget) -> Response {
    let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(lugar).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    dentro.add(peca)
}

/// Texto que aparece ao parar o mouse em cima, no idioma da Medusa.
pub trait Dica {
    fn dica(self, texto: impl AsRef<str>) -> Self;
}

impl Dica for Response {
    fn dica(self, texto: impl AsRef<str>) -> Self {
        // Traduz só quando vai mostrar.
        if self.hovered() { self.on_hover_text(tr(texto.as_ref())) } else { self }
    }
}

pub fn mao(r: &Response, ligado: bool) {
    if ligado && r.hovered() {
        r.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

pub fn medir(p: &Painter, texto: &str, letra: FontId) -> Vec2 {
    p.layout_no_wrap(tr(texto).into_owned(), letra, TEXTO).size()
}

pub fn escrever(p: &Painter, onde: Pos2, alinhar: Align2, texto: &str, letra: FontId, cor: Color32) -> Rect {
    p.text(onde, alinhar, tr(texto), letra, cor)
}

/// Texto em até `linhas` linhas, com "…" no fim se não couber.
pub fn compor(p: &Painter, texto: &str, letra: FontId, cor: Color32, largura: f32, linhas: usize) -> Arc<Galley> {
    let mut trabalho = LayoutJob::single_section(tr(texto).into_owned(), TextFormat { font_id: letra, color: cor, ..Default::default() });
    trabalho.wrap = TextWrapping { max_width: largura, max_rows: linhas, break_anywhere: linhas == 1, overflow_character: Some('…') };
    p.layout_job(trabalho)
}

/// Texto cortado para caber. Devolve o espaço que ocupou.
pub fn caber(p: &Painter, onde: Pos2, texto: &str, letra: FontId, cor: Color32, largura: f32, linhas: usize) -> Rect {
    let escrito = compor(p, texto, letra, cor, largura, linhas);
    let lugar = Rect::from_min_size(onde, escrito.size());
    p.galley(onde, escrito, cor);
    lugar
}

/// Texto com espaço entre as letras (títulos pequenos em maiúsculas).
pub fn espacado(p: &Painter, onde: Pos2, texto: &str, letra: FontId, cor: Color32, vao: f32) -> Rect {
    let formato = TextFormat { font_id: letra, color: cor, extra_letter_spacing: vao, ..Default::default() };
    let escrito = p.layout_job(LayoutJob::single_section(tr(texto).to_uppercase(), formato));
    let lugar = Rect::from_min_size(onde, escrito.size());
    p.add(Shape::Text(TextShape::new(onde, escrito, cor)));
    lugar
}

/// Cores derivadas do nome, iguais em qualquer PC: (começo do fundo, fim do fundo, iniciais).
pub fn cores_do_nome(nome: &str) -> (Color32, Color32, Color32) {
    let soma = nome.chars().fold(0u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32));
    let tom = (soma % 360) as f32;
    (hsl(tom, 0.45, 0.22), hsl((tom + 40.0) % 360.0, 0.55, 0.09), hsl(tom, 0.70, 0.62))
}

pub fn iniciais(nome: &str) -> String {
    nome.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).take(2).filter_map(|p| p.chars().next()).flat_map(char::to_uppercase).collect()
}

