//! Biblioteca: o jogo de agora em destaque, os filtros e todos os jogos em capas ou em lista.

use std::cmp::Reverse;

use super::jogos::{combina, dia_relativo};
use super::*;
use crate::dados::Jogo;
use crate::imagens::Foto;
use crate::telas::biblioteca::{capa_do_jogo, simples};

const DESTAQUE: u8 = 1;
const FERRAMENTAS: u8 = 2;
const ABAS_DELA: u8 = 3;
const JOGOS: u8 = 4;

const ORDENS: [&str; 6] = ["Jogados por último", "Mais jogados", "Nome (A–Z)", "Nome (Z–A)", "Adicionados por último", "Adicionados primeiro"];
const FILTROS: [&str; 4] = ["Todos os jogos", "Instalados", "Não instalados", "Nunca jogados"];

#[derive(Default)]
pub struct Estado {
    lida: bool,
    busca: String,
    ordem: usize,
    filtro: usize,
    em_lista: bool,
    /// "todos", "favoritos", "completos" ou o código de uma coleção.
    aba: String,
    /// Qual dos últimos jogados está no destaque, e desde quando.
    destaque: usize,
    trocou: Option<Instant>,
}

fn completo(j: &Jogo) -> bool {
    j.conquistas.1 > 0 && j.conquistas.0 >= j.conquistas.1
}

/// "23 minutos jogados", "2,5 horas jogadas"…
fn jogado(ms: f64) -> String {
    let segundos = (ms / 1000.0) as u64;
    let com = |n: u64, um: &str, varios: &str| if n == 1 { format!("1 {um}") } else { format!("{} {varios}", crate::dados::milhares(n)) };
    match segundos {
        0 => "Nunca jogado".into(),
        1..=59 => com(segundos, "segundo jogado", "segundos jogados"),
        60..=3599 => com(segundos / 60, "minuto jogado", "minutos jogados"),
        _ => com(segundos / 3600, "hora jogada", "horas jogadas"),
    }
}

fn arrumar(lista: &mut [Jogo], ordem: usize) {
    let nome = |j: &Jogo| simples(&j.titulo);
    match ordem {
        1 => lista.sort_by_cached_key(|j| (Reverse(j.tempo as u64), nome(j))),
        2 => lista.sort_by_cached_key(nome),
        3 => lista.sort_by_cached_key(|j| Reverse(nome(j))),
        4 => lista.sort_by_cached_key(|j| (Reverse(j.adicionado), nome(j))),
        5 => lista.sort_by_cached_key(|j| (j.adicionado == 0, j.adicionado, nome(j))),
        _ => lista.sort_by_cached_key(|j| (Reverse(j.ultima), nome(j))),
    }
}

