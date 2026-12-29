//! O desenho do aviso, igual ao da Medusa de sempre (achievement-notification.scss). Quem compõe é o mesmo egui das telas,
//! mas os pontos são pintados aqui: a janela é pequena, e a placa de vídeo está ocupada com o jogo.

use std::collections::HashMap;

use eframe::egui::{
    self, epaint, pos2, text::LayoutJob, vec2, Color32, ColorImage, CornerRadius, LayerId, Mesh, Painter, Pos2, RawInput, Rect, Shape, Stroke, StrokeKind, TextFormat, TextureHandle,
    TextureId, TextureOptions, Vec2,
};

use super::{Cartao, Lugar, Tipo, ALTURA, LARGURA};
use crate::icones::Icone;
use crate::imagens::desenhar_svg;
use crate::tema::{self, com, corpo, negrito};

const CIRCULO: f32 = 72.0;
const ABERTO: f32 = 380.0;
const LADO: f32 = 20.0;
const BORDA: f32 = 28.0;
const ESCURO: Color32 = Color32::from_rgb(16, 20, 18);
const INTEIRA: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// cubic-bezier() do CSS.
fn curva(t: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return t.clamp(0.0, 1.0);
    }
    let b = |s: f32, a: f32, c: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * c + s * s * s;
    let (mut de, mut ate) = (0.0, 1.0);
    for _ in 0..20 {
        let meio = (de + ate) / 2.0;
        if b(meio, x1, x2) < t { de = meio } else { ate = meio }
    }
    b((de + ate) / 2.0, y1, y2)
}
const SUAVE: [f32; 4] = [0.2, 0.8, 0.2, 1.0];
const PULO: [f32; 4] = [0.34, 1.56, 0.64, 1.0];
const ACELERA: [f32; 4] = [0.42, 0.0, 1.0, 1.0];
const FREIA: [f32; 4] = [0.0, 0.0, 0.58, 1.0];
const VAI_E_VEM: [f32; 4] = [0.42, 0.0, 0.58, 1.0];

/// Quanto de uma animação já passou, de 0 a 1.
fn parte(agora: f32, comeca: f32, dura: f32) -> f32 {
    ((agora - comeca) / dura).clamp(0.0, 1.0)
}

struct Cores {
    degrade: &'static [(f32, [u8; 3])],
    brilho: Color32,
    destaque: Color32,
}

fn cores(c: &Cartao) -> Cores {
    const fn cor(r: u8, g: u8, b: u8) -> Color32 {
        Color32::from_rgb(r, g, b)
    }
    match c.tipo {
        Tipo::Platina => Cores { degrade: &[(0.0, [0x7f, 0xf6, 0xe6]), (0.5, [0x19, 0xc9, 0xb4]), (1.0, [0x0b, 0x6f, 0x63])], brilho: cor(12, 241, 202), destaque: cor(0x7f, 0xf6, 0xe6) },
        Tipo::Nivel => Cores { degrade: &[(0.0, [0x8a, 0xff, 0xd1]), (1.0, [0x2f, 0xd3, 0x9a])], brilho: cor(47, 211, 154), destaque: cor(0x8a, 0xff, 0xd1) },
        _ if c.rara => Cores { degrade: &[(0.0, [0xff, 0xd3, 0x6a]), (0.55, [0xd9, 0x8f, 0x12]), (1.0, [0x8a, 0x5a, 0x07])], brilho: cor(244, 165, 16), destaque: cor(0xff, 0xcc, 0x66) },
        _ => Cores { degrade: &[(0.0, [0x3b, 0xe3, 0xa8]), (1.0, [0x15, 0xa0, 0x72])], brilho: cor(47, 211, 154), destaque: cor(0x5f, 0xf0, 0xbd) },
    }
}

