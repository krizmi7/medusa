//! Peças que as páginas da tela cheia usam.

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};

use super::*;
use crate::controle::{marca, tem, Marca};
use crate::dados::Jogo;
use crate::imagens::Foto;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Botao {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    Menu,
}

impl Botao {
    pub fn redondo(self) -> bool {
        matches!(self, Botao::A | Botao::B | Botao::X | Botao::Y | Botao::Menu)
    }

    /// O nome no controle ligado (pela posição do botão), ou a tecla quando não há nenhum.
    pub fn nome(self) -> &'static str {
        let qual = self as usize;
        let nomes = if !tem() {
            ["Enter", "Esc", "X", "Y", "Q", "E", "Z", "C", "M"]
        } else {
            match marca() {
                Marca::Xbox => ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "☰"],
                Marca::PlayStation => ["", "", "", "", "L1", "R1", "L2", "R2", "☰"],
                // No Nintendo, o de baixo é o B.
                Marca::Nintendo => ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "+"],
            }
        };
        nomes[qual]
    }

    /// Os botões que são um desenho, e não uma letra.
    pub fn desenho(self) -> Option<Icone> {
        if !tem() || marca() != Marca::PlayStation {
            return None;
        }
        Some(match self {
            Botao::A => Icone::PCruz,
            Botao::B => Icone::PCirculo,
            Botao::X => Icone::PQuadrado,
            Botao::Y => Icone::PTriangulo,
            _ => return None,
        })
    }
}

/// Imagens de um jogo para um espaço pequeno e largo, em ordem de preferência.
pub fn artes_largas(j: &Jogo) -> Vec<String> {
    [&j.larga, &j.heroi, &j.capa, &j.icone].into_iter().filter(|x| !x.is_empty()).cloned().collect()
}

/// Para um fundo ou uma faixa larga.
pub fn artes_de_fundo(j: &Jogo) -> Vec<String> {
    [&j.heroi, &j.larga, &j.capa].into_iter().filter(|x| !x.is_empty()).cloned().collect()
}

/// Texto grande, com a altura de linha apertada dos títulos.
pub fn titulao(p: &egui::Painter, texto: &str, tamanho: f32, largura: f32, linhas: usize, altura: f32, vao: f32) -> std::sync::Arc<egui::Galley> {
    let formato = TextFormat { font_id: titulo_forte(tamanho), color: TEXTO, extra_letter_spacing: vao, line_height: Some(tamanho * altura), ..Default::default() };
    let mut trabalho = LayoutJob::single_section(tr(texto).into_owned(), formato);
    trabalho.wrap = TextWrapping { max_width: largura, max_rows: linhas, break_anywhere: false, overflow_character: Some('…') };
    p.layout_job(trabalho)
}

/// Texto corrido com altura de linha escolhida.
pub fn paragrafo(p: &egui::Painter, texto: &str, letra: egui::FontId, cor: Color32, largura: f32, linhas: usize, altura: f32) -> std::sync::Arc<egui::Galley> {
    let tamanho = letra.size;
    let mut trabalho = LayoutJob::single_section(tr(texto).into_owned(), TextFormat { font_id: letra, color: cor, line_height: Some(tamanho * altura), ..Default::default() });
    trabalho.wrap = TextWrapping { max_width: largura, max_rows: linhas, break_anywhere: false, overflow_character: Some('…') };
    p.layout_job(trabalho)
}

/// Barra fina de progresso (0 a 1).
pub fn trilho(p: &egui::Painter, q: Rect, parte: f32, fundo: Color32, cor: Color32) {
    let raio = (q.height() / 2.0) as u8;
    p.rect_filled(q, raio, fundo);
    if parte > 0.0 {
        p.rect_filled(q.with_max_x(q.left() + (q.width() * parte.min(1.0)).max(q.height())), raio, cor);
    }
}

/// Quanto da imagem se perderia para preencher o espaço.
fn corte(imagem: f32, espaco: f32) -> f32 {
    1.0 - (imagem / espaco).min(espaco / imagem)
}

