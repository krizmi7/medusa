//! A arte do jogo virada pedra: a serpente devolve a cor dela conforme o download avança.

use eframe::egui::epaint::{Mesh, PathShape, PathStroke, Vertex};
use eframe::egui::emath::Rot2;
use eframe::egui::{vec2, Color32, Pos2, Rect, Shape, Stroke, TextureId, Vec2};

use super::*;
use crate::imagens::Foto;

#[derive(Clone, Copy, PartialEq)]
pub enum Situacao {
    Baixando,
    Parado,
    Extraindo,
    Erro,
}

impl Situacao {
    /// Pele e escamas.
    fn tons(self) -> (Color32, Color32) {
        match self {
            Situacao::Baixando => (Color32::from_rgb(0x0f, 0x5c, 0x43), VERDE),
            Situacao::Extraindo => (Color32::from_rgb(0x6b, 0x4a, 0x12), LARANJA),
            Situacao::Parado => (Color32::from_rgb(0x39, 0x42, 0x3e), TEXTO_FRACO),
            Situacao::Erro => (Color32::from_rgb(0x5e, 0x1f, 0x2a), PERIGO),
        }
    }
}

struct Lasca {
    onde: Vec2,
    vai: Vec2,
    tamanho: f32,
    giro: f32,
    vida: f32,
    faisca: bool,
}

#[derive(Default)]
pub struct Serpente {
    lascas: Vec<Lasca>,
    /// O progresso mostrado, que persegue o de verdade.
    mostrado: Option<f32>,
    ultimo: f64,
    sorte: u64,
    /// Rachaduras (de 0 a 1 na largura e na altura) e a grossura de cada uma.
    rachaduras: Vec<(Vec<Vec2>, f32)>,
}

/// Sorteio com semente: as rachaduras ficam no mesmo lugar toda vez.
fn sortear(estado: &mut u64) -> f32 {
    *estado = (*estado * 1_664_525 + 1_013_904_223) % 4_294_967_296;
    *estado as f32 / 4_294_967_296.0
}

fn rachar(proporcao: f32) -> Vec<(Vec<Vec2>, f32)> {
    let mut s = 7;
    (0..15)
        .map(|_| {
            // Em alturas da cena, para as linhas não esticarem.
            let mut x = sortear(&mut s) * proporcao;
            let mut y = sortear(&mut s) * 0.3;
            let mut angulo = std::f32::consts::FRAC_PI_2 + (sortear(&mut s) - 0.5) * 1.6;
            let mut pontos = vec![vec2(x, y)];
            let mut passo = 0.0;
            while passo < 9.0 + sortear(&mut s) * 12.0 {
                angulo += (sortear(&mut s) - 0.5) * 1.1;
                let l = 0.02 + sortear(&mut s) * 0.05;
                x += angulo.cos() * l;
                y += angulo.sin() * l;
                pontos.push(vec2(x, y));
                passo += 1.0;
            }
            (pontos, 0.8 + sortear(&mut s) * 1.8)
        })
        .collect()
}

/// Onde a serpente está nesta altura da cena.
fn borda(medida: Vec2, progresso: f32, y: f32, tempo: f32) -> f32 {
    // Perto de 0% e de 100% ela fica quase reta, para não sair da tela.
    let espaco = 1.0f32.min(progresso * 14.0).min((1.0 - progresso) * 14.0);
    let onda = medida.x * (0.006 + 0.012 * espaco);
    let volta = y / medida.y;
    medida.x * (0.012 + progresso * 0.976) + (volta * 9.0 + tempo * 1.1).sin() * onda + (volta * 21.0 - tempo * 0.7).sin() * onda * 0.32
}