fn cor_da_faixa(faixa: &str) -> Color32 {
    let (r, g, b) = match faixa {
        "incomum" => (0x7f, 0xd6, 0xa8),
        "rara" => (0x5f, 0xb0, 0xff),
        "epica" => (0xb8, 0x8b, 0xff),
        "lendaria" => (0xff, 0xbf, 0x5c),
        "mitica" => (0xff, 0x6b, 0x9a),
        "desconhecida" => (0x82, 0x91, 0x8b),
        _ => (0xb6, 0xc3, 0xbe),
    };
    Color32::from_rgb(r, g, b)
}

/// Um círculo com a borda suave. `cor` recebe a posição de 0 a 1 e devolve a cor já multiplicada.
fn redondo(lado: usize, cor: impl Fn(f32, f32) -> Color32) -> ColorImage {
    let meio = lado as f32 / 2.0;
    let pixels = (0..lado * lado)
        .map(|i| {
            let (x, y) = ((i % lado) as f32 + 0.5, (i / lado) as f32 + 0.5);
            let dentro = (meio - (x - meio).hypot(y - meio) + 0.5).clamp(0.0, 1.0);
            cor(x / lado as f32, y / lado as f32).gamma_multiply(dentro)
        })
        .collect();
    ColorImage::new([lado, lado], pixels)
}

struct Texturas {
    escala: f32,
    circulo: TextureHandle,
    trofeu: TextureHandle,
    medalha: TextureHandle,
    olho: TextureHandle,
    icone: Option<TextureHandle>,
}

pub struct Pincel {
    tela: egui::Context,
    foto: Option<image::DynamicImage>,
    texturas: Option<Texturas>,
    guardadas: HashMap<TextureId, ColorImage>,
    pixels: Vec<u32>,
}

pub fn medida(escala: f32) -> (u32, u32) {
    ((LARGURA * escala).round() as u32, (ALTURA * escala).round() as u32)
}

impl Pincel {
    pub fn novo(cartao: &Cartao) -> Pincel {
        let tela = egui::Context::default();
        tema::preparar(&tela);
        // Ícone que não abre: fica o troféu.
        let foto = cartao.icone.as_ref().and_then(|a| std::fs::read(a).ok()).and_then(|b| image::load_from_memory(&b).ok());
        Pincel { tela, foto, texturas: None, guardadas: HashMap::new(), pixels: Vec::new() }
    }

    fn preparar(&mut self, escala: f32, cores: &Cores) {
        if self.texturas.as_ref().is_some_and(|t| t.escala == escala) {
            return;
        }
        let ponto = |lado: f32| (lado * escala).round().max(1.0) as u32;
        let guardar = |nome: &str, desenho: ColorImage| self.tela.load_texture(nome, desenho, TextureOptions::LINEAR);
        let svg = |nome: Icone, lado: f32| desenhar_svg(nome.svg(), ponto(lado), ponto(lado));
        // linear-gradient(145deg)
        let (s, c) = 145f32.to_radians().sin_cos();
        let comprimento = s.abs() + c.abs();
        let degrade = |x: f32, y: f32| {
            let t = (((x - 0.5) * s - (y - 0.5) * c) / comprimento + 0.5).clamp(0.0, 1.0);
            let i = cores.degrade.iter().position(|p| p.0 >= t).unwrap_or(cores.degrade.len() - 1).max(1);
            let ((a, de), (b, para)) = (cores.degrade[i - 1], cores.degrade[i]);
            let q = (t - a) / (b - a);
            let m = |k: usize| (de[k] as f32 + (para[k] as f32 - de[k] as f32) * q).round() as u8;
            Color32::from_rgb(m(0), m(1), m(2))
        };
        let icone = self.foto.as_ref().map(|foto| {
            let lado = ponto(CIRCULO - 12.0);
            let foto = foto.resize_to_fill(lado, lado, image::imageops::FilterType::Triangle).into_rgba8();
            redondo(lado as usize, |x, y| {
                let [r, g, b, a] = foto.get_pixel(((x * lado as f32) as u32).min(lado - 1), ((y * lado as f32) as u32).min(lado - 1)).0;
                let f = |v: u8, fundo: u8| ((v as u32 * a as u32 + fundo as u32 * (255 - a as u32)) / 255) as u8;
                Color32::from_rgb(f(r, 16), f(g, 20), f(b, 18))
            })
        });
        self.texturas = Some(Texturas {
            escala,
            circulo: guardar("circulo", redondo(ponto(CIRCULO) as usize, degrade)),
            trofeu: guardar("trofeu", svg(Icone::TrofeuDaConquista, 34.0)),
            medalha: guardar("medalha", svg(Icone::PMedalha, 14.0)),
            olho: guardar("olho", svg(Icone::OlhoFechado, 14.0)),
            icone: icone.map(|i| guardar("icone", i)),
        });
    }

