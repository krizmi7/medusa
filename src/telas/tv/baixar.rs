//! Baixar um jogo: escolher a versão e conferir onde e por onde.

use std::cmp::Reverse;

use super::*;
use crate::dados::dia;
use crate::telas::baixar::{situacoes, Situacao, Versao};
use crate::telas::biblioteca::simples;
use crate::telas::downloads::nome_do_meio;

const FERRAMENTAS: u8 = 1;
const FONTES: u8 = 2;
const VERSOES: u8 = 3;
const RESUMO: u8 = 4;
const AJUSTES: u8 = 5;

const ORDENS: [&str; 4] = ["Mais novos", "Mais antigos", "Maiores", "Menores"];

#[derive(Default)]
pub struct Estado {
    loja: String,
    objeto: String,
    titulo: String,
    /// As opções chegaram e a lista está montada.
    pronta: bool,
    ordem: usize,
    /// Pastas que dá para escolher, com o espaço de cada disco.
    pastas: Vec<(String, Resposta)>,
}

fn id_da_versao(id: &str) -> Id {
    Id::unique(("tv-versao", id))
}

/// "14 jun 2025"
fn dia_curto(quando: i64) -> String {
    dia(quando).replace(" de ", " ").replace('.', "")
}

fn em_ordem<'a>(lista: impl Iterator<Item = &'a Versao>, ordem: usize) -> Vec<(usize, &'a Versao)> {
    let mut v: Vec<(usize, &Versao)> = lista.enumerate().collect();
    let bytes = |v: &Versao| v.tamanho.as_ref().map_or(0, |t| t.2 as u64);
    match ordem {
        1 => v.sort_by_key(|x| x.1.opcao.data),
        2 => v.sort_by_key(|x| Reverse(bytes(x.1))),
        3 => v.sort_by_key(|x| (bytes(x.1) == 0, bytes(x.1))),
        _ => v.sort_by_key(|x| Reverse(x.1.opcao.data)),
    }
    v
}

impl App {
    pub(super) fn tv_baixar(&mut self, tv: &mut Tv, loja: &str, objeto: &str, titulo: &str) {
        tv.baixar = Some(Estado { loja: loja.into(), objeto: objeto.into(), titulo: titulo.into(), ..Default::default() });
        tv.foco.esquecer(JANELA);
        tv.foco.escrevendo = None;
        self.jogo.fechar_janelas();
    }

