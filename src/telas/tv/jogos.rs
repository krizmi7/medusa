//! A primeira página: a biblioteca numa lista, e o jogo escolhido ocupando o resto da tela.

use std::sync::Arc;

use super::janelas::Acao;
use super::*;
use crate::dados::{agora, Jogo};
use crate::imagens::DE_PERTO;
use crate::telas::biblioteca::simples;

const LISTA: u8 = 1;
const ACOES: u8 = 2;

#[derive(Default)]
pub struct Estado {
    escolhido: Option<String>,
    lista: Vec<Jogo>,
    feita_com: Option<(Arc<Vec<Jogo>>, String)>,
    buscando: bool,
    busca: String,
    /// Situação do save de cada jogo no Google Drive, e quando foi lida.
    saves: HashMap<String, (Option<&'static str>, Instant)>,
    pedido: Option<(String, Resposta)>,
    /// O jogo em foco, e desde quando: passar rápido pela lista não consulta nada.
    parado: Option<(String, Instant)>,
}

/// "27 h", "35 min" ou nada para quem nunca jogou.
pub fn tempo_curto(ms: f64) -> String {
    match ms {
        ..60_000.0 => String::new(),
        ..3_600_000.0 => format!("{} min", (ms / 60_000.0) as u64),
        _ => format!("{} h", crate::dados::milhares((ms / 3_600_000.0) as u64)),
    }
}

/// "hoje", "ontem", "há 3 dias"…
pub fn dia_relativo(quando: i64) -> String {
    let meia_noite = |s: i64| (s + crate::dados::fuso(s)).div_euclid(86_400);
    let dias = (meia_noite(agora()) - meia_noite(quando)).max(0);
    match dias {
        0 => "hoje".into(),
        1 => "ontem".into(),
        2 => "anteontem".into(),
        d if d < 30 => format!("há {d} dias"),
        d if d < 60 => "mês passado".into(),
        d if d < 365 => format!("há {} meses", d / 30),
        d if d < 730 => "ano passado".into(),
        d => format!("há {} anos", d / 365),
    }
}

/// Letras seguidas, sem ligar para acentos.
pub fn combina(busca: &str, nome: &str) -> bool {
    let (busca, nome) = (simples(busca.trim()), simples(nome));
    let mut letras = nome.chars();
    busca.chars().all(|b| letras.any(|n| n == b))
}

fn texto_do_save(v: &serde_json::Value) -> Option<&'static str> {
    if v["driveEnabled"] != true {
        return None;
    }
    Some(if v["driveFailed"] == true {
        "Erro no Google Drive: o save está só neste PC"
    } else if v["isPending"] == true {
        "O último save não foi enviado ao Google Drive"
    } else if v["lastSyncId"].is_string() {
        "Save guardado no Google Drive"
    } else {
        "Save ainda sem cópia no Google Drive"
    })
}

impl Estado {
    fn save_de(&mut self, tela: &egui::Context, j: &Jogo) -> Option<&'static str> {
        if let Some((id, r)) = &self.pedido {
            if let Some(v) = r.chegou() {
                if let Ok(v) = v {
                    self.saves.insert(id.clone(), (texto_do_save(v), Instant::now()));
                }
                self.pedido = None;
            }
        }
        if self.parado.as_ref().is_none_or(|p| p.0 != j.id) {
            self.parado = Some((j.id.clone(), Instant::now()));
        }
        let guardado = self.saves.get(&j.id).copied();
        if guardado.is_none_or(|g| g.1.elapsed() > Duration::from_secs(60)) && self.pedido.is_none() {
            let espera = Duration::from_millis(900).saturating_sub(self.parado.as_ref().unwrap().1.elapsed());
            if espera.is_zero() {
                self.pedido = Some((j.id.clone(), motor().api("post", "/local/saves/info", json!({ "shop": j.loja, "objectId": j.objeto }))));
                // Sem resposta, só tenta de novo daqui a um minuto.
                self.saves.insert(j.id.clone(), (guardado.and_then(|g| g.0), Instant::now()));
            } else {
                tela.request_repaint_after(espera);
            }
        }
        guardado.and_then(|g| g.0)
    }
}

fn id_da_linha(j: &Jogo) -> Id {
    Id::unique(("tv-jogo", &j.id))
}

impl App {
    fn nota_do_jogo(&self, j: &Jogo) -> String {
        if self.rodando.contains(&j.id) {
            "Aberto".into()
        } else if janelas::pendente(j) {
            janelas::texto_do_download(j, None)
        } else if self.acao_do_jogo(j) == Acao::Instalar {
            "Pronto para instalar".into()
        } else {
            tempo_curto(j.tempo)
        }
    }