impl Serpente {
    pub fn desenhar(&mut self, kit: &mut Kit, p: &egui::Painter, q: Rect, arte: &str, progresso: f32, situacao: Situacao) {
        let tela = p.ctx().clone();
        let anda = matches!(situacao, Situacao::Baixando | Situacao::Extraindo);
        let (tempo, focada) = tela.input(|i| (i.time, i.focused));
        // Com um jogo por cima, a cena quase não gasta nada.
        let vivo = anda && focada;
        let dt = (tempo - self.ultimo).clamp(0.0, 0.1) as f32;
        self.ultimo = tempo;
        let progresso = progresso.clamp(0.0, 1.0);
        let mostrado = match self.mostrado {
            Some(m) if vivo => m + (progresso - m) * (dt * 2.5).min(1.0),
            _ => progresso,
        };
        self.mostrado = Some(mostrado);
        let agora = if anda { (tempo % 100_000.0) as f32 } else { 0.0 };
        if anda {
            tela.request_repaint_after(Duration::from_millis(if vivo { 33 } else { 1000 }));
        }
        let medida = q.size();
        let u = medida.y / 550.0;
        let p = p.with_clip_rect(q.intersect(p.clip_rect()));
        let (pele, escamas) = situacao.tons();

        // A pedra, com as rachaduras.
        p.rect_filled(q, 0, Color32::from_rgb(0x2a, 0x30, 0x2d));
        kit.foto_com_corte(&p, q, 0, &format!("pedra:{arte}"), 1.0, 35);
        p.rect_filled(q, 0, Color32::from_rgba_unmultiplied(120, 130, 126, 31));
        if self.rachaduras.is_empty() {
            self.rachaduras = rachar(medida.x / medida.y);
        }
        let fino = medida.x / 1600.0;
        for (pontos, grossura) in &self.rachaduras {
            let linha = |fora: f32| pontos.iter().map(|v| q.min + *v * medida.y + Vec2::splat(fora)).collect::<Vec<_>>();
            p.line(linha(0.0), Stroke::new(grossura * fino.max(0.7), Color32::from_black_alpha(153)));
            p.line(linha(1.2 * fino), Stroke::new(grossura * 0.5 * fino.max(0.7), branco(41)));
        }

        // O que já baixou, com as cores de volta.
        let passo = (6.0 * u).max(4.0);
        let n = (medida.y / passo).ceil() as usize + 1;
        let alturas: Vec<f32> = (0..=n).map(|i| i as f32 * passo).collect();
        let bordas: Vec<f32> = alturas.iter().map(|y| borda(medida, mostrado, *y, agora)).collect();
        let forca = if anda { 1.0 } else { 0.7 };
        let faixa = |textura: TextureId, uv: Option<Rect>, esquerda: &dyn Fn(usize) -> f32, direita: &dyn Fn(usize) -> f32, cor: Color32| {
            let mut m = Mesh::with_texture(textura);
            for (i, y) in alturas.iter().enumerate() {
                for x in [esquerda(i), direita(i)] {
                    let parte = vec2(x / medida.x, y / medida.y);
                    let uv = uv.map_or(eframe::egui::epaint::WHITE_UV, |r| r.min + parte * r.size());
                    m.vertices.push(Vertex { pos: q.min + vec2(x, *y), uv, color: cor });
                }
                if i > 0 {
                    let b = (i as u32 - 1) * 2;
                    m.indices.extend([b, b + 1, b + 2, b + 1, b + 3, b + 2]);
                }
            }
            p.add(Shape::mesh(m));
        };
        match kit.imagens.pegar_com_corte(&tela, arte, medida, 35) {
            Foto::Pronta(id, imagem, quanto) => faixa(id, Some(cobrir(imagem, medida)), &|_| 0.0, &|i| bordas[i], com(Color32::WHITE, quanto * forca)),
            _ if arte.is_empty() => faixa(TextureId::default(), None, &|_| 0.0, &|i| bordas[i], com(Color32::from_rgb(0x0f, 0x5c, 0x43), forca)),
            _ => {}
        }

        // O brilho soma luz por cima: a cor vai sem opacidade nenhuma.
        for (largura, luz) in [(70.0, 0.05), (38.0, 0.08), (16.0, 0.16)] {
            let luz = if anda { luz } else { luz / 2.0 };
            let c = |v: u8| (v as f32 * luz) as u8;
            let cor = Color32::from_rgba_premultiplied(c(escamas.r()), c(escamas.g()), c(escamas.b()), 0);
            let meia = largura * u / 2.0;
            faixa(TextureId::default(), None, &|i| bordas[i] - meia, &|i| bordas[i] + meia, cor);
        }
        let caminho: Vec<Pos2> = alturas.iter().zip(&bordas).map(|(y, x)| q.min + vec2(*x, *y)).collect();
        p.line(caminho, Stroke::new(2.0 * u, com(escamas, 0.8)));

        self.andar_lascas(medida, mostrado, agora, dt, vivo);
        for l in &self.lascas {
            let c = q.min + l.onde;
            if l.faisca {
                p.circle_filled(c, l.tamanho * u, com(escamas, l.vida));
            } else {
                let r = Rot2::from_angle(l.giro);
                let pontos = [vec2(-1.0, 0.6), vec2(0.0, -1.0), vec2(1.0, 0.4)].map(|v| c + r * (v * l.tamanho * u));
                p.add(Shape::convex_polygon(pontos.to_vec(), com(Color32::from_rgb(0x87, 0x91, 0x8d), l.vida), Stroke::NONE));
            }
        }

        // Corpo: sombra, pele e as escamas, que andam como se ela rastejasse.
        let topo = medida.y * (0.3 + (agora * 0.5).sin() * 0.03);
        let onde = |y: f32| q.min + vec2(borda(medida, mostrado, y, agora), y);
        let corpo: Vec<Pos2> = std::iter::successors(Some(topo), |y| Some(y + passo)).take_while(|y| *y < medida.y + 2.0 * passo).map(onde).collect();
        p.line(corpo.clone(), Stroke::new(19.0 * u, Color32::from_black_alpha(115)));
        p.line(corpo.clone(), Stroke::new(14.0 * u, pele));
        let ciclo = 11.0 * u;
        let mut resto = -((agora * 26.0 * u) % ciclo);
        for par in corpo.windows(2) {
            let v = par[1] - par[0];
            let l = v.length();
            let mut s = resto;
            while s < l {
                let (a, b) = (s.max(0.0), (s + 5.0 * u).min(l));
                if b > a {
                    p.line_segment([par[0] + v * (a / l), par[0] + v * (b / l)], Stroke::new(9.0 * u, escamas));
                }
                s += ciclo;
            }
            resto = s - ciclo - l;
        }

        // Cabeça, na direção do corpo.
        let cabeca = onde(topo);
        let nuca = onde(topo + 14.0 * u);
        let r = Rot2::from_angle((cabeca.x - nuca.x).atan2(14.0 * u));
        let ponto = |x: f32, y: f32| cabeca + r * (vec2(x, y) * u);
        if situacao == Situacao::Baixando && agora % 2.6 < 0.5 {
            let lingua = Stroke::new(2.0 * u, PERIGO);
            p.line(vec![ponto(0.0, -18.0), ponto(0.0, -29.0), ponto(-4.0, -35.0)], lingua);
            p.line_segment([ponto(0.0, -29.0), ponto(4.0, -35.0)], lingua);
        }
        let curva = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
            (0..12).map(move |i| {
                let t = i as f32 / 12.0;
                let s = 1.0 - t;
                a * s.powi(3) + b * 3.0 * s * s * t + c * 3.0 * s * t * t + d * t.powi(3)
            })
        };
        let forma = curva(vec2(0.0, -21.0), vec2(13.0, -17.0), vec2(14.0, 2.0), vec2(6.0, 9.0)).chain(curva(vec2(6.0, 9.0), vec2(2.0, 9.0), vec2(-2.0, 9.0), vec2(-6.0, 9.0))).chain(curva(vec2(-6.0, 9.0), vec2(-14.0, 2.0), vec2(-13.0, -17.0), vec2(0.0, -21.0)));
        p.add(PathShape { points: forma.map(|v| ponto(v.x, v.y)).collect(), closed: true, fill: escamas, stroke: PathStroke::NONE });
        for lado in [-1.0f32, 1.0] {
            let gira = Rot2::from_angle(lado * 0.35);
            let olho = (0..16).map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let v = vec2(lado * 6.0, -7.0) + gira * vec2(a.cos() * 1.7, a.sin() * 3.6);
                ponto(v.x, v.y)
            });
            p.add(Shape::convex_polygon(olho.collect(), FUNDO, Stroke::NONE));
        }
    }

    fn andar_lascas(&mut self, medida: Vec2, progresso: f32, tempo: f32, dt: f32, vivo: bool) {
        self.sorte = self.sorte.wrapping_add((tempo * 1000.0) as u64) % 4_294_967_296;
        let mut n = || sortear(&mut self.sorte);
        if vivo && self.lascas.len() < 46 && n() < dt * 26.0 {
            let y = n() * medida.y;
            let faisca = n() < 0.45;
            self.lascas.push(Lasca {
                onde: vec2(borda(medida, progresso, y, tempo), y),
                vai: vec2(if faisca { -20.0 } else { 26.0 } + n() * 44.0, if faisca { -20.0 - n() * 40.0 } else { -30.0 + n() * 20.0 }),
                tamanho: if faisca { 1.0 + n() * 1.6 } else { 2.0 + n() * 4.5 },
                giro: n() * 6.0,
                vida: 1.0,
                faisca,
            });
        }
        for l in &mut self.lascas {
            l.onde += l.vai * dt;
            if !l.faisca {
                l.vai.y += 190.0 * dt;
            }
            l.giro += dt * 4.0;
            l.vida -= dt * if l.faisca { 0.6 } else { 0.8 };
        }
        self.lascas.retain(|l| l.vida > 0.0 && l.onde.y < medida.y + 10.0);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn serpente_fica_dentro_da_cena() {
        let m = vec2(1600.0, 550.0);
        for parte in [0.0, 0.01, 0.5, 0.99, 1.0] {
            for y in 0..55 {
                let x = borda(m, parte, y as f32 * 10.0, 3.0);
                assert!((-5.0..=m.x + 5.0).contains(&x), "{parte} {y} {x}");
            }
        }
        assert_eq!(rachar(3.0).len(), 15);
        assert!(rachar(3.0).iter().all(|r| r.0.len() > 8));
    }
}
