//! Descobertas: um jogo em destaque e as fileiras de sugestões.

use super::*;
use crate::dados::Item;
use crate::imagens::Foto;

const DESTAQUE: u8 = 1;
/// Cada fileira tem o seu grupo, a partir daqui.
const FILEIRAS: u8 = 2;

#[derive(Default)]
pub struct Estado {
    pedida: bool,
    destaque: Option<Item>,
    /// Populares, em alta e platinas difíceis.
    listas: [Vec<Item>; 3],
    pedidos: Vec<(usize, Resposta)>,
    /// Quanto cada fileira andou para o lado.
    alvos: [f32; 2],
}

const LISTAS: [(&str, usize); 4] = [("weekly", 24), ("hot", 24), ("achievements", 12), ("featured", 0)];

impl Estado {
    fn atualizar(&mut self) {
        if !std::mem::replace(&mut self.pedida, true) {
            for (i, (nome, quantos)) in LISTAS.iter().enumerate() {
                let dados = if *quantos == 0 { json!({ "language": if crate::ingles::ligado() { "en" } else { "pt" } }) } else { json!({ "take": quantos, "skip": 0 }) };
                self.pedidos.push((i, motor().api("get", &format!("/catalogue/{nome}"), dados)));
            }
        }
        let mut chegaram = Vec::new();
        self.pedidos.retain(|(i, r)| {
            if let Some(v) = r.chegou() {
                chegaram.push((*i, v.as_ref().map(Item::lista).unwrap_or_default()));
            }
            r.chegou().is_none()
        });
        for (i, lista) in chegaram {
            if i == 3 {
                self.destaque = lista.into_iter().next();
            } else {
                self.listas[i] = lista;
            }
        }
    }
}

impl App {
    pub(super) fn tv_descobertas(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let d = m.d;
        tv.descobertas.atualizar();
        tv.dica(Botao::A, "Selecionar");
        tv.dica(Botao::X, "Opções");
        tv.dica(Botao::B, "Voltar");
        tv.dica(Botao::Y, "Buscar");
        let e = &tv.descobertas;
        if e.destaque.is_none() && e.listas.iter().all(Vec::is_empty) {
            if e.pedidos.is_empty() {
                escrever(ui.painter(), m.area.center(), Align2::CENTER_CENTER, "Ainda não há sugestões. Elas aparecem conforme as suas fontes.", corpo(16.0 * m.px), TEXTO_SUAVE);
            } else {
                crate::app::girar(ui.ctx(), ui.painter(), m.area.center(), 18.0 * d);
            }
            return;
        }
        let rolou = tv.comecar_rolagem(ui, "descobertas", m.area);
        tv.rolou = rolou > 8.0;
        let comeco = m.area.top() - rolou;
        let mut y = comeco;
        if let Some(i) = tv.descobertas.destaque.clone() {
            let q = Rect::from_min_size(pos2(m.area.left(), y), vec2(m.area.width(), 750.0 * d));
            self.destaque_das_descobertas(ui, tv, m, q, &i);
            y = q.bottom();
        } else {
            y += m.topo() - m.area.top() + 16.0 * d;
        }
        for (qual, nome) in [(0, "Populares nas suas fontes"), (1, "Em alta agora")] {
            let lista = std::mem::take(&mut tv.descobertas.listas[qual]);
            if !lista.is_empty() {
                y = self.fileira_na_tv(ui, tv, m, y, qual, nome, &lista) + 64.0 * d;
            }
            tv.descobertas.listas[qual] = lista;
        }
        let dificeis = std::mem::take(&mut tv.descobertas.listas[2]);
        if !dificeis.is_empty() {
            let x = m.area.left() + 64.0 * d;
            let p = ui.painter().clone();
            y = escrever(&p, pos2(x, y), Align2::LEFT_TOP, "Desafio: platinas difíceis", titulo_forte(24.0 * m.px), TEXTO_SUAVE).bottom() + 20.0 * d;
            let n = if m.tudo.width() >= 2560.0 { 3 } else { 2 };
            let vao = 128.0 * d;
            let w = (m.area.width() - 128.0 * d - vao * (n - 1) as f32) / n as f32;
            let h = 280.0 * d * 103.0 / 200.0 + 2.0;
            for (i, item) in dificeis.iter().enumerate() {
                let q = Rect::from_min_size(pos2(x + (i % n) as f32 * (w + vao), y + (i / n) as f32 * (h + 16.0 * d)), vec2(w, h));
                self.cartao_do_desafio(ui, tv, m, q, item);
            }
            y += dificeis.len().div_ceil(n) as f32 * (h + 16.0 * d) + 48.0 * d;
        }
        tv.descobertas.listas[2] = dificeis;
        let folga = m.topo() - m.area.top() + 64.0 * d;
        tv.acabar_rolagem("descobertas", m.area, y - comeco, (folga, 48.0 * d));
    }