impl App {
    pub(super) fn tv_biblioteca(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let d = m.d;
        if !std::mem::replace(&mut tv.biblioteca.lida, true) {
            let g = self.guardado.pegar("/tv-biblioteca");
            let n = |c: &str, ate: usize| (g[c].as_u64().unwrap_or(0) as usize).min(ate);
            (tv.biblioteca.ordem, tv.biblioteca.filtro, tv.biblioteca.em_lista) = (n("ordem", 5), n("filtro", 3), g["lista"] == true);
            tv.biblioteca.aba = "todos".into();
        }
        match tv.escolha {
            Some(("ordem-da-biblioteca", i)) => (tv.biblioteca.ordem, tv.escolha) = (i, None),
            Some(("filtro-da-biblioteca", i)) => (tv.biblioteca.filtro, tv.escolha) = (i, None),
            _ => {}
        }
        self.lateral.receber();
        let todos: Vec<Jogo> = self.jogos.iter().filter(|j| !self.jogo_trancado(j)).cloned().collect();
        tv.dica(Botao::A, "Selecionar");
        tv.dica(Botao::X, "Opções");
        tv.dica(Botao::Y, "Buscar");
        tv.dica(Botao::B, "Voltar");
        if todos.is_empty() {
            if self.jogos_prontos {
                escrever(ui.painter(), m.area.center(), Align2::CENTER_CENTER, "Nenhum jogo na biblioteca", corpo(16.0 * m.px), TEXTO_SUAVE);
            }
            return;
        }
        let busca = Id::unique("tv-busca-da-biblioteca");
        if tv.foco.ativa == PAGINA && std::mem::take(&mut tv.foco.t.y) {
            tv.foco.por(busca);
            tv.foco.escrevendo = Some(busca);
            if crate::controle::tem() {
                tv.teclado = Some(janelas::Teclado::default());
                tv.foco.esquecer(TECLADO);
            }
        }

        let rolou = tv.comecar_rolagem(ui, "biblioteca", m.area);
        tv.rolou = rolou > 8.0;
        let comeco = m.area.top() - rolou;
        let destaque = Rect::from_min_size(pos2(m.area.left(), comeco), vec2(m.area.width(), 620.0 * d));
        self.destaque_da_biblioteca(ui, tv, m, destaque, &todos);

        // Título, busca e jeitos de ver.
        let (x, fim) = (m.area.left() + 64.0 * d, m.area.right() - 64.0 * d);
        let p = ui.painter().clone();
        let mut y = destaque.bottom() + 14.0 * d;
        y = escrever(&p, pos2(x, y), Align2::LEFT_TOP, "Sua biblioteca", titulo_forte(24.0 * m.px), TEXTO).bottom() + 16.0 * d;
        let alto = 44.0 * m.px;
        let mut texto = std::mem::take(&mut tv.biblioteca.busca);
        let pronto = self.tv_campo(ui, tv, busca, Rect::from_min_size(pos2(x, y), vec2(450.0 * d, alto)), &mut texto, "Procurar na biblioteca", 14.0 * m.px, 8.0 * d, FERRAMENTAS);
        tv.biblioteca.busca = texto;
        let mut bx = x + 450.0 * d + 12.0 * d;
        p.vline(bx + 0.5, y + alto / 2.0 - 14.0 * d..=y + alto / 2.0 + 14.0 * d, Stroke::new(1.0, com(TEXTO_FRACO, 0.7)));
        bx += 13.0 * d;
        for (nome, opcoes, atual, icone) in [("ordem-da-biblioteca", &ORDENS[..], tv.biblioteca.ordem, Icone::POrdem), ("filtro-da-biblioteca", &FILTROS[..], tv.biblioteca.filtro, Icone::PFunil)] {
            let l = medir(&p, opcoes[atual], corpo(14.0 * m.px)).x + 22.0 * m.px + 16.0 * m.px + 56.0 * d;
            self.tv_lista(ui, tv, m, nome, Rect::from_min_size(pos2(bx, y + (alto - 44.0 * d) / 2.0), vec2(l, 44.0 * d)), Some(icone), opcoes, atual, FERRAMENTAS);
            bx += l + 12.0 * d;
        }
        let lado = 44.0 * m.px;
        for (i, icone) in [(1, Icone::PGrade), (0, Icone::PLista)] {
            let q = Rect::from_min_size(pos2(fim - lado - (1 - i) as f32 * (lado + 8.0 * d), y), Vec2::splat(lado));
            let este = tv.biblioteca.em_lista == (i == 0);
            let (_, t) = self.tv_botao_em(ui, tv, m, Id::unique(("tv-jeito", i)), q, "", Some(icone), if este { Jeito::Principal } else { Jeito::Normal }, true, FERRAMENTAS);
            if t.tocou() {
                tv.biblioteca.em_lista = i == 0;
            }
        }
        y += alto + 40.0 * d;

        // Abas: todos, favoritos, completos e as coleções.
        let mut abas = vec![("todos".to_string(), "Todos".to_string(), todos.len()), ("favoritos".into(), "Favoritos".into(), todos.iter().filter(|j| j.favorito).count()), ("completos".into(), "Completos".into(), todos.iter().filter(|j| completo(j)).count())];
        let mut colecoes: Vec<(String, String)> = self.lateral.colecoes.iter().filter(|c| self.lateral_mostra(&c.id)).map(|c| (c.id.clone(), c.nome.clone())).collect();
        colecoes.sort_by_cached_key(|c| simples(&c.1));
        abas.extend(colecoes.into_iter().map(|(id, nome)| {
            let n = todos.iter().filter(|j| j.colecoes.contains(&id)).count();
            (id, nome, n)
        }));
        if !abas.iter().any(|a| a.0 == tv.biblioteca.aba) {
            tv.biblioteca.aba = "todos".into();
        }
        let base = y + 19.0 * m.px + 15.0 * d;
        p.hline(x..=fim, base - 0.5, Stroke::new(1.0, misturar(FUNDO, VERDE, 0.14)));
        let mut ax = x + 16.0 * d;
        for (id, nome, n) in &abas {
            let texto = format!("{nome} ({n})");
            let l = medir(&p, &texto, corpo(14.0 * m.px)).x;
            let q = Rect::from_min_size(pos2(ax - 6.0 * d, y - 6.0 * d), vec2(l + 12.0 * d, 19.0 * m.px + 14.0 * d));
            if ax + l > fim {
                break;
            }
            let t = tv.foco.peca(ui, Id::unique(("tv-aba-da-biblioteca", id)), q, ABAS_DELA);
            let esta = *id == tv.biblioteca.aba;
            escrever(&p, pos2(ax, y), Align2::LEFT_TOP, &texto, corpo(14.0 * m.px), if t.foco { TEXTO } else if esta || t.mouse { TEXTO_SUAVE } else { TEXTO_FRACO });
            if esta {
                p.rect_filled(Rect::from_min_max(pos2(ax - 4.0 * d, base - 3.0), pos2(ax + l + 4.0 * d, base)), 0, TEXTO_SUAVE);
            }
            if t.foco {
                p.rect_stroke(q, (6.0 * d) as u8, Stroke::new(3.0, VERDE), StrokeKind::Outside);
            }
            if t.tocou() {
                tv.biblioteca.aba = id.clone();
            }
            ax += l + 48.0 * d;
        }
        y = base + 33.0 * d;

        let e = &tv.biblioteca;
        let mut lista: Vec<Jogo> = todos
            .into_iter()
            .filter(|j| match e.aba.as_str() {
                "todos" => true,
                "favoritos" => j.favorito,
                "completos" => completo(j),
                c => j.colecoes.iter().any(|x| x == c),
            })
            .filter(|j| match e.filtro {
                1 => !j.programa.is_empty(),
                2 => j.programa.is_empty(),
                3 => j.tempo <= 0.0,
                _ => true,
            })
            .filter(|j| combina(&e.busca, &j.titulo))
            .collect();
        arrumar(&mut lista, e.ordem);
        let novo = json!({ "ordem": e.ordem, "filtro": e.filtro, "lista": e.em_lista });
        if *self.guardado.pegar("/tv-biblioteca") != novo {
            self.guardado.por("tv-biblioteca", novo);
        }
        if pronto {
            if let Some(j) = lista.first() {
                tv.foco.por(id_do_jogo(j));
            }
        }
        let largura = m.tudo.width();
        let em_lista = tv.biblioteca.em_lista;
        let (n, vao, entre) = if em_lista { (if largura >= 2240.0 { 4 } else { 3 }, 32.0 * d, 32.0 * d) } else { (if largura >= 2560.0 { 6 } else if largura >= 1920.0 { 5 } else { 4 }, 32.0, 64.0 * d) };
        let w = (fim - x - vao * (n - 1) as f32) / n as f32;
        let capa = if em_lista { w * 215.0 / 460.0 } else { w * 1.5 };
        let h = capa + 8.0 * d + 3.0 * 18.7 * m.px + 20.0 * d;
        for (i, j) in lista.iter().enumerate() {
            let q = Rect::from_min_size(pos2(x + (i % n) as f32 * (w + vao), y + (i / n) as f32 * (h + entre)), vec2(w, h));
            self.jogo_da_biblioteca(ui, tv, m, q, capa, j, em_lista);
        }
        y += lista.len().div_ceil(n) as f32 * (h + entre);
        if lista.is_empty() {
            escrever(&p, pos2(x, y), Align2::LEFT_TOP, "Nenhum jogo aqui.", corpo(16.0 * m.px), TEXTO_FRACO);
            y += 200.0 * d;
        }
        let folga = m.topo() - m.area.top() + 24.0 * d;
        tv.acabar_rolagem("biblioteca", m.area, y - comeco, (folga, 32.0 * d));
    }

