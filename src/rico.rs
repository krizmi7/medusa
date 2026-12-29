//! Textos da loja (HTML) com títulos, negrito, listas e imagens.

use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Galley, Pos2, Rect, Vec2};
use egui::text::{LayoutJob, TextFormat};

use crate::dados::trocar_codigos;
use crate::imagens::Foto;
use crate::tema::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Pedaco {
    texto: String,
    forte: bool,
    elo: bool,
    /// Dentro de um parágrafo as linhas são mais juntas.
    junto: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bloco {
    Titulo(u8, String),
    Linha(Vec<Pedaco>),
    /// Um ponto de lista e a profundidade dele.
    Item(u8, Vec<Pedaco>),
    Imagem(String),
    Vazia,
}

/// O valor de um atributo: src="…".
fn atributo(marca: &str, nome: &str) -> Option<String> {
    let baixa = marca.to_ascii_lowercase();
    let mut desde = 0;
    while let Some(i) = baixa[desde..].find(nome) {
        let i = desde + i;
        let depois = &marca[i + nome.len()..];
        let antes_ok = i == 0 || baixa.as_bytes()[i - 1].is_ascii_whitespace();
        if let (true, Some(resto)) = (antes_ok, depois.trim_start().strip_prefix('=')) {
            let resto = resto.trim_start();
            let valor = match resto.chars().next() {
                Some(a @ ('"' | '\'')) => resto[1..].split(a).next().unwrap_or(""),
                _ => resto.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
            };
            return Some(trocar_codigos(valor));
        }
        desde = i + nome.len();
    }
    None
}

#[derive(Default)]
struct Leitor {
    blocos: Vec<Bloco>,
    linha: Vec<Pedaco>,
    forte: u32,
    elo: u32,
    titulo: u8,
    listas: u8,
    no_item: bool,
    junto: bool,
}

impl Leitor {
    fn texto(&mut self, texto: &str) {
        for letra in trocar_codigos(texto).chars() {
            let letra = if letra.is_whitespace() { ' ' } else { letra };
            let fim_com_espaco = self.linha.last().is_none_or(|p| p.texto.ends_with(' '));
            if letra == ' ' && fim_com_espaco {
                continue;
            }
            let (forte, elo) = (self.forte > 0, self.elo > 0);
            match self.linha.last_mut().filter(|p| p.forte == forte && p.elo == elo) {
                Some(p) => p.texto.push(letra),
                None => self.linha.push(Pedaco { texto: letra.into(), forte, elo, junto: self.junto }),
            }
        }
    }

    /// Fecha a linha. Sem nada nela, `vazia` deixa uma linha em branco.
    fn quebrar(&mut self, vazia: bool) {
        let mut linha = std::mem::take(&mut self.linha);
        if let Some(p) = linha.last_mut() {
            p.texto.truncate(p.texto.trim_end().len());
        }
        linha.retain(|p| !p.texto.is_empty());
        if linha.is_empty() {
            let dobrada = self.blocos.iter().rev().take(2).filter(|b| **b == Bloco::Vazia).count();
            if vazia && !self.blocos.is_empty() && dobrada < 1 {
                self.blocos.push(Bloco::Vazia);
            }
            return;
        }
        self.blocos.push(if self.titulo > 0 {
            Bloco::Titulo(self.titulo, linha.into_iter().map(|p| p.texto).collect())
        } else if self.no_item {
            self.no_item = false;
            Bloco::Item(self.listas.max(1), linha)
        } else {
            Bloco::Linha(linha)
        });
    }
}

pub fn ler(html: &str) -> Vec<Bloco> {
    let mut l = Leitor::default();
    let mut resto = html;
    while let Some(abre) = resto.find('<') {
        l.texto(&resto[..abre]);
        // "a < b" é texto, não marca.
        if !resto[abre + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            l.texto("<");
            resto = &resto[abre + 1..];
            continue;
        }
        let Some(fecha) = resto[abre..].find('>') else { resto = ""; break };
        let marca = &resto[abre + 1..abre + fecha];
        let fim = marca.starts_with('/');
        let nome = marca.trim_start_matches('/').split([' ', '/', '\n']).next().unwrap_or("").to_ascii_lowercase();
        let mudar = |v: &mut u32| *v = if fim { v.saturating_sub(1) } else { *v + 1 };
        match nome.as_str() {
            "br" => l.quebrar(true),
            "p" => {
                l.quebrar(false);
                l.junto = !fim;
            }
            "div" | "tr" | "blockquote" | "table" => l.quebrar(false),
            "h1" | "h2" | "h3" | "h4" => {
                l.quebrar(false);
                l.titulo = if fim { 0 } else { nome.as_bytes()[1] - b'0' };
            }
            "ul" | "ol" => {
                l.quebrar(false);
                l.no_item = false;
                l.listas = if fim { l.listas.saturating_sub(1) } else { l.listas + 1 };
            }
            "li" => {
                l.quebrar(false);
                l.no_item = !fim;
            }
            "strong" | "b" => mudar(&mut l.forte),
            "a" => mudar(&mut l.elo),
            "img" => {
                if let Some(src) = atributo(marca, "src") {
                    l.quebrar(false);
                    l.blocos.push(Bloco::Imagem(src));
                }
            }
            // Vídeos curtos no meio do texto: a imagem de espera deles.
            "video" if !fim => {
                if let Some(src) = atributo(marca, "poster") {
                    l.quebrar(false);
                    l.blocos.push(Bloco::Imagem(src));
                }
            }
            "script" | "style" if !fim => {
                let depois = &resto[abre + fecha + 1..];
                let ate = depois.to_ascii_lowercase().find(&format!("</{nome}")).unwrap_or(depois.len());
                resto = &depois[ate..];
                continue;
            }
            _ => {}
        }
        resto = &resto[abre + fecha + 1..];
    }
    l.texto(resto);
    l.quebrar(false);
    while l.blocos.last() == Some(&Bloco::Vazia) {
        l.blocos.pop();
    }
    l.blocos
}

/// Só o texto, sem marcas.
pub fn simples(html: &str) -> String {
    ler(html)
        .iter()
        .filter_map(|b| match b {
            Bloco::Titulo(_, t) => Some(t.clone()),
            Bloco::Linha(l) | Bloco::Item(_, l) => Some(l.iter().map(|p| p.texto.as_str()).collect()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Só o texto de uma linha.
pub fn texto_de(linha: &[Pedaco]) -> String {
    linha.iter().map(|p| p.texto.as_str()).collect()
}

enum Peca {
    Texto(f32, Arc<Galley>, bool),
    Imagem(egui::TextureId, Vec2, f32),
}

/// Um texto já no tamanho em que vai aparecer.
pub struct Montado {
    pecas: Vec<(f32, f32, Peca)>,
    pub altura: f32,
}

pub fn montar(kit: &mut Kit, p: &egui::Painter, blocos: &[Bloco], largura: f32, tamanho: f32) -> Montado {
    let mut pecas = Vec::new();
    let mut y = 0.0;
    let juntar = |linha: &[Pedaco], l: f32| {
        let mut trabalho = LayoutJob::default();
        for pedaco in linha {
            let cor = if pedaco.elo { VERDE } else { TEXTO_SUAVE };
            let altura = (tamanho * if pedaco.junto { 1.4286 } else { 1.7 }).floor();
            let letra = if pedaco.forte { negrito(tamanho) } else { corpo(tamanho) };
            trabalho.append(&pedaco.texto, 0.0, TextFormat { font_id: letra, color: cor, line_height: Some(altura), valign: egui::Align::Center, ..Default::default() });
        }
        trabalho.wrap.max_width = l;
        p.layout_job(trabalho)
    };
    let mut em_lista = false;
    for bloco in blocos {
        let item = matches!(bloco, Bloco::Item(..));
        if item != em_lista {
            em_lista = item;
            y += if pecas.is_empty() { 0.0 } else { 10.0 };
        }
        match bloco {
            Bloco::Vazia => y += (tamanho * 1.7).floor(),
            Bloco::Titulo(nivel, texto) => {
                let letra = match nivel {
                    1 => tamanho * 1.8,
                    2 => tamanho * 1.5,
                    3 => tamanho * 1.17,
                    _ => tamanho,
                };
                y += 16.0;
                let mut trabalho = LayoutJob::default();
                trabalho.append(texto, 0.0, TextFormat { font_id: titulo(letra), color: TEXTO, line_height: Some((letra * 1.7).floor()), valign: egui::Align::Center, ..Default::default() });
                trabalho.wrap.max_width = largura;
                let g = p.layout_job(trabalho);
                let a = g.size().y;
                pecas.push((y, a, Peca::Texto(0.0, g, false)));
                y += a + 16.0;
            }
            Bloco::Linha(linha) => {
                let g = juntar(linha, largura);
                let a = g.size().y;
                pecas.push((y, a, Peca::Texto(0.0, g, false)));
                y += a;
            }
            Bloco::Item(nivel, linha) => {
                let recuo = 40.0 * *nivel as f32;
                let g = juntar(linha, largura - recuo);
                let a = g.size().y;
                pecas.push((y, a, Peca::Texto(recuo, g, true)));
                y += a;
            }
            Bloco::Imagem(origem) => match kit.imagens.inteira(&kit.tela.clone(), origem, vec2(largura, 1400.0)) {
                Foto::Pronta(id, medida, quanto) => {
                    let escala = (largura / medida.x).min(1.0 / p.pixels_per_point().min(1.0)).min(1.0);
                    let medida = medida * escala;
                    y += 8.0;
                    pecas.push((y, medida.y, Peca::Imagem(id, medida, quanto)));
                    y += medida.y + 24.0;
                }
                Foto::Carregando => y += 220.0,
                Foto::Falhou => {}
            },
        }
    }
    Montado { pecas, altura: y }
}

impl Montado {
    pub fn desenhar(self, p: &egui::Painter, canto: Pos2) {
        let visivel = p.clip_rect();
        for (y, altura, peca) in self.pecas {
            let y = canto.y + y;
            if y > visivel.bottom() || y + altura < visivel.top() {
                continue;
            }
            match peca {
                Peca::Texto(recuo, g, ponto) => {
                    if ponto {
                        let linha = g.rows.first().map_or(altura, |r| r.rect().height());
                        p.circle_filled(pos2(canto.x + recuo - 15.0, y + linha / 2.0 + 1.0), 2.5, TEXTO_SUAVE);
                    }
                    p.galley(pos2(canto.x + recuo, y), g, TEXTO_SUAVE);
                }
                Peca::Imagem(id, medida, quanto) => {
                    let lugar = Rect::from_min_size(pos2(canto.x, y), medida);
                    p.add(egui::epaint::RectShape::filled(lugar, 8, com(Color32::WHITE, quanto)).with_texture(id, INTEIRA));
                }
            }
        }
        let _ = Align2::LEFT_TOP;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_html() {
        let b = ler("<h2 class=\"bb_tag\">A história</h2><p>Um <strong>jogo</strong><br><br>muito &amp; bom</p><ul><li>Item 1<br></li><li><b>Item</b> 2</li></ul><img src=\"https://x/y.jpg?a=1&amp;b=2\" >");
        assert_eq!(b[0], Bloco::Titulo(2, "A história".into()));
        assert!(matches!(&b[1], Bloco::Linha(l) if l.len() == 2 && l[1].forte && l[1].texto == "jogo"));
        assert_eq!(b[2], Bloco::Vazia);
        assert!(matches!(&b[4], Bloco::Item(1, l) if l[0].texto == "Item 1"));
        assert!(matches!(&b[5], Bloco::Item(1, l) if l[0].forte));
        assert_eq!(b[6], Bloco::Imagem("https://x/y.jpg?a=1&b=2".into()));
        assert_eq!(b.len(), 7);
        assert_eq!(simples("a < b"), "a < b");
        assert_eq!(simples("<strong>Mínimos:</strong><br><ul><li>8 GB</li></ul>"), "Mínimos:\n8 GB");
    }
}