impl Kit {
    /// Arte de um jogo sem corte: se a proporção não for a do espaço, ela aparece inteira, com ela mesma desfocada
    /// atrás. `pedir` é o tamanho em que a imagem é aberta (o espaço pode estar crescendo). Falso se nenhuma abriu.
    pub fn arte(&mut self, p: &egui::Painter, q: Rect, raio: u8, origens: &[String], pedir: Vec2) -> bool {
        if !p.clip_rect().intersects(q) {
            return true;
        }
        for origem in origens {
            match self.imagens.inteira(&self.tela, origem, pedir) {
                Foto::Falhou => continue,
                Foto::Carregando => return true,
                Foto::Pronta(id, medida, quanto) => {
                    let cor = com(Color32::WHITE, quanto);
                    if corte(medida.x / medida.y, q.width() / q.height()) <= 0.06 {
                        let uv = cobrir(medida, q.size());
                        p.add(egui::epaint::RectShape::filled(q, raio, cor).with_texture(id, uv));
                    } else {
                        self.foto_borrada(p, q, raio, origem, 0.6);
                        let e = (q.width() / medida.x).min(q.height() / medida.y);
                        p.image(id, Rect::from_center_size(q.center(), medida * e), INTEIRA, cor);
                    }
                    return true;
                }
            }
        }
        false
    }
}

/// Aparência de um botão das páginas.
#[derive(Clone, Copy, PartialEq)]
pub enum Jeito {
    Principal,
    Normal,
    Perigo,
}

impl App {
    /// Botão das páginas (Jogos usa outro, maior). Devolve o lugar dele e o que aconteceu.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_botao(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, id: Id, canto: egui::Pos2, altura: f32, texto: &str, icone: Option<Icone>, jeito: Jeito, ligado: bool, grupo: u8) -> (Rect, Toque) {
        let l = largura_do_botao(ui.painter(), m, altura, texto, icone.is_some()) + if tv.pagina_de_jogo() && !texto.is_empty() { medir(ui.painter(), texto, forte(2.0 * m.px)).x } else { 0.0 };
        let q = Rect::from_min_size(canto, vec2(l, altura));
        self.tv_botao_em(ui, tv, m, id, q, texto, icone, jeito, ligado, grupo)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_botao_em(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, id: Id, q: Rect, texto: &str, icone: Option<Icone>, jeito: Jeito, ligado: bool, grupo: u8) -> (Rect, Toque) {
        let (d, p) = (m.d, ui.painter().clone());
        let mut t = tv.foco.peca(ui, id, q, grupo);
        let raio = (12.0 * d) as u8;
        let perto = ui.ctx().animate_bool_with_time(id.with("perto"), t.mouse && ligado, 0.2);
        let (fundo, borda, cor) = match jeito {
            Jeito::Principal => (misturar(VERDE, VERDE_FORTE, perto), NADA, VERDE_TINTA),
            Jeito::Normal => (misturar(SUPERFICIE_2, Color32::from_rgb(45, 51, 48), perto), branco(26), TEXTO_SUAVE),
            Jeito::Perigo => (com(PERIGO, 0.08 + 0.12 * perto), com(PERIGO, 0.2), PERIGO),
        };
        let forca = if ligado { 1.0 } else { 0.5 };
        p.rect(q, raio, com(fundo, forca), Stroke::new(1.0, borda), StrokeKind::Inside);
        if t.foco {
            p.rect_stroke(q.expand(3.0), raio.saturating_add(3), Stroke::new(3.0, TEXTO), StrokeKind::Outside);
        }
        let cor = com(cor, forca);
        let letra = forte(if tv.pagina_de_jogo() { 16.0 } else { 14.0 } * m.px);
        let lado = 20.0 * m.px;
        match icone {
            Some(icone) if texto.is_empty() => self.kit.icone(&p, icone, q.center(), lado, cor),
            Some(icone) => {
                self.kit.icone(&p, icone, pos2(q.left() + 16.0 * d + lado / 2.0, q.center().y), lado, cor);
                let x = q.left() + 32.0 * d + lado;
                p.vline(x, q.top() + 1.0..=q.bottom() - 1.0, Stroke::new(1.0, com(cor, 0.2 * forca)));
                escrever(&p, pos2((x + q.right()) / 2.0, q.center().y), Align2::CENTER_CENTER, texto, letra, cor);
            }
            None => {
                escrever(&p, q.center(), Align2::CENTER_CENTER, texto, letra, cor);
            }
        }
        if !ligado {
            (t.apertou, t.clicou) = (false, false);
        }
        (q, t)
    }