    fn lateral_mostra(&self, colecao: &str) -> bool {
        self.lateral.destravada || !self.ajustes_da_colecao(colecao).2
    }

    fn destaque_da_biblioteca(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, todos: &[Jogo]) {
        let d = m.d;
        let mut ultimos: Vec<&Jogo> = todos.iter().filter(|j| j.ultima > 0).collect();
        ultimos.sort_by_key(|j| Reverse(j.ultima));
        ultimos.truncate(3);
        // Um jogo por minuto.
        let e = &mut tv.biblioteca;
        let desde = *e.trocou.get_or_insert_with(Instant::now);
        if ultimos.len() > 1 && desde.elapsed() > Duration::from_secs(60) {
            e.destaque += 1;
            e.trocou = Some(Instant::now());
        }
        let principal = Id::unique("tv-destaque");
        let Some(j) = ultimos.get(e.destaque % ultimos.len().max(1)).copied().or(todos.first()) else { return };
        let p = ui.painter().clone();
        self.tv_destaque(&p, q, &artes_de_fundo(j), false);
        let x = q.left() + 64.0 * d;
        let base = q.bottom() - 64.0 * d;
        let altura = 44.0 * m.px;
        let y = base - altura;
        tv.foco.comecar_em(principal);
        let ja = tv.foco.pecas.len();
        let acao = self.acao_do_jogo(j);
        let icone = match acao {
            janelas::Acao::Jogar => Icone::PJogar,
            janelas::Acao::Fechar => Icone::PParar,
            janelas::Acao::Achar => Icone::PArquivo,
            _ => Icone::PBaixar,
        };
        let nome = self.nome_da_acao(acao, j);
        let (r, t) = self.tv_botao(ui, tv, m, principal, pos2(x, y), altura, &nome, Some(icone), Jeito::Principal, true, DESTAQUE);
        if t.tocou() {
            self.fazer_a_acao(tv, j);
        }
        let bx = r.right() + 16.0 * d;
        p.vline(bx + 0.5, y + altura / 2.0 - 14.0 * d..=y + altura / 2.0 + 14.0 * d, Stroke::new(1.0, com(TEXTO_FRACO, 0.7)));
        let (_, t) = self.tv_botao(ui, tv, m, Id::unique("tv-favorito"), pos2(bx + 17.0 * d, y), altura, "", Some(if j.favorito { Icone::PCoracaoCheio } else { Icone::PCoracao }), Jeito::Normal, true, DESTAQUE);
        if t.tocou() {
            self.favoritar(j);
        }
        if tv.foco.pecas[ja..].iter().any(|x| tv.foco.em(x.id)) && tv.foco.alvo.is_some() {
            tv.foco.alvo = Some(q);
        }
        let mut y = y - 24.0 * d;
        let quando = if j.ultima > 0 { format!("Última vez {}", dia_relativo(j.ultima)) } else { "Nunca jogado".into() };
        escrever(&p, pos2(x, y - 8.0 * m.px), Align2::LEFT_CENTER, &quando, medio(16.0 * m.px), TEXTO_FRACO);
        y -= 16.0 * m.px + 8.0 * d;
        escrever(&p, pos2(x, y - 10.0 * m.px), Align2::LEFT_CENTER, "Continue jogando:", negrito(20.0 * m.px), TEXTO_SUAVE);
        y -= 20.0 * m.px + 24.0 * d;
        let lugar = Rect::from_min_size(pos2(x, y - 210.0 * d), vec2(337.0, 210.0) * d);
        if j.logo.is_empty() || matches!(self.kit.logo(&p, lugar, Align2::LEFT_CENTER, &j.logo), Foto::Falhou) {
            let g = titulao(&p, &j.titulo, 48.0 * m.px, 760.0 * d, 2, 1.1, 0.0);
            p.galley(pos2(x, y - g.size().y), g, TEXTO);
        }

        // Conquistas e horas.
        let l = 420.0 * d;
        let w = (l - 4.0 * d) / 2.0;
        let horas = if j.tempo <= 0.0 { "0h".into() } else { format!("{}h", ((j.tempo / 3_600_000.0).round() as u64).max(1)) };
        for (i, (icone, valor, nome)) in [(Icone::PTrofeu, j.conquistas.0.to_string(), "Conquistas"), (Icone::PRelogio, horas, "Horas jogadas")].into_iter().enumerate() {
            let bx = q.right() - 64.0 * d - l + i as f32 * (w + 4.0 * d);
            let rodape = Rect::from_min_size(pos2(bx, base - 37.0 * d.max(m.px)), vec2(w, 37.0 * d.max(m.px)));
            let topo = Rect::from_min_size(pos2(bx, rodape.top() - 95.0 * d), vec2(w, 91.0 * d));
            let r = (8.0 * d) as u8;
            let (e, f) = if i == 0 { (r, 0) } else { (0, r) };
            p.rect_filled(topo, egui::CornerRadius { nw: e, ne: f, ..Default::default() }, SUPERFICIE);
            p.rect_filled(rodape, egui::CornerRadius { sw: e, se: f, ..Default::default() }, SUPERFICIE);
            let g = p.layout_no_wrap(valor, negrito(28.0 * m.px), TEXTO_SUAVE);
            let e = topo.center().x - (g.size().x + 32.0 * m.px) / 2.0;
            self.kit.icone(&p, icone, pos2(e + 14.0 * m.px, topo.center().y), 28.0 * m.px, TEXTO_SUAVE);
            p.galley(pos2(e + 32.0 * m.px, topo.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
            escrever(&p, rodape.center(), Align2::CENTER_CENTER, nome, corpo(16.0 * m.px), TEXTO_FRACO);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn jogo_da_biblioteca(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, capa: f32, j: &Jogo, em_lista: bool) {
        let d = m.d;
        let id = id_do_jogo(j);
        let t = tv.foco.peca(ui, id, q, JOGOS);
        if t.tocou() {
            tv.ir(Pagina::DoJogo(j.loja.clone(), j.objeto.clone(), j.titulo.clone()));
        }
        if t.direito || t.foco && std::mem::take(&mut tv.foco.t.x) {
            self.abrir_opcoes_do_jogo(tv, j, q, m.u);
        }
        let p = ui.painter().clone();
        if !q.intersects(p.clip_rect()) {
            return;
        }
        let raio = (8.0 * d) as u8;
        let perto = ui.ctx().animate_bool_with_time(id.with("perto"), t.foco || t.mouse, 0.2);
        if perto > 0.0 {
            p.rect(q, raio, com(SUPERFICIE, perto), Stroke::new(1.0, com(branco(26), perto)), StrokeKind::Inside);
        }
        if t.foco {
            p.rect_stroke(q.expand(3.0), raio + 3, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let lugar = q.with_max_y(q.top() + capa);
        let artes: Vec<String> = if em_lista { artes_de_fundo(j).into_iter().chain(artes_largas(j)).collect() } else { [&j.capa, &j.larga, &j.icone].into_iter().filter(|a| !a.is_empty()).cloned().collect() };
        if artes.is_empty() || !self.kit.arte(&p, lugar, (4.0 * d) as u8, &artes, lugar.size()) {
            capa_do_jogo(&mut self.kit, &p, lugar, (4.0 * d) as u8, j);
        }
        reflexo(&p, lugar, perto > 0.5);
        let recuo = 8.0 * d * perto;
        let (x, l) = (q.left() + recuo, q.width() - 2.0 * recuo);
        let linha = 18.7 * m.px;
        let mut y = lugar.bottom() + 8.0 * d;
        let g = compor(&p, &j.titulo, negrito(14.0 * m.px), TEXTO_SUAVE, l, 1);
        p.galley(pos2(x, y), g, TEXTO_SUAVE);
        y += linha + 4.0 * d;
        escrever(&p, pos2(x, y), Align2::LEFT_TOP, &jogado(j.tempo), corpo(14.0 * m.px), TEXTO_FRACO);
        y += linha + 8.0 * d;
        let (ganhas, total) = j.conquistas;
        if total > 0 {
            let cor = LARANJA;
            let clara = misturar(Color32::WHITE, cor, 0.7);
            let meio = y + linha / 2.0;
            self.kit.icone(&p, Icone::PTrofeuCheio, pos2(x + 8.0 * m.px, meio), 16.0 * m.px, clara);
            let t = escrever(&p, pos2(x + 16.0 * m.px + 4.0 * d, meio), Align2::LEFT_CENTER, &format!("{ganhas}/{total}"), corpo(14.0 * m.px), clara);
            let b = Rect::from_min_size(pos2(t.right() + 8.0 * d, meio - 2.0 * d), vec2(100.0 * d, 4.0 * d));
            trilho(&p, b, ganhas as f32 / total as f32, com(cor, 0.2), cor);
        }
    }
}

fn id_do_jogo(j: &Jogo) -> Id {
    Id::unique(("tv-da-biblioteca", &j.id))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ordens_e_textos() {
        let j = |titulo: &str, tempo: f64, ultima: i64, adicionado: i64| Jogo { titulo: titulo.into(), tempo, ultima, adicionado, ..Default::default() };
        let mut lista = [j("Beta", 5.0, 1, 30), j("alfa", 9.0, 0, 10), j("Çeta", 1.0, 7, 20)];
        for (ordem, certo) in [(0, ["Çeta", "Beta", "alfa"]), (1, ["alfa", "Beta", "Çeta"]), (2, ["alfa", "Beta", "Çeta"]), (3, ["Çeta", "Beta", "alfa"]), (4, ["Beta", "Çeta", "alfa"]), (5, ["alfa", "Çeta", "Beta"])] {
            arrumar(&mut lista, ordem);
            assert_eq!(lista.iter().map(|j| j.titulo.as_str()).collect::<Vec<_>>(), certo, "{ordem}");
        }
        assert_eq!(jogado(0.0), "Nunca jogado");
        assert_eq!(jogado(60_000.0), "1 minuto jogado");
        assert_eq!(jogado(7_300_000.0), "2 horas jogadas");
    }
}