    /// `agora` e `saindo` em milésimos. Pixels em ARGB, já multiplicados.
    pub fn quadro(&mut self, cartao: &Cartao, lugar: Lugar, escala: f32, agora: f32, saindo: Option<f32>) -> (&[u32], u32, u32) {
        let cores = cores(cartao);
        self.preparar(escala, &cores);
        let area = Rect::from_min_size(Pos2::ZERO, vec2(LARGURA, ALTURA));
        let mut entrada = RawInput { screen_rect: Some(area), ..Default::default() };
        entrada.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(escala);
        self.tela.begin_pass(entrada);
        let p = self.tela.layer_painter(LayerId::background());
        let canto = pos2(LADO, if lugar.embaixo { ALTURA - BORDA - CIRCULO } else { BORDA });
        self.compor(&p, cartao, &cores, canto, agora, saindo);
        let mut saida = self.tela.end_pass();
        for (id, mudancas) in &saida.textures_delta.set {
            for m in mudancas {
                let epaint::ImageData::Color(imagem) = &m.image;
                match (m.pos, self.guardadas.get_mut(id)) {
                    (Some([x, y]), Some(toda)) => {
                        let (l, inteira) = (imagem.width(), toda.width());
                        for (n, linha) in imagem.pixels().chunks_exact(l).enumerate() {
                            let para = (y + n) * inteira + x;
                            toda.pixels_mut()[para..para + l].copy_from_slice(linha);
                        }
                    }
                    _ => drop(self.guardadas.insert(*id, (**imagem).clone())),
                }
            }
        }
        for id in &saida.textures_delta.free {
            self.guardadas.remove(id);
        }
        saida.textures_delta.clear();
        let (l, a) = medida(escala);
        let mut tela = vec![[0f32; 4]; (l * a) as usize];
        for primitiva in self.tela.tessellate(saida.shapes, saida.pixels_per_point) {
            if let epaint::Primitive::Mesh(malha) = &primitiva.primitive {
                if let Some(textura) = self.guardadas.get(&malha.texture_id) {
                    pintar(&mut tela, l as i32, a as i32, malha, textura, primitiva.clip_rect, escala);
                }
            }
        }
        let com_reflexo = cartao.rara || matches!(cartao.tipo, Tipo::Platina | Tipo::Nivel);
        if com_reflexo && saindo.is_none() {
            let onde = curva(parte(agora, 1350.0, 700.0), VAI_E_VEM);
            if onde > 0.0 && onde < 1.0 {
                reflexo(&mut tela, l as usize, canto, escala, -80.0 + (ABERTO + 120.0) * onde);
            }
        }
        self.pixels.clear();
        self.pixels.extend(tela.iter().map(|c| {
            let n = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
            n(c[3]) << 24 | n(c[0].min(c[3])) << 16 | n(c[1].min(c[3])) << 8 | n(c[2].min(c[3]))
        }));
        (&self.pixels, l, a)
    }