    /// Campo de texto. Com o controle, abre o teclado da tela. Devolve true quando a pessoa terminou (Enter ou seta).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_campo(&mut self, ui: &mut Ui, tv: &mut Tv, id: Id, q: Rect, valor: &mut String, dica: &str, letra: f32, raio: f32, grupo: u8) -> bool {
        self.tv_campo_com(ui, tv, id, q, valor, dica, letra, raio, grupo, false)
    }

    /// `secreto`: o que se escreve aparece como pontos, sem a lupa.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_campo_com(&mut self, ui: &mut Ui, tv: &mut Tv, id: Id, q: Rect, valor: &mut String, dica: &str, letra: f32, raio: f32, grupo: u8, secreto: bool) -> bool {
        let p = ui.painter().clone();
        let t = tv.foco.peca(ui, id, q, grupo);
        let interno = id.with("campo");
        if t.tocou() && tv.foco.escrevendo != Some(id) {
            tv.foco.escrevendo = Some(id);
            ui.memory_mut(|x| x.request_focus(interno));
            if t.apertou && tv.foco.t.do_controle {
                tv.teclado = Some(janelas::Teclado::default());
                tv.foco.esquecer(TECLADO);
            }
        }
        let escrevendo = tv.foco.escrevendo == Some(id);
        let cor = if escrevendo { branco(90) } else { branco(26) };
        p.rect(q, raio as u8, Color32::from_rgb(9, 12, 11), Stroke::new(1.0, cor), StrokeKind::Inside);
        if t.foco && !escrevendo {
            p.rect_stroke(q.expand(2.0), raio as u8 + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let recuo = letra * 0.62;
        if !secreto {
            self.kit.icone(&p, Icone::PLupa, pos2(q.left() + recuo + letra * 0.6, q.center().y), letra * 1.35, TEXTO_SUAVE);
        }
        let dentro = q.with_min_x(q.left() + recuo * if secreto { 1.0 } else { 2.0 } + if secreto { 0.0 } else { letra * 1.0 }).with_max_x(q.right() - recuo);
        let campo = egui::TextEdit::singleline(valor)
            .id(interno)
            .font(corpo(letra))
            .text_color(TEXTO)
            .hint_text(egui::RichText::new(crate::ingles::tr(dica)).font(corpo(letra)).color(TEXTO_FRACO))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .password(secreto)
            .interactive(escrevendo);
        colocar(ui, dentro, campo);
        if !escrevendo {
            return false;
        }
        ui.memory_mut(|x| x.request_focus(interno));
        // Com o teclado da tela aberto, os botões do controle são dele; só o Enter do teclado de verdade termina.
        if tv.teclado.is_some() && (tv.foco.t.do_controle || !tv.foco.t.a) {
            return false;
        }
        let mut pronto = std::mem::take(&mut tv.foco.t.a);
        let setas = std::mem::take(&mut tv.foco.t.setas);
        pronto |= setas.iter().any(|s| matches!(s, Lado::Baixo | Lado::Cima));
        let saiu = std::mem::take(&mut tv.foco.t.b);
        if pronto || saiu {
            self.parar_de_escrever(ui, tv, interno);
        }
        pronto
    }

    fn parar_de_escrever(&mut self, ui: &Ui, tv: &mut Tv, interno: Id) {
        tv.foco.escrevendo = None;
        tv.teclado = None;
        ui.memory_mut(|x| x.surrender_focus(interno));
    }
}

pub fn largura_do_botao(p: &egui::Painter, m: &Medidas, altura: f32, texto: &str, icone: bool) -> f32 {
    if texto.is_empty() {
        return altura;
    }
    let l = medir(p, texto, forte(14.0 * m.px)).x + 32.0 * m.d;
    l + if icone { 20.0 * m.px + 32.0 * m.d } else { 0.0 }
}

