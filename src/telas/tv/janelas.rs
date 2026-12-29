//! O que abre por cima das páginas: opções de um jogo, "tem certeza?" e o teclado da tela.

use super::*;
use crate::dados::Jogo;

/// Escolha de um arquivo no computador, e para quê.
pub enum Destino {
    /// Trocar o programa deste jogo.
    Programa(Jogo),
    /// Um jogo novo na biblioteca.
    JogoNovo,
}

/// Uma linha de um menu, e o que ela faz.
#[derive(Clone)]
pub struct Item {
    pub faz: Faz,
    pub nome: String,
    pub icone: Option<Icone>,
    pub perigo: bool,
}

impl Item {
    pub fn novo(faz: Faz, nome: impl Into<String>, icone: Icone) -> Item {
        Item { faz, nome: nome.into(), icone: Some(icone), perigo: false }
    }
    pub fn perigoso(faz: Faz, nome: impl Into<String>, icone: Icone) -> Item {
        Item { faz, nome: nome.into(), icone: Some(icone), perigo: true }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Faz {
    Principal,
    Programa,
    Favorito,
    Conquistas,
    Apagar,
    Remover,
    Pausar,
    Continuar,
    Cancelar,
    Subir,
    Descer,
    Extrair,
    Semear,
    PararDeSemear,
    Dispensar,
    /// Do catálogo, sem estar na biblioteca.
    Baixar,
    Adicionar,
    Loja,
    /// Uma lista de uma página: qual lista, e a linha escolhida.
    Escolher(&'static str, usize),
}

pub struct Opcoes {
    pub jogo: Jogo,
    pub itens: Vec<Item>,
    pub canto: egui::Pos2,
    pub largura: f32,
    /// Linha em foco ao abrir.
    pub comeco: usize,
}

pub enum Certeza {
    ApagarArquivos(Jogo),
    Remover(Jogo),
    CancelarDownload(Jogo),
}

#[derive(Default)]
pub struct Teclado {
    simbolos: bool,
    maiuscula: bool,
}

/// O que o botão principal de um jogo faz agora.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Acao {
    Fechar,
    Jogar,
    /// Ver o download.
    Baixando,
    Instalar,
    /// Escolher o .exe.
    Achar,
    Baixar,
}

pub fn terminado(j: &Jogo) -> bool {
    j.baixado.as_ref().is_some_and(|d| !d.extraindo && matches!(d.situacao.as_str(), "complete" | "seeding"))
}

pub fn pendente(j: &Jogo) -> bool {
    j.baixado.as_ref().is_some_and(|d| !terminado(j) && (d.extraindo || d.na_fila || matches!(d.situacao.as_str(), "active" | "waiting" | "extracting" | "paused" | "error")))
}

/// "Baixando 40%", "Na fila"… `ao_vivo` é o andamento de agora, se é este que está baixando.
pub fn texto_do_download(j: &Jogo, ao_vivo: Option<f32>) -> String {
    let Some(d) = &j.baixado else { return String::new() };
    let parte = (ao_vivo.unwrap_or(d.progresso) * 100.0).floor() as u32;
    match d.situacao.as_str() {
        _ if d.extraindo => "Extraindo".into(),
        "extracting" => "Extraindo".into(),
        "error" => "O download parou".into(),
        "active" => format!("Baixando {parte}%"),
        _ if d.na_fila => "Na fila".into(),
        _ => format!("Pausado em {parte}%"),
    }
}

/// Abre um menu por cima da página.
pub fn abrir_menu(tv: &mut Tv, jogo: Jogo, itens: Vec<Item>, canto: egui::Pos2, largura: f32, comeco: usize) {
    if !itens.is_empty() {
        tv.opcoes = Some(Opcoes { jogo, itens, canto, largura, comeco });
        tv.rolagens.remove("opcoes");
        tv.foco.esquecer(OPCOES);
    }
}

impl App {
    pub(super) fn acao_do_jogo(&self, j: &Jogo) -> Acao {
        if self.rodando.contains(&j.id) {
            Acao::Fechar
        } else if !j.programa.is_empty() {
            Acao::Jogar
        } else if pendente(j) {
            Acao::Baixando
        } else if terminado(j) {
            Acao::Instalar
        } else if j.loja == "custom" {
            Acao::Achar
        } else {
            Acao::Baixar
        }
    }

    pub(super) fn nome_da_acao(&self, acao: Acao, j: &Jogo) -> String {
        match acao {
            Acao::Fechar => "Fechar o jogo".into(),
            Acao::Jogar => "Jogar".into(),
            Acao::Baixando => texto_do_download(j, self.andamento.as_ref().filter(|a| a.jogo == j.id).map(|a| a.progresso)),
            Acao::Instalar => "Instalar".into(),
            Acao::Achar => "Escolher o .exe".into(),
            Acao::Baixar => "Baixar".into(),
        }
    }

    pub(super) fn fazer_a_acao(&mut self, tv: &mut Tv, j: &Jogo) {
        let alvo = json!([j.loja, j.objeto]);
        match self.acao_do_jogo(j) {
            Acao::Fechar => {
                self.mandar("closeGame", alvo, "O jogo não fechou");
            }
            Acao::Jogar => self.jogar(j),
            Acao::Baixando => tv.ir(Pagina::Downloads),
            Acao::Instalar => {
                self.mandar_e_avisar("openGameInstaller", alvo, "Abrindo o instalador", "Não foi possível abrir o instalador");
            }
            Acao::Achar => self.escolher_programa(tv, j),
            Acao::Baixar => self.tv_baixar(tv, &j.loja, &j.objeto, &j.titulo),
        }
    }

    pub(super) fn escolher_programa(&mut self, tv: &mut Tv, j: &Jogo) {
        let pasta = j.baixado.as_ref().map(|d| d.pasta.clone()).unwrap_or_default();
        let pedido = motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "defaultPath": pasta, "filters": programas() }]));
        tv.arquivo = Some((Destino::Programa(j.clone()), pedido));
    }

    pub(super) fn adicionar_jogo(&mut self, tv: &mut Tv) {
        if tv.arquivo.is_none() {
            tv.arquivo = Some((Destino::JogoNovo, motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": programas() }]))));
        }
    }

    pub(super) fn receber_arquivo(&mut self, tv: &mut Tv) {
        let Some(resultado) = tv.arquivo.as_ref().and_then(|a| a.1.chegou()).cloned() else { return };
        let (destino, _) = tv.arquivo.take().unwrap();
        let Some(caminho) = resultado.ok().and_then(|v| v["filePaths"][0].as_str().map(String::from)) else { return };
        match destino {
            Destino::Programa(j) => {
                self.mandar("updateExecutablePath", json!([j.loja, j.objeto, caminho]), "Não foi possível usar este arquivo");
            }
            Destino::JogoNovo => {
                let arquivo = caminho.rsplit(['/', '\\']).next().unwrap_or("");
                let nome = arquivo.rsplit_once('.').map_or(arquivo, |x| x.0);
                self.mandar_e_avisar("addCustomGameToLibrary", json!([nome, caminho, "", "", ""]), "Jogo adicionado", "Não foi possível adicionar o jogo. Confira se ele já está na biblioteca");
            }
        }
    }

    pub(super) fn abrir_opcoes_do_jogo(&mut self, tv: &mut Tv, jogo: &Jogo, perto_de: Rect, u: f32) {
        let acao = self.acao_do_jogo(jogo);
        let icone = match acao {
            Acao::Jogar | Acao::Fechar => Icone::PJogar,
            Acao::Achar => Icone::PArquivo,
            _ => Icone::PBaixar,
        };
        let mut itens = vec![Item::novo(Faz::Principal, self.nome_da_acao(acao, jogo), icone)];
        if acao != Acao::Achar {
            itens.push(Item::novo(Faz::Programa, if jogo.programa.is_empty() { "Escolher o .exe" } else { "Trocar o .exe" }, Icone::PArquivo));
        }
        itens.push(if jogo.favorito { Item::novo(Faz::Favorito, "Tirar dos favoritos", Icone::PCoracaoCheio) } else { Item::novo(Faz::Favorito, "Adicionar aos favoritos", Icone::PCoracao) });
        itens.push(Item::novo(Faz::Conquistas, "Ver conquistas", Icone::PTrofeu));
        if jogo.baixado.as_ref().is_some_and(|d| !d.pasta.is_empty()) {
            itens.push(Item::perigoso(Faz::Apagar, "Apagar arquivos baixados", Icone::PLixeira));
        }
        itens.push(Item::perigoso(Faz::Remover, "Remover da biblioteca", Icone::PFecharCirculo));
        abrir_menu(tv, jogo.clone(), itens, pos2(perto_de.right() + 16.0 * u, perto_de.top()), 460.0 * u, 0);
    }

    /// Opções de um jogo do catálogo; se ele já está na biblioteca, as de sempre.
    pub(super) fn abrir_opcoes_do_item(&mut self, tv: &mut Tv, item: &crate::dados::Item, perto_de: Rect, u: f32) {
        if let Some(j) = self.achar(&item.loja, &item.objeto) {
            return self.abrir_opcoes_do_jogo(tv, &j, perto_de, u);
        }
        let itens = vec![
            Item::novo(Faz::Baixar, "Opções de download", Icone::PBaixar),
            Item::novo(Faz::Adicionar, "Adicionar à biblioteca", Icone::PMaisCirculo),
            Item::novo(Faz::Conquistas, "Ver conquistas", Icone::PTrofeu),
            Item::novo(Faz::Loja, "Abrir na loja da Steam", Icone::PLoja),
        ];
        let jogo = Jogo { id: format!("{}:{}", item.loja, item.objeto), loja: item.loja.clone(), objeto: item.objeto.clone(), titulo: item.titulo.clone(), ..Default::default() };
        abrir_menu(tv, jogo, itens, pos2(perto_de.right() + 16.0 * u, perto_de.top()), 460.0 * u, 0);
    }

    pub(super) fn tv_janelas(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        if tv.baixar.is_some() {
            tv.foco.camada = JANELA;
            self.tv_janela_de_baixar(ui, tv, m);
        }
        if tv.opcoes.is_some() {
            tv.foco.camada = OPCOES;
            self.tv_opcoes(ui, tv, m);
        }
        if tv.certeza.is_some() {
            tv.foco.camada = CERTEZA;
            self.tv_certeza(ui, tv, m);
        }
    }

    fn tv_opcoes(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let (u, d) = (m.u, m.d);
        let Some(Opcoes { jogo, itens, canto, largura, comeco }) = &tv.opcoes else { return };
        let (jogo, itens, canto, largura, comeco) = (jogo.clone(), itens.clone(), *canto, *largura, *comeco);
        let fora = ui.interact(m.area, Id::unique("tv-fora-das-opcoes"), Sense::click());
        let limite = m.area.shrink(16.0 * u);
        let conteudo = itens.len() as f32 * 72.0 * u + 18.0 * u;
        let medida = vec2(largura, conteudo.min(limite.height()));
        let canto = pos2(canto.x.min(limite.right() - medida.x).max(limite.left()), canto.y.min(limite.bottom() - medida.y).max(limite.top()));
        let q = Rect::from_min_size(canto, medida);
        ui.interact(q, Id::unique("tv-opcoes"), Sense::click());
        let p = ui.painter().clone();
        let raio = (18.0 * u) as u8;
        brilho(&p, q.translate(vec2(4.0, 4.0)), raio, Color32::from_black_alpha(153), 16);
        p.rect(q, raio, SUPERFICIE, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
        tv.foco.comecar_em(Id::unique(("tv-opcao", comeco)));
        let dentro = q.shrink2(vec2(0.0, 9.0 * u));
        let corte = ui.clip_rect();
        ui.set_clip_rect(dentro);
        let p = ui.painter().clone();
        let rolou = tv.comecar_rolagem(ui, "opcoes", dentro);
        let mut feita = None;
        for (i, item) in itens.iter().enumerate() {
            let linha = Rect::from_min_size(pos2(q.left() + 9.0 * u, dentro.top() - rolou + i as f32 * 72.0 * u), vec2(q.width() - 18.0 * u, 72.0 * u));
            let t = tv.foco.peca(ui, Id::unique(("tv-opcao", i)), linha, 0);
            if t.foco || t.mouse {
                p.rect_filled(linha, (12.0 * u) as u8, if t.foco { VERDE } else { SUPERFICIE_3 });
            }
            let cor = if t.foco { VERDE_TINTA } else if item.perigo { PERIGO } else { TEXTO };
            let mut x = linha.left() + 16.0 * d;
            if let Some(icone) = item.icone {
                self.kit.icone(&p, icone, pos2(x + 9.0 * m.px, linha.center().y), 18.0 * m.px, cor);
                x += 12.0 * d + 18.0 * m.px;
            }
            let g = compor(&p, &item.nome, medio(23.0 * u), cor, linha.right() - 12.0 * d - x, 1);
            p.galley(pos2(x, linha.center().y - g.size().y / 2.0), g, cor);
            if t.tocou() {
                feita = Some(item.faz);
            }
        }
        tv.acabar_rolagem("opcoes", dentro, itens.len() as f32 * 72.0 * u, (0.0, 0.0));
        ui.set_clip_rect(corte);
        if tv.foco.ativa == OPCOES {
            tv.dicas = vec![(Botao::A, "Selecionar".into()), (Botao::B, "Voltar".into())];
        }
        if tv.foco.ativa == OPCOES && (std::mem::take(&mut tv.foco.t.b) | std::mem::take(&mut tv.foco.t.x)) || fora.clicked() || feita.is_some() {
            tv.opcoes = None;
        }
        let Some(faz) = feita else { return };
        // O jogo pode ter mudado com o menu aberto.
        let jogo = self.achar(&jogo.loja, &jogo.objeto).unwrap_or(jogo);
        let alvo = json!([jogo.loja, jogo.objeto]);
        match faz {
            Faz::Principal => self.fazer_a_acao(tv, &jogo),
            Faz::Programa => self.escolher_programa(tv, &jogo),
            Faz::Favorito => self.favoritar(&jogo),
            Faz::Conquistas => tv.ir(Pagina::ConquistasDoJogo(jogo.loja.clone(), jogo.objeto.clone(), jogo.titulo.clone())),
            Faz::Apagar => self.perguntar_certeza(tv, Certeza::ApagarArquivos(jogo)),
            Faz::Remover => self.perguntar_certeza(tv, Certeza::Remover(jogo)),
            Faz::Cancelar => self.perguntar_certeza(tv, Certeza::CancelarDownload(jogo)),
            Faz::Pausar => drop(self.mandar("pauseGameDownload", alvo, "O download não pausou")),
            Faz::Continuar => drop(self.mandar("resumeGameDownload", alvo, "O download não continuou")),
            Faz::Subir | Faz::Descer => {
                self.mandar("updateDownloadQueuePosition", json!([jogo.loja, jogo.objeto, if faz == Faz::Subir { "up" } else { "down" }]), "A fila não mudou");
                self.downloads.visto = false;
            }
            Faz::Extrair => drop(self.mandar("extractGameDownload", alvo, "Os arquivos não foram extraídos")),
            Faz::Semear => drop(self.mandar("resumeGameSeed", alvo, "O torrent não voltou a semear")),
            Faz::PararDeSemear => drop(self.mandar("pauseGameSeed", alvo, "O torrent continuou semeando")),
            Faz::Dispensar => drop(self.mandar("dismissDownload", alvo, "O download continuou na lista")),
            Faz::Baixar => self.tv_baixar(tv, &jogo.loja, &jogo.objeto, &jogo.titulo),
            Faz::Adicionar => self.mandar_e_avisar("addGameToLibrary", json!([jogo.loja, jogo.objeto, jogo.titulo]), "Adicionado à biblioteca", "O jogo não foi adicionado"),
            Faz::Loja => {
                let _ = crate::sistema::abrir(&format!("https://store.steampowered.com/app/{}/", jogo.objeto));
            }
            Faz::Escolher(lista, qual) => tv.escolha = Some((lista, qual)),
        }
    }

    pub(super) fn perguntar_certeza(&mut self, tv: &mut Tv, c: Certeza) {
        tv.certeza = Some(c);
        tv.foco.esquecer(CERTEZA);
    }

    fn tv_certeza(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let d = m.d;
        let (nome, texto, botao) = match tv.certeza.as_ref().unwrap() {
            Certeza::ApagarArquivos(_) => ("Apagar os arquivos baixados?", "Os arquivos deste jogo serão apagados do disco.".to_string(), "Apagar arquivos"),
            Certeza::Remover(j) => ("Remover da biblioteca?", format!("{} sai da sua biblioteca. Os arquivos baixados continuam no disco.", j.titulo), "Remover"),
            Certeza::CancelarDownload(j) => ("Cancelar o download?", format!("O que já foi baixado de {} será apagado.", j.titulo), "Cancelar o download"),
        };
        let p = ui.painter().clone();
        let fora = ui.interact(m.area, Id::unique("tv-fora-da-certeza"), Sense::click());
        p.rect_filled(m.area, 0, Color32::from_black_alpha(166));
        let l = 640.0 * d;
        let escrito = paragrafo(&p, &texto, corpo(14.0 * m.px), TEXTO_FRACO, l - 48.0 * d, 4, 1.4);
        let alto = 24.0 * d + 16.0 * m.px * 1.3 + 4.0 * d + escrito.size().y + 48.0 * d + 44.0 * m.px + 24.0 * d;
        let q = Rect::from_center_size(m.area.center(), vec2(l, alto));
        ui.interact(q, Id::unique("tv-certeza"), Sense::click());
        let raio = (12.0 * d) as u8;
        brilho(&p, q.translate(vec2(0.0, 24.0)), raio, Color32::from_black_alpha(140), 80);
        p.rect(q, raio, FUNDO, Stroke::new(1.0, SUPERFICIE_2), StrokeKind::Inside);
        let e = q.min + vec2(24.0 * d, 24.0 * d);
        escrever(&p, e, Align2::LEFT_TOP, nome, titulo(16.0 * m.px), TEXTO);
        p.galley(e + vec2(0.0, 16.0 * m.px * 1.3 + 4.0 * d), escrito, TEXTO_FRACO);
        tv.foco.comecar_em(Id::unique(("tv-certeza", 0)));
        let base = q.bottom() - 24.0 * d - 44.0 * m.px;
        let l1 = largura_do_botao(&p, m, 44.0 * m.px, botao, false);
        let l0 = largura_do_botao(&p, m, 44.0 * m.px, "Cancelar", false);
        let x1 = q.right() - 24.0 * d - l1;
        let volta = if matches!(tv.certeza, Some(Certeza::CancelarDownload(_))) { "Continuar baixando" } else { "Cancelar" };
        let l0 = if volta == "Cancelar" { l0 } else { largura_do_botao(&p, m, 44.0 * m.px, volta, false) };
        let (_, nao) = self.tv_botao(ui, tv, m, Id::unique(("tv-certeza", 0)), pos2(x1 - 16.0 * d - l0, base), 44.0 * m.px, volta, None, Jeito::Normal, true, 0);
        let (_, sim) = self.tv_botao(ui, tv, m, Id::unique(("tv-certeza", 1)), pos2(x1, base), 44.0 * m.px, botao, None, Jeito::Perigo, true, 0);
        if tv.foco.ativa == CERTEZA {
            tv.dicas = vec![(Botao::A, "Selecionar".into()), (Botao::B, "Voltar".into())];
        }
        if sim.tocou() {
            match tv.certeza.take() {
                Some(Certeza::ApagarArquivos(j)) => {
                    self.parar_antes_de_apagar(&j, true);
                    self.mandar_e_avisar("deleteGameFolder", json!([j.loja, j.objeto]), "Arquivos apagados", "Não foi possível remover agora. Feche o jogo e tente de novo");
                }
                Some(Certeza::Remover(j)) => {
                    self.parar_antes_de_apagar(&j, false);
                    self.mandar_e_avisar("removeGameFromLibrary", json!([j.loja, j.objeto]), "Removido da biblioteca", "Não foi possível remover agora. Feche o jogo e tente de novo");
                }
                Some(Certeza::CancelarDownload(j)) => {
                    self.mandar("cancelGameDownload", json!([j.loja, j.objeto]), "O download não foi cancelado");
                }
                None => {}
            }
        } else if nao.tocou() || std::mem::take(&mut tv.foco.t.b) || fora.clicked() {
            tv.certeza = None;
        }
    }

    /// Um download ligado a este jogo para antes.
    fn parar_antes_de_apagar(&mut self, j: &Jogo, arquivos: bool) {
        let Some(d) = &j.baixado else { return };
        if d.extraindo || matches!(d.situacao.as_str(), "active" | "extracting") {
            self.mandar("cancelGameDownload", json!([j.loja, j.objeto]), "O download não foi cancelado");
        } else if arquivos && d.situacao == "seeding" {
            self.mandar("pauseGameSeed", json!([j.loja, j.objeto]), "O envio não parou");
        }
    }

    /// Teclado para escrever com o controle.
    pub(super) fn tv_teclado(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let Some(mut teclado) = tv.teclado.take() else { return };
        let d = m.d;
        let p = ui.painter().clone();
        let l = (1200.0f32).max(1200.0 * d).min(m.tudo.width() - 64.0 * d);
        let alto = 5.0 * 65.0 * d + 4.0 * 8.0 * d + 32.0 * d;
        let q = Rect::from_min_size(pos2(m.tudo.center().x - l / 2.0, m.tudo.bottom() - 20.0 * d - alto), vec2(l, alto));
        ui.interact(q, Id::unique("tv-teclado"), Sense::click());
        let raio = (16.0 * d) as u8;
        brilho(&p, q.translate(vec2(0.0, 24.0)), raio, Color32::from_black_alpha(148), 80);
        p.rect(q, raio, misturar(FUNDO, SUPERFICIE_2, 0.6), Stroke::new(1.0, branco(26)), StrokeKind::Inside);
        let fileiras: [&str; 4] = if teclado.simbolos { ["1234567890", "@#$%&*()-+", "!?:;'\"/\\_=", "[]{}<>,.|~"] } else { ["1234567890", "qwertyuiop", "asdfghjkl/", " zxcvbnm,."] };
        let celula = (l - 32.0 * d - 10.0 * 8.0 * d) / 11.0;
        let lugar = |coluna: f32, linha: f32, larga: f32, alta: f32| {
            Rect::from_min_size(q.min + vec2(16.0 * d + coluna * (celula + 8.0 * d), 16.0 * d + linha * 73.0 * d), vec2(celula * larga + 8.0 * d * (larga - 1.0), 65.0 * d * alta + 8.0 * d * (alta - 1.0)))
        };
        // (nome, lugar, atalho)
        let mut teclas: Vec<(String, Rect, &str)> = Vec::new();
        for (i, fileira) in fileiras.iter().enumerate() {
            for (j, c) in fileira.chars().enumerate().filter(|x| x.1 != ' ') {
                let c = if teclado.maiuscula { c.to_uppercase().to_string() } else { c.to_string() };
                teclas.push((c, lugar(j as f32, i as f32, 1.0, 1.0), ""));
            }
        }
        teclas.push(("Apagar".into(), lugar(10.0, 0.0, 1.0, 1.0), Botao::X.nome()));
        teclas.push(("Limpar".into(), lugar(10.0, 1.0, 1.0, 1.0), ""));
        teclas.push(("Pronto".into(), lugar(10.0, 2.0, 1.0, 2.0), Botao::Rt.nome()));
        if !teclado.simbolos {
            teclas.push(("Shift".into(), lugar(0.0, 3.0, 1.0, 1.0), Botao::Lt.nome()));
        }
        teclas.push((if teclado.simbolos { "ABC" } else { "123#" }.into(), lugar(0.0, 4.0, 2.0, 1.0), ""));
        teclas.push(("Espaço".into(), lugar(2.0, 4.0, 7.0, 1.0), Botao::Y.nome()));
        teclas.push(("←".into(), lugar(9.0, 4.0, 1.0, 1.0), Botao::Lb.nome()));
        teclas.push(("→".into(), lugar(10.0, 4.0, 1.0, 1.0), Botao::Rb.nome()));
        tv.foco.comecar_em(Id::unique(("tv-tecla", 10usize)));
        let t = std::mem::take(&mut tv.foco.t);
        let mut feitas: Vec<String> = Vec::new();
        for (botao, nome) in [(t.x, "Apagar"), (t.y, "Espaço"), (t.lb, "←"), (t.rb, "→"), (t.rt, "Pronto"), (t.lt, "Shift"), (t.b, "Pronto")] {
            if botao {
                feitas.push(nome.into());
            }
        }
        tv.foco.t.a = t.a;
        for (i, (nome, q, atalho)) in teclas.iter().enumerate() {
            let t = tv.foco.peca(ui, Id::unique(("tv-tecla", i)), *q, 0);
            let letra = nome.chars().count() == 1 && !matches!(nome.as_str(), "←" | "→");
            let base = if letra { SUPERFICIE_2 } else { misturar(SUPERFICIE_2, VERDE, 0.08) };
            let acesa = nome == "Shift" && teclado.maiuscula;
            p.rect_filled(*q, (4.0 * d) as u8, if t.mouse || acesa { misturar(base, VERDE, 0.14) } else { base });
            if t.foco {
                p.rect_stroke(q.expand(3.0), (7.0 * d) as u8, Stroke::new(3.0, TEXTO), StrokeKind::Outside);
            }
            if nome == "Apagar" {
                self.kit.icone(&p, Icone::PApagar, q.center(), 24.0 * d, TEXTO);
            } else {
                escrever(&p, q.center(), Align2::CENTER_CENTER, nome, forte(16.0 * m.px), TEXTO);
            }
            escrever(&p, q.max - vec2(8.0 * d, 6.0 * d), Align2::RIGHT_BOTTOM, atalho, negrito(10.0 * m.px), TEXTO_FRACO);
            if t.tocou() {
                feitas.push(nome.clone());
            }
        }
        let tecla = |key: Key, modifiers: Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let mut fecha = false;
        for nome in feitas {
            match nome.as_str() {
                "Apagar" => tv.injetar.push(tecla(Key::Backspace, Modifiers::NONE)),
                "Limpar" => tv.injetar.extend([tecla(Key::A, Modifiers::COMMAND), tecla(Key::Backspace, Modifiers::NONE)]),
                "Espaço" => tv.injetar.push(egui::Event::Text(" ".into())),
                "←" => tv.injetar.push(tecla(Key::ArrowLeft, Modifiers::NONE)),
                "→" => tv.injetar.push(tecla(Key::ArrowRight, Modifiers::NONE)),
                "Shift" => teclado.maiuscula = !teclado.maiuscula,
                "123#" | "ABC" => teclado = Teclado { simbolos: !teclado.simbolos, maiuscula: false },
                "Pronto" => fecha = true,
                letra => {
                    tv.injetar.push(egui::Event::Text(letra.into()));
                    teclado.maiuscula = false;
                }
            }
        }
        ui.ctx().request_repaint();
        if fecha {
            // O campo termina no próximo quadro, como com um Enter.
            tv.apertos.push(Key::Enter);
        } else {
            tv.teclado = Some(teclado);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::dados::Baixado;

    #[test]
    fn situacao_dos_downloads() {
        let com = |situacao: &str, na_fila: bool, extraindo: bool| Jogo { baixado: Some(Baixado { situacao: situacao.into(), progresso: 0.409, na_fila, extraindo, ..Default::default() }), ..Default::default() };
        assert_eq!(texto_do_download(&com("active", true, false), None), "Baixando 40%");
        assert_eq!(texto_do_download(&com("active", true, false), Some(0.5)), "Baixando 50%");
        assert_eq!(texto_do_download(&com("paused", true, false), None), "Na fila");
        assert_eq!(texto_do_download(&com("paused", false, false), None), "Pausado em 40%");
        assert_eq!(texto_do_download(&com("complete", false, true), None), "Extraindo");
        assert!(pendente(&com("complete", false, true)) && !terminado(&com("complete", false, true)));
        assert!(terminado(&com("seeding", false, false)));
        assert!(!pendente(&Jogo::default()));
    }
}