    fn destaque_das_descobertas(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, i: &Item) {
        let d = m.d;
        let p = ui.painter().clone();
        let artes: Vec<String> = [&i.heroi, &i.larga].into_iter().filter(|a| !a.is_empty()).cloned().collect();
        self.tv_destaque(&p, q, &artes, true);
        let (x, altura) = (q.left() + 64.0 * d, 48.0 * m.px);
        let y = q.bottom() - 64.0 * d - altura;
        let pagina = Id::unique("tv-destaque");
        tv.foco.comecar_em(pagina);
        let ja = tv.foco.pecas.len();
        let (r, t) = self.tv_botao(ui, tv, m, pagina, pos2(x, y), altura, "Página do jogo", None, Jeito::Principal, true, DESTAQUE);
        if t.tocou() {
            tv.ir(Pagina::DoJogo(i.loja.clone(), i.objeto.clone(), i.titulo.clone()));
        }
        let canto = pos2(r.right() + 16.0 * d, y);
        let segundo = Id::unique("tv-destaque-2");
        match self.achar(&i.loja, &i.objeto) {
            Some(j) => {
                let acao = self.acao_do_jogo(&j);
                let nome = self.nome_da_acao(acao, &j);
                let (_, t) = self.tv_botao(ui, tv, m, segundo, canto, altura, &nome, Some(if acao == janelas::Acao::Jogar { Icone::PJogar } else { Icone::PBaixar }), Jeito::Principal, true, DESTAQUE);
                if t.tocou() {
                    self.fazer_a_acao(tv, &j);
                }
            }
            None => {
                let (_, t) = self.tv_botao(ui, tv, m, segundo, canto, altura, "Adicionar à biblioteca", Some(Icone::PMaisCirculo), Jeito::Normal, true, DESTAQUE);
                if t.tocou() {
                    self.mandar_e_avisar("addGameToLibrary", json!([i.loja, i.objeto, i.titulo]), "Adicionado à biblioteca", "O jogo não foi adicionado");
                }
            }
        }
        if tv.foco.pecas[ja..].iter().any(|x| tv.foco.em(x.id)) && tv.foco.alvo.is_some() {
            tv.foco.alvo = Some(q);
        }
        let mut y = y - 40.0 * d;
        if !i.descricao.is_empty() {
            let g = paragrafo(&p, &i.descricao, medio(16.0 * m.px), TEXTO_SUAVE, 520.0 * d, 6, 1.35);
            y -= g.size().y;
            p.galley(pos2(x, y), g, TEXTO_SUAVE);
            y -= 40.0 * d;
        }
        let lugar = Rect::from_min_size(pos2(x, y - 260.0 * d), vec2(520.0, 260.0) * d);
        if i.logo.is_empty() || matches!(self.kit.logo(&p, lugar, Align2::LEFT_CENTER, &i.logo), Foto::Falhou) {
            let g = titulao(&p, &i.titulo, 56.0 * m.px, 1100.0 * d, 2, 1.0, 0.0);
            p.galley(pos2(x, y - g.size().y), g, TEXTO);
        }
    }

