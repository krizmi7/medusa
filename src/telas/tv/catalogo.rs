//! Catálogo: busca, ordem, a grade de jogos e os filtros à direita.

use super::*;
use crate::dados::Item;
use crate::telas::biblioteca::simples;
use crate::telas::catalogo::{Escolhas, ORDENS, PAGINA as POR_PAGINA};

const TOPO: u8 = 1;
const GRADE: u8 = 2;
const FILTROS: u8 = 3;
const PAGINAS: u8 = 4;

fn id_do_item(i: &Item) -> Id {
    Id::unique(("tv-item", &i.loja, &i.objeto))
}

/// As páginas mostradas embaixo: as pontas e as vizinhas da atual. Zero é um "…".
fn numeros(atual: usize, total: usize) -> Vec<usize> {
    let (de, ate) = (atual.saturating_sub(1).max(1).min(total.saturating_sub(2).max(1)), (atual + 1).max(3).min(total));
    let mut v = Vec::new();
    if de > 1 {
        v.push(1);
        if de > 2 {
            v.push(0);
        }
    }
    v.extend(de..=ate);
    if ate < total {
        if ate + 1 < total {
            v.push(0);
        }
        v.push(total);
    }
    v
}

impl App {
    pub(super) fn tv_catalogo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let d = m.d;
        let tempo = ui.input(|i| i.time);
        if motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            self.catalogo.atualizar(tempo);
        }
        if self.catalogo.mudou > 0.0 {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        }
        if let Some(("ordem-do-catalogo", i)) = tv.escolha {
            self.catalogo.ordem = i;
            tv.escolha = None;
        }
        let busca = Id::unique("tv-busca-do-catalogo");
        let itens = self.catalogo.itens.clone();
        let primeiro = itens.first().map(id_do_item);
        let pediu = tv.foco.ativa == PAGINA && std::mem::take(&mut tv.foco.t.y);
        if pediu || std::mem::take(&mut tv.buscar) {
            tv.foco.por(busca);
            tv.foco.escrevendo = Some(busca);
            if crate::controle::tem() {
                tv.teclado = Some(janelas::Teclado::default());
                tv.foco.esquecer(TECLADO);
            }
        }
        if let Some(p) = primeiro {
            tv.foco.comecar_em(p);
        }
        // Página nova de resultados: volta ao começo.
        if std::mem::take(&mut self.catalogo.topo) {
            tv.rolagens.remove("catalogo");
        }

        let rolou = tv.comecar_rolagem(ui, "catalogo", m.area);
        tv.rolou = rolou > 8.0;
        let comeco = m.area.top() - rolou;
        let (x, fim) = (m.area.left() + 64.0 * d, m.area.right() - 64.0 * d);
        let lado = 400.0 * d;
        let mut y = comeco + (m.topo() - m.area.top()) + 16.0 * d;

        // Busca, filtros ligados e ordem.
        let alto = 44.0 * m.px;
        let mut texto = std::mem::take(&mut self.catalogo.busca);
        let pronto = self.tv_campo(ui, tv, busca, Rect::from_min_size(pos2(x, y), vec2((560.0 * m.px).min(fim - x - lado - 32.0 * d), alto)), &mut texto, "Procurar no catálogo", 14.0 * m.px, 8.0 * d, TOPO);
        self.catalogo.busca = texto;
        if pronto {
            if let Some(p) = primeiro {
                tv.foco.por(p);
            }
        }
        let nomes: Vec<&str> = ORDENS.iter().map(|o| o.0).collect();
        self.tv_lista(ui, tv, m, "ordem-do-catalogo", Rect::from_min_size(pos2(fim - lado, y + (alto - 44.0 * d) / 2.0), vec2(lado, 44.0 * d)), Some(Icone::POrdem), &nomes, self.catalogo.ordem, TOPO);
        y += alto + 8.0 * d;
        y = self.filtros_ligados_na_tv(ui, tv, m, pos2(x, y), fim - lado - 32.0 * d) + 32.0 * d;

        // A grade.
        let topo_da_grade = y;
        let colunas = if m.tudo.width() >= 1440.0 { 3 } else { 2 };
        let l = fim - lado - 32.0 * d - x;
        let w = (l - 16.0 * d * (colunas - 1) as f32) / colunas as f32;
        let p = ui.painter().clone();
        let linha = 18.7 * m.px;
        for fileira in itens.chunks(colunas) {
            let generos = fileira.iter().any(|i| !i.generos.is_empty());
            let h = w * 215.0 / 460.0 + 8.0 * d + linha + if generos { linha + 4.0 * d } else { 4.0 * d } + 8.0 * d + altura_da_fonte(m) + 8.0 * d;
            for (k, i) in fileira.iter().enumerate() {
                let q = Rect::from_min_size(pos2(x + k as f32 * (w + 16.0 * d), y), vec2(w, h));
                self.cartao_do_catalogo(ui, tv, m, &p, q, i, linha);
            }
            y += h + 32.0 * d;
        }
        if itens.is_empty() {
            let esperando = self.catalogo.total.is_none();
            if esperando {
                crate::app::girar(ui.ctx(), &p, pos2(x + l / 2.0, y + 120.0 * d), 18.0 * d);
            } else {
                escrever(&p, pos2(x, y + 12.0 * d), Align2::LEFT_TOP, "Nenhum jogo encontrado.", corpo(16.0 * m.px), TEXTO_FRACO);
            }
            y += 240.0 * d;
        }

        // Os filtros ocupam a altura de duas fileiras cada um.
        let mut fy = topo_da_grade;
        let alto_do_filtro = (m.area.height() * 0.6).max(420.0 * d);
        for qual in 0..2 {
            fy = self.filtro_na_tv(ui, tv, m, Rect::from_min_size(pos2(fim - lado, fy), vec2(lado, alto_do_filtro)), qual) + 32.0 * d;
        }

        // Páginas.
        let total = self.catalogo.total.unwrap_or(0).div_ceil(POR_PAGINA);
        if total > 1 {
            y += self.paginas_na_tv(ui, tv, m, pos2(x + l / 2.0, y + 16.0 * d), total) + 32.0 * d;
        }
        tv.foco.desviar(FILTROS, Lado::Esquerda, primeiro.unwrap_or(busca));
        let folga = m.topo() - m.area.top() + 16.0 * d;
        tv.acabar_rolagem("catalogo", m.area, y.max(fy) - comeco, (folga, 32.0 * d));
        if tv.foco.em(busca) && tv.foco.seguir.is_some() {
            tv.rolagens.entry("catalogo").or_default().alvo = 0.0;
        }
        tv.dica(Botao::A, "Selecionar");
        tv.dica(Botao::B, "Voltar");
        tv.dica(Botao::Y, "Buscar");
    }

    #[allow(clippy::too_many_arguments)]
    fn cartao_do_catalogo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, p: &egui::Painter, q: Rect, i: &Item, linha: f32) {
        let d = m.d;
        let t = tv.foco.peca(ui, id_do_item(i), q, GRADE);
        if t.tocou() {
            tv.ir(Pagina::DoJogo(i.loja.clone(), i.objeto.clone(), i.titulo.clone()));
        }
        if t.direito || t.foco && std::mem::take(&mut tv.foco.t.x) {
            self.abrir_opcoes_do_item(tv, i, q, m.u);
        }
        if !q.intersects(p.clip_rect()) {
            return;
        }
        let raio = (8.0 * d) as u8;
        let perto = ui.ctx().animate_bool_with_time(id_do_item(i).with("perto"), t.foco || t.mouse, 0.2);
        if perto > 0.0 {
            p.rect(q, raio, com(SUPERFICIE, perto), Stroke::new(1.0, com(branco(26), perto)), StrokeKind::Inside);
        }
        if t.foco {
            p.rect_stroke(q.expand(3.0), raio + 3, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let arte = q.with_max_y(q.top() + q.width() * 215.0 / 460.0);
        self.arte_do_item(p, arte, (4.0 * d) as u8, i);
        reflexo(p, arte, perto > 0.5);
        let recuo = 8.0 * d * perto;
        let x = q.left() + recuo;
        let l = q.width() - 2.0 * recuo;
        let mut y = arte.bottom() + 8.0 * d;
        let g = compor(p, &i.titulo, negrito(14.0 * m.px), TEXTO_SUAVE, l, 1);
        p.galley(pos2(x, y), g, TEXTO_SUAVE);
        y += linha + 4.0 * d;
        if !i.generos.is_empty() {
            let g = compor(p, &i.generos, corpo(14.0 * m.px), TEXTO_FRACO, l, 1);
            p.galley(pos2(x, y), g, TEXTO_FRACO);
        }
        fontes_do_item(p, m, pos2(x, q.bottom() - 8.0 * d - altura_da_fonte(m)), q.right() - recuo, &i.fontes);
    }

    /// A imagem larga de um jogo do catálogo; sem nenhuma, uma capa feita com o nome.
    pub(super) fn arte_do_item(&mut self, p: &egui::Painter, q: Rect, raio: u8, i: &Item) {
        let larga: Vec<String> = [&i.larga, &i.cartao].into_iter().filter(|a| !a.is_empty()).cloned().collect();
        if larga.is_empty() || !self.kit.arte(p, q, raio, &larga, q.size()) {
            self.imagem_do_item(p, q, raio.into(), i);
        }
    }

    fn filtros_ligados_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, canto: egui::Pos2, fim: f32) -> f32 {
        let d = m.d;
        let e = &self.catalogo;
        let nome_de = |e: &Escolhas, v: &serde_json::Value| e.itens.iter().find(|i| i.0 == *v).map_or_else(|| v.as_str().map_or(v.to_string(), String::from), |i| i.1.clone());
        let mut lista: Vec<(usize, serde_json::Value, String)> = e.marcas.marcados.iter().map(|v| (0, v.clone(), nome_de(&e.marcas, v))).collect();
        lista.extend(e.fontes.marcados.iter().map(|v| (1, v.clone(), nome_de(&e.fontes, v))));
        if lista.is_empty() {
            return canto.y;
        }
        let p = ui.painter().clone();
        let alto = 19.0 * m.px + 16.0 * d;
        let (mut x, mut y) = (canto.x, canto.y);
        let mut tirar = None;
        for (qual, valor, nome) in lista.iter() {
            let texto = medir(&p, nome, corpo(14.0 * m.px)).x;
            let l = texto + 11.0 * d + 8.0 * d + 24.0 * d + 24.0 * d;
            if x + l > fim && x > canto.x {
                x = canto.x;
                y += alto + 8.0 * d;
            }
            let q = Rect::from_min_size(pos2(x, y), vec2(l, alto));
            let t = tv.foco.peca(ui, Id::unique(("tv-chip", qual, nome)), q, TOPO);
            p.rect_filled(q, (8.0 * d) as u8, SUPERFICIE);
            if t.foco {
                p.rect_stroke(q.expand(2.0), (10.0 * d) as u8, Stroke::new(3.0, VERDE), StrokeKind::Outside);
            }
            p.circle_filled(pos2(q.left() + 12.0 * d + 5.5 * d, q.center().y), 5.5 * d, cor_do_filtro(*qual));
            escrever(&p, pos2(q.left() + 31.0 * d, q.center().y), Align2::LEFT_CENTER, nome, corpo(14.0 * m.px), TEXTO_SUAVE);
            self.kit.icone(&p, Icone::PCruz, pos2(q.right() - 18.0 * d, q.center().y), 13.0 * d, if t.mouse { TEXTO } else { TEXTO_FRACO });
            if t.tocou() {
                tirar = Some((*qual, valor.clone()));
            }
            x = q.right() + 8.0 * d;
        }
        let l = medir(&p, "Limpar tudo", corpo(14.0 * m.px)).x + 16.0 * d;
        if x + l > fim {
            x = canto.x;
            y += alto + 8.0 * d;
        }
        let q = Rect::from_min_size(pos2(x, y), vec2(l, alto));
        let t = tv.foco.peca(ui, Id::unique("tv-limpar"), q, TOPO);
        if t.foco {
            p.rect_stroke(q.expand(2.0), (8.0 * d) as u8, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let r = escrever(&p, q.center(), Align2::CENTER_CENTER, "Limpar tudo", corpo(14.0 * m.px), TEXTO_SUAVE);
        p.hline(r.x_range(), r.bottom(), Stroke::new(1.0, TEXTO_SUAVE));
        if t.tocou() {
            self.catalogo.marcas.marcados.clear();
            self.catalogo.fontes.marcados.clear();
        }
        if let Some((qual, v)) = tirar {
            let e = if qual == 0 { &mut self.catalogo.marcas } else { &mut self.catalogo.fontes };
            e.marcados.retain(|x| *x != v);
        }
        y + alto
    }

    /// Um quadro de filtro: 0 são as marcas, 1 as fontes. Devolve onde ele acaba.
    fn filtro_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, qual: usize) -> f32 {
        let d = m.d;
        let (nome, dica) = if qual == 0 { ("Marcadores", "Procurar em marcadores") } else { ("Fontes de download", "Procurar em fontes de download") };
        let mut e = std::mem::take(if qual == 0 { &mut self.catalogo.marcas } else { &mut self.catalogo.fontes });
        let p = ui.painter().clone();
        let cabeca = q.with_max_y(q.top() + 19.0 * m.px + 16.0 * d);
        let t = tv.foco.peca(ui, Id::unique(("tv-filtro", qual)), cabeca, FILTROS);
        let r = (8.0 * d) as u8;
        let b = if e.fechada { r } else { (4.0 * d) as u8 };
        p.rect_filled(cabeca, egui::CornerRadius { nw: r, ne: r, sw: b, se: b }, SUPERFICIE_2);
        if t.foco {
            p.rect_stroke(cabeca.expand(2.0), r + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        p.circle_filled(pos2(cabeca.left() + 21.0 * d, cabeca.center().y), 5.5 * d, cor_do_filtro(qual));
        escrever(&p, pos2(cabeca.left() + 34.0 * d, cabeca.center().y), Align2::LEFT_CENTER, nome, corpo(14.0 * m.px), TEXTO_SUAVE);
        self.kit.icone(&p, if e.fechada { Icone::PBaixo } else { Icone::PCima }, pos2(cabeca.right() - 26.0 * d, cabeca.center().y), 18.0 * m.px, TEXTO_FRACO);
        let n = e.itens.len();
        escrever(&p, pos2(cabeca.right() - 44.0 * d, cabeca.center().y), Align2::RIGHT_CENTER, &format!("{n} {}", if n == 1 { "opção" } else { "opções" }), corpo(14.0 * m.px), TEXTO_SUAVE);
        if t.tocou() {
            e.fechada = !e.fechada;
        }
        let mut fim = cabeca.bottom();
        if !e.fechada {
            let termo = simples(e.busca.trim());
            let lista: Vec<usize> = (0..n).filter(|i| termo.is_empty() || simples(&e.itens[*i].1).contains(&termo)).collect();
            let alto = 44.0 * m.px;
            let linha = 44.0 * d;
            // Com poucas opções, o quadro encolhe.
            let cabe = (q.bottom() - cabeca.bottom() - alto - 48.0 * d).max(3.0 * linha);
            let vista = (lista.len().max(1) as f32 * linha).min(cabe);
            let corpo_dele = Rect::from_min_size(pos2(q.left(), cabeca.bottom() + 4.0 * d), vec2(q.width(), alto + vista + 40.0 * d));
            p.rect_filled(corpo_dele, egui::CornerRadius { nw: (4.0 * d) as u8, ne: (4.0 * d) as u8, sw: r, se: r }, SUPERFICIE_2);
            fim = corpo_dele.bottom();
            let dentro = corpo_dele.shrink(16.0 * d);
            let campo = dentro.with_max_y(dentro.top() + alto);
            let id = Id::unique(("tv-busca-no-filtro", qual));
            let mut texto = std::mem::take(&mut e.busca);
            if self.tv_campo(ui, tv, id, campo, &mut texto, dica, 14.0 * m.px, 8.0 * d, FILTROS) {
                if let Some(i) = lista.first() {
                    tv.foco.por(Id::unique(("tv-opcao-do-filtro", qual, &e.itens[*i].1)));
                }
            }
            e.busca = texto;
            let area = Rect::from_min_max(pos2(dentro.left(), campo.bottom() + 8.0 * d), dentro.max);
            if lista.is_empty() {
                escrever(&p, area.min + vec2(0.0, 14.0 * d), Align2::LEFT_TOP, "Nada encontrado", corpo(14.0 * m.px), TEXTO_FRACO);
            } else {
                let corte = ui.clip_rect();
                ui.set_clip_rect(area.expand2(vec2(5.0, 5.0)).intersect(corte));
                let nome_da_rolagem = if qual == 0 { "filtro-das-marcas" } else { "filtro-das-fontes" };
                let rolou = tv.comecar_rolagem(ui, nome_da_rolagem, area);
                for (k, i) in lista.iter().enumerate() {
                    let (valor, nome) = e.itens[*i].clone();
                    let q = Rect::from_min_size(pos2(area.left(), area.top() - rolou + k as f32 * linha), vec2(area.width() - 8.0 * d, linha)).shrink(3.0);
                    let marcado = e.marcados.contains(&valor);
                    if self.tv_caixinha(ui, tv, m, Id::unique(("tv-opcao-do-filtro", qual, &nome)), q, &nome, marcado, true, FILTROS) {
                        if marcado {
                            e.marcados.retain(|x| *x != valor);
                        } else {
                            e.marcados.push(valor);
                        }
                    }
                }
                let agora = tv.acabar_rolagem(nome_da_rolagem, area, lista.len() as f32 * linha, (8.0 * d, 8.0 * d));
                ui.set_clip_rect(corte);
                let altura = lista.len() as f32 * linha;
                if altura > area.height() + 1.0 {
                    let h = (area.height() * area.height() / altura).max(24.0);
                    let y = area.top() + (area.height() - h) * agora / (altura - area.height());
                    p.rect_filled(Rect::from_min_size(pos2(area.right() - 4.0 * d, y), vec2(4.0 * d, h)), 2, branco(51));
                }
            }
        }
        *(if qual == 0 { &mut self.catalogo.marcas } else { &mut self.catalogo.fontes }) = e;
        fim
    }

    fn paginas_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, meio: egui::Pos2, total: usize) -> f32 {
        let d = m.d;
        let atual = self.catalogo.pagina + 1;
        let lado = 44.0 * d;
        let mut botoes: Vec<(String, Option<usize>, Option<Icone>)> = vec![("volta".into(), (atual > 1).then(|| atual - 1), Some(Icone::PEsquerda))];
        botoes.extend(numeros(atual, total).into_iter().map(|n| if n == 0 { ("…".into(), None, None) } else { (n.to_string(), Some(n), None) }));
        botoes.push(("avanca".into(), (atual < total).then_some(atual + 1), Some(Icone::PDireita)));
        let mut x = meio.x - (botoes.len() as f32 * (lado + 4.0 * d) - 4.0 * d) / 2.0;
        let p = ui.painter().clone();
        for (k, (texto, destino, icone)) in botoes.into_iter().enumerate() {
            let q = Rect::from_min_size(pos2(x, meio.y), Vec2::splat(lado));
            x = q.right() + 4.0 * d;
            if texto == "…" {
                escrever(&p, q.center(), Align2::CENTER_CENTER, "…", forte(14.0 * m.px), TEXTO_FRACO);
                continue;
            }
            // As setas têm sempre o mesmo nome: dá para apertar várias vezes.
            let id = if icone.is_some() { Id::unique(("tv-pagina", &texto)) } else { Id::unique(("tv-pagina", k, &texto)) };
            let aqui = icone.is_none() && destino == Some(atual);
            let (_, t) = self.tv_botao_em(ui, tv, m, id, q, if icone.is_some() { "" } else { &texto }, icone, if aqui { Jeito::Principal } else { Jeito::Normal }, destino.is_some(), PAGINAS);
            if let Some(n) = destino.filter(|_| t.tocou()) {
                self.catalogo.pagina = n - 1;
                tv.foco.esquecer(PAGINA);
            }
        }
        lado + 16.0 * d
    }
}

fn cor_do_filtro(qual: usize) -> Color32 {
    if qual == 0 { Color32::YELLOW } else { Color32::RED }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn paginas() {
        assert_eq!(numeros(1, 1), [1]);
        assert_eq!(numeros(1, 3), [1, 2, 3]);
        assert_eq!(numeros(1, 9), [1, 2, 3, 0, 9]);
        assert_eq!(numeros(5, 9), [1, 0, 4, 5, 6, 0, 9]);
        assert_eq!(numeros(9, 9), [1, 0, 7, 8, 9]);
        assert_eq!(numeros(2, 4), [1, 2, 3, 4]);
    }
}