    fn compor(&self, p: &Painter, cartao: &Cartao, cores: &Cores, canto: Pos2, agora: f32, saindo: Option<f32>) {
        let t = self.texturas.as_ref().unwrap();
        let centro = canto + Vec2::splat(CIRCULO / 2.0);

        // O círculo: aparece com um pulo e, no fim, encolhe.
        let entrou = curva(parte(agora, 0.0, 420.0), SUAVE);
        let pulo = {
            let x = parte(agora, 0.0, 420.0);
            if x < 0.6 { 0.35 + (1.08 - 0.35) * curva(x / 0.6, PULO) } else { 1.08 + (1.0 - 1.08) * curva((x - 0.6) / 0.4, PULO) }
        };
        let fim = saindo.map_or(0.0, |s| curva(parte(s, 290.0, 160.0), ACELERA));
        let tamanho = pulo * (1.0 - 0.6 * fim);
        let forca = (entrou * 1.6).min(1.0) * (1.0 - fim);

        // A pílula: do tamanho do círculo até aberta.
        let aberta = match saindo {
            Some(s) => 1.0 - curva(parte(s, 100.0, 230.0), ACELERA),
            None => curva(parte(agora, 380.0, 520.0), SUAVE),
        };
        let largura = CIRCULO + (ABERTO - CIRCULO) * aberta;
        let pilula = Rect::from_min_size(canto, vec2(largura, CIRCULO));
        if aberta > 0.001 {
            p.rect(pilula, 36, com(ESCURO, 0.94), Stroke::new(1.0, com(Color32::WHITE, 0.08)), StrokeKind::Inside);
        }

        // Os textos entram um depois do outro, vindos da direita.
        let sumindo = saindo.map_or(1.0, |s| 1.0 - curva(parte(s, 0.0, 140.0), ACELERA));
        let texto = |atraso: f32| {
            let q = curva(parte(agora, atraso, 360.0), SUAVE);
            (14.0 * (1.0 - q), q * sumindo)
        };
        let dentro = p.with_clip_rect(Rect::from_min_max(pilula.min, pos2(pilula.right() - 6.0, pilula.bottom())));
        let mut direita = canto.x + ABERTO - 14.0;
        if let Some(xp) = cartao.xp {
            let (anda, some) = texto(860.0);
            let cor = com(cores.destaque, some);
            let g = p.layout_no_wrap(format!("{xp} XP"), negrito(12.0), cor);
            let caixa = Rect::from_min_max(pos2(direita - g.size().x - 34.0, centro.y - 11.0), pos2(direita, centro.y + 11.0));
            let q = caixa.translate(vec2(anda, 0.0));
            dentro.rect_filled(q, 11, com(Color32::WHITE, 0.08 * some));
            dentro.image(t.medalha.id(), Rect::from_center_size(q.left_center() + vec2(15.0, 0.0), Vec2::splat(14.0)), INTEIRA, cor);
            dentro.galley(pos2(q.left() + 26.0, centro.y - g.size().y / 2.0), g, cor);
            direita = caixa.left() - 10.0;
        }
        let esquerda = canto.x + CIRCULO + 12.0;
        let montar = |partes: Vec<(String, TextFormat)>, largura: f32| {
            let mut job = LayoutJob::default();
            for (texto, formato) in partes {
                job.append(&tema::tr(&texto), 0.0, formato);
            }
            job.wrap = egui::text::TextWrapping { max_width: largura, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
            p.layout_job(job)
        };
        let alto = match cartao.tipo {
            // Com a raridade ao lado, o nome inteiro não cabe.
            Tipo::Conquista if cartao.raridade.is_some() => "Conquista",
            Tipo::Conquista => "Conquista desbloqueada",
            Tipo::Platina => "Platina conquistada",
            Tipo::Nivel => "Subiu de nível",
            Tipo::Reiniciar => "Reinicie o jogo",
        };
        let ((anda1, some1), (anda2, some2), (anda3, some3)) = (texto(620.0), texto(700.0), texto(780.0));
        let miudo = |cor: Color32| TextFormat { font_id: negrito(10.5), color: com(cor, some1), extra_letter_spacing: 0.5, ..Default::default() };
        let mut partes = vec![(alto.to_uppercase(), miudo(cores.destaque))];
        if let Some((faixa, rotulo)) = &cartao.raridade {
            partes.push((format!(" · {}", rotulo.trim_end_matches(" dos jogadores").to_uppercase()), miudo(cor_da_faixa(faixa))));
        }
        let cabe = direita - esquerda;
        let olho = if cartao.oculta { 18.0 } else { 0.0 };
        let simples = |texto: &str, letra, cor: Color32| vec![(texto.replace('\n', " "), TextFormat { font_id: letra, color: cor, ..Default::default() })];
        let g1 = montar(partes, cabe);
        let g2 = montar(simples(&cartao.titulo, negrito(14.0), com(Color32::WHITE, some2)), cabe - olho);
        let g3 = (!cartao.texto.is_empty()).then(|| montar(simples(&cartao.texto, corpo(12.0), com(Color32::from_rgb(0xb9, 0xc6, 0xc1), some3)), cabe));
        let total = g1.size().y + 1.0 + g2.size().y + g3.as_ref().map_or(0.0, |g| 1.0 + g.size().y);
        let mut y = centro.y - total / 2.0;
        let (a1, a2) = (g1.size().y + 1.0, g2.size().y + 1.0);
        dentro.galley(pos2(esquerda + anda1, y), g1, Color32::WHITE);
        y += a1;
        if cartao.oculta {
            dentro.image(t.olho.id(), Rect::from_center_size(pos2(esquerda + 7.0 + anda2, y + (a2 - 1.0) / 2.0), Vec2::splat(14.0)), INTEIRA, com(Color32::WHITE, 0.6 * some2));
        }
        dentro.galley(pos2(esquerda + olho + anda2, y), g2, Color32::WHITE);
        y += a2;
        if let Some(g3) = g3 {
            dentro.galley(pos2(esquerda + anda3, y), g3, Color32::WHITE);
        }

        // Por cima da pílula: a sombra colorida, o contorno escuro e o círculo.
        let raio = CIRCULO / 2.0 * tamanho;
        let q = Rect::from_center_size(centro, Vec2::splat(raio * 2.0));
        let luz = epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: com(cores.brilho, 0.55 * forca) };
        p.add(luz.as_shape(q, CornerRadius::same(raio as u8)));
        p.circle_filled(centro, raio + 3.0 * tamanho, com(ESCURO, 0.94 * forca));
        p.image(t.circulo.id(), q, INTEIRA, com(Color32::WHITE, forca));

        // O anel de luz que se abre em volta.
        let anel = parte(agora, 120.0, 720.0);
        if saindo.is_none() && anel > 0.0 && anel < 1.0 {
            let e = curva(anel, FREIA);
            let abre = 0.85 + (1.75 - 0.85) * e;
            p.circle_stroke(centro, (CIRCULO / 2.0 - 1.0) * abre, Stroke::new(2.0 * abre, com(cores.destaque, 0.85 * (1.0 - e))));
        }

        // O troféu gira e vira o ícone da conquista.
        let virada = if t.icone.is_none() { 0.0 } else if saindo.is_some() { 1.0 } else { curva(parte(agora, 1050.0, 520.0), SUAVE) };
        let fino = (virada * std::f32::consts::PI).cos();
        let (textura, lado) = match &t.icone {
            Some(i) if fino < 0.0 => (i, CIRCULO - 12.0),
            _ => (&t.trofeu, 34.0),
        };
        let q = Rect::from_center_size(centro, vec2(lado * fino.abs(), lado) * tamanho);
        p.add(Shape::image(textura.id(), q, INTEIRA, com(Color32::WHITE, forca)));
    }
}

