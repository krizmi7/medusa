//! A página de um jogo: arte e botões no alto, imagens e texto à esquerda, números e dados à direita.

use super::janelas::Acao;
use super::jogos::tempo_curto;
use super::*;
use crate::imagens::Foto;
use crate::rico;

const BOTOES: u8 = 1;
const MIDIA: u8 = 2;
const TEXTO_DO_JOGO: u8 = 3;
const LADO: u8 = 4;

fn id_da_midia(i: usize) -> Id {
    Id::unique(("tv-midia", i))
}

/// "há 20 horas", "há 3 dias"…
fn ha_quanto(quando: i64) -> String {
    let m = (crate::dados::agora() - quando).max(0) / 60;
    let com = |n: i64, um: &str, varios: &str| format!("há {n} {}", if n == 1 { um } else { varios });
    match m {
        0 => "agora".into(),
        1..=59 => com(m, "minuto", "minutos"),
        60..=1439 => com(m / 60, "hora", "horas"),
        1440..=43_199 => com(m / 1440, "dia", "dias"),
        43_200..=525_599 => com(m / 43_200, "mês", "meses"),
        _ => com(m / 525_600, "ano", "anos"),
    }
}

/// Um cartão da coluna da direita: um título e linhas embaixo, com um vão fino entre elas.
struct Cartao<'a> {
    p: &'a egui::Painter,
    x: f32,
    l: f32,
    d: f32,
    px: f32,
    y: f32,
}