    pub(super) fn tv_jogos(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let u = m.u;
        let p = ui.painter().clone();
        let tela = ui.ctx().clone();
        let e = &mut tv.jogos;
        if !e.feita_com.as_ref().is_some_and(|f| Arc::ptr_eq(&f.0, &self.jogos) && f.1 == e.busca) {
            e.lista = self.jogos.iter().filter(|j| combina(&e.busca, &j.titulo)).cloned().collect();
            // Jogados ou adicionados há pouco primeiro: um jogo novo não some no fim.
            e.lista.sort_by_cached_key(|j| (-j.ultima.max(j.adicionado), simples(&j.titulo)));
            e.feita_com = Some((self.jogos.clone(), e.busca.clone()));
        }
        let lista = e.lista.clone();
        let adicionar = Id::unique("tv-adicionar");
        // A linha em foco é o jogo escolhido.
        if let Some(j) = lista.iter().find(|j| tv.foco.em(id_da_linha(j))) {
            tv.jogos.escolhido = Some(j.id.clone());
        }
        let escolhido = lista.iter().find(|j| Some(&j.id) == tv.jogos.escolhido.as_ref()).or(lista.first()).cloned();
        if let Some(j) = &escolhido {
            tv.foco.comecar_em(id_da_linha(j));
        } else if self.jogos_prontos && !tv.jogos.buscando {
            tv.foco.comecar_em(adicionar);
        }

        // Fundo: a arte de perto, ao lado da lista.
        if let Some(j) = &escolhido {
            let fundo = m.area.with_min_x(m.area.left() + 600.0 * u);
            for arte in artes_de_fundo(j) {
                if matches!(self.kit.imagens.pegar_com_corte(&tela, &arte, fundo.size(), DE_PERTO), crate::imagens::Foto::Falhou) {
                    continue;
                }
                self.kit.foto_com_corte(&p, fundo, 0, &arte, 1.0, DE_PERTO);
                break;
            }
            let meio = fundo.left() + fundo.width() * 0.4;
            self.kit.degrade_reto(&p, fundo.with_max_x(meio), 0, FUNDO, com(FUNDO, 0.35), Sentido::Direita);
            self.kit.degrade_reto(&p, fundo.with_min_x(meio), 0, com(FUNDO, 0.35), com(FUNDO, 0.1), Sentido::Direita);
            let (de, ate) = (fundo.bottom() - fundo.height() * 0.52, fundo.bottom() - fundo.height() * 0.04);
            self.kit.degrade_reto(&p, fundo.with_min_y(de).with_max_y(ate), 0, com(FUNDO, 0.0), FUNDO, Sentido::Baixo);
            p.rect_filled(fundo.with_min_y(ate), 0, FUNDO);
        }

        // A lista.
        let coluna = Rect::from_min_max(pos2(m.area.left() + 44.0 * u, m.topo() + 8.0 * u), pos2(m.area.left() + 756.0 * u, m.area.bottom()));
        let corte = ui.clip_rect();
        ui.set_clip_rect(coluna);
        let rolou = tv.comecar_rolagem(ui, "jogos", coluna);
        let (x, l) = (coluna.left() + 6.0 * u, 700.0 * u);
        let comeco = coluna.top() + 6.0 * u - rolou;
        let mut y = comeco;
        let da_busca = Id::unique("tv-busca-dos-jogos");
        if tv.jogos.buscando {
            y += 90.0 * u;
        }
        let jogar = Id::unique("tv-jogar");
        tv.foco.desviar(LISTA, Lado::Direita, jogar);
        let voltar_para = escolhido.as_ref().map_or(adicionar, id_da_linha);
        tv.foco.desviar(ACOES, Lado::Esquerda, voltar_para);
        tv.foco.desviar(BARRA, Lado::Baixo, voltar_para);
        let p = ui.painter().clone();
        let mut opcoes_de: Option<(Jogo, Rect)> = None;
        let mut fazer: Option<Jogo> = None;
        for j in &lista {
            let id = id_da_linha(j);
            let foco = tv.foco.em(id) && tv.foco.ativa == PAGINA;
            let quanto = tela.animate_bool_with_time(id.with("cresce"), foco, 0.14);
            let q = Rect::from_min_size(pos2(x, y), vec2(l, (88.0 + 24.0 * quanto) * u));
            y = q.bottom() + 8.0 * u;
            let t = tv.foco.peca(ui, id, q, LISTA);
            if !q.intersects(coluna) {
                continue;
            }
            let este = escolhido.as_ref().is_some_and(|e| e.id == j.id);
            let fundo = if t.foco { misturar(SUPERFICIE_3, VERDE, quanto) } else if este { SUPERFICIE_3 } else if t.mouse { branco(13) } else { NADA };
            p.rect_filled(q, (16.0 * u) as u8, fundo);
            let larga = (146.0 + 25.0 * quanto) * u;
            let arte = Rect::from_center_size(pos2(q.left() + 14.0 * u + larga / 2.0, q.center().y), vec2(larga, larga * 215.0 / 460.0));
            let cor = if t.foco { VERDE_TINTA } else { TEXTO };
            if !self.kit.arte(&p, arte, (10.0 * u) as u8, &artes_largas(j), vec2(171.0, 80.0) * u) {
                p.rect_filled(arte, (10.0 * u) as u8, SUPERFICIE_3);
                self.kit.icone(&p, Icone::PControle, arte.center(), 32.0 * u, cor);
            }
            let nota = p.layout_no_wrap(crate::ingles::tr(&self.nota_do_jogo(j)).into_owned(), corpo(20.0 * u), if t.foco { cor } else { TEXTO_SUAVE });
            let direita = q.right() - 24.0 * u;
            let onde = pos2(direita - nota.size().x, q.center().y - nota.size().y / 2.0);
            let sobra = onde.x - arte.right() - 44.0 * u;
            p.galley(onde, nota, cor);
            let nome = compor(&p, &j.titulo, titulo((25.0 + 3.0 * quanto) * u), cor, sobra, if t.foco { 2 } else { 1 });
            p.galley(pos2(arte.right() + 22.0 * u, q.center().y - nome.size().y / 2.0), nome, cor);
            if t.apertou || t.duplo {
                fazer = Some(j.clone());
            }
            if t.direito || t.foco && std::mem::take(&mut tv.foco.t.x) {
                opcoes_de = Some((j.clone(), q));
            }
        }
        if lista.is_empty() && !tv.jogos.busca.is_empty() {
            let t = escrever(&p, pos2(x + 24.0 * u, y + 24.0 * u), Align2::LEFT_TOP, "Nenhum jogo com esse nome.", corpo(22.0 * u), TEXTO_SUAVE);
            y = t.bottom() + 32.0 * u;
        }
        if self.jogos_prontos {
            let foco = tv.foco.em(adicionar) && tv.foco.ativa == PAGINA;
            let quanto = tela.animate_bool_with_time(adicionar.with("cresce"), foco, 0.14);
            let q = Rect::from_min_size(pos2(x, y), vec2(l, (88.0 + 24.0 * quanto) * u));
            y = q.bottom() + 8.0 * u;
            let t = tv.foco.peca(ui, adicionar, q, LISTA);
            if t.foco || t.mouse {
                p.rect_filled(q, (16.0 * u) as u8, if t.foco { VERDE } else { branco(13) });
            }
            let cor = if t.foco { VERDE_TINTA } else { TEXTO_SUAVE };
            let larga = (146.0 + 25.0 * quanto) * u;
            self.kit.icone(&p, Icone::PMais, pos2(q.left() + 14.0 * u + larga / 2.0, q.center().y), 32.0 * u, cor);
            escrever(&p, pos2(q.left() + 36.0 * u + larga, q.center().y), Align2::LEFT_CENTER, "Adicionar jogo", corpo(23.0 * u), cor);
            if t.tocou() {
                self.adicionar_jogo(tv);
            }
        }
        let folga = if tv.jogos.buscando { 96.0 * u } else { 6.0 * u };
        tv.acabar_rolagem("jogos", coluna, y - comeco + 38.0 * u, (folga, 40.0 * u));

        // A busca fica parada no alto enquanto a lista rola.
        if tv.jogos.buscando {
            let q = Rect::from_min_size(pos2(x, coluna.top() + 6.0 * u), vec2(l, 72.0 * u));
            p.rect_filled(coluna.with_max_y(q.bottom() + 10.0 * u), 0, FUNDO);
            let mut busca = std::mem::take(&mut tv.jogos.busca);
            let escrevia = tv.foco.escrevendo == Some(da_busca);
            let sair = tv.foco.ativa == PAGINA && std::mem::take(&mut tv.foco.t.b);
            let pronto = self.tv_campo(ui, tv, da_busca, q, &mut busca, "Procurar na biblioteca", 23.0 * u, 14.0 * u, LISTA);
            tv.jogos.busca = busca;
            if sair {
                tv.jogos.busca.clear();
                tv.jogos.buscando = false;
                tv.foco.escrevendo = None;
                if let Some(j) = &escolhido {
                    tv.foco.por(id_da_linha(j));
                }
            } else if pronto && escrevia {
                if let Some(j) = lista.first() {
                    tv.foco.por(id_da_linha(j));
                }
            }
        }
        ui.set_clip_rect(corte);

        if let Some(j) = &escolhido {
            if let Some(o) = self.detalhes_do_jogo(ui, tv, m, j, jogar) {
                opcoes_de = Some((j.clone(), o));
            }
        } else if self.jogos_prontos && self.jogos.is_empty() {
            self.biblioteca_vazia(ui, tv, m, jogar);
        }

        // O que cada botão faz agora.
        let em_jogo = escolhido.as_ref().filter(|j| tv.foco.em(id_da_linha(j)) || tv.foco.em(jogar));
        let nome = match em_jogo {
            Some(j) if self.acao_do_jogo(j) == Acao::Baixando => "Ver o download".to_string(),
            Some(j) => self.nome_da_acao(self.acao_do_jogo(j), j),
            None => "Selecionar".into(),
        };
        tv.dica(Botao::A, nome);
        if escolhido.is_some() && !tv.foco.em(adicionar) {
            tv.dica(Botao::X, "Opções");
        }
        tv.dica(Botao::Y, "Buscar");
        if tv.jogos.buscando {
            tv.dica(Botao::B, "Fechar a busca");
        }
        if tv.foco.ativa == PAGINA && std::mem::take(&mut tv.foco.t.y) {
            tv.jogos.buscando = true;
            tv.foco.por(da_busca);
            // Como se a pessoa já tivesse aberto o campo.
            tv.foco.escrevendo = Some(da_busca);
            if crate::controle::tem() {
                tv.teclado = Some(janelas::Teclado::default());
                tv.foco.esquecer(TECLADO);
            }
        }
        if let Some((j, q)) = opcoes_de {
            self.abrir_opcoes_do_jogo(tv, &j, q, u);
        }
        if let Some(j) = fazer {
            self.fazer_a_acao(tv, &j);
        }
    }