    pub(super) fn tv_janela_de_baixar(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let Some(mut b) = tv.baixar.take() else { return };
        let d = m.d;
        self.acompanhar_jogo(&b.loja, &b.objeto);
        if !b.pronta && self.jogo.opcoes_chegaram {
            b.pronta = true;
            let opcoes = self.jogo.opcoes();
            self.abrir_versoes_para_baixar(&b.loja, &b.objeto, &b.titulo, opcoes, false);
        }
        let mut e = std::mem::take(&mut self.jogo.baixar);
        if b.pronta {
            self.limpar_novidades();
            self.receber_do_baixar(&mut e);
        }
        let livre = tv.foco.ativa == JANELA;
        let enviou = b.pronta && !e.aberta;

        let p = ui.painter().clone();
        let fora = ui.interact(m.area, Id::unique("tv-fora-de-baixar"), Sense::click());
        p.rect_filled(m.area, 0, Color32::from_black_alpha(178));
        let q = Rect::from_center_size(m.area.center(), vec2((1180.0 * d).min(m.area.width() - 32.0 * d), (860.0 * d).min(m.area.height() - 32.0 * d)));
        ui.interact(q, Id::unique("tv-baixar"), Sense::click());
        let raio = (12.0 * d) as u8;
        brilho(&p, q.translate(vec2(0.0, 24.0)), raio, Color32::from_black_alpha(140), 80);
        p.rect_filled(q, raio, FUNDO);
        // A arte à direita, sumindo para a esquerda e para baixo.
        let topo = q.with_max_y(q.top() + 190.0 * d);
        let arte = topo.with_min_x(q.right() - 588.0 * d);
        self.kit.foto(&p, arte, egui::CornerRadius { ne: raio, ..Default::default() }, &e.arte);
        self.kit.degrade_reto(&p, arte.with_max_x(arte.left() + arte.width() * 0.45), 0, FUNDO, com(FUNDO, 0.0), Sentido::Direita);
        self.kit.degrade_reto(&p, arte.with_min_y(arte.bottom() - arte.height() * 0.45), 0, com(FUNDO, 0.0), FUNDO, Sentido::Baixo);
        p.rect_stroke(q, raio, Stroke::new(1.0, SUPERFICIE_2), StrokeKind::Inside);
        let x = q.left() + 36.0 * d;
        let segundo = e.escolhida.is_some();
        let descricao = if segundo { "Confira e comece o download" } else { "Escolha a versão" };
        escrever(&p, pos2(x, topo.bottom() - 28.0 * d), Align2::LEFT_BOTTOM, descricao, corpo(18.0 * d), TEXTO_SUAVE);
        let nome = titulao(&p, &b.titulo, 38.0 * d, q.width() * 0.7, 1, 1.1, -0.76 * d);
        p.galley(pos2(x, topo.bottom() - 56.0 * d - nome.size().y), nome, TEXTO);

        let dentro = Rect::from_min_max(pos2(x, topo.bottom() + 8.0 * d), pos2(q.right() - 36.0 * d, q.bottom() - 22.0 * d));
        let mut fecha = enviou;
        if !b.pronta {
            crate::app::girar(ui.ctx(), &p, dentro.center(), 16.0 * d);
        } else if e.versoes.is_empty() {
            fecha |= self.sem_versoes_na_tv(ui, tv, m, dentro, e.tem_fontes || e.pedido_fontes.is_some());
        } else if !segundo {
            self.passo_das_versoes(ui, tv, m, dentro, &mut b, &mut e);
        } else {
            self.passo_do_download(ui, tv, m, dentro.with_max_y(q.bottom() - 32.0 * d), &mut b, &mut e);
        }
        if livre {
            tv.dicas = vec![(Botao::A, "Selecionar".into()), (Botao::B, "Voltar".into())];
        }
        if livre && std::mem::take(&mut tv.foco.t.b) {
            match e.escolhida.take() {
                // Volta para a lista, na mesma versão.
                Some(i) => tv.foco.por(id_da_versao(&e.versoes[i].opcao.id)),
                None => fecha = true,
            }
        }
        fecha |= fora.clicked() && livre;
        if enviou {
            self.recado(if self.andamento.is_some() { "Download na fila" } else { "O download começou" }, false);
        }
        if fecha {
            if e.enviado.is_some() {
                motor().pedir("cancelGameDownload", json!([e.loja, e.objeto]));
            }
        } else {
            self.jogo.baixar = e;
            tv.baixar = Some(b);
        }
    }