    /// Uma fileira que anda para o lado. Devolve onde ela acaba.
    #[allow(clippy::too_many_arguments)]
    fn fileira_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, y: f32, qual: usize, nome: &str, lista: &[Item]) -> f32 {
        let d = m.d;
        let p = ui.painter().clone();
        let (x, fim) = (m.area.left() + 64.0 * d, m.area.right() - 64.0 * d);
        let lado = 44.0 * d;
        escrever(&p, pos2(x, y + lado / 2.0), Align2::LEFT_CENTER, nome, titulo_forte(24.0 * m.px), TEXTO_SUAVE);
        let em_pe = qual == 0;
        let w = if em_pe { 350.0 * d } else { 500.0 * d };
        let capa = if em_pe { w * 400.0 / 268.0 } else { w * 215.0 / 460.0 };
        let linha = 18.7 * m.px;
        let h = capa + if em_pe { 20.0 * d } else { 16.0 * d } + 2.0 * linha + 12.0 * d;
        let passo = w + 26.0 * d;
        let limite = (lista.len() as f32 * passo - 16.0 * d - (fim - x)).max(0.0);
        let id = |i: usize| Id::unique(("tv-fileira", qual, i));
        // O cartão em foco fica no começo da fileira.
        if let Some(i) = (0..lista.len()).find(|i| tv.foco.em(id(*i))) {
            tv.descobertas.alvos[qual] = i as f32 * passo;
        }
        let alvo = tv.descobertas.alvos[qual].clamp(0.0, limite);
        for (k, (icone, novo)) in [(Icone::PEsquerda, alvo - passo * 2.0), (Icone::PDireita, alvo + passo * 2.0)].into_iter().enumerate() {
            let q = Rect::from_min_size(pos2(fim - lado - (1 - k) as f32 * (lado + 12.0 * d), y), Vec2::splat(lado));
            let pode = if k == 0 { alvo > 1.0 } else { alvo < limite - 1.0 };
            let r = (tv.foco.ativa == PAGINA).then(|| ui.interact(q.intersect(ui.clip_rect()), Id::unique(("tv-andar", qual, k)), Sense::click()));
            let some = if pode { 1.0 } else { 0.5 };
            p.rect(q, (4.0 * d) as u8, com(if r.as_ref().is_some_and(|r| r.hovered()) { SUPERFICIE_3 } else { SUPERFICIE_2 }, some), Stroke::new(1.0, branco(26)), StrokeKind::Inside);
            self.kit.icone(&p, icone, q.center(), 20.0 * d, com(TEXTO_SUAVE, some));
            if r.is_some_and(|r| r.clicked()) && pode {
                tv.descobertas.alvos[qual] = novo.clamp(0.0, limite);
                tv.foco.focos[PAGINA] = None;
            }
        }
        let topo = y + lado + 12.0 * d;
        let rolagem = ui.ctx().animate_value_with_time(Id::unique(("tv-rolagem-da-fileira", qual)), alvo, 0.25);
        let janela = Rect::from_min_max(pos2(x - 5.0 * d, topo - 5.0 * d), pos2(fim, topo + h + 5.0 * d));
        let corte = ui.clip_rect();
        ui.set_clip_rect(janela.intersect(corte));
        let recorte = ui.painter().clone();
        for (i, item) in lista.iter().enumerate() {
            let q = Rect::from_min_size(pos2(x + i as f32 * passo - rolagem, topo), vec2(w, h));
            let t = tv.foco.peca(ui, id(i), q, FILEIRAS + qual as u8);
            if t.tocou() {
                tv.ir(Pagina::DoJogo(item.loja.clone(), item.objeto.clone(), item.titulo.clone()));
            }
            if t.direito || t.foco && std::mem::take(&mut tv.foco.t.x) {
                self.abrir_opcoes_do_item(tv, item, q, m.u);
            }
            if !q.intersects(janela) || !q.intersects(corte) {
                continue;
            }
            let raio = (8.0 * d) as u8;
            let perto = ui.ctx().animate_bool_with_time(id(i).with("perto"), t.foco || t.mouse, 0.2);
            if perto > 0.0 {
                recorte.rect(q, raio, com(SUPERFICIE, perto), Stroke::new(1.0, com(branco(26), perto)), StrokeKind::Inside);
            }
            if t.foco {
                recorte.rect_stroke(q.expand(2.0), raio + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
            }
            let lugar = q.with_max_y(q.top() + capa);
            if em_pe {
                let artes: Vec<String> = [&item.capa, &item.larga].into_iter().filter(|a| !a.is_empty()).cloned().collect();
                if artes.is_empty() || !self.kit.arte(&recorte, lugar, (4.0 * d) as u8, &artes, lugar.size()) {
                    self.imagem_do_item(&recorte, lugar, ((4.0 * d) as u8).into(), item);
                }
            } else {
                self.arte_do_item(&recorte, lugar, (4.0 * d) as u8, item);
            }
            reflexo(&recorte, lugar, perto > 0.5);
            let recuo = 8.0 * d * perto;
            let ty = lugar.bottom() + if em_pe { 20.0 * d } else { 16.0 * d };
            let g = compor(&recorte, &item.titulo, negrito(14.0 * m.px), TEXTO_SUAVE, w - 2.0 * recuo, 1);
            recorte.galley(pos2(q.left() + recuo, ty), g, TEXTO_SUAVE);
            let mut fontes = item.fontes.clone();
            fontes.dedup();
            let n = fontes.len();
            escrever(&recorte, pos2(q.left() + recuo, ty + linha + 4.0 * d), Align2::LEFT_TOP, &format!("{n} {}", if n == 1 { "fonte de download" } else { "fontes de download" }), corpo(14.0 * m.px), TEXTO_FRACO);
        }
        ui.set_clip_rect(corte);
        if alvo < limite - 1.0 {
            self.kit.degrade_reto(&p, janela.with_min_x(fim - 240.0 * d), 0, com(FUNDO, 0.0), FUNDO, Sentido::Direita);
        }
        topo + h
    }

    fn cartao_do_desafio(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, i: &Item) {
        let d = m.d;
        let id = Id::unique(("tv-desafio", &i.loja, &i.objeto));
        let t = tv.foco.peca(ui, id, q, FILEIRAS + 2);
        if t.tocou() {
            tv.ir(Pagina::DoJogo(i.loja.clone(), i.objeto.clone(), i.titulo.clone()));
        }
        if t.direito || t.foco && std::mem::take(&mut tv.foco.t.x) {
            self.abrir_opcoes_do_item(tv, i, q, m.u);
        }
        let p = ui.painter().clone();
        if !q.intersects(p.clip_rect()) {
            return;
        }
        let raio = (8.0 * d) as u8;
        if t.foco || t.mouse {
            p.rect(q, raio, SUPERFICIE, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
        }
        if t.foco {
            p.rect_stroke(q.expand(3.0), raio + 3, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let capa = Rect::from_min_size(q.min + vec2(1.0, 1.0), vec2(280.0 * d, q.height() - 2.0));
        if !self.kit.foto(&p, capa, (4.0 * d) as u8, if i.larga.is_empty() { &i.cartao } else { &i.larga }) {
            self.imagem_do_item(&p, capa, ((4.0 * d) as u8).into(), i);
        }
        let x = capa.right() + 16.0 * d;
        let l = q.right() - 8.0 * d - x;
        let nome = compor(&p, &i.titulo, negrito(16.0 * m.px), TEXTO_SUAVE, l, 1);
        let generos = (!i.generos.is_empty()).then(|| compor(&p, &i.generos, corpo(14.0 * m.px), TEXTO_FRACO, l, 1));
        let meio = generos.as_ref().map_or(0.0, |g| g.size().y + 4.0 * d);
        let alto = nome.size().y + meio + 12.0 * d + altura_da_fonte(m);
        let mut y = q.center().y - alto / 2.0;
        let passo = nome.size().y;
        p.galley(pos2(x, y), nome, TEXTO_SUAVE);
        y += passo;
        if let Some(g) = generos {
            p.galley(pos2(x, y + 4.0 * d), g, TEXTO_FRACO);
        }
        y += meio + 12.0 * d;
        fontes_do_item(&p, m, pos2(x, y), q.right() - 8.0 * d, &i.fontes);
    }
}