    /// Nome, situação e botões do jogo escolhido. Devolve onde abrir as opções, se foram pedidas.
    fn detalhes_do_jogo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, j: &Jogo, jogar: Id) -> Option<Rect> {
        let u = m.u;
        let p = ui.painter().clone();
        let x = m.area.left() + 860.0 * u;
        let l = m.area.right() - m.margem() - x;
        let base = m.area.bottom() - 48.0 * u;
        let acao = self.acao_do_jogo(j);
        let mut botoes = vec![(jogar, self.nome_da_acao(acao, j), Some(match acao {
            Acao::Fechar => Icone::PParar,
            Acao::Jogar => Icone::PJogar,
            Acao::Instalar => Icone::PPacote,
            Acao::Achar => Icone::PArquivo,
            Acao::Baixando | Acao::Baixar => Icone::PBaixarForte,
        }))];
        let (achar, pagina, opcoes) = (Id::unique("tv-achar"), Id::unique("tv-pagina"), Id::unique("tv-opcoes-do-jogo"));
        if matches!(acao, Acao::Baixar | Acao::Instalar) {
            botoes.push((achar, "Escolher o .exe".into(), Some(Icone::PArquivo)));
        }
        botoes.push((pagina, "Página do jogo".into(), None));
        botoes.push((opcoes, "Opções".into(), Some(Icone::PEngrenagem)));
        let mut bx = x;
        let mut abrir = None;
        for (id, nome, icone) in botoes {
            let principal = id == jogar;
            let (letra, e, d) = if principal { (negrito(26.0 * u), 32.0 * u, 38.0 * u) } else { (medio(22.0 * u), 28.0 * u, 28.0 * u) };
            let texto = medir(&p, &nome, letra.clone()).x;
            let q = Rect::from_min_size(pos2(bx, base - 72.0 * u), vec2(e + d + texto + if icone.is_some() { 38.0 * u } else { 0.0 }, 72.0 * u));
            bx = q.right() + 16.0 * u;
            let t = tv.foco.peca(ui, id, q, ACOES);
            let raio = (14.0 * u) as u8;
            let (fundo, borda, cor) = if principal { (if t.mouse { VERDE_FORTE } else { VERDE }, NADA, VERDE_TINTA) } else { (if t.mouse { SUPERFICIE_3 } else { com(SUPERFICIE, 0.88) }, branco(51), TEXTO) };
            if t.foco {
                p.rect_filled(q.expand(8.0 * u), (22.0 * u) as u8, TEXTO);
                p.rect_filled(q.expand(4.0 * u), (18.0 * u) as u8, FUNDO);
            }
            p.rect(q, raio, fundo, Stroke::new(1.0, borda), StrokeKind::Inside);
            let mut tx = q.left() + e;
            if let Some(icone) = icone {
                self.kit.icone(&p, icone, pos2(tx + 13.0 * u, q.center().y), 26.0 * u, cor);
                tx += 38.0 * u;
            }
            escrever(&p, pos2(tx, q.center().y), Align2::LEFT_CENTER, &nome, letra, cor);
            if t.foco && std::mem::take(&mut tv.foco.t.x) {
                abrir = Some(q);
            }
            if t.tocou() {
                if id == jogar {
                    self.fazer_a_acao(tv, j);
                } else if id == achar {
                    self.escolher_programa(tv, j);
                } else if id == pagina {
                    tv.ir(Pagina::DoJogo(j.loja.clone(), j.objeto.clone(), j.titulo.clone()));
                } else {
                    abrir = Some(q);
                }
            }
        }

        let cinza = Color32::from_rgb(0xd5, 0xdf, 0xda);
        let mut fatos = vec![(if self.rodando.contains(&j.id) { "Aberto agora".to_string() } else if j.ultima == 0 { "Nunca jogado".into() } else { format!("Última vez {}", dia_relativo(j.ultima)) }, cinza)];
        if j.conquistas.1 > 0 {
            fatos.push((format!("{} de {} {}", j.conquistas.0, j.conquistas.1, if j.conquistas.1 == 1 { "conquista" } else { "conquistas" }), cinza));
        }
        if let Some(texto) = tv.jogos.save_de(ui.ctx(), j) {
            fatos.push((texto.into(), VERDE_FORTE));
        }
        let y = base - 96.0 * u - 31.0 * u;
        let mut fx = x;
        for (texto, cor) in fatos {
            fx = escrever(&p, pos2(fx, y + 15.5 * u), Align2::LEFT_CENTER, &texto, corpo(22.0 * u), cor).right() + 28.0 * u;
        }
        let letra = if j.titulo.chars().count() > 24 { 60.0 } else { 84.0 } * u;
        let nome = titulao(&p, &j.titulo, letra, l, 2, 1.04, letra * -0.02);
        p.galley(pos2(x, y - 24.0 * u - letra * 0.08 - nome.size().y), nome, TEXTO);
        abrir
    }

    fn biblioteca_vazia(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, id: Id) {
        let u = m.u;
        let p = ui.painter().clone();
        let x = m.area.left() + 860.0 * u;
        let y = m.area.center().y;
        self.kit.faixa(&p, pos2(x + 320.0 * u, y - 100.0 * u), 77.0 * u);
        escrever(&p, pos2(x, y), Align2::LEFT_CENTER, "Sua biblioteca está vazia", titulo_forte(52.0 * u), TEXTO);
        escrever(&p, pos2(x, y + 70.0 * u), Align2::LEFT_CENTER, "Adicione um jogo pelo .exe ou escolha um no catálogo.", corpo(24.0 * u), TEXTO_SUAVE);
        let l = medir(&p, "Abrir o catálogo", negrito(26.0 * u)).x + 70.0 * u;
        let q = Rect::from_min_size(pos2(x, y + 110.0 * u), vec2(l, 72.0 * u));
        let t = tv.foco.peca(ui, id, q, ACOES);
        if t.foco {
            p.rect_filled(q.expand(8.0 * u), (22.0 * u) as u8, TEXTO);
            p.rect_filled(q.expand(4.0 * u), (18.0 * u) as u8, FUNDO);
        }
        p.rect_filled(q, (14.0 * u) as u8, if t.mouse { VERDE_FORTE } else { VERDE });
        escrever(&p, q.center(), Align2::CENTER_CENTER, "Abrir o catálogo", negrito(26.0 * u), VERDE_TINTA);
        if t.tocou() {
            tv.ir(Pagina::Catalogo);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn textos_curtos() {
        assert_eq!(tempo_curto(59_000.0), "");
        assert_eq!(tempo_curto(23.9 * 60_000.0), "23 min");
        assert_eq!(tempo_curto(27.9 * 3_600_000.0), "27 h");
        assert_eq!(dia_relativo(agora()), "hoje");
        assert_eq!(dia_relativo(agora() - 86_400), "ontem");
        assert_eq!(dia_relativo(agora() - 5 * 86_400), "há 5 dias");
        assert!(combina("skrm", "The Elder Scrolls V: Skyrim") && !combina("zz", "Skyrim"));
    }
}
