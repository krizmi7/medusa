//! Downloads: o de agora com a serpente, os dados da rede, a fila, os pausados e os terminados.

use super::janelas::{abrir_menu, Certeza, Faz, Item};
use super::jogos::dia_relativo;
use super::serpente::Situacao;
use super::*;
use crate::dados::{tamanho, Jogo};
use crate::imagens::Foto;
use crate::telas::downloads::{nome_do_meio, quanto_falta};

const TOPO: u8 = 1;
const LISTAS: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
enum Parte {
    Fila,
    Pausados,
    Terminados,
}

fn porcento(parte: f32) -> String {
    let t = format!("{:.1}", parte * 100.0).replace('.', ",");
    format!("{}%", crate::ingles::numero(t.strip_suffix(",0").unwrap_or(&t).into()))
}

impl App {
    pub(super) fn tv_downloads(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let d = m.d;
        let [agora, esperando, terminados] = self.separar_downloads();
        let (fila, pausados): (Vec<Jogo>, Vec<Jogo>) = esperando.into_iter().partition(|j| j.baixado.as_ref().is_some_and(|b| b.na_fila));
        tv.dica(Botao::A, "Selecionar");
        if agora.is_empty() && fila.is_empty() && pausados.is_empty() && terminados.is_empty() {
            if self.jogos_prontos {
                self.sem_downloads(ui, tv, m);
            }
            tv.dica(Botao::B, "Voltar");
            tv.dica(Botao::Y, "Buscar");
            return;
        }
        let rolou = tv.comecar_rolagem(ui, "downloads", m.area);
        tv.rolou = rolou > 8.0;
        let comeco = m.area.top() - rolou;
        let (x, l) = (m.area.left() + 64.0 * d, m.area.width() - 128.0 * d);
        let mut y = comeco;
        // Sem nenhum baixando, as listas começam no alto.
        if let Some(j) = agora.first() {
            self.download_de_agora(ui, tv, m, Rect::from_min_size(pos2(m.area.left(), y), vec2(m.area.width(), 660.0 * d)), j);
            y += 680.0 * d;
            y = self.dados_da_rede(ui, m, pos2(x, y), l, j) + 20.0 * d;
        } else {
            y = m.topo() + 12.0 * d - rolou;
        }
        for (parte, nome, lista) in [(Parte::Fila, "Na fila", &fila), (Parte::Pausados, "Pausado", &pausados), (Parte::Terminados, "Downloads terminados", &terminados)] {
            if parte == Parte::Terminados && lista.is_empty() {
                continue;
            }
            let p = ui.painter().clone();
            let t = escrever(&p, pos2(x, y), Align2::LEFT_TOP, nome, titulo_forte(20.0 * m.px), TEXTO_SUAVE);
            escrever(&p, pos2(t.right() + 12.0 * d, y), Align2::LEFT_TOP, &lista.len().to_string(), titulo_fino(20.0 * m.px), TEXTO_FRACO);
            y = t.bottom() + 12.0 * d;
            if lista.is_empty() {
                let q = Rect::from_min_size(pos2(x, y), vec2(l, 128.0 * d));
                p.rect_filled(q, (8.0 * d) as u8, SUPERFICIE);
                tracejado(&p, q, 8.0 * d);
                let texto = if parte == Parte::Fila { "Os próximos downloads ficam aqui e começam sozinhos, um depois do outro." } else { "O que você pausar fica aqui." };
                escrever(&p, q.center(), Align2::CENTER_CENTER, texto, corpo(14.0 * m.px), TEXTO_FRACO);
                y = q.bottom() + 20.0 * d;
                continue;
            }
            for (i, j) in lista.iter().enumerate() {
                y = self.cartao_do_download(ui, tv, m, pos2(x, y), l, j, parte, i, lista.len()) + 8.0 * d;
            }
            y += 12.0 * d;
        }
        let folga = m.topo() - m.area.top() + 40.0 * d;
        tv.acabar_rolagem("downloads", m.area, y - comeco + 20.0 * d, (folga, 40.0 * d));
        tv.dica(Botao::B, "Voltar");
        tv.dica(Botao::Y, "Buscar");
    }