/// O brilho que atravessa a pílula. Só clareia o que já está pintado; o círculo fica por cima.
fn reflexo(tela: &mut [[f32; 4]], largura: usize, canto: Pos2, escala: f32, x: f32) {
    let centro = canto + Vec2::splat(CIRCULO / 2.0);
    let inclina = 20f32.to_radians().tan();
    for (i, c) in tela.iter_mut().enumerate() {
        let ponto = pos2(((i % largura) as f32 + 0.5) / escala, ((i / largura) as f32 + 0.5) / escala);
        if c[3] < 0.5 || (ponto - centro).length() < CIRCULO / 2.0 + 3.0 || (ponto.y - centro.y).abs() > CIRCULO / 2.0 {
            continue;
        }
        let dentro = (ponto.x - canto.x + (ponto.y - centro.y) * inclina - x) / 36.0;
        if (0.0..1.0).contains(&dentro) {
            let luz = 0.22 * (1.0 - (dentro * 2.0 - 1.0).abs()) * c[3];
            for v in &mut c[..3] {
                *v += luz * (1.0 - *v);
            }
        }
    }
}

/// Pinta os triângulos. As beiradas suaves já vêm prontas do egui.
fn pintar(tela: &mut [[f32; 4]], l: i32, a: i32, malha: &Mesh, textura: &ColorImage, recorte: Rect, escala: f32) {
    const PASSO: f32 = 256.0;
    let corte = [
        ((recorte.min.x * escala).round() as i32).clamp(0, l),
        ((recorte.min.y * escala).round() as i32).clamp(0, a),
        ((recorte.max.x * escala).round() as i32).clamp(0, l),
        ((recorte.max.y * escala).round() as i32).clamp(0, a),
    ];
    let [tl, ta] = textura.resolution();
    let pontos = textura.pixels();
    let amostra = |u: f32, v: f32| -> [f32; 4] {
        let (x, y) = ((u * tl as f32 - 0.5).clamp(0.0, (tl - 1) as f32), (v * ta as f32 - 0.5).clamp(0.0, (ta - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (x1, y1) = ((x0 + 1).min(tl - 1), (y0 + 1).min(ta - 1));
        let ponto = |x: usize, y: usize| pontos[y * tl + x].to_array();
        let (p00, p10, p01, p11) = (ponto(x0, y0), ponto(x1, y0), ponto(x0, y1), ponto(x1, y1));
        std::array::from_fn(|i| {
            let cima = p00[i] as f32 * (1.0 - fx) + p10[i] as f32 * fx;
            let baixo = p01[i] as f32 * (1.0 - fx) + p11[i] as f32 * fx;
            (cima * (1.0 - fy) + baixo * fy) / 255.0
        })
    };
    for tri in malha.indices.chunks_exact(3) {
        let mut v = [0, 1, 2].map(|i| malha.vertices[tri[i] as usize]);
        let fixo = |p: Pos2| ((p.x * escala * PASSO).round() as i64, (p.y * escala * PASSO).round() as i64);
        let mut q = v.map(|v| fixo(v.pos));
        let area = |a: (i64, i64), b: (i64, i64), c: (i64, i64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        let mut dobro = area(q[0], q[1], q[2]);
        if dobro == 0 {
            continue;
        }
        if dobro < 0 {
            v.swap(1, 2);
            q.swap(1, 2);
            dobro = -dobro;
        }
        // Um ponto bem na divisa pertence a um triângulo só.
        let divisa = |a: (i64, i64), b: (i64, i64)| if (a.1 == b.1 && b.0 > a.0) || b.1 < a.1 { 0 } else { -1 };
        let folga = [divisa(q[1], q[2]), divisa(q[2], q[0]), divisa(q[0], q[1])];
        let menor = |f: fn(&(i64, i64)) -> i64| q.iter().map(f).min().unwrap().div_euclid(PASSO as i64) as i32;
        let maior = |f: fn(&(i64, i64)) -> i64| q.iter().map(f).max().unwrap().div_euclid(PASSO as i64) as i32 + 1;
        let cores = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
        for y in menor(|p| p.1).max(corte[1])..maior(|p| p.1).min(corte[3]) {
            for x in menor(|p| p.0).max(corte[0])..maior(|p| p.0).min(corte[2]) {
                let aqui = (x as i64 * 256 + 128, y as i64 * 256 + 128);
                let w = [area(q[1], q[2], aqui), area(q[2], q[0], aqui), area(q[0], q[1], aqui)];
                if (0..3).any(|i| w[i] + folga[i] < 0) {
                    continue;
                }
                let w = w.map(|w| w as f32 / dobro as f32);
                let mistura = |f: &dyn Fn(usize) -> f32| w[0] * f(0) + w[1] * f(1) + w[2] * f(2);
                let t = amostra(mistura(&|i| v[i].uv.x), mistura(&|i| v[i].uv.y));
                let destino = &mut tela[(y * l + x) as usize];
                let forca = mistura(&|i| cores[i][3]) * t[3];
                for k in 0..3 {
                    destino[k] = mistura(&|i| cores[i][k]) * t[k] + destino[k] * (1.0 - forca);
                }
                destino[3] = forca + destino[3] * (1.0 - forca);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Com MEDUSA_AVISOS=<pasta>, guarda os quadros para olhar.
    #[test]
    fn desenha_todos_os_momentos() {
        let pasta = std::env::var("MEDUSA_AVISOS").ok();
        let mut comum = Cartao::novo(Tipo::Conquista, "Esta é uma notificação de teste", "Bem legal, né?");
        comum.raridade = Some(("incomum".into(), "Incomum · 34% dos jogadores".into()));
        comum.xp = Some(18);
        let mut rara = Cartao::novo(Tipo::Conquista, "Um nome de conquista comprido demais para caber na linha", "E uma descrição que também não cabe de jeito nenhum aqui dentro");
        (rara.rara, rara.oculta, rara.xp) = (true, true, Some(245));
        rara.raridade = Some(("mitica".into(), "Mítica · 0,5% dos jogadores".into()));
        rara.icone = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/recursos/icone.png").into());
        let mut platina = Cartao::novo(Tipo::Platina, "Resident Evil 2 platinado", "Todas as 42 conquistas");
        platina.xp = Some(980);
        let nivel = Cartao::novo(Tipo::Nivel, "Nível 5", "Você subiu de nível na Medusa");
        for (n, cartao) in [comum, rara, platina, nivel].iter().enumerate() {
            for escala in [1.0, 1.25, 2.0] {
                let mut pincel = Pincel::novo(cartao);
                for (agora, saindo) in [(0.0, None), (150.0, None), (450.0, None), (700.0, None), (1200.0, None), (1700.0, None), (4000.0, None), (5200.0, Some(200.0)), (5350.0, Some(350.0))] {
                    let (pixels, l, a) = pincel.quadro(cartao, Lugar { coluna: 0, embaixo: n % 2 == 1 }, escala, agora, saindo);
                    assert_eq!(pixels.len(), (l * a) as usize);
                    assert!(pixels.iter().all(|p| (0..3).all(|c| (p >> (8 * c)) & 255 <= p >> 24)), "cor mais forte que a transparência");
                    let pintados = pixels.iter().filter(|p| *p >> 24 > 200).count() as f32 / (escala * escala);
                    if agora == 4000.0 {
                        assert!(pintados > 25_000.0 && pintados < 29_000.0, "{pintados}");
                    }
                    if let Some(pasta) = &pasta {
                        let bytes = pixels.iter().flat_map(|p| {
                            let v = |c: u32| (((p >> c) & 255) + 90 * (255 - (p >> 24)) / 255) as u8;
                            [v(16), v(8), v(0)]
                        });
                        image::RgbImage::from_raw(l, a, bytes.collect()).unwrap().save(format!("{pasta}/{n}-{escala}-{agora:04}.png")).unwrap();
                    }
                }
            }
        }
    }
}