    fn sem_versoes_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, tem_fontes: bool) -> bool {
        let (d, px) = (m.d, m.px);
        let p = ui.painter().clone();
        let (nome, texto) = if tem_fontes {
            ("Nenhum download para este jogo", "Este jogo não está em nenhuma das suas fontes. Se você já tem o jogo no PC, use “Escolher o .exe”.")
        } else {
            ("Você ainda não tem fontes de download", "Para adicionar uma, saia da tela cheia, abra os Ajustes e escolha um arquivo .json. Depois é só voltar aqui e baixar.")
        };
        let t = escrever(&p, pos2(q.left(), q.top() + 24.0 * d), Align2::LEFT_TOP, nome, titulo_forte(22.0 * px), TEXTO);
        let g = paragrafo(&p, texto, corpo(16.0 * px), TEXTO_SUAVE, 520.0 * px, 4, 1.5);
        let y = t.bottom() + 16.0 * d;
        p.galley(pos2(q.left(), y), g.clone(), TEXTO_SUAVE);
        let id = Id::unique("tv-entendi");
        tv.foco.comecar_em(id);
        self.tv_botao(ui, tv, m, id, pos2(q.left(), y + g.size().y + 16.0 * d), 44.0 * px, "Entendi", None, Jeito::Principal, true, RESUMO).1.tocou()
    }

    fn passo_das_versoes(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, b: &mut Estado, e: &mut crate::telas::baixar::Estado) {
        let d = m.d;
        if let Some(("ordem-das-versoes", i)) = tv.escolha {
            (b.ordem, tv.escolha) = (i, None);
        }
        let termo = simples(e.busca.trim());
        let lista: Vec<(usize, String)> = em_ordem(e.versoes.iter(), b.ordem)
            .into_iter()
            .filter(|(_, v)| e.so_da_fonte.as_ref().is_none_or(|f| v.opcao.fonte == *f || v.tambem.contains(f)))
            .filter(|(_, v)| termo.is_empty() || simples(&v.opcao.titulo).contains(&termo))
            .map(|(i, v)| (i, v.opcao.id.clone()))
            .collect();
        let primeira = lista.first().map(|l| id_da_versao(&l.1));
        if let Some(id) = primeira {
            tv.foco.comecar_em(id);
        }

        // Busca e ordem.
        let alto = 44.0 * m.px;
        let l_ordem = 220.0 * d.max(m.px);
        let busca = Id::unique("tv-busca-de-versao");
        let mut texto = std::mem::take(&mut e.busca);
        let pronto = self.tv_campo(ui, tv, busca, Rect::from_min_size(q.min, vec2(q.width() - l_ordem - 12.0 * d, alto)), &mut texto, "Procurar uma versão", 14.0 * m.px, 8.0 * d, FERRAMENTAS);
        e.busca = texto;
        if let (true, Some(id)) = (pronto, primeira) {
            tv.foco.por(id);
        }
        self.tv_lista(ui, tv, m, "ordem-das-versoes", Rect::from_min_size(pos2(q.right() - l_ordem, q.top()), vec2(l_ordem, alto)), Some(Icone::POrdem), &ORDENS, b.ordem, FERRAMENTAS);

        let p = ui.painter().clone();
        let n = e.versoes.len();
        let resumo = format!("{n} {} em {} {}", if n == 1 { "versão" } else { "versões" }, e.fontes.len(), if e.fontes.len() == 1 { "fonte" } else { "fontes" });
        escrever(&p, q.left_bottom(), Align2::LEFT_BOTTOM, &resumo, corpo(16.0 * d), TEXTO_FRACO);
        let area = Rect::from_min_max(pos2(q.left(), q.top() + alto + 18.0 * d), pos2(q.right(), q.bottom() - 40.0 * d));

        // Fontes à esquerda, quando há mais de uma.
        let mut lugar = area;
        if e.fontes.len() > 1 {
            let coluna = area.with_max_x(area.left() + 250.0 * d);
            lugar.min.x = coluna.right() + 24.0 * d;
            let todas = std::iter::once((None, "Todas as fontes".to_string(), n)).chain(e.fontes.iter().map(|f| (Some(f.0.clone()), f.0.clone(), f.1)));
            let todas: Vec<_> = todas.collect();
            let corte = ui.clip_rect();
            ui.set_clip_rect(coluna);
            let rolou = tv.comecar_rolagem(ui, "fontes", coluna);
            let p = ui.painter().clone();
            for (i, (fonte, nome, quantas)) in todas.iter().enumerate() {
                let linha = Rect::from_min_size(pos2(coluna.left(), coluna.top() - rolou + i as f32 * 60.0 * d), vec2(coluna.width(), 54.0 * d));
                let id = Id::unique(("tv-fonte", nome));
                let aqui = e.so_da_fonte == *fonte;
                if aqui {
                    tv.foco.desviar(VERSOES, Lado::Esquerda, id);
                }
                let t = tv.foco.peca(ui, id, linha, FONTES);
                let fundo = if t.foco { VERDE } else if aqui { SUPERFICIE_3 } else if t.mouse { branco(13) } else { NADA };
                p.rect_filled(linha, (12.0 * d) as u8, fundo);
                let (cor, fraca) = if t.foco { (VERDE_TINTA, VERDE_TINTA) } else if aqui { (TEXTO, TEXTO_FRACO) } else { (TEXTO_SUAVE, TEXTO_FRACO) };
                let c = escrever(&p, linha.right_center() - vec2(18.0 * d, 0.0), Align2::RIGHT_CENTER, &quantas.to_string(), corpo(16.0 * d), fraca);
                let g = compor(&p, nome, if aqui { forte(18.0 * d) } else { corpo(18.0 * d) }, cor, c.left() - linha.left() - 38.0 * d, 1);
                p.galley(pos2(linha.left() + 18.0 * d, linha.center().y - g.size().y / 2.0), g, cor);
                if t.tocou() {
                    e.so_da_fonte = fonte.clone();
                }
            }
            tv.acabar_rolagem("fontes", coluna, todas.len() as f32 * 60.0 * d, (0.0, 0.0));
            ui.set_clip_rect(corte);
        }

        let corte = ui.clip_rect();
        ui.set_clip_rect(lugar);
        let rolou = tv.comecar_rolagem(ui, "versoes", lugar);
        let p = ui.painter().clone();
        let mut escolhida = None;
        for (k, (i, id)) in lista.iter().enumerate() {
            let v = &e.versoes[*i];
            let linha = Rect::from_min_size(pos2(lugar.left(), lugar.top() - rolou + k as f32 * 92.0 * d), vec2(lugar.width(), 86.0 * d));
            let t = tv.foco.peca(ui, id_da_versao(id), linha, VERSOES);
            if t.tocou() {
                escolhida = Some(*i);
            }
            if !linha.intersects(lugar) {
                continue;
            }
            p.rect_filled(linha, (12.0 * d) as u8, if t.foco { VERDE } else if t.mouse { misturar(SUPERFICIE, Color32::WHITE, 0.05) } else { SUPERFICIE });
            let (cor, fraca) = if t.foco { (VERDE_TINTA, VERDE_TINTA) } else { (TEXTO, TEXTO_FRACO) };
            let mut fim = linha.right() - 22.0 * d;
            let (alto, baixo) = (linha.center().y - 14.0 * d, linha.center().y + 17.0 * d);
            let mut esquerda = fim;
            if let Some((numero, unidade, _)) = &v.tamanho {
                let a = escrever(&p, pos2(fim, alto + 2.0 * d), Align2::RIGHT_CENTER, unidade, corpo(16.0 * d), fraca);
                esquerda = escrever(&p, pos2(a.left() - 6.0 * d, alto), Align2::RIGHT_CENTER, numero, titulo(23.0 * d), cor).left();
            }
            if v.opcao.data > 0 {
                esquerda = esquerda.min(escrever(&p, pos2(fim, baixo), Align2::RIGHT_CENTER, &dia_curto(v.opcao.data), corpo(16.0 * d), fraca).left());
            }
            fim = esquerda - 20.0 * d;
            let x = linha.left() + 22.0 * d;
            let novo = e.recente.as_ref() == Some(id);
            let l_novo = if novo { medir(&p, "Mais recente", negrito(14.0 * d)).x + 32.0 * d } else { 0.0 };
            let l_edicao = if v.titulo.edicao.is_empty() { 0.0 } else { medir(&p, &v.titulo.edicao, titulo(17.0 * d)).x + 12.0 * d };
            let g = compor(&p, &v.titulo.nome, titulo(23.0 * d), cor, fim - x - l_novo - l_edicao, 1);
            let mut nx = x + g.size().x;
            p.galley(pos2(x, alto - g.size().y / 2.0), g, cor);
            if l_edicao > 0.0 {
                nx = escrever(&p, pos2(nx + 12.0 * d, alto + 1.0 * d), Align2::LEFT_CENTER, &v.titulo.edicao, titulo(17.0 * d), cor).right();
            }
            if novo {
                let c = Rect::from_min_size(pos2(nx + 12.0 * d, alto - 12.0 * d), vec2(l_novo - 12.0 * d, 24.0 * d));
                let (fundo, letra) = if t.foco { (VERDE_TINTA, VERDE) } else { (TEXTO, FUNDO) };
                p.rect_filled(c, (6.0 * d) as u8, fundo);
                escrever(&p, c.center(), Align2::CENTER_CENTER, "Mais recente", negrito(14.0 * d), letra);
            }
            let fora = !v.opcao.enderecos.is_empty() && v.opcao.enderecos.iter().all(|u| v.opcao.fora.contains(u));
            let partes = [v.opcao.fonte.as_str(), &v.titulo.detalhe, if fora { "Links offline" } else { "" }];
            let texto = partes.iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · ");
            let g = compor(&p, &texto, corpo(16.0 * d), fraca, fim - x, 1);
            p.galley(pos2(x, baixo - g.size().y / 2.0), g, fraca);
        }
        if lista.is_empty() {
            escrever(&p, lugar.min + vec2(0.0, 16.0 * d), Align2::LEFT_TOP, "Nenhuma versão com esse nome.", corpo(16.0 * d), TEXTO_FRACO);
        }
        tv.acabar_rolagem("versoes", lugar, lista.len() as f32 * 92.0 * d, (0.0, 0.0));
        ui.set_clip_rect(corte);
        if let Some(i) = escolhida {
            self.escolher_versao(e, i);
            b.pastas.clear();
            tv.rolagens.remove("ajustes-do-download");
            tv.foco.por(Id::unique("tv-comecar"));
        }
    }

    fn passo_do_download(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, b: &mut Estado, e: &mut crate::telas::baixar::Estado) {
        let d = m.d;
        let Some(i) = e.escolhida else { return };
        let v = &e.versoes[i];
        let opcao = v.opcao.clone();
        let precisa = v.tamanho.as_ref().map_or(0.0, |t| t.2);
        for pasta in pastas_de_download(&self.preferencias, &e.pasta) {
            if !b.pastas.iter().any(|x| x.0 == pasta) {
                let espaco = motor().pedir("getDiskFreeSpace", json!([pasta]));
                b.pastas.push((pasta, espaco));
            }
        }
        let comecar = Id::unique("tv-comecar");
        tv.foco.comecar_em(comecar);

        // Resumo da versão.
        let p = ui.painter().clone();
        let quadro = q.with_max_x(q.left() + 330.0 * d);
        p.rect_filled(quadro, (16.0 * d) as u8, SUPERFICIE);
        let r = quadro.shrink(26.0 * d);
        let nome = titulao(&p, &v.titulo.nome, 32.0 * d, r.width(), 3, 1.1, 0.0);
        let mut y = r.top() + nome.size().y + 12.0 * d;
        p.galley(r.min, nome, TEXTO);
        let extra = [v.titulo.edicao.as_str(), &v.titulo.detalhe].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        if !extra.is_empty() {
            let g = paragrafo(&p, &extra, corpo(17.0 * d), TEXTO_SUAVE, r.width(), 4, 1.4);
            p.galley(pos2(r.left(), y), g.clone(), TEXTO_SUAVE);
            y += g.size().y + 12.0 * d;
        }
        y += 22.0 * d;
        let mut fatos = vec![("Fonte", opcao.fonte.clone())];
        if let Some((n, u, _)) = &v.tamanho {
            fatos.push(("Tamanho", format!("{n} {u}")));
        }
        if opcao.data > 0 {
            fatos.push(("Data", dia_curto(opcao.data)));
        }
        for (nome, valor) in fatos {
            let a = escrever(&p, pos2(r.left(), y), Align2::LEFT_CENTER, nome, corpo(17.0 * d), TEXTO_FRACO);
            let g = compor(&p, &valor, corpo(17.0 * d), TEXTO, r.right() - a.right() - 18.0 * d, 1);
            p.galley(pos2(r.right() - g.size().x, y - g.size().y / 2.0), g, TEXTO);
            y += 34.0 * d;
        }
        let pode = e.enviado.is_none() && e.meio.is_some() && !e.pasta.is_empty();
        let texto = if e.enviado.is_some() { "Começando…" } else if self.andamento.is_some() { "Colocar na fila" } else { "Baixar" };
        let (_, t) = self.tv_botao_em(ui, tv, m, comecar, r.with_min_y(r.bottom() - 64.0 * d), texto, Some(Icone::PBaixar), Jeito::Principal, pode, RESUMO);
        let mandou = t.tocou();

        // Onde, por onde e o que fazer no fim.
        let lado = Rect::from_min_max(pos2(quadro.right() + 32.0 * d, q.top()), q.max);
        let corte = ui.clip_rect();
        ui.set_clip_rect(lado.expand(5.0 * d));
        let rolou = tv.comecar_rolagem(ui, "ajustes-do-download", lado);
        tv.foco.desviar(AJUSTES, Lado::Esquerda, comecar);
        let p = ui.painter().clone();
        let topo = lado.top() + 5.0 * d - rolou;
        let mut y = topo;
        let secao = |y: &mut f32, nome: &str| {
            *y = escrever(&p, pos2(lado.left() + 5.0 * d, *y), Align2::LEFT_TOP, nome, titulo(21.0 * d), TEXTO).bottom() + 12.0 * d;
        };
        secao(&mut y, "Onde baixar");
        let (x, l) = (lado.left() + 5.0 * d, lado.width() - 10.0 * d);
        let w = (l - 12.0 * d) / 2.0;
        let alto = altura_do_disco(m);
        let mut falta = false;
        let n = b.pastas.len();
        for (k, (pasta, espaco)) in b.pastas.iter().enumerate() {
            let c = Rect::from_min_size(pos2(x + (k % 2) as f32 * (w + 12.0 * d), y + (k / 2) as f32 * (alto + 12.0 * d)), vec2(w, alto));
            let espaco = ler_espaco(espaco);
            let esta = *pasta == e.pasta;
            falta |= esta && espaco.is_some_and(|s| s.0 < precisa);
            if self.tv_disco(ui, tv, m, Id::unique(("tv-pasta", pasta)), c, pasta, espaco, esta, true, AJUSTES).tocou() {
                e.pasta = pasta.clone();
            }
        }
        let c = Rect::from_min_size(pos2(x + (n % 2) as f32 * (w + 12.0 * d), y + (n / 2) as f32 * (alto + 12.0 * d)), vec2(w, alto));
        let t = tv.foco.peca(ui, Id::unique("tv-outra-pasta"), c, AJUSTES);
        tracejado(&p, c, 8.0 * d);
        if t.foco {
            p.rect_stroke(c.expand(2.5), (10.0 * d) as u8, Stroke::new(3.0, TEXTO), StrokeKind::Outside);
        }
        let g = p.layout_no_wrap(crate::ingles::tr("Escolher outra pasta").into_owned(), corpo(14.0 * m.px), TEXTO_SUAVE);
        let ix = c.center().x - (g.size().x + 34.0 * d) / 2.0;
        self.kit.icone(&p, Icone::PMaisCirculo, pos2(ix + 12.0 * d, c.center().y), 24.0 * d, TEXTO_SUAVE);
        p.galley(pos2(ix + 34.0 * d, c.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
        if t.tocou() && e.escolha_pasta.is_none() {
            e.escolha_pasta = Some(motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"], "defaultPath": e.pasta }])));
        }
        y = c.bottom() + 12.0 * d;
        if falta {
            let t = format!("Este disco tem menos espaço livre do que o tamanho do download ({}).", opcao.tamanho);
            let g = paragrafo(&p, &t, corpo(14.0 * m.px), LARANJA, l, 3, 1.4);
            p.galley(pos2(x, y), g.clone(), LARANJA);
            y += g.size().y + 12.0 * d;
        }

        y += 16.0 * d;
        secao(&mut y, "Baixar por");
        let meios: Vec<i64> = situacoes(&opcao, &self.preferencias).into_iter().filter(|s| s.1 == Situacao::Pronto).map(|s| s.0).collect();
        if meios.is_empty() {
            let g = paragrafo(&p, "Nenhuma forma de baixar está disponível com os seus ajustes atuais.", corpo(17.0 * d), LARANJA, l, 3, 1.4);
            p.galley(pos2(x, y), g.clone(), LARANJA);
            y += g.size().y;
        } else {
            let faixa = Rect::from_min_size(pos2(x, y), vec2(l, 34.0 * m.px + 14.0 * d));
            p.rect(faixa, (8.0 * d) as u8, FUNDO, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
            let w = (l - 14.0 * d - 4.0 * d * (meios.len() - 1) as f32) / meios.len() as f32;
            for (k, meio) in meios.iter().enumerate() {
                let c = Rect::from_min_size(pos2(x + 7.0 * d + k as f32 * (w + 4.0 * d), y + 7.0 * d), vec2(w, 34.0 * m.px));
                let t = tv.foco.peca(ui, Id::unique(("tv-meio", meio)), c, AJUSTES);
                let este = e.meio == Some(*meio);
                if este {
                    p.rect(c, (4.0 * d) as u8, SUPERFICIE, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
                    self.kit.icone(&p, Icone::VistoCheio, pos2(c.right() - 18.0 * d, c.center().y), 16.0 * m.px, VERDE);
                }
                if t.foco {
                    p.rect_stroke(c.expand(2.0), (6.0 * d) as u8, Stroke::new(3.0, TEXTO), StrokeKind::Outside);
                }
                escrever(&p, c.center(), Align2::CENTER_CENTER, nome_do_meio(*meio), corpo(14.0 * m.px), if este || t.mouse { TEXTO } else { TEXTO_SUAVE });
                if t.tocou() {
                    e.meio = Some(*meio);
                }
            }
            y = faixa.bottom();
        }

        y += 28.0 * d;
        secao(&mut y, "Ao terminar");
        let alta = 19.6 * m.px + 16.0 * d;
        if self.tv_caixinha(ui, tv, m, Id::unique("tv-extrair"), Rect::from_min_size(pos2(x, y), vec2(l, alta)), "Extrair os arquivos", e.extrair, true, AJUSTES) {
            e.extrair = !e.extrair;
        }
        y += alta + 12.0 * d;
        if self.tv_caixinha(ui, tv, m, Id::unique("tv-apagar"), Rect::from_min_size(pos2(x, y), vec2(l, alta)), "Apagar os arquivos compactados depois de extrair", e.apagar, e.extrair, AJUSTES) {
            e.apagar = !e.apagar;
        }
        y += alta;
        tv.acabar_rolagem("ajustes-do-download", lado, y - topo + 10.0 * d, (40.0 * d, 8.0 * d));
        ui.set_clip_rect(corte);
        if mandou {
            self.comecar_download(e, &opcao, None);
        }
    }
}