    fn sem_downloads(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let p = ui.painter().clone();
        let c = m.area.center();
        escrever(&p, c - vec2(0.0, 62.0 * m.px), Align2::CENTER_CENTER, "Nenhum download ainda", titulo_forte(32.0 * m.px), TEXTO_SUAVE);
        escrever(&p, c - vec2(0.0, 18.0 * m.px), Align2::CENTER_CENTER, "Comece um download e ele aparece aqui.", corpo(14.0 * m.px), TEXTO_FRACO);
        let id = Id::unique("tv-abrir-catalogo");
        tv.foco.comecar_em(id);
        let l = largura_do_botao(&p, m, 44.0 * m.px, "Abrir o catálogo", false);
        let (_, t) = self.tv_botao(ui, tv, m, id, pos2(c.x - l / 2.0, c.y + 12.0 * m.px), 44.0 * m.px, "Abrir o catálogo", None, Jeito::Principal, true, TOPO);
        if t.tocou() {
            tv.ir(Pagina::Catalogo);
        }
    }

    fn download_de_agora(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, q: Rect, j: &Jogo) {
        let d = m.d;
        let b = j.baixado.clone().unwrap_or_default();
        let a = self.andamento.clone().filter(|a| a.jogo == j.id && !b.extraindo);
        let situacao = if b.extraindo { Situacao::Extraindo } else if b.situacao == "error" { Situacao::Erro } else if b.situacao == "paused" { Situacao::Parado } else { Situacao::Baixando };
        let progresso = if b.extraindo { b.extracao } else { a.as_ref().map_or(b.progresso, |a| a.progresso.max(b.progresso)) }.clamp(0.0, 1.0);
        let p = ui.painter().clone();
        if p.clip_rect().intersects(q) {
            tv.serpente.desenhar(&mut self.kit, &p, q, artes_de_fundo(j).first().map_or("", |x| x), progresso, situacao);
        }
        let em = |parte: f32| q.top() + q.height() * parte;
        for (de, ate, a, b) in [(0.0, 0.32, 0.72, 0.0), (0.42, 0.84, 0.0, 0.82), (0.84, 1.0, 0.82, 1.0)] {
            self.kit.degrade_reto(&p, Rect::from_x_y_ranges(q.x_range(), em(de)..=em(ate)), 0, com(FUNDO, a), com(FUNDO, b), Sentido::Baixo);
        }
        self.kit.degrade_reto(&p, q.with_max_x(q.left() + q.width() * 0.48), 0, com(FUNDO, 0.6), com(FUNDO, 0.0), Sentido::Direita);

        let (x, base) = (q.left() + 64.0 * d, q.bottom() - 36.0 * d);
        // Porcentagem e situação.
        let numero = p.layout_no_wrap(((progresso * 100.0).floor() as u32).to_string(), titulo_forte(104.0 * d), TEXTO);
        let alto = 94.0 * d;
        let meio = base - alto / 2.0;
        let larga = numero.size().x;
        p.galley(pos2(x, meio - numero.size().y / 2.0), numero, TEXTO);
        let s = escrever(&p, pos2(x + larga + 4.0 * d, meio + 40.0 * d), Align2::LEFT_BOTTOM, "%", titulo_forte(43.7 * d), TEXTO_SUAVE);
        let (nome, cor) = match situacao {
            Situacao::Parado => ("Download pausado", TEXTO_SUAVE),
            Situacao::Extraindo => ("Extraindo os arquivos", LARANJA),
            Situacao::Erro => ("O download parou", PERIGO),
            _ if a.as_ref().is_some_and(|a| a.conferindo) => ("Conferindo os arquivos", VERDE),
            _ if a.as_ref().is_some_and(|a| a.buscando) => ("Buscando os dados do torrent", VERDE),
            _ if a.is_none() => ("Começando o download", VERDE),
            _ => ("Baixando agora", VERDE),
        };
        let fx = s.right() + 24.0 * d;
        escrever(&p, pos2(fx, meio - 3.0 * d), Align2::LEFT_BOTTOM, nome, negrito(17.0 * m.px), cor);
        let total = a.as_ref().map(|a| a.total).filter(|t| *t > 0.0).unwrap_or(b.tamanho);
        let feitos = if b.extraindo { total * progresso as f64 } else { a.as_ref().map_or(b.baixados, |a| a.baixados.max(b.baixados)) };
        let mut fatos = vec![if total > 0.0 { format!("{} / {}", tamanho(feitos), tamanho(total)) } else { tamanho(feitos) }];
        if let (Situacao::Baixando, Some(a)) = (situacao, &a) {
            if a.velocidade > 0.0 {
                fatos.push(self.velocidade(a.velocidade));
            }
            fatos.extend(quanto_falta(a.falta));
        }
        escrever(&p, pos2(fx, meio + 3.0 * d), Align2::LEFT_TOP, &fatos.join("  ·  "), corpo(17.0 * m.px), TEXTO_SUAVE);
        // Logo.
        let lugar = Rect::from_min_size(pos2(x, base - alto - 24.0 * d - 150.0 * d), vec2(420.0, 150.0) * d);
        if j.logo.is_empty() || matches!(self.kit.logo(&p, lugar, Align2::LEFT_CENTER, &j.logo), Foto::Falhou) {
            let t = titulao(&p, &j.titulo, 56.0 * m.px, 900.0 * d, 2, 1.0, 0.0);
            p.galley(pos2(x, lugar.bottom() - t.size().y), t, TEXTO);
        }

        let alvo = json!([j.loja, j.objeto]);
        let altura = 48.0 * m.px;
        let (pausar, cancelar) = (Id::unique("tv-pausar"), Id::unique("tv-cancelar"));
        tv.foco.comecar_em(pausar);
        let continuar = matches!(situacao, Situacao::Parado | Situacao::Erro);
        let nome = if continuar { "Continuar o download" } else { "Pausar o download" };
        let l1 = largura_do_botao(&p, m, altura, "Cancelar", false);
        let l0 = largura_do_botao(&p, m, altura, nome, true);
        let fim = q.right() - 76.0 * d;
        let icone = if continuar { Icone::PJogar } else { Icone::PPausa };
        let (_, t) = self.tv_botao(ui, tv, m, pausar, pos2(fim - l1 - 16.0 * d - l0, base - altura), altura, nome, Some(icone), Jeito::Principal, !b.extraindo, TOPO);
        if t.tocou() {
            let (canal, erro) = if continuar { ("resumeGameDownload", "O download não continuou") } else { ("pauseGameDownload", "O download não pausou") };
            self.mandar(canal, alvo, erro);
        }
        let (_, t) = self.tv_botao(ui, tv, m, cancelar, pos2(fim - l1, base - altura), altura, "Cancelar", None, Jeito::Perigo, true, TOPO);
        if t.tocou() {
            self.perguntar_certeza(tv, Certeza::CancelarDownload(j.clone()));
        }
    }

