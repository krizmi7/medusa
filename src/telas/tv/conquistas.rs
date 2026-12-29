//! Conquistas: a lista à esquerda e, à direita, o cartão do que está escolhido.

use super::*;
use crate::dados::{dia_e_hora, Jogo};
use crate::telas::conquistas::Conquista;

const LISTA: u8 = 1;
const EMULADOR: Color32 = LARANJA;
const DA_STEAM: Color32 = Color32::from_rgb(0x7a, 0xb2, 0xff);

#[derive(Default)]
pub struct Estado {
    pub escolhida: Option<Id>,
    pedida: bool,
}

/// Nome, explicação e cor de onde veio a prova: os tipos nunca se confundem.
fn origem(qual: &str) -> Option<(&'static str, &'static str, Color32)> {
    Some(match qual {
        "medusa-local" => ("Local da Medusa", "comprovada pelo save ou pelo jogo", VERDE_FORTE),
        "goldberg" => ("Goldberg", "registrada pelo emulador", EMULADOR),
        "emulador" => ("Emulador", "registrada pelo emulador", EMULADOR),
        "steam-importado" => ("Steam", "cópia do que a Steam guarda", DA_STEAM),
        _ => return None,
    })
}

fn porcento(n: f32) -> String {
    let t = format!("{n:.1}").replace('.', ",");
    crate::ingles::numero(t.strip_suffix(",0").map(String::from).unwrap_or(t))
}

fn raridade(n: f32) -> String {
    let nome = match n {
        50.0.. => "Comum",
        25.0.. => "Incomum",
        10.0.. => "Rara",
        3.0.. => "Épica",
        1.0.. => "Lendária",
        _ => "Mítica",
    };
    format!("{nome}, {}% dos jogadores", porcento(n))
}

/// As ganhas primeiro (as mais novas antes); depois as mais fáceis.
fn em_ordem(lista: &[Conquista]) -> Vec<&Conquista> {
    let mut v: Vec<&Conquista> = lista.iter().collect();
    v.sort_by(|a, b| b.ganha.cmp(&a.ganha).then_with(|| if a.ganha { b.quando.cmp(&a.quando) } else { b.jogadores.unwrap_or(-1.0).total_cmp(&a.jogadores.unwrap_or(-1.0)) }));
    v
}

struct Fato {
    valor: String,
    nome: String,
    cor: Color32,
}

impl Fato {
    fn novo(valor: impl Into<String>, nome: &str) -> Fato {
        Fato { valor: valor.into(), nome: nome.into(), cor: TEXTO }
    }
}

struct Linha<'a> {
    id: Id,
    /// Largura e altura da imagem, e a imagem.
    larga: bool,
    imagens: Vec<String>,
    apagada: bool,
    nome: &'a str,
    nota: String,
    /// Barra de progresso no lugar da nota.
    parte: Option<f32>,
}

impl App {
    fn icone_da_conquista(&mut self, p: &egui::Painter, q: Rect, raio: f32, icone: &str, apagado: bool) {
        p.rect_filled(q, raio as u8, SUPERFICIE_3);
        let icone = if apagado && !icone.is_empty() { format!("cinza:{icone}") } else { icone.to_string() };
        if !self.kit.foto_com(p, q, raio as u8, &icone, if apagado { 0.6 } else { 1.0 }) {
            self.kit.icone(p, Icone::PTrofeuCheio, q.center(), q.width() * 0.48, TEXTO_FRACO);
        }
    }