impl App {
    /// Botão que abre uma lista. A escolha chega em `tv.escolha` com este nome.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_lista(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, nome: &'static str, q: Rect, icone: Option<Icone>, opcoes: &[&str], atual: usize, grupo: u8) {
        let d = m.d;
        let p = ui.painter().clone();
        let id = Id::unique(("tv-lista", nome));
        let t = tv.foco.peca(ui, id, q, grupo);
        let raio = (8.0 * d) as u8;
        p.rect(q, raio, if t.mouse { misturar(FUNDO, VERDE, 0.03) } else { FUNDO }, Stroke::new(1.0, if t.foco { VERDE } else { branco(26) }), StrokeKind::Inside);
        if t.foco {
            p.rect_stroke(q.expand(1.0), raio + 1, Stroke::new(2.0, VERDE), StrokeKind::Outside);
        }
        let mut x = q.left() + 16.0 * d;
        if let Some(icone) = icone {
            self.kit.icone(&p, icone, pos2(x + 11.0 * m.px, q.center().y), 22.0 * m.px, TEXTO_SUAVE);
            x += 22.0 * m.px + 8.0 * d;
        }
        let g = compor(&p, opcoes.get(atual).unwrap_or(&""), corpo(14.0 * m.px), TEXTO_SUAVE, q.right() - 36.0 * d - x, 1);
        p.galley(pos2(x, q.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
        self.kit.icone(&p, Icone::PBaixo, pos2(q.right() - 24.0 * d, q.center().y), 16.0 * m.px, TEXTO_SUAVE);
        if t.tocou() {
            let itens = opcoes.iter().enumerate().map(|(i, o)| janelas::Item { faz: janelas::Faz::Escolher(nome, i), nome: o.to_string(), icone: (i == atual).then_some(Icone::PVisto), perigo: false }).collect();
            janelas::abrir_menu(tv, Jogo::default(), itens, pos2(q.left(), q.bottom() + 6.0 * d), q.width().max(380.0 * m.u), atual);
        }
    }

    /// Opção de marcar, ocupando a linha toda. Devolve se foi tocada.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_caixinha(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, id: Id, q: Rect, nome: &str, marcada: bool, pode: bool, grupo: u8) -> bool {
        let d = m.d;
        let p = ui.painter().clone();
        let t = tv.foco.peca(ui, id, q, grupo);
        let raio = (8.0 * d) as u8;
        if t.foco || t.mouse {
            p.rect_filled(q, raio, SUPERFICIE_2);
        }
        if t.foco {
            p.rect_stroke(q.expand(2.0), raio + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let some = if pode { 1.0 } else { 0.5 };
        let c = Rect::from_center_size(pos2(q.left() + 8.0 * d + 8.0 * m.px, q.center().y), Vec2::splat(16.0 * m.px));
        p.rect(c, 2, if marcada { com(VERDE, some) } else { NADA }, Stroke::new(1.0, com(VERDE, some)), StrokeKind::Inside);
        if marcada {
            self.kit.icone(&p, Icone::PVisto, c.center(), 12.0 * m.px, FUNDO);
        }
        let g = compor(&p, nome, corpo(14.0 * m.px), com(TEXTO_SUAVE, some), q.right() - c.right() - 16.0 * d, 1);
        p.galley(pos2(c.right() + 8.0 * d, q.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
        t.tocou() && pode
    }

    /// Uma pasta de downloads com o espaço do disco (livre e total, em bytes).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tv_disco(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, id: Id, q: Rect, pasta: &str, espaco: Option<(f64, f64)>, escolhida: bool, com_visto: bool, grupo: u8) -> Toque {
        let d = m.d;
        let p = ui.painter().clone();
        let t = tv.foco.peca(ui, id, q, grupo);
        let raio = (8.0 * d) as u8;
        let borda = if escolhida && com_visto { VERDE } else if t.mouse { TEXTO_FRACO } else { branco(26) };
        p.rect(q, raio, if escolhida { SUPERFICIE } else { FUNDO }, Stroke::new(1.0, borda), StrokeKind::Inside);
        if t.foco {
            p.rect_stroke(q.expand(2.5), raio + 2, Stroke::new(3.0, TEXTO), StrokeKind::Outside);
        }
        let letra = |n: f32| corpo(n * m.px);
        let e = 17.0 * d;
        let mut y = q.top() + e + 9.5 * m.px;
        let nome = pasta.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(pasta);
        self.kit.icone(&p, Icone::PPasta, pos2(q.left() + e + 10.0 * m.px, y), 20.0 * m.px, TEXTO_SUAVE);
        let x = q.left() + e + 20.0 * m.px + 8.0 * d;
        let g = compor(&p, nome, medio(14.0 * m.px), TEXTO_SUAVE, q.right() - 40.0 * d - x, 1);
        p.galley(pos2(x, y - g.size().y / 2.0), g, TEXTO_SUAVE);
        if escolhida && com_visto {
            self.kit.icone(&p, Icone::VistoCheio, pos2(q.right() - 12.0 * d - 9.0 * m.px, q.top() + 12.0 * d + 9.0 * m.px), 18.0 * m.px, VERDE);
        }
        y += 19.0 * m.px + 8.0 * d;
        let g = compor(&p, pasta, letra(14.0), TEXTO_FRACO, q.width() - 2.0 * e, 1);
        p.galley(pos2(q.left() + e, y - g.size().y / 2.0), g, TEXTO_FRACO);
        y = q.bottom() - e - 9.5 * m.px;
        let (livre, total) = espaco.unwrap_or((0.0, 0.0));
        trilho(&p, Rect::from_min_max(pos2(q.left() + e, y - 9.5 * m.px - 16.0 * d), pos2(q.right() - e, y - 9.5 * m.px - 12.0 * d)), if total > 0.0 { ((total - livre) / total) as f32 } else { 0.0 }, branco(26), TEXTO_SUAVE);
        if espaco.is_some() {
            escrever(&p, pos2(q.left() + e, y), Align2::LEFT_CENTER, &format!("{} livre", crate::dados::tamanho(livre)), letra(14.0), TEXTO_SUAVE);
            escrever(&p, pos2(q.right() - e, y), Align2::RIGHT_CENTER, &format!("{} no total", crate::dados::tamanho(total)), letra(14.0), TEXTO_FRACO);
        }
        t
    }
}

/// Altura do cartão de uma pasta.
pub fn altura_do_disco(m: &Medidas) -> f32 {
    3.0 * 19.0 * m.px + (34.0 + 8.0 + 24.0 + 16.0) * m.d
}

/// Todas as pastas de download guardadas, a de agora primeiro.
pub fn pastas_de_download(preferencias: &serde_json::Value, atual: &str) -> Vec<String> {
    let guardadas = preferencias["downloadDirectories"].as_array().into_iter().flatten().filter_map(|x| x["path"].as_str());
    let mut lista: Vec<String> = Vec::new();
    for c in std::iter::once(atual).chain(guardadas) {
        if !c.is_empty() && !lista.iter().any(|l| l == c) {
            lista.push(c.into());
        }
    }
    lista
}

/// Livre e total, da resposta do motor.
pub fn ler_espaco(r: &Resposta) -> Option<(f64, f64)> {
    let v = r.valor()?;
    Some((v["free"].as_f64()?, v["size"].as_f64().or(v["total"].as_f64())?))
}

/// O reflexo de luz por cima de uma capa.
pub fn reflexo(p: &egui::Painter, q: Rect, forte: bool) {
    let e = if forte { 1.0 } else { 0.5 };
    let mut m = egui::epaint::Mesh::default();
    let claro = |a: f32| Color32::from_white_alpha((a * e * 255.0) as u8);
    for (onde, cor) in [(q.left_top(), Color32::from_black_alpha((25.0 * e) as u8)), (q.right_top(), claro(0.05)), (q.left_bottom(), claro(0.0)), (q.right_bottom(), claro(0.16))] {
        m.colored_vertex(onde, cor);
    }
    m.indices.extend([0, 1, 2, 1, 3, 2]);
    p.add(m);
}

/// Etiquetas das fontes de um jogo do catálogo.
pub fn fontes_do_item(p: &egui::Painter, m: &Medidas, canto: egui::Pos2, fim: f32, fontes: &[String]) {
    let d = m.d;
    let mut x = canto.x;
    let mut vistas: Vec<&String> = Vec::new();
    for f in fontes {
        if !vistas.contains(&f) {
            vistas.push(f);
        }
    }
    let nomes: Vec<String> = vistas.iter().take(3).map(|f| f.to_string()).chain((vistas.len() > 3).then(|| format!("+{}", vistas.len() - 3))).collect();
    for nome in nomes {
        let g = p.layout_no_wrap(tr(&nome).into_owned(), corpo(12.0 * m.px), VERDE_FORTE);
        let l = g.size().x + 24.0 * d;
        if x + l > fim {
            break;
        }
        let q = Rect::from_min_size(pos2(x, canto.y), vec2(l, altura_da_fonte(m)));
        p.rect_filled(q, (4.0 * d) as u8, SUPERFICIE_2);
        p.galley(q.center() - g.size() / 2.0, g, VERDE_FORTE);
        x = q.right() + 8.0 * d;
    }
}

pub fn altura_da_fonte(m: &Medidas) -> f32 {
    16.4 * m.px + 16.0 * m.d
}

impl App {
    /// A arte grande no alto de uma página, sumindo para os lados e para baixo.
    /// `cortar`: preenche o espaço todo, mesmo que uma parte da arte fique de fora.
    pub(super) fn tv_destaque(&mut self, p: &egui::Painter, q: Rect, artes: &[String], cortar: bool) {
        if cortar {
            let _ = artes.iter().any(|a| self.kit.foto(p, q, 0, a));
        } else {
            self.kit.arte(p, q, 0, artes, q.size());
        }
        for (de, ate, a, b) in [(0.0, 0.25, 1.0, 0.0), (0.75, 1.0, 0.0, 1.0)] {
            let r = Rect::from_x_y_ranges(q.left() + q.width() * de..=q.left() + q.width() * ate, q.y_range());
            self.kit.degrade_reto(p, r, 0, com(FUNDO, a), com(FUNDO, b), Sentido::Direita);
        }
        self.kit.degrade_reto(p, q, 0, com(FUNDO, 0.0), FUNDO, Sentido::Baixo);
        p.rect_filled(q.with_min_y(q.bottom() - q.height() * 0.03), 0, FUNDO);
    }
}