    fn dados_da_rede(&mut self, ui: &mut Ui, m: &Medidas, canto: egui::Pos2, l: f32, j: &Jogo) -> f32 {
        let d = m.d;
        let p = ui.painter().clone();
        let a = self.andamento.clone().filter(|a| a.jogo == j.id);
        let agora = a.as_ref().map_or(0.0, |a| a.velocidade);
        let texto = |v: f64| if v > 0.0 { self.velocidade(v) } else { "0 B/s".into() };
        let mut linhas = vec![
            (Icone::Raio, vec![("Rede:", texto(agora))]),
            (Icone::Grafico, vec![("Pico:", texto(self.downloads.pico.max(agora)))]),
            (Icone::PBaixar, vec![("Baixando por:", nome_do_meio(j.baixado.as_ref().map_or(-1, |b| b.meio)).to_string())]),
        ];
        if let Some(a) = a.filter(|a| a.semeadores + a.pares > 0) {
            linhas.push((Icone::Elo, vec![("Seeds:", a.semeadores.to_string()), ("Peers:", a.pares.to_string())]));
        }
        let passo = 25.4 * d + 12.0 * d;
        let q = Rect::from_min_size(canto, vec2(l, (linhas.len() as f32 * passo - 12.0 * d + 48.0 * d).max(132.0 * d)));
        p.rect_filled(q, (12.0 * d) as u8, SUPERFICIE_2);
        let arte = artes_de_fundo(j).first().cloned().unwrap_or_default();
        let cor = self.kit.imagens.cor_de(&arte).map(clarear).unwrap_or(VERDE);
        let mut largura: f32 = 0.0;
        for (i, (icone, partes)) in linhas.iter().enumerate() {
            let y = q.top() + 24.0 * d + i as f32 * passo + 12.7 * d;
            let mut x = q.left() + 24.0 * d;
            self.kit.icone(&p, *icone, pos2(x + 9.0 * m.px, y), 18.0 * m.px, cor);
            x += 18.0 * m.px + 8.0 * d;
            for (nome, valor) in partes {
                x = escrever(&p, pos2(x, y), Align2::LEFT_CENTER, nome, corpo(14.0 * m.px), TEXTO_FRACO).right() + 6.0 * d;
                x = escrever(&p, pos2(x, y), Align2::LEFT_CENTER, valor, medio(14.0 * m.px), TEXTO_SUAVE).right() + 6.0 * d;
            }
            largura = largura.max(x - q.left());
        }
        // Uma barra por segundo, a de agora à direita.
        const BARRAS: usize = 120;
        let grafico = Rect::from_min_max(pos2(q.left() + largura + 10.0 * d, q.top() + 29.0 * d), pos2(q.right() - 24.0 * d, q.top() + 119.0 * d));
        let passo = grafico.width() / BARRAS as f32;
        let v = &self.downloads.velocidades;
        let v = &v[v.len().saturating_sub(BARRAS)..];
        let maior = v.iter().copied().fold(1.0, f64::max);
        let fundo = Color32::from_rgb(92, 97, 95);
        for i in 0..BARRAS {
            let x = grafico.left() + i as f32 * passo + (passo - 4.0 * d) / 2.0;
            let b = Rect::from_min_size(pos2(x, grafico.top()), vec2(4.0 * d, grafico.height()));
            p.rect_filled(b, (2.0 * d) as u8, fundo);
            if let Some(v) = (i + v.len()).checked_sub(BARRAS).and_then(|k| v.get(k)).filter(|v| **v > 0.0) {
                p.rect_filled(b.with_min_y(b.bottom() - b.height() * (v / maior) as f32), (2.0 * d) as u8, cor);
            }
        }
        self.kit.degrade_reto(&p, grafico.with_max_x(grafico.left() + 72.0 * d), 0, SUPERFICIE_2, com(SUPERFICIE_2, 0.0), Sentido::Direita);
        q.bottom()
    }