    /// A lista da esquerda. Devolve qual está escolhida e qual foi aberta.
    fn tv_lista_de_conquistas(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, topo: f32, linhas: &[Linha], vazio: &str) -> (usize, Option<usize>) {
        let u = m.u;
        let coluna = Rect::from_min_max(pos2(m.area.left() + 44.0 * u, topo), pos2(m.area.left() + 756.0 * u, m.area.bottom()));
        let corte = ui.clip_rect();
        ui.set_clip_rect(coluna);
        let p = ui.painter().clone();
        let rolou = tv.comecar_rolagem(ui, "lista", coluna);
        let comeco = coluna.top() + 6.0 * u - rolou;
        if let Some(l) = linhas.iter().find(|l| tv.foco.em(l.id)) {
            tv.conquistas.escolhida = Some(l.id);
        }
        let escolhida = linhas.iter().position(|l| Some(l.id) == tv.conquistas.escolhida).unwrap_or(0);
        if let Some(l) = linhas.get(escolhida) {
            tv.foco.comecar_em(l.id);
            tv.foco.desviar(BARRA, Lado::Baixo, l.id);
        }
        let mut aberta = None;
        for (i, l) in linhas.iter().enumerate() {
            let q = Rect::from_min_size(pos2(coluna.left() + 6.0 * u, comeco + i as f32 * 112.0 * u), vec2(700.0 * u, 104.0 * u));
            let t = tv.foco.peca(ui, l.id, q, LISTA);
            if t.apertou || t.duplo {
                aberta = Some(i);
            }
            if !q.intersects(coluna) {
                continue;
            }
            p.rect_filled(q, (16.0 * u) as u8, if t.foco { VERDE } else if i == escolhida { SUPERFICIE_3 } else if t.mouse { branco(13) } else { NADA });
            let (cor, fraca) = if t.foco { (VERDE_TINTA, VERDE_TINTA) } else { (TEXTO, TEXTO_SUAVE) };
            let medida = if l.larga { vec2(146.0, 146.0 * 215.0 / 460.0) } else { vec2(72.0, 72.0) } * u;
            let imagem = Rect::from_min_size(pos2(q.left() + 16.0 * u, q.center().y - medida.y / 2.0), medida);
            if !l.larga {
                self.icone_da_conquista(&p, imagem, 14.0 * u, l.imagens.first().map_or("", |x| x), l.apagada);
            } else if !self.kit.arte(&p, imagem, (10.0 * u) as u8, &l.imagens, imagem.size()) {
                p.rect_filled(imagem, (10.0 * u) as u8, SUPERFICIE_3);
                self.kit.icone(&p, Icone::PControle, imagem.center(), 32.0 * u, cor);
            }
            let (x, fim) = (imagem.right() + 22.0 * u, q.right() - 24.0 * u);
            let nome = compor(&p, l.nome, titulo(25.0 * u), cor, fim - x, 1);
            let alto = nome.size().y + 4.0 * u + 26.0 * u;
            let y = q.center().y - alto / 2.0;
            p.galley(pos2(x, y), nome.clone(), cor);
            let meio = y + nome.size().y + 17.0 * u;
            match l.parte {
                Some(parte) => {
                    let n = escrever(&p, pos2(fim, meio), Align2::RIGHT_CENTER, &l.nota, corpo(19.0 * u), fraca);
                    let q = Rect::from_min_max(pos2(x, meio - 3.0 * u), pos2(n.left() - 16.0 * u, meio + 3.0 * u));
                    let (fundo, frente) = if t.foco { (com(VERDE_TINTA, 0.24), VERDE_TINTA) } else { (branco(41), VERDE) };
                    trilho(&p, q, parte, fundo, frente);
                }
                None => {
                    escrever(&p, pos2(x, meio), Align2::LEFT_CENTER, &l.nota, corpo(19.0 * u), fraca);
                }
            }
        }
        if linhas.is_empty() && !vazio.is_empty() {
            escrever(&p, coluna.min + vec2(26.0 * u, 22.0 * u), Align2::LEFT_TOP, vazio, corpo(22.0 * u), TEXTO_SUAVE);
        }
        tv.acabar_rolagem("lista", coluna, linhas.len() as f32 * 112.0 * u + 38.0 * u, (6.0 * u, 40.0 * u));
        ui.set_clip_rect(corte);
        (escolhida, aberta)
    }