impl Cartao<'_> {
    /// Reserva uma linha com esta altura de conteúdo.
    fn linha(&mut self, altura: f32, primeira: bool, ultima: bool) -> Rect {
        let q = Rect::from_min_size(pos2(self.x, self.y), vec2(self.l, altura + 32.0 * self.d));
        let r = (12.0 * self.d) as u8;
        let (a, b) = (if primeira { r } else { 0 }, if ultima { r } else { 0 });
        self.p.rect_filled(q, egui::CornerRadius { nw: a, ne: a, sw: b, se: b }, SUPERFICIE_2);
        self.y = q.bottom() + if ultima { 0.0 } else { 4.0 * self.d };
        q
    }
    fn titulo(&mut self, nome: &str) -> Rect {
        let q = self.linha(16.0 * self.px, true, false);
        escrever(self.p, q.center(), Align2::CENTER_CENTER, nome, corpo(16.0 * self.px), TEXTO_FRACO);
        q
    }
    fn par(&mut self, nome: &str, valor: &str, primeira: bool, ultima: bool) {
        let q = self.linha(19.0 * self.px, primeira, ultima);
        let e = 16.0 * self.d;
        let n = escrever(self.p, q.left_center() + vec2(e, 0.0), Align2::LEFT_CENTER, nome, corpo(16.0 * self.px), TEXTO_FRACO);
        let g = compor(self.p, valor, medio(16.0 * self.px), TEXTO_SUAVE, q.right() - e - n.right() - 12.0 * self.d, 1);
        self.p.galley(pos2(q.right() - e - g.size().x, q.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
    }
}

impl App {
    pub(super) fn tv_jogo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, loja: &str, objeto: &str, nome: &str) {
        let d = m.d;
        self.acompanhar_jogo(loja, objeto);
        tv.dica(Botao::A, "Selecionar");
        tv.dica(Botao::B, "Voltar");
        tv.dica(Botao::Y, "Buscar");
        let meu = self.achar(loja, objeto);
        if !self.jogo.ficha_chegou && loja == "steam" {
            escrever(ui.painter(), m.area.center(), Align2::CENTER_CENTER, "Carregando…", corpo(28.0 * m.u), TEXTO_SUAVE);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        let titulo_certo = meu.as_ref().map(|j| j.titulo.clone()).or_else(|| [&self.jogo.arte.titulo, &self.jogo.ficha.nome].into_iter().find(|t| !t.is_empty()).cloned()).unwrap_or_else(|| nome.to_string());
        tv.foco.vista = Some(m.area.with_min_y(m.topo()));
        let rolou = tv.comecar_rolagem(ui, "pagina-do-jogo", m.area);
        tv.rolou = rolou > 8.0;
        let topo = m.area.top() - rolou;
        let arte = Rect::from_min_size(pos2(m.area.left(), topo), vec2(m.area.width(), 620.0 * d));
        self.alto_da_pagina(ui, tv, m, arte, meu.as_ref(), loja, objeto, &titulo_certo);

        let margem = 64.0 * d;
        let lado = 500.0 * d;
        let y = arte.bottom() + 88.0 * d;
        let direita = m.area.right() - margem - 6.0;
        let l = direita - lado - margem - (m.area.left() + margem);
        let esquerda = self.coluna_das_imagens(ui, tv, m, pos2(m.area.left() + margem, y), l);
        let lateral = self.coluna_dos_dados(ui, tv, m, pos2(direita - lado, y), lado, loja, objeto, &titulo_certo, meu.as_ref());
        let fim = esquerda.max(lateral) + 88.0 * d;
        tv.acabar_rolagem("pagina-do-jogo", m.area, fim - topo, (m.topo() - m.area.top() + 24.0 * d, 40.0 * d));
    }

    #[allow(clippy::too_many_arguments)]
    fn alto_da_pagina(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, meu: Option<&crate::dados::Jogo>, loja: &str, objeto: &str, nome: &str) {
        let d = m.d;
        let p = ui.painter().clone();
        let mut artes: Vec<String> = meu.map(|j| artes_de_fundo(j).into_iter().take(1).collect()).unwrap_or_default();
        artes.extend([self.jogo.arte.heroi.clone(), self.jogo.arte.larga.clone()].into_iter().filter(|a| !a.is_empty()));
        if let Some(j) = meu {
            artes.extend(artes_de_fundo(j));
        }
        self.tv_destaque(&p, q, &artes, false);

        let x = q.left() + 64.0 * d;
        let altura = 48.0 * m.px;
        let base = q.bottom() - 48.0 * d;
        let resumo = self.jogo.ficha.resumo.clone();
        let texto: String = resumo.iter().filter_map(|b| if let rico::Bloco::Linha(l) = b { Some(rico::texto_de(l)) } else { None }).collect::<Vec<_>>().join(" ");
        let mut y = base - altura - 24.0 * d;
        if !texto.is_empty() {
            let g = paragrafo(&p, &texto, corpo(16.0 * m.px), com(Color32::WHITE, 0.8), 512.0 * d, 5, 1.36);
            y -= g.size().y;
            p.galley(pos2(x, y), g, com(Color32::WHITE, 0.8));
            y -= 24.0 * d;
        }
        let logo = meu.map(|j| j.logo.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| self.jogo.arte.logo.clone());
        let lugar = Rect::from_min_size(pos2(x, y - 180.0 * d), vec2(337.0 * d, 180.0 * d));
        if logo.is_empty() || matches!(self.kit.logo(&p, lugar, Align2::LEFT_BOTTOM, &logo), Foto::Falhou) {
            let g = titulao(&p, nome, 56.0 * m.px, q.width() * 0.6, 2, 1.06, 0.0);
            p.galley(pos2(x, y - g.size().y), g, TEXTO);
        }

        let principal = Id::unique("tv-principal");
        tv.foco.comecar_em(principal);
        tv.foco.desviar(BARRA, Lado::Baixo, principal);
        let ja = tv.foco.pecas.len();
        let mut x = x;
        let y = base - altura;
        let acao = meu.map_or(Acao::Baixar, |j| self.acao_do_jogo(j));
        let texto = meu.map_or("Baixar".into(), |j| self.nome_da_acao(acao, j));
        let icone = match acao {
            Acao::Fechar => Icone::PParar,
            Acao::Jogar => Icone::PJogar,
            Acao::Instalar => Icone::PPacote,
            Acao::Achar => Icone::PArquivo,
            _ => Icone::PBaixar,
        };
        let (r, t) = self.tv_botao(ui, tv, m, principal, pos2(x, y), altura, &texto, Some(icone), Jeito::Principal, true, BOTOES);
        x = r.right() + 16.0 * d;
        if t.tocou() {
            match meu {
                Some(j) => self.fazer_a_acao(tv, j),
                None => self.tv_baixar(tv, loja, objeto, nome),
            }
        }
        let segundo = match meu {
            Some(_) if matches!(acao, Acao::Baixar | Acao::Instalar) => Some(("Escolher o .exe", Icone::PArquivo)),
            None => Some(("Adicionar à biblioteca", Icone::PMaisCirculo)),
            _ => None,
        };
        if let Some((texto, icone)) = segundo {
            let (r, t) = self.tv_botao(ui, tv, m, Id::unique("tv-segundo"), pos2(x, y), altura, texto, Some(icone), Jeito::Normal, true, BOTOES);
            x = r.right() + 16.0 * d;
            if t.tocou() {
                match meu {
                    Some(j) => self.escolher_programa(tv, j),
                    None => self.mandar_e_avisar("addGameToLibrary", json!([loja, objeto, nome]), "Adicionado à biblioteca", "O jogo não foi adicionado"),
                }
            }
        }
        if let Some(j) = meu {
            p.vline(x + 0.5, y + altura / 2.0 - 14.0 * d..=y + altura / 2.0 + 14.0 * d, Stroke::new(1.0, com(TEXTO_FRACO, 0.7)));
            x += 17.0 * d;
            let (_, t) = self.tv_botao(ui, tv, m, Id::unique("tv-favorito"), pos2(x, y), altura, "", Some(if j.favorito { Icone::PCoracaoCheio } else { Icone::PCoracao }), Jeito::Normal, true, BOTOES);
            if t.tocou() {
                self.favoritar(j);
            }
        }
        // Nos botões, a página volta ao começo e mostra a arte inteira.
        if tv.foco.pecas[ja..].iter().any(|x| tv.foco.em(x.id)) && tv.foco.alvo.is_some() {
            tv.foco.alvo = Some(q);
        }
    }

    fn coluna_das_imagens(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, canto: egui::Pos2, l: f32) -> f32 {
        let d = m.d;
        let p = ui.painter().clone();
        let tela = ui.ctx().clone();
        let mut y = canto.y;
        let midias = self.jogo.ficha.midias.clone();
        if !midias.is_empty() {
            if let Some(i) = (0..midias.len()).find(|i| tv.foco.em(id_da_midia(*i))) {
                self.jogo.midia.atual = i;
            }
            let atual = self.jogo.midia.atual.min(midias.len() - 1);
            let passo = l * 0.8 + 16.0 * d;
            let medida = vec2(l * 0.8 - 12.0, (l * 0.8 - 12.0) * 9.0 / 16.0);
            let fim = (midias.len() as f32 * passo - 16.0 * d - l).max(0.0);
            let rolagem = tela.animate_value_with_time(Id::unique("tv-rolagem-das-imagens"), (atual as f32 * passo).min(fim), 0.25);
            let janela = Rect::from_min_size(pos2(canto.x, y), vec2(l, medida.y + 12.0));
            let recorte = p.with_clip_rect(janela.intersect(p.clip_rect()));
            let corte = ui.clip_rect();
            ui.set_clip_rect(janela.intersect(corte));
            for (i, x) in midias.iter().enumerate() {
                let q = Rect::from_min_size(pos2(canto.x + 6.0 + i as f32 * passo - rolagem, y + 6.0), medida);
                let t = tv.foco.peca(ui, id_da_midia(i), q, MIDIA);
                if !q.intersects(janela) || !q.intersects(corte) {
                    continue;
                }
                let raio = (8.0 * d) as u8;
                recorte.rect_filled(q, raio, Color32::from_rgb(0x11, 0x11, 0x11));
                if !x.miniatura.is_empty() {
                    self.kit.foto(&recorte, q, raio, &x.miniatura);
                }
                self.kit.foto(&recorte, q, raio, &x.imagem);
                if i == atual && !x.video.is_empty() && tv.foco.ativa == PAGINA {
                    let r = ui.interact(q.intersect(ui.clip_rect()), Id::unique("tv-trailer"), Sense::hover());
                    self.trailer(ui, &recorte, q, x, &r, t.mouse);
                }
                if t.foco {
                    recorte.rect_stroke(q.expand(4.0), raio + 4, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                }
                if t.clicou {
                    self.jogo.midia.atual = i;
                }
            }
            if midias[atual].video.is_empty() || tv.foco.ativa != PAGINA {
                self.jogo.midia.trailer = None;
            }
            ui.set_clip_rect(corte);
            tv.foco.desviar(LADO, Lado::Esquerda, id_da_midia(atual));
            tv.foco.desviar(BOTOES, Lado::Baixo, id_da_midia(atual));
            tv.foco.desviar(TEXTO_DO_JOGO, Lado::Cima, id_da_midia(atual));
            tv.foco.desviar(MIDIA, Lado::Baixo, Id::unique("tv-texto-do-jogo"));

            // Setas e pontos.
            y = janela.bottom() + 8.0 * d + 16.0 * d;
            let c = canto.x + l / 2.0;
            let pontos = midias.len() as f32 * 18.0 * d + 6.0 * d;
            let mut x = c - pontos / 2.0;
            for i in 0..midias.len() {
                let w = if i == atual { 24.0 } else { 10.0 } * d;
                p.rect_filled(Rect::from_min_size(pos2(x, y - 5.0 * d), vec2(w, 10.0 * d)), (5.0 * d) as u8, if i == atual { Color32::WHITE } else { Color32::from_gray(0x55) });
                x += w + 8.0 * d;
            }
            for (x, icone, novo) in [(c - pontos / 2.0 - 32.0 * d, Icone::PEsquerda, atual.checked_sub(1)), (c + pontos / 2.0 + 24.0 * d, Icone::PDireita, Some(atual + 1).filter(|n| *n < midias.len()))] {
                let q = Rect::from_center_size(pos2(x, y), Vec2::splat(32.0 * d));
                self.kit.icone(&p, icone, q.center(), 24.0 * d, if novo.is_some() { Color32::WHITE } else { branco(80) });
                if tv.foco.ativa == PAGINA {
                    let r = ui.interact(q.intersect(ui.clip_rect()), Id::unique(("tv-passar", icone)), Sense::click());
                    mao(&r, novo.is_some());
                    if let Some(novo) = novo.filter(|_| r.clicked()) {
                        self.jogo.midia.atual = novo;
                        tv.foco.por(id_da_midia(novo));
                    }
                }
            }
            y += 16.0 * d + 32.0 * d;
        }

        let sobre = self.jogo.ficha.sobre.clone();
        if !sobre.is_empty() {
            let texto = rico::montar(&mut self.kit, &p, &sobre, l - 64.0 * d, 16.0 * m.px);
            let q = Rect::from_min_size(pos2(canto.x, y), vec2(l, texto.altura + 48.0 * d));
            let id = Id::unique("tv-texto-do-jogo");
            let t = tv.foco.peca(ui, id, q, TEXTO_DO_JOGO);
            let raio = (12.0 * d) as u8;
            p.rect_filled(q, raio, SUPERFICIE_2);
            texto.desenhar(&p, q.min + vec2(32.0 * d, 24.0 * d));
            if t.foco {
                p.rect_stroke(q.expand(4.0), raio + 4, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            }
            y = q.bottom();
        }
        y
    }

    #[allow(clippy::too_many_arguments)]
    fn coluna_dos_dados(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, canto: egui::Pos2, l: f32, loja: &str, objeto: &str, nome: &str, meu: Option<&crate::dados::Jogo>) -> f32 {
        let (d, px) = (m.d, m.px);
        let p = ui.painter().clone();
        let vao = 24.0 * d;
        let mut c = Cartao { p: &p, x: canto.x, l, d, px, y: canto.y };
        // Cada cartão pronto vira uma peça: a borda de foco vai por cima dele.
        let fechar = |tv: &mut Tv, nome: &str, de: f32, c: &mut Cartao| {
            let q = Rect::from_min_max(pos2(canto.x, de), pos2(canto.x + l, c.y));
            let t = tv.foco.peca(ui, Id::unique(("tv-cartao", nome)), q, LADO);
            if t.foco {
                p.rect_stroke(q.expand(4.0), (16.0 * d) as u8, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            }
            c.y += vao;
            t
        };

        let (ganhas, total) = (self.jogo.conquistas.iter().filter(|c| c.ganha).count(), self.jogo.conquistas.len());
        let de = c.y;
        c.titulo("Números do jogo");
        let tempo = meu.map(|j| tempo_curto(j.tempo)).filter(|t| !t.is_empty()).unwrap_or("–".into());
        c.par("Tempo de jogo", &tempo, false, false);
        c.par("Última vez", &meu.filter(|j| j.ultima > 0).map_or("–".into(), |j| ha_quanto(j.ultima)), false, false);
        c.par("Conquistas", &if total > 0 { format!("{ganhas} de {total}") } else { "–".into() }, false, true);
        fechar(tv, "numeros", de, &mut c);

        if !self.jogo.duracao.is_empty() {
            let de = c.y;
            c.titulo("Tempo para terminar");
            let n = self.jogo.duracao.len();
            let w = (l - 4.0 * d * (n - 1) as f32) / n as f32;
            let y = c.y;
            for (i, (nome, tempo, _)) in self.jogo.duracao.iter().enumerate() {
                let x = canto.x + i as f32 * (w + 4.0 * d);
                let q = Rect::from_min_size(pos2(x, y), vec2(w, 32.0 * px + 32.0 * d));
                p.rect_filled(q, 0, SUPERFICIE_2);
                let g = p.layout_no_wrap(tempo.split(' ').next().unwrap_or("").into(), negrito(32.0 * px), TEXTO_SUAVE);
                let largura = 28.0 * px + 8.0 * d + g.size().x;
                let e = q.center().x - largura / 2.0;
                self.kit.icone(&p, Icone::PRelogio, pos2(e + 14.0 * px, q.center().y), 28.0 * px, TEXTO_FRACO);
                p.galley(pos2(e + 28.0 * px + 8.0 * d, q.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
                let r = (12.0 * d) as u8;
                let b = Rect::from_min_size(pos2(x, q.bottom() + 4.0 * d), vec2(w, 16.0 * px + 32.0 * d));
                p.rect_filled(b, egui::CornerRadius { sw: if i == 0 { r } else { 0 }, se: if i + 1 == n { r } else { 0 }, ..Default::default() }, SUPERFICIE_2);
                let g = compor(&p, nome, corpo(16.0 * px), TEXTO_FRACO, w - 12.0 * d, 1);
                p.galley(b.center() - g.size() / 2.0, g, TEXTO_FRACO);
                c.y = b.bottom();
            }
            fechar(tv, "duracao", de, &mut c);
        }

        if let Some(x) = self.jogo.linux.clone() {
            let (nome, texto, icone, cor) = match x.nivel.as_str() {
                "native" => ("Nativo", "Tem versão para Linux.", Icone::Nativo, VERDE),
                "great" => ("Verificado", "Funciona pelo Proton sem ajustes.", Icone::Verificado, VERDE),
                "good" | "tweaks" => ("Jogável", "Funciona pelo Proton, mas pode pedir ajustes.", Icone::Jogavel, AMARELO),
                _ => ("Não compatível", "Não funciona bem no Linux.", Icone::Proibido, Color32::from_rgb(0x8a, 0x93, 0x91)),
            };
            let de = c.y;
            c.titulo("Compatibilidade");
            let g = paragrafo(&p, texto, corpo(16.0 * px), TEXTO_SUAVE, l - 32.0 * d, 3, 1.4);
            let q = c.linha(27.0 * px + g.size().y + 19.0 * px + 20.0 * d, false, true);
            let e = q.min + vec2(16.0, 16.0) * d;
            self.kit.icone(&p, icone, e + vec2(12.0 * px, 13.5 * px), 24.0 * px, cor);
            escrever(&p, e + vec2(24.0 * px + 12.0 * d, 13.5 * px), Align2::LEFT_CENTER, nome, negrito(20.0 * px), TEXTO_SUAVE);
            p.galley(e + vec2(0.0, 27.0 * px + 10.0 * d), g, TEXTO_SUAVE);
            let fonte = match x.fonte.as_str() {
                "steam" => "Fonte: loja Steam".to_string(),
                "valve" => "Fonte: Valve".into(),
                _ => format!("Fonte: ProtonDB ({} relatos)", crate::dados::milhares(x.relatos)),
            };
            escrever(&p, pos2(e.x, q.bottom() - 16.0 * d - 9.5 * px), Align2::LEFT_CENTER, &fonte, corpo(14.0 * px), TEXTO_FRACO);
            fechar(tv, "linux", de, &mut c);
        }

        if total > 0 {
            let de = c.y;
            let q = c.linha(19.0 * px, true, false);
            escrever(&p, q.left_center() + vec2(16.0 * d, 0.0), Align2::LEFT_CENTER, "Conquistas", corpo(16.0 * px), TEXTO_FRACO);
            escrever(&p, q.right_center() - vec2(16.0 * d, 0.0), Align2::RIGHT_CENTER, &format!("{ganhas} / {total}"), medio(16.0 * px), TEXTO_SUAVE);
            for a in self.jogo.conquistas.iter().take(6).map(|a| (a.icone.clone(), a.nome.clone(), if a.oculta && !a.ganha && a.descricao.is_empty() { "Conquista oculta".into() } else { a.descricao.clone() }, a.ganha)).collect::<Vec<_>>() {
                let texto = compor(&p, &a.2, corpo(14.0 * px), TEXTO_FRACO, l - 104.0 * d, 2);
                let alto = 19.0 * px + 4.0 * d + texto.size().y;
                let q = c.linha(alto.max(56.0 * d), false, false);
                let i = Rect::from_center_size(pos2(q.left() + 44.0 * d, q.center().y), Vec2::splat(56.0 * d));
                p.rect_filled(i, (8.0 * d) as u8, SUPERFICIE_3);
                let icone = if a.3 || a.0.is_empty() { a.0 } else { format!("cinza:{}", a.0) };
                if !self.kit.foto_com(&p, i, (8.0 * d) as u8, &icone, if a.3 { 1.0 } else { 0.55 }) {
                    self.kit.icone(&p, Icone::PTrofeuCheio, i.center(), 26.0 * d, TEXTO_FRACO);
                }
                let y = q.center().y - alto / 2.0;
                let x = q.left() + 88.0 * d;
                let g = compor(&p, &a.1, medio(16.0 * px), TEXTO_SUAVE, l - 104.0 * d, 1);
                p.galley(pos2(x, y), g, TEXTO_SUAVE);
                p.galley(pos2(x, y + 19.0 * px + 4.0 * d), texto, TEXTO_FRACO);
            }
            let q = c.linha(56.0 * d, false, true);
            let i = Rect::from_center_size(pos2(q.left() + 44.0 * d, q.center().y), Vec2::splat(56.0 * d));
            p.rect_filled(i, (8.0 * d) as u8, FUNDO);
            self.kit.icone(&p, Icone::Olho, i.center(), 24.0 * d, TEXTO_FRACO);
            escrever(&p, pos2(q.left() + 88.0 * d, q.center().y - 2.0 * d), Align2::LEFT_BOTTOM, "Ver todas as conquistas", medio(16.0 * px), TEXTO_SUAVE);
            escrever(&p, pos2(q.left() + 88.0 * d, q.center().y + 2.0 * d), Align2::LEFT_TOP, "Hora de platinar!", corpo(14.0 * px), TEXTO_FRACO);
            escrever(&p, q.right_center() - vec2(16.0 * d, 0.0), Align2::RIGHT_CENTER, &total.to_string(), corpo(16.0 * px), TEXTO_FRACO);
            if fechar(tv, "conquistas", de, &mut c).tocou() {
                tv.ir(Pagina::ConquistasDoJogo(loja.into(), objeto.into(), nome.into()));
            }
        }

        let f = &self.jogo.ficha;
        let pares: Vec<(&str, String)> = [("Desenvolvido por", &f.empresa), ("Distribuído por", &f.editora), ("Lançamento", &f.lancamento)].into_iter().filter(|x| !x.1.is_empty()).map(|x| (x.0, x.1.clone())).collect();
        if !pares.is_empty() {
            let de = c.y;
            for (i, (nome, valor)) in pares.iter().enumerate() {
                c.par(nome, valor, i == 0, i + 1 == pares.len());
            }
            fechar(tv, "ficha", de, &mut c);
        }

        if self.jogo.ficha.requisitos.iter().any(|r| !r.is_empty()) {
            let de = c.y;
            let q = c.linha(38.0 * px, true, false);
            escrever(&p, q.left_center() + vec2(16.0 * d, 0.0), Align2::LEFT_CENTER, "Requisitos", corpo(16.0 * px), TEXTO_FRACO);
            let qual = self.jogo.requisitos;
            let mut fim = q.right() - 16.0 * d;
            for (i, nome) in ["Mínimos", "Recomendados"].into_iter().enumerate().rev() {
                let w = medir(&p, nome, titulo(14.0 * px)).x + 28.0 * d;
                let b = Rect::from_min_size(pos2(fim - w, q.center().y - 18.0 * px), vec2(w, 36.0 * px));
                p.rect_filled(b.expand2(vec2(3.0 * d, 3.0 * d)), (8.0 * d) as u8, FUNDO);
                if i == qual {
                    p.rect_filled(b, (6.0 * d) as u8, SUPERFICIE_2);
                }
                escrever(&p, b.center(), Align2::CENTER_CENTER, nome, titulo(14.0 * px), if i == qual { TEXTO_SUAVE } else { TEXTO_FRACO });
                fim = b.left();
            }
            let mut blocos = self.jogo.ficha.requisitos[qual].clone();
            if blocos.is_empty() {
                blocos = rico::ler("O jogo não informa.");
            }
            let texto = rico::montar(&mut self.kit, &p, &blocos, l - 32.0 * d, 14.0 * px);
            let q = c.linha(texto.altura, false, true);
            texto.desenhar(&p, q.min + vec2(16.0, 16.0) * d);
            // Enter troca entre os mínimos e os recomendados.
            if fechar(tv, "requisitos", de, &mut c).tocou() {
                self.jogo.requisitos = 1 - qual;
            }
        }

        let idiomas = self.jogo.ficha.idiomas.clone();
        if !idiomas.is_empty() {
            let de = c.y;
            let q = c.linha(16.0 * px, true, false);
            let centro = |q: Rect, n: f32| pos2(q.right() - 16.0 * d - 36.0 * d - n * 88.0 * d, q.center().y);
            escrever(&p, q.left_center() + vec2(16.0 * d, 0.0), Align2::LEFT_CENTER, "Idiomas", corpo(16.0 * px), TEXTO_FRACO);
            escrever(&p, centro(q, 1.0), Align2::CENTER_CENTER, "Legenda", corpo(14.0 * px), TEXTO_FRACO);
            escrever(&p, centro(q, 0.0), Align2::CENTER_CENTER, "Áudio", corpo(14.0 * px), TEXTO_FRACO);
            for (i, (nome, audio)) in idiomas.iter().enumerate() {
                let q = c.linha(20.0 * px, false, i + 1 == idiomas.len());
                if !q.intersects(p.clip_rect()) {
                    continue;
                }
                let g = compor(&p, nome, medio(16.0 * px), TEXTO_SUAVE, l - 220.0 * d, 1);
                p.galley(pos2(q.left() + 16.0 * d, q.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
                self.kit.icone(&p, Icone::PVisto, centro(q, 1.0), 18.0 * px, TEXTO_SUAVE);
                if *audio {
                    self.kit.icone(&p, Icone::PVisto, centro(q, 0.0), 18.0 * px, TEXTO_SUAVE);
                } else {
                    self.kit.icone(&p, Icone::PCruz, centro(q, 0.0), 18.0 * px, com(TEXTO_SUAVE, 0.45));
                }
            }
            fechar(tv, "idiomas", de, &mut c);
        }
        c.y - vao
    }
}