    #[allow(clippy::too_many_arguments)]
    fn cartao_do_download(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, canto: egui::Pos2, l: f32, j: &Jogo, parte: Parte, posicao: usize, total: usize) -> f32 {
        let d = m.d;
        let b = j.baixado.clone().unwrap_or_default();
        let larga = (m.tudo.width() * 0.18).clamp(176.0 * d, 272.0 * d);
        let q = Rect::from_min_size(canto, vec2(l, larga * 215.0 / 460.0 + 18.0 * d));
        let id = Id::unique(("tv-download", &j.id));
        tv.foco.comecar_em(id);
        let t = tv.foco.peca(ui, id, q, LISTAS);
        let p = ui.painter().clone();
        let semeando = b.situacao == "seeding" || self.semeando.iter().any(|s| s.0 == j.id);
        let mut abrir = (t.foco && std::mem::take(&mut tv.foco.t.x) || t.direito).then(|| pos2(q.right() - 560.0 * m.u, q.top()));
        let mut mexer = false;
        if t.foco {
            tv.dica(Botao::X, "Opções");
        }
        if q.intersects(p.clip_rect()) {
            let raio = (12.0 * d) as u8;
            if t.foco || t.mouse {
                p.rect(q, raio, com(SUPERFICIE, 0.82), Stroke::new(1.0, branco(26)), StrokeKind::Inside);
            }
            if t.foco {
                p.rect_stroke(q.expand(2.0), raio + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
            }
            let arte = Rect::from_min_size(q.min + vec2(9.0 * d, 9.0 * d), vec2(larga, larga * 215.0 / 460.0));
            if !self.kit.arte(&p, arte, (8.0 * d) as u8, &artes_largas(j), arte.size()) {
                p.rect_filled(arte, (8.0 * d) as u8, SUPERFICIE_2);
            }
            let x = arte.right() + 32.0 * d;
            let mut fim = q.right() - 9.0 * d;
            // Botões para o mouse; com o controle, tudo está nas Opções.
            let lado = 44.0 * m.px;
            let mut botoes = vec![(Icone::PLista, "opcoes")];
            if parte != Parte::Terminados {
                botoes.push((if parte == Parte::Fila { Icone::PPausa } else { Icone::PJogar }, "mexer"));
            }
            for (icone, qual) in botoes {
                let b = Rect::from_min_size(pos2(fim - lado, q.center().y - lado / 2.0), Vec2::splat(lado));
                let r = (tv.foco.ativa == PAGINA).then(|| ui.interact(b.intersect(ui.clip_rect()), id.with(qual), Sense::click()));
                let perto = r.as_ref().is_some_and(|r| r.hovered()) && tv.foco.mouse;
                p.rect(b, (12.0 * d) as u8, if perto { SUPERFICIE_3 } else { SUPERFICIE_2 }, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
                if qual == "opcoes" {
                    for i in -1..=1 {
                        p.circle_filled(b.center() + vec2(0.0, i as f32 * 6.0 * m.px), 1.8 * m.px, TEXTO_SUAVE);
                    }
                } else {
                    self.kit.icone(&p, icone, b.center(), 22.0 * m.px, TEXTO_SUAVE);
                }
                if r.is_some_and(|r| r.clicked()) {
                    if qual == "opcoes" {
                        abrir = Some(pos2(b.right() - 460.0 * m.u, b.bottom() + 4.0));
                    } else {
                        mexer = true;
                    }
                }
                fim = b.left() - 8.0 * d;
            }
            fim -= 8.0 * d;
            let letra = corpo(14.0 * m.px);
            if parte == Parte::Terminados {
                let texto = if semeando {
                    let v = self.semeando.iter().find(|s| s.0 == j.id).map_or(0.0, |s| s.1);
                    format!("Semeando: {}", if v > 0.0 { self.velocidade(v) } else { "0 B/s".into() })
                } else if j.programa.is_empty() {
                    "Pronto para instalar".into()
                } else if b.terminou > 0 {
                    format!("Terminado {}", dia_relativo(b.terminou))
                } else {
                    "Terminado".into()
                };
                let a = escrever(&p, pos2(fim, q.center().y - 2.0 * d), Align2::RIGHT_BOTTOM, &texto, letra.clone(), TEXTO_SUAVE);
                escrever(&p, pos2(fim, q.center().y + 2.0 * d), Align2::RIGHT_TOP, nome_do_meio(b.meio), letra.clone(), TEXTO_FRACO);
                fim = a.left();
            } else {
                let trilha = Rect::from_min_size(pos2(fim - 280.0 * d, q.center().y + 6.0 * d), vec2(280.0 * d, 6.0 * d));
                escrever(&p, pos2(trilha.left(), trilha.top() - 6.0 * d), Align2::LEFT_BOTTOM, nome_do_meio(b.meio), letra.clone(), TEXTO_SUAVE);
                escrever(&p, pos2(trilha.right(), trilha.top() - 6.0 * d), Align2::RIGHT_BOTTOM, &porcento(b.progresso), letra.clone(), TEXTO_SUAVE);
                trilho(&p, trilha, b.progresso, com(TEXTO_SUAVE, 0.18), TEXTO_SUAVE);
                fim = trilha.left();
            }
            let nome = compor(&p, &j.titulo, medio(16.0 * m.px), TEXTO_SUAVE, fim - 24.0 * d - x, 1);
            p.galley(pos2(x, q.center().y - 2.0 * d - nome.size().y), nome, TEXTO_SUAVE);
            let texto = match (b.baixados, b.tamanho) {
                _ if b.situacao == "error" => "O download parou".into(),
                (feitos, total) if total > 0.0 => format!("{} / {}", tamanho(feitos), tamanho(total)),
                (feitos, _) if feitos > 0.0 => tamanho(feitos),
                _ => "Desconhecido".into(),
            };
            escrever(&p, pos2(x, q.center().y + 2.0 * d), Align2::LEFT_TOP, &texto, letra, if b.situacao == "error" { PERIGO } else { TEXTO_SUAVE });
        }
        if mexer {
            let (canal, erro) = if parte == Parte::Fila { ("pauseGameDownload", "O download não pausou") } else { ("resumeGameDownload", "O download não continuou") };
            self.mandar(canal, json!([j.loja, j.objeto]), erro);
        } else if let Some(canto) = abrir {
            let mut itens = Vec::new();
            match parte {
                Parte::Fila => {
                    itens.push(Item::novo(Faz::Continuar, "Baixar agora", Icone::PJogar));
                    itens.push(Item::novo(Faz::Pausar, "Pausar", Icone::PPausa));
                }
                Parte::Pausados => itens.push(Item::novo(Faz::Continuar, "Continuar", Icone::PJogar)),
                Parte::Terminados => {
                    itens.push(Item::novo(Faz::Extrair, "Extrair arquivos", Icone::PPasta));
                    if b.meio == 1 {
                        itens.push(if semeando { Item::novo(Faz::PararDeSemear, "Parar de semear", Icone::PPausa) } else { Item::novo(Faz::Semear, "Voltar a semear", Icone::PCima) });
                    }
                    itens.push(Item::novo(Faz::Dispensar, "Tirar da lista", Icone::PFecharCirculo));
                }
            }
            if parte == Parte::Fila && posicao > 0 {
                itens.push(Item::novo(Faz::Subir, "Mover para cima", Icone::PCima));
            }
            if parte == Parte::Fila && posicao + 1 < total {
                itens.push(Item::novo(Faz::Descer, "Mover para baixo", Icone::PBaixo));
            }
            if parte != Parte::Terminados {
                itens.push(Item::perigoso(Faz::Cancelar, "Cancelar", Icone::PFecharCirculo));
            }
            abrir_menu(tv, j.clone(), itens, canto, 460.0 * m.u, 0);
        } else if t.tocou() {
            tv.ir(Pagina::DoJogo(j.loja.clone(), j.objeto.clone(), j.titulo.clone()));
        }
        q.bottom()
    }
}

/// A cor da arte, clara o bastante para aparecer no escuro.
fn clarear(c: Color32) -> Color32 {
    let maior = c.r().max(c.g()).max(c.b()).max(1) as f32;
    let e = (190.0 / maior).max(1.0);
    Color32::from_rgb((c.r() as f32 * e) as u8, (c.g() as f32 * e) as u8, (c.b() as f32 * e) as u8)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros() {
        assert_eq!(porcento(0.5), "50%");
        assert_eq!(porcento(0.3331), "33,3%");
        assert_eq!(clarear(Color32::from_rgb(95, 10, 0)), Color32::from_rgb(190, 20, 0));
        assert_eq!(clarear(Color32::from_rgb(200, 10, 0)), Color32::from_rgb(200, 10, 0));
    }
}