    fn topo_da_lista(&mut self, ui: &Ui, m: &Medidas, nome: &str, nota: &str, parte: Option<f32>) -> f32 {
        let u = m.u;
        let p = ui.painter();
        let (x, fim) = (m.area.left() + 64.0 * u, m.area.left() + 736.0 * u);
        let y = m.topo() + 20.0 * u;
        let n = escrever(p, pos2(fim, y + 18.0 * u), Align2::RIGHT_CENTER, nota, corpo(21.0 * u), TEXTO_SUAVE);
        let g = compor(p, nome, titulo(26.0 * u), TEXTO, n.left() - 20.0 * u - x, 1);
        p.galley(pos2(x, y + 17.0 * u - g.size().y / 2.0), g, TEXTO);
        let mut baixo = y + 33.0 * u;
        if let Some(parte) = parte {
            trilho(p, Rect::from_min_max(pos2(x, baixo + 14.0 * u), pos2(fim, baixo + 22.0 * u)), parte, branco(41), VERDE);
            baixo += 22.0 * u;
        }
        baixo + 20.0 * u
    }

    /// O cartão vazio da direita, com a capa. Devolve a área de texto (começa logo abaixo da capa).
    fn cartao_da_conquista(&mut self, ui: &Ui, m: &Medidas, capas: &[String]) -> Rect {
        let u = m.u;
        let p = ui.painter();
        let q = Rect::from_min_max(pos2(m.area.left() + 860.0 * u, m.topo() + 20.0 * u), pos2(m.area.right() - m.margem(), m.area.bottom() - 40.0 * u));
        let raio = 20.0 * u;
        p.rect_filled(q, raio as u8, SUPERFICIE);
        let capa = q.with_max_y(q.top() + q.width() * 620.0 / 1920.0);
        let p = p.with_clip_rect(q);
        p.rect_filled(capa, egui::CornerRadius { nw: raio as u8, ne: raio as u8, ..Default::default() }, SUPERFICIE_3);
        self.kit.arte(&p, capa, 0, capas, capa.size());
        arredondar(&p, q, raio, FUNDO);
        p.rect_stroke(q, raio as u8, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
        q.with_min_y(capa.bottom()).shrink2(vec2(56.0 * u, 0.0))
    }

    fn fatos_da_conquista(&self, p: &egui::Painter, u: f32, area: Rect, y: f32, fatos: &[Fato]) -> f32 {
        let (mut x, mut y) = (area.left(), y);
        for f in fatos {
            let (a, b) = (medir(p, &f.valor, negrito(25.0 * u)), medir(p, &f.nome, corpo(19.0 * u)));
            let l = a.x.max(b.x);
            if x > area.left() && x + l > area.right() {
                x = area.left();
                y += 87.0 * u;
            }
            escrever(p, pos2(x, y + 17.0 * u), Align2::LEFT_CENTER, &f.valor, negrito(25.0 * u), f.cor);
            escrever(p, pos2(x, y + 54.0 * u), Align2::LEFT_CENTER, &f.nome, corpo(19.0 * u), TEXTO_SUAVE);
            x += l + 64.0 * u;
        }
        y + 67.0 * u
    }

    pub(super) fn tv_conquistas(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let u = m.u;
        if !std::mem::replace(&mut tv.conquistas.pedida, true) || self.voltou_ao_foco {
            self.geral.atualizar();
        }
        self.geral.receber();
        // (jogo, posição no resumo, ganhas, total)
        let mut linhas: Vec<(Jogo, Option<usize>, u32, u32)> = self
            .jogos
            .iter()
            .map(|j| {
                let i = self.geral.jogos.iter().position(|g| g.loja == j.loja && g.objeto == j.objeto);
                let (ganhas, total) = i.map(|i| (self.geral.jogos[i].ganhas, self.geral.jogos[i].total)).filter(|x| x.1 > 0).unwrap_or(j.conquistas);
                (j.clone(), i, ganhas, total)
            })
            .filter(|l| l.3 > 0)
            .collect();
        linhas.sort_by_cached_key(|l| (std::cmp::Reverse(l.2), crate::telas::biblioteca::simples(&l.0.titulo)));
        let ganhas: u32 = linhas.iter().map(|l| l.2).sum();
        let titulo_da_lista = format!("{ganhas} {}", if ganhas == 1 { "conquista desbloqueada" } else { "conquistas desbloqueadas" });
        let topo = self.topo_da_lista(ui, m, &titulo_da_lista, &format!("{} {}", linhas.len(), if linhas.len() == 1 { "jogo" } else { "jogos" }), None);
        let pecas: Vec<Linha> = linhas
            .iter()
            .map(|(j, _, g, t)| Linha { id: Id::unique(("tv-conquistas", &j.id)), larga: true, imagens: artes_largas(j), apagada: false, nome: &j.titulo, nota: format!("{g}/{t}"), parte: Some(*g as f32 / *t as f32) })
            .collect();
        let vazio = if self.jogos_prontos { "As conquistas dos seus jogos aparecem aqui." } else { "" };
        let (escolhida, aberta) = self.tv_lista_de_conquistas(ui, tv, m, topo, &pecas, vazio);
        drop(pecas);
        if let Some((j, resumo, ganhas, total)) = linhas.get(escolhida).cloned() {
            let area = self.cartao_da_conquista(ui, m, &artes_de_fundo(&j));
            let p = ui.painter().with_clip_rect(area.expand2(vec2(50.0 * u, 0.0)));
            let mut y = area.top() + 36.0 * u;
            let nome = titulao(&p, &j.titulo, 56.0 * u, area.width(), 2, 1.06, 0.0);
            p.galley(pos2(area.left(), y), nome.clone(), TEXTO);
            y += nome.size().y + (56.0 * 0.08 + 24.0) * u;
            let mut fatos = vec![Fato::novo(format!("{ganhas} de {total}"), "conquistas"), Fato::novo(format!("{}%", ganhas * 100 / total), "completo")];
            if let Some(i) = resumo {
                fatos.extend(self.geral.jogos[i].origens.iter().filter_map(|o| origem(o)).map(|o| Fato { valor: o.0.into(), nome: o.1.into(), cor: o.2 }));
            }
            y = self.fatos_da_conquista(&p, u, area, y, &fatos) + 36.0 * u;
            // As quatro últimas.
            let ultimas: Vec<(String, String, i64)> = self.geral.ganhas.iter().filter(|c| Some(c.jogo) == resumo).take(4).map(|c| (c.icone.clone(), c.nome.clone(), c.quando)).collect();
            let l = (area.width() - 32.0 * u) / 2.0;
            for (i, (icone, nome, quando)) in ultimas.iter().enumerate() {
                let canto = pos2(area.left() + (i % 2) as f32 * (l + 32.0 * u), y + (i / 2) as f32 * 92.0 * u);
                let q = Rect::from_min_size(canto, Vec2::splat(72.0 * u));
                self.icone_da_conquista(&p, q, 14.0 * u, icone, false);
                let g = compor(&p, nome, negrito(21.0 * u), TEXTO, l - 90.0 * u, 1);
                p.galley(pos2(q.right() + 18.0 * u, q.center().y - 1.0 * u - g.size().y), g, TEXTO);
                escrever(&p, pos2(q.right() + 18.0 * u, q.center().y + 3.0 * u), Align2::LEFT_TOP, &dia_e_hora(quando / 1000), corpo(17.0 * u), TEXTO_SUAVE);
            }
        }
        tv.dica(Botao::A, "Ver conquistas");
        tv.dica(Botao::B, "Voltar");
        if let Some((j, ..)) = aberta.map(|i| linhas[i].clone()) {
            tv.ir(Pagina::ConquistasDoJogo(j.loja, j.objeto, j.titulo));
        }
    }

    pub(super) fn tv_conquistas_do_jogo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, loja: &str, objeto: &str, nome: &str) {
        let u = m.u;
        self.acompanhar_jogo(loja, objeto);
        let todas = self.jogo.conquistas.clone();
        let lista = em_ordem(&todas);
        let ganhas = lista.iter().filter(|c| c.ganha).count();
        let nota = if lista.is_empty() { String::new() } else { format!("{ganhas} de {}", lista.len()) };
        let topo = self.topo_da_lista(ui, m, nome, &nota, Some(ganhas as f32 / lista.len().max(1) as f32));
        let linhas: Vec<Linha> = lista
            .iter()
            .enumerate()
            .map(|(i, c)| Linha {
                id: Id::unique(("tv-conquista", i, &c.nome)),
                larga: false,
                imagens: vec![c.icone.clone()],
                apagada: !c.ganha,
                nome: &c.nome,
                nota: match (c.ganha, c.jogadores, c.progresso) {
                    (true, Some(n), _) => raridade(n),
                    (true, None, _) => "Desbloqueada".into(),
                    (false, _, Some((feito, total))) => format!("{feito} de {total}"),
                    _ => "Bloqueada".into(),
                },
                parte: None,
            })
            .collect();
        let vazio = if self.jogo.conquistas_chegaram { "Este jogo não tem conquistas conhecidas." } else { "" };
        let (escolhida, _) = self.tv_lista_de_conquistas(ui, tv, m, topo, &linhas, vazio);
        drop(linhas);
        if let Some(c) = lista.get(escolhida) {
            let meu = self.achar(loja, objeto).unwrap_or_default();
            let mut capas = artes_de_fundo(&meu);
            capas.extend([self.jogo.arte.heroi.clone(), self.jogo.arte.larga.clone()].into_iter().filter(|x| !x.is_empty()));
            let area = self.cartao_da_conquista(ui, m, &capas);
            let p = ui.painter().clone();
            let q = Rect::from_min_size(area.min - vec2(0.0, 72.0 * u), Vec2::splat(152.0 * u));
            p.rect_filled(q.expand(8.0 * u), (34.0 * u) as u8, SUPERFICIE);
            self.icone_da_conquista(&p, q, 26.0 * u, &c.icone, !c.ganha);
            let mut y = q.bottom() + 24.0 * u;
            let t = titulao(&p, &c.nome, 56.0 * u, area.width(), 2, 1.06, 0.0);
            p.galley(pos2(area.left(), y), t.clone(), TEXTO);
            y += t.size().y + (56.0 * 0.08 + 24.0) * u;
            let descricao = if c.oculta && !c.ganha && c.descricao.is_empty() { "Conquista oculta. Continue jogando para revelar." } else { &c.descricao };
            if !descricao.is_empty() {
                let cinza = Color32::from_rgb(0xd5, 0xdf, 0xda);
                let t = paragrafo(&p, descricao, corpo(25.0 * u), cinza, area.width(), 6, 1.45);
                p.galley(pos2(area.left(), y), t.clone(), cinza);
                y += t.size().y + 24.0 * u;
            }
            let mut fatos = vec![match (c.ganha, c.quando) {
                (true, 0) => Fato::novo("Desbloqueada", "sem data registrada"),
                (true, quando) => Fato::novo(dia_e_hora(quando), "desbloqueada"),
                _ => Fato::novo("Bloqueada", "ainda não conquistada"),
            }];
            if let Some(n) = c.jogadores {
                fatos.push(Fato::novo(format!("{}%", porcento(n)), "dos jogadores têm"));
            }
            if let Some(o) = origem(&c.origem).filter(|_| c.ganha) {
                fatos.push(Fato { valor: o.0.into(), nome: o.1.into(), cor: o.2 });
            }
            self.fatos_da_conquista(&p, u, area, y, &fatos);
        }
        tv.dica(Botao::B, "Voltar");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ordem_e_raridade() {
        let c = |nome: &str, ganha: bool, quando: i64, jogadores: f32| Conquista { nome: nome.into(), ganha, quando, jogadores: Some(jogadores), ..Default::default() };
        let lista = [c("facil", false, 0, 90.0), c("velha", true, 5, 1.0), c("dificil", false, 0, 2.0), c("nova", true, 9, 1.0)];
        assert_eq!(em_ordem(&lista).iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(), ["nova", "velha", "facil", "dificil"]);
        assert_eq!(raridade(95.0), "Comum, 95% dos jogadores");
        assert_eq!(raridade(33.9), "Incomum, 33,9% dos jogadores");
        assert_eq!(raridade(0.4), "Mítica, 0,4% dos jogadores");
    }
}
