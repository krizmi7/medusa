//! Tela cheia para jogar do sofá, com o controle ou o teclado: a moldura (barras, menu, foco). Cada página fica num
//! arquivo daqui.
//!
//! O foco funciona assim: cada peça diz onde está enquanto é desenhada, e as setas procuram a mais próxima naquela
//! direção. As camadas de cima (menu, janelas, teclado) prendem o foco enquanto estão abertas.

mod ajustes;
mod baixar;
mod biblioteca;
mod catalogo;
mod conquistas;
mod descobertas;
mod downloads;
mod janelas;
mod jogo;
mod jogos;
mod pecas;
mod serpente;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportCommand};
use serde_json::json;

use super::*;
use crate::app::App;
use crate::motor::{motor, Resposta};
use pecas::*;

pub const FUNDO_2: Color32 = Color32::from_rgb(12, 16, 15);

#[derive(Clone, PartialEq, Debug)]
pub enum Pagina {
    Jogos,
    Biblioteca,
    Conquistas,
    Downloads,
    Catalogo,
    Descobertas,
    Ajustes,
    DoJogo(String, String, String),
    ConquistasDoJogo(String, String, String),
}

/// As que o LB e o RB trocam.
const ABAS: [(Pagina, &str); 4] = [(Pagina::Jogos, "Jogos"), (Pagina::Conquistas, "Conquistas"), (Pagina::Downloads, "Downloads"), (Pagina::Catalogo, "Catálogo")];

impl Pagina {
    fn aba(&self) -> Option<usize> {
        match self {
            Pagina::Jogos | Pagina::DoJogo(..) => Some(0),
            Pagina::Conquistas | Pagina::ConquistasDoJogo(..) => Some(1),
            Pagina::Downloads => Some(2),
            Pagina::Catalogo => Some(3),
            _ => None,
        }
    }
}

/// As medidas mudam com o tamanho da tela, como na Medusa: `u` é um pixel de uma tela de 1920×1080.
#[derive(Clone, Copy)]
pub struct Medidas {
    pub tudo: Rect,
    /// Tudo menos a barra de baixo.
    pub area: Rect,
    pub u: f32,
    /// Igual, mas nunca fica pequeno demais.
    pub d: f32,
    /// Para as letras.
    pub px: f32,
}

impl Medidas {
    fn novas(tudo: Rect) -> Medidas {
        let e = (tudo.width() / 1920.0).min(tudo.height() / 1080.0);
        let u = e.clamp(0.62, 3.0);
        Medidas { tudo, area: tudo.with_max_y(tudo.bottom() - 64.0 * u), u, d: e.clamp(0.8, 3.0), px: (tudo.width() * 0.0007).clamp(1.0, 2.6) }
    }
    /// Onde acaba a barra de cima.
    pub fn topo(&self) -> f32 {
        self.tudo.top() + 112.0 * self.u
    }
    pub fn margem(&self) -> f32 {
        64.0 * self.u
    }
}

pub struct Tv {
    pagina: Pagina,
    historia: Vec<Pagina>,
    /// Estava maximizada antes: volta como estava.
    pub maximizada: bool,
    /// Quando o mouse mexeu: parado, ele some.
    mouse: f64,
    pub(super) foco: Foco,
    /// O que o controle apertou desde o último quadro.
    pub apertos: Vec<Key>,
    /// Letras do teclado da tela, a caminho do campo.
    pub injetar: Vec<egui::Event>,
    dicas: Vec<(Botao, String)>,
    /// A página rolou: a barra de cima ganha fundo.
    rolou: bool,
    rolagens: HashMap<&'static str, Rolagem>,
    menu: bool,
    nivel: Option<Resposta>,
    opcoes: Option<janelas::Opcoes>,
    /// Linha escolhida numa lista de uma página.
    escolha: Option<(&'static str, usize)>,
    certeza: Option<janelas::Certeza>,
    baixar: Option<baixar::Estado>,
    teclado: Option<janelas::Teclado>,
    /// Escolha de arquivo em andamento, e o que fazer com ele.
    arquivo: Option<(janelas::Destino, Resposta)>,
    jogos: jogos::Estado,
    conquistas: conquistas::Estado,
    serpente: serpente::Serpente,
    biblioteca: biblioteca::Estado,
    descobertas: descobertas::Estado,
    ajustes: ajustes::Estado,
    /// Chegando no catálogo, já abre a busca.
    buscar: bool,
    /// O foco de cada rolagem que contém outra.
    alvos: Vec<Option<Rect>>,
}

impl Tv {
    pub(super) fn ir(&mut self, pagina: Pagina) {
        if self.pagina != pagina {
            self.historia.push(std::mem::replace(&mut self.pagina, pagina));
            if self.historia.len() > 40 {
                self.historia.remove(0);
            }
            self.chegou();
        }
    }

    /// Na página do jogo as letras dos botões são maiores.
    fn pagina_de_jogo(&self) -> bool {
        self.foco.camada == PAGINA && matches!(self.pagina, Pagina::DoJogo(..))
    }

    fn voltar(&mut self) {
        let antes = self.historia.pop().unwrap_or(Pagina::Jogos);
        if self.pagina != antes {
            self.pagina = antes;
            self.chegou();
        }
    }

    /// Página nova: o foco e a rolagem recomeçam.
    fn chegou(&mut self) {
        self.foco.vista = None;
        self.foco.empurrar = 0.0;
        self.foco.esquecer(PAGINA);
        self.rolagens.clear();
        self.conquistas.escolhida = None;
    }

    /// Começo de uma parte que rola. Devolve quanto já rolou.
    fn comecar_rolagem(&mut self, ui: &Ui, nome: &'static str, area: Rect) -> f32 {
        self.alvos.push(self.foco.alvo.take());
        let livre = self.foco.ativa == self.foco.camada;
        let quadro = ui.ctx().cumulative_frame_nr();
        let nivel = self.alvos.len();
        // Com o mouse sobre uma lista que rola, a página de fora fica parada.
        let de_fora = self.rolagens.values().any(|r| r.dentro_de > nivel && r.quadro + 1 >= quadro && r.limite > 0.0 && r.area.is_some_and(|a| ui.rect_contains_pointer(a)));
        let r = self.rolagens.entry(nome).or_default();
        (r.area, r.dentro_de, r.quadro) = (Some(area), nivel, quadro);
        if livre && ui.rect_contains_pointer(area) && !de_fora {
            r.alvo -= ui.input_mut(|i| if r.limite > 0.0 { std::mem::take(&mut i.smooth_scroll_delta.y) } else { 0.0 });
        }
        if livre {
            r.alvo += std::mem::take(&mut self.foco.empurrar);
        }
        r.andar(ui.ctx());
        r.agora
    }

    /// Fim dela: `altura` é o tamanho do que foi desenhado. A peça em foco fica à vista, com esta folga em volta.
    fn acabar_rolagem(&mut self, nome: &'static str, area: Rect, altura: f32, folga: (f32, f32)) -> f32 {
        let alvo = self.foco.alvo.take();
        let r = self.rolagens.entry(nome).or_default();
        r.limite = (altura - area.height()).max(0.0);
        if let Some(q) = alvo {
            if q.top() - folga.0 < area.top() {
                r.alvo = r.agora + q.top() - folga.0 - area.top();
            } else if q.bottom() + folga.1 > area.bottom() {
                r.alvo = r.agora + (q.bottom() + folga.1 - area.bottom()).min(q.top() - folga.0 - area.top());
            }
        }
        r.alvo = r.alvo.clamp(0.0, r.limite);
        // Uma lista dentro de uma página que rola: a página acompanha a lista inteira.
        self.foco.alvo = alvo.map(|_| area).or(self.alvos.pop().flatten());
        r.agora
    }

    fn dica(&mut self, botao: Botao, texto: impl Into<String>) {
        self.dicas.push((botao, texto.into()));
    }
}

#[derive(Default, Clone, Copy)]
pub struct Rolagem {
    agora: f32,
    alvo: f32,
    limite: f32,
    /// Onde ela está, dentro de quantas outras, e quando foi desenhada.
    area: Option<Rect>,
    dentro_de: usize,
    quadro: u64,
}

impl Rolagem {
    fn andar(&mut self, tela: &egui::Context) {
        self.alvo = self.alvo.clamp(0.0, self.limite);
        let falta = self.alvo - self.agora;
        if falta.abs() < 0.5 {
            self.agora = self.alvo;
        } else {
            let dt = tela.input(|i| i.stable_dt).min(0.05);
            self.agora += falta * (1.0 - (-dt * 16.0).exp());
            tela.request_repaint();
        }
    }
}

impl App {
    pub fn abrir_tv(&mut self, tela: &egui::Context) {
        if self.tv.is_some() {
            return;
        }
        let maximizada = tela.input(|i| i.viewport().maximized.unwrap_or(false));
        self.tv = Some(Tv {
            pagina: Pagina::Jogos,
            historia: Vec::new(),
            maximizada,
            mouse: tela.input(|i| i.time),
            foco: Foco::default(),
            apertos: Vec::new(),
            injetar: Vec::new(),
            dicas: Vec::new(),
            rolou: false,
            rolagens: HashMap::new(),
            menu: false,
            nivel: None,
            opcoes: None,
            escolha: None,
            certeza: None,
            baixar: None,
            teclado: None,
            arquivo: None,
            jogos: Default::default(),
            conquistas: Default::default(),
            serpente: Default::default(),
            biblioteca: Default::default(),
            descobertas: Default::default(),
            ajustes: Default::default(),
            buscar: false,
            alvos: Vec::new(),
        });
        crate::controle::ligar(tela);
        tela.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    }

    /// Para o passeio de teste.
    pub fn sair_da_tv(&mut self, tela: &egui::Context) {
        if let Some(tv) = self.tv.take() {
            self.fechar_tv(tela, tv);
        }
    }

    fn fechar_tv(&mut self, tela: &egui::Context, tv: Tv) {
        crate::controle::desligar();
        tela.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        if tv.maximizada {
            tela.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }

    /// Desenha a tela cheia. Devolve falso se ela não está aberta.
    pub fn tela_tv(&mut self, ui: &mut Ui, tudo: Rect) -> bool {
        let Some(mut tv) = self.tv.take() else { return false };
        let tela = ui.ctx().clone();
        let m = Medidas::novas(tudo);
        let p = ui.painter().clone();

        // Quem está por cima fica com os botões. Com uma pergunta da Medusa aberta, eles são dela.
        let ativa = if self.ocupada_com_pergunta() {
            CAMADAS
        } else if tv.teclado.is_some() {
            TECLADO
        } else if tv.certeza.is_some() {
            CERTEZA
        } else if tv.opcoes.is_some() {
            OPCOES
        } else if tv.baixar.is_some() {
            JANELA
        } else if tv.menu {
            MENU
        } else {
            PAGINA
        };
        if tv.foco.escrevendo.is_none() {
            // As setas não podem pular entre as peças por conta própria.
            tela.memory_mut(|x| {
                if let Some(id) = x.focused() {
                    x.surrender_focus(id);
                }
            });
        }
        let apertos = std::mem::take(&mut tv.apertos);
        tv.foco.mouse = tela.input(|i| i.time) - tv.mouse <= 2.0;
        tv.foco.comecar(&tela, ativa, apertos);
        self.receber_arquivo(&mut tv);

        p.rect_filled(tudo, 0, FUNDO);
        tv.dicas.clear();
        tv.rolou = false;
        let mut fechar = false;
        if ativa == PAGINA {
            if tv.foco.t.menu {
                tv.menu = true;
                tv.foco.esquecer(MENU);
                tv.nivel = Some(motor().api("get", "/local/progression", json!({})));
            }
            let passo = tv.foco.t.rb as i32 - tv.foco.t.lb as i32;
            if passo != 0 {
                let n = ABAS.len() as i32;
                let nova = match tv.pagina.aba() {
                    Some(a) if tv.pagina == ABAS[a].0 || passo != 0 => (a as i32 + passo + n) % n,
                    _ if passo > 0 => 0,
                    _ => n - 1,
                };
                tv.ir(ABAS[nova as usize].0.clone());
            }
        }

        // A página fica recortada acima da barra de baixo.
        let corte = ui.clip_rect();
        ui.set_clip_rect(m.area);
        tv.foco.camada = PAGINA;
        match tv.pagina.clone() {
            Pagina::Conquistas => self.tv_conquistas(ui, &mut tv, &m),
            Pagina::ConquistasDoJogo(loja, objeto, nome) => self.tv_conquistas_do_jogo(ui, &mut tv, &m, &loja, &objeto, &nome),
            Pagina::Catalogo => self.tv_catalogo(ui, &mut tv, &m),
            Pagina::Ajustes => self.tv_ajustes(ui, &mut tv, &m),
            Pagina::Descobertas => self.tv_descobertas(ui, &mut tv, &m),
            Pagina::Biblioteca => self.tv_biblioteca(ui, &mut tv, &m),
            Pagina::Downloads => self.tv_downloads(ui, &mut tv, &m),
            Pagina::DoJogo(loja, objeto, nome) => self.tv_jogo(ui, &mut tv, &m, &loja, &objeto, &nome),
            Pagina::Jogos => self.tv_jogos(ui, &mut tv, &m),
        }
        self.tv_barra_de_cima(ui, &mut tv, &m);
        if ativa == PAGINA && std::mem::take(&mut tv.foco.t.b) && tv.pagina != Pagina::Jogos {
            tv.voltar();
        }
        if ativa == PAGINA && std::mem::take(&mut tv.foco.t.y) {
            tv.ir(Pagina::Catalogo);
            tv.buscar = true;
        }

        // O que abre por cima.
        if tv.menu {
            tv.foco.camada = MENU;
            fechar |= self.tv_menu(ui, &mut tv, &m);
        }
        self.tv_janelas(ui, &mut tv, &m);
        ui.set_clip_rect(corte);
        self.tv_barra_de_baixo(ui, &mut tv, &m);
        if tv.teclado.is_some() {
            tv.foco.camada = TECLADO;
            self.tv_teclado(ui, &mut tv, &m);
        }
        tv.foco.acabar(&tela);

        // O ponteiro parado atrapalha na TV.
        let (tempo, mexeu) = tela.input(|i| (i.time, i.pointer.delta() != Vec2::ZERO || i.pointer.any_down()));
        if mexeu {
            tv.mouse = tempo;
        }
        if tempo - tv.mouse > 2.0 {
            tela.set_cursor_icon(CursorIcon::None);
        } else {
            tela.request_repaint_after(Duration::from_secs(2));
        }
        // O relógio.
        tela.request_repaint_after(Duration::from_secs(20));

        if fechar {
            self.fechar_tv(&tela, tv);
        } else {
            self.tv = Some(tv);
        }
        true
    }

    fn tv_barra_de_cima(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let u = m.u;
        let p = ui.painter().clone();
        let barra = m.tudo.with_max_y(m.topo());
        let solida = ui.ctx().animate_bool_with_time(Id::unique("tv-barra"), tv.rolou, 0.16);
        // O começo da página aparece por baixo da barra, escurecido.
        let alto = barra.height() * 1.35;
        let meio = barra.top() + alto / 2.0;
        self.kit.degrade_reto(&p, barra.with_max_y(meio), 0, com(FUNDO, 0.9), com(FUNDO, 0.66), Sentido::Baixo);
        self.kit.degrade_reto(&p, Rect::from_x_y_ranges(barra.x_range(), meio..=barra.top() + alto), 0, com(FUNDO, 0.66), com(FUNDO, 0.0), Sentido::Baixo);
        if solida > 0.0 {
            p.rect_filled(barra, 0, com(FUNDO, solida));
            p.hline(barra.x_range(), barra.bottom() - 0.5, Stroke::new(1.0, com(branco(20), solida)));
        }
        let y = barra.center().y;
        let mut x = m.tudo.left() + m.margem();
        let tecla = |p: &egui::Painter, x: f32, nome: &str| {
            let g = p.layout_no_wrap(tr(nome).into_owned(), negrito(15.0 * u), TEXTO_SUAVE);
            let q = Rect::from_min_size(pos2(x, y - 14.0 * u), vec2(g.size().x + 20.0 * u, 28.0 * u));
            p.rect(q, (7.0 * u) as u8, NADA, Stroke::new(1.0, branco(71)), StrokeKind::Inside);
            p.galley(q.center() - g.size() / 2.0, g, TEXTO_SUAVE);
            q.right() + 28.0 * u
        };
        x = tecla(&p, x, Botao::Lb.nome());
        let ativa = tv.pagina.aba();
        for (i, (pagina, nome)) in ABAS.iter().enumerate() {
            let l = medir(&p, nome, titulo(27.0 * u)).x + 8.0 * u;
            let q = Rect::from_center_size(pos2(x + l / 2.0, y), vec2(l, 50.0 * u));
            let t = tv.foco.peca(ui, Id::unique(("tv-aba", i)), q, BARRA);
            let aqui = ativa == Some(i);
            escrever(&p, q.center(), Align2::CENTER_CENTER, nome, titulo(27.0 * u), if aqui || t.foco || t.mouse { TEXTO } else { TEXTO_SUAVE });
            if aqui {
                p.rect_filled(Rect::from_min_max(pos2(q.left() + 4.0 * u, q.bottom() - 2.0 * u), pos2(q.right() - 4.0 * u, q.bottom() + 2.0 * u)), (2.0 * u) as u8, VERDE);
            }
            if t.foco {
                p.rect_stroke(q, (8.0 * u) as u8, Stroke::new(3.0 * u, VERDE), StrokeKind::Outside);
            }
            if t.tocou() {
                tv.ir(pagina.clone());
            }
            x = q.right() + 28.0 * u;
        }
        tecla(&p, x, Botao::Rb.nome());

        let foto = Rect::from_center_size(pos2(m.tudo.right() - m.margem() - 22.0 * u, y), Vec2::splat(44.0 * u));
        let perfil = self.cabecalho.perfil.foto.clone();
        self.foto_do_perfil(&p, foto, (22.0 * u) as u8, 2.0 * u, &perfil);
        escrever(&p, pos2(foto.left() - 20.0 * u, y), Align2::RIGHT_CENTER, &crate::dados::hora_agora(), corpo(21.0 * u), TEXTO);
    }

    /// Foto da pessoa com a borda verde.
    fn foto_do_perfil(&mut self, p: &egui::Painter, q: Rect, raio: u8, borda: f32, foto: &str) {
        p.rect_filled(q, raio, SUPERFICIE_3);
        if !self.kit.foto(p, q.shrink(borda * 0.5), raio, foto) {
            self.kit.icone(p, Icone::PPessoa, q.center(), q.width() * 0.55, TEXTO_SUAVE);
        }
        p.rect_stroke(q, raio, Stroke::new(borda, VERDE), StrokeKind::Inside);
    }

    fn tv_barra_de_baixo(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let u = m.u;
        let p = ui.painter().clone();
        let barra = m.tudo.with_min_y(m.area.bottom());
        p.rect_filled(barra, 0, FUNDO_2);
        p.hline(barra.x_range(), barra.top() + 0.5, Stroke::new(1.0, branco(26)));
        let y = barra.center().y;
        let x = m.tudo.left() + m.margem();
        let fim = self.tecla_da_dica(&p, pos2(x, y), Botao::Menu, false, u);
        let t = escrever(&p, pos2(fim + 10.0 * u, y), Align2::LEFT_CENTER, "Menu", corpo(19.0 * u), TEXTO_SUAVE);
        let r = ui.interact(Rect::from_min_max(pos2(x, barra.top()), pos2(t.right(), barra.bottom())), Id::unique("tv-abrir-menu"), Sense::click());
        mao(&r, true);
        if r.clicked() && matches!(tv.foco.ativa, PAGINA | MENU) {
            tv.menu = !tv.menu;
            tv.foco.esquecer(MENU);
            tv.nivel = Some(motor().api("get", "/local/progression", json!({})));
        }
        // Da direita para a esquerda.
        let mut x = m.tudo.right() - m.margem();
        for (botao, texto) in tv.dicas.iter().rev() {
            let t = escrever(&p, pos2(x, y), Align2::RIGHT_CENTER, texto, corpo(19.0 * u), TEXTO_SUAVE);
            let l = self.largura_da_tecla(&p, *botao, u);
            x = t.left() - 10.0 * u - l;
            self.tecla_da_dica(&p, pos2(x, y), *botao, *botao == Botao::A, u);
            x -= 32.0 * u;
        }
    }

    fn largura_da_tecla(&self, p: &egui::Painter, botao: Botao, u: f32) -> f32 {
        if crate::controle::tem() && botao.redondo() { 30.0 * u } else { (medir(p, botao.nome(), negrito(15.0 * u)).x + 18.0 * u).max(30.0 * u) }
    }

    /// Um botão desenhado na barra de baixo. Devolve onde ele acaba.
    fn tecla_da_dica(&mut self, p: &egui::Painter, meio_esquerda: egui::Pos2, botao: Botao, principal: bool, u: f32) -> f32 {
        let l = self.largura_da_tecla(p, botao, u);
        let q = Rect::from_min_size(meio_esquerda - vec2(0.0, 15.0 * u), vec2(l, 30.0 * u));
        let redondo = crate::controle::tem() && botao.redondo();
        let (fundo, cor) = if principal { (VERDE, VERDE_TINTA) } else { (SUPERFICIE_3, TEXTO) };
        p.rect_filled(q, if redondo { 15.0 * u } else { 7.0 * u } as u8, fundo);
        match botao.desenho() {
            Some(icone) => self.kit.icone(p, icone, q.center(), 17.0 * u, cor),
            None if botao.nome() == "☰" => {
                for i in -1..=1 {
                    let y = q.center().y + i as f32 * 5.0 * u;
                    p.hline(q.center().x - 7.0 * u..=q.center().x + 7.0 * u, y, Stroke::new(1.8 * u, cor));
                }
            }
            None => {
                escrever(p, q.center(), Align2::CENTER_CENTER, botao.nome(), negrito(15.0 * u), cor);
            }
        }
        q.right()
    }

    /// Menu lateral com todas as páginas. Devolve true para sair da tela cheia.
    fn tv_menu(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) -> bool {
        let u = m.u;
        let p = ui.painter().clone();
        let livre = tv.foco.ativa == MENU;
        let fundo = ui.interact(m.area, Id::unique("tv-fundo-do-menu"), Sense::click());
        p.rect_filled(m.area, 0, com(Color32::from_rgb(4, 7, 6), 0.66));
        let entrou = ui.ctx().animate_bool_with_time(Id::unique("tv-menu-aberto"), livre, 0.16);
        let painel = Rect::from_min_size(m.area.min - vec2(31.0 * u * (1.0 - entrou), 0.0), vec2(520.0 * u, m.area.height()));
        ui.interact(painel, Id::unique("tv-menu"), Sense::click());
        p.rect_filled(painel, 0, FUNDO_2);

        // Perfil: a foto fica por cima da borda do banner.
        let perfil = self.cabecalho.perfil.clone();
        let faixa = painel.with_max_y(painel.top() + 236.0 * u);
        p.rect_filled(faixa, 0, SUPERFICIE);
        let recorte = p.with_clip_rect(faixa);
        if perfil.faixa.is_empty() || !self.kit.foto_com(&recorte, faixa, 0, &perfil.faixa, if perfil.faixa_escura { 0.55 } else { 1.0 }) {
            clarao(&recorte, faixa.min + vec2(faixa.width() * 0.15, 0.0), faixa.size() * 0.8, com(VERDE, 0.32));
            clarao(&recorte, faixa.min + vec2(faixa.width() * 0.9, faixa.height()), faixa.size() * 0.7, com(Color32::from_rgb(95, 176, 255), 0.18));
        }
        self.kit.degrade_reto(&p, faixa.with_min_y(faixa.top() + faixa.height() * 0.45), 0, com(FUNDO_2, 0.0), FUNDO_2, Sentido::Baixo);
        let foto = Rect::from_min_size(pos2(painel.left() + 36.0 * u, faixa.bottom() - 72.0 * u), Vec2::splat(116.0 * u));
        brilho(&p, foto.translate(vec2(0.0, 8.0 * u)), (20.0 * u) as u8, Color32::from_black_alpha(128), (24.0 * u) as u8);
        self.foto_do_perfil(&p, foto, (20.0 * u) as u8, 3.0 * u, &perfil.foto);
        let mut fim = painel.right() - 36.0 * u;
        if let Some(nivel) = tv.nivel.as_ref().and_then(Resposta::valor).and_then(|v| v["level"].as_u64()) {
            let g = p.layout_no_wrap(nivel.to_string(), negrito(23.0 * u), TEXTO);
            let l = (g.size().x + 26.0 * u).max(54.0 * u);
            let q = Rect::from_min_size(pos2(fim - l, foto.bottom() - 58.0 * u), vec2(l, 54.0 * u));
            p.rect(q, (27.0 * u) as u8, FUNDO_2, Stroke::new(3.0 * u, VERDE), StrokeKind::Inside);
            p.galley(q.center() - g.size() / 2.0, g, TEXTO);
            fim = q.left() - 20.0 * u;
        }
        let x = foto.right() + 20.0 * u;
        let g = compor(&p, &perfil.nome, titulo_forte(30.0 * u), TEXTO, fim - x, 2);
        p.galley(pos2(x, foto.bottom() - 10.0 * u - g.size().y), g, TEXTO);

        let itens = [
            (Pagina::Jogos, "Jogos", Icone::PControle),
            (Pagina::Biblioteca, "Biblioteca", Icone::PLivro),
            (Pagina::Conquistas, "Conquistas", Icone::PTrofeu),
            (Pagina::Downloads, "Downloads", Icone::PBaixar),
            (Pagina::Catalogo, "Catálogo", Icone::PGrade),
            (Pagina::Descobertas, "Descobertas", Icone::PBussola),
            (Pagina::Ajustes, "Ajustes", Icone::PAjustes),
        ];
        let aqui = itens.iter().position(|i| i.0 == tv.pagina);
        tv.foco.comecar_em(Id::unique(("tv-menu", aqui.unwrap_or(0))));
        let mut y = foto.bottom() + 28.0 * u;
        let mut destino = None;
        let (mut fecha, mut sair) = (false, false);
        for i in 0..=itens.len() {
            let (nome, icone) = itens.get(i).map_or(("Sair do Big Picture", Icone::PSair), |x| (x.1, x.2));
            if i == itens.len() {
                y = painel.bottom() - 96.0 * u;
            }
            let q = Rect::from_min_size(pos2(painel.left() + 36.0 * u, y), vec2(448.0 * u, 68.0 * u));
            let t = tv.foco.peca(ui, Id::unique(("tv-menu", i)), q, 1);
            if t.foco || t.mouse {
                p.rect_filled(q, (14.0 * u) as u8, if t.foco { VERDE } else { SUPERFICIE_3 });
            }
            let cor = if t.foco { VERDE_TINTA } else if aqui == Some(i) { VERDE_FORTE } else { TEXTO };
            self.kit.icone(&p, icone, q.left_center() + vec2(38.0 * u, 0.0), 28.0 * u, cor);
            escrever(&p, q.left_center() + vec2(72.0 * u, 0.0), Align2::LEFT_CENTER, nome, medio(24.0 * u), cor);
            if let (3, Some(a)) = (i, &self.andamento) {
                escrever(&p, q.right_center() - vec2(24.0 * u, 0.0), Align2::RIGHT_CENTER, &format!("{}%", (a.progresso * 100.0) as u32), corpo(18.0 * u), if t.foco { VERDE_TINTA } else { VERDE_FORTE });
            }
            if t.tocou() {
                match itens.get(i) {
                    Some(x) => destino = Some(x.0.clone()),
                    None => sair = true,
                }
                fecha = true;
            }
            y += 76.0 * u;
        }
        p.vline(painel.right() - 0.5, painel.y_range(), Stroke::new(1.0, branco(26)));
        if livre {
            tv.dicas = vec![(Botao::A, "Selecionar".into()), (Botao::B, "Voltar".into())];
            fecha |= std::mem::take(&mut tv.foco.t.b) || std::mem::take(&mut tv.foco.t.menu) || fundo.clicked();
        }
        if fecha {
            tv.menu = false;
        }
        if let Some(d) = destino {
            tv.ir(d);
        }
        sair
    }
}

/// Quanto tempo a rolagem acompanha o foco depois que ele muda (as peças ainda estão crescendo).
const ACOMPANHAR: Duration = Duration::from_millis(260);

/// Camadas: quanto maior, mais por cima.
pub const PAGINA: usize = 0;
pub const MENU: usize = 1;
pub const JANELA: usize = 2;
pub const OPCOES: usize = 3;
pub const CERTEZA: usize = 4;
pub const TECLADO: usize = 5;
pub const CAMADAS: usize = 6;

/// Grupo das abas de cima.
pub const BARRA: u8 = 255;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lado {
    Cima,
    Baixo,
    Esquerda,
    Direita,
}

#[derive(Clone, Copy)]
struct Peca {
    id: Id,
    lugar: Rect,
    grupo: u8,
    camada: usize,
}

/// O que aconteceu com uma peça neste quadro.
#[derive(Clone, Copy, Default)]
pub struct Toque {
    pub foco: bool,
    pub mouse: bool,
    /// Botão A ou Enter.
    pub apertou: bool,
    pub clicou: bool,
    pub duplo: bool,
    pub direito: bool,
}

impl Toque {
    pub fn tocou(&self) -> bool {
        self.apertou || self.clicou
    }
}

/// O que foi apertado neste quadro. Quem usa um botão apaga o aperto.
#[derive(Default, Clone)]
pub struct Teclas {
    pub setas: Vec<Lado>,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub lb: bool,
    pub rb: bool,
    pub lt: bool,
    pub rt: bool,
    pub menu: bool,
    /// O A veio do controle: um campo de texto abre o teclado da tela.
    pub do_controle: bool,
}

#[derive(Default)]
pub struct Foco {
    pecas: Vec<Peca>,
    antes: Vec<Peca>,
    focos: [Option<Id>; CAMADAS],
    /// Onde a peça em foco estava: se ela sumir, o foco vai para a mais próxima.
    lugares: [Option<Rect>; CAMADAS],
    /// Onde as peças estão sendo postas agora, e quem recebe os botões.
    pub camada: usize,
    pub ativa: usize,
    desvios: Vec<(u8, Lado, Id)>,
    /// A parte da tela em que as peças aparecem.
    pub vista: Option<Rect>,
    /// A peça em foco não cabe na tela: a seta rola um pouco antes de sair dela.
    empurrar: f32,
    seguir: Option<Instant>,
    /// O foco foi para uma peça que ainda vai aparecer.
    esperando: bool,
    /// O mouse está à vista.
    pub mouse: bool,
    pub alvo: Option<Rect>,
    pub t: Teclas,
    /// Campo de texto recebendo letras.
    pub escrevendo: Option<Id>,
}

impl Foco {
    fn comecar(&mut self, tela: &egui::Context, ativa: usize, controle: Vec<Key>) {
        self.antes = std::mem::take(&mut self.pecas);
        self.ativa = ativa;
        self.t = Teclas::default();
        if ativa >= CAMADAS {
            return;
        }
        let escrevendo = self.escrevendo.is_some() && ativa != TECLADO;
        let mut teclas: Vec<(Key, bool)> = controle.into_iter().map(|k| (k, true)).collect();
        const DO_TECLADO: [(Key, Key); 17] = [
            (Key::ArrowUp, Key::ArrowUp), (Key::ArrowDown, Key::ArrowDown), (Key::ArrowLeft, Key::ArrowLeft), (Key::ArrowRight, Key::ArrowRight),
            (Key::Enter, Key::Enter), (Key::Escape, Key::Escape), (Key::X, Key::X), (Key::Y, Key::Y), (Key::Q, Key::PageUp), (Key::E, Key::PageDown),
            (Key::PageUp, Key::PageUp), (Key::PageDown, Key::PageDown), (Key::Z, Key::Home), (Key::C, Key::End), (Key::M, Key::F13), (Key::F11, Key::F14), (Key::Space, Key::Enter),
        ];
        for (de, para) in DO_TECLADO {
            // Escrevendo, as letras e as setas para os lados são do campo.
            if escrevendo && !matches!(de, Key::Enter | Key::Escape | Key::ArrowDown | Key::ArrowUp) || ativa == TECLADO && !matches!(para, Key::Enter | Key::Escape) {
                continue;
            }
            let vezes = tela.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, de));
            teclas.extend(std::iter::repeat_n((para, false), vezes));
        }
        let t = &mut self.t;
        for (tecla, do_controle) in teclas {
            match tecla {
                Key::ArrowUp => t.setas.push(Lado::Cima),
                Key::ArrowDown => t.setas.push(Lado::Baixo),
                Key::ArrowLeft => t.setas.push(Lado::Esquerda),
                Key::ArrowRight => t.setas.push(Lado::Direita),
                Key::Enter => (t.a, t.do_controle) = (true, do_controle),
                Key::Escape => t.b = true,
                Key::X => t.x = true,
                Key::Y => t.y = true,
                Key::PageUp => t.lb = true,
                Key::PageDown => t.rb = true,
                Key::Home => t.lt = true,
                Key::End => t.rt = true,
                Key::F13 => t.menu = true,
                _ => {}
            }
        }
        if self.escrevendo.is_none() || ativa == TECLADO {
            for lado in std::mem::take(&mut self.t.setas) {
                self.mover(lado);
            }
        }
        self.desvios.clear();
    }

    fn mover(&mut self, lado: Lado) {
        let camada = self.ativa;
        let aqui: Vec<Peca> = self.antes.iter().filter(|p| p.camada == camada).copied().collect();
        self.seguir = Some(Instant::now());
        let Some(atual) = self.focos[camada].and_then(|id| aqui.iter().find(|p| p.id == id)).copied() else {
            self.focos[camada] = aqui.iter().find(|p| p.grupo != BARRA && p.lugar.top() > 0.0).or(aqui.first()).map(|p| p.id);
            self.seguir = Some(Instant::now());
            return;
        };
        if let Some(vista) = self.vista.filter(|v| camada == PAGINA && atual.lugar.height() > v.height() * 0.6) {
            let passo = vista.height() * 0.45;
            let falta = match lado {
                Lado::Baixo => (atual.lugar.bottom() - vista.bottom() + 40.0).clamp(0.0, passo),
                Lado::Cima => (atual.lugar.top() - vista.top() - 40.0).clamp(-passo, 0.0),
                _ => 0.0,
            };
            if falta.abs() > 48.0 {
                self.empurrar = falta;
                self.seguir = None;
                return;
            }
        }
        self.seguir = Some(Instant::now());
        let desvio = self.desvios.iter().find(|d| d.0 == atual.grupo && d.1 == lado).map(|d| d.2);
        let desvio = desvio.filter(|d| aqui.iter().any(|p| p.id == *d));
        let perto = |mesmo: bool| {
            aqui.iter()
                .filter(|p| p.id != atual.id && (p.grupo == atual.grupo) == mesmo)
                .filter_map(|p| distancia(atual.lugar, p.lugar, lado).map(|d| (d, p.id)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|x| x.1)
        };
        if let Some(novo) = perto(true).or(desvio).or_else(|| perto(false)) {
            self.focos[camada] = Some(novo);
        }
    }

    /// Diz que há uma peça aqui e devolve o que aconteceu com ela.
    pub fn peca(&mut self, ui: &Ui, id: Id, lugar: Rect, grupo: u8) -> Toque {
        let camada = self.camada;
        self.pecas.push(Peca { id, lugar, grupo, camada });
        let ativa = camada == self.ativa;
        let mut t = Toque { foco: ativa && self.focos[camada] == Some(id), ..Default::default() };
        let vista = lugar.intersect(ui.clip_rect());
        if ativa && vista.is_positive() {
            let r = ui.interact(vista, id, Sense::click());
            mao(&r, true);
            (t.mouse, t.clicou, t.duplo, t.direito) = (r.hovered() && self.mouse, r.clicked(), r.double_clicked(), r.secondary_clicked());
            if t.clicou || t.direito {
                self.focos[camada] = Some(id);
                self.escrevendo = self.escrevendo.filter(|e| *e == id || camada == TECLADO);
                t.foco = true;
            }
        }
        if t.foco {
            self.lugares[camada] = Some(lugar);
            if self.seguir.is_some_and(|s| s.elapsed() < ACOMPANHAR) {
                self.alvo = Some(lugar);
            }
            if (self.escrevendo.is_none() || camada == TECLADO) && std::mem::take(&mut self.t.a) {
                t.apertou = true;
            }
        }
        t
    }

    /// Foco inicial desta camada, enquanto nada tem foco.
    pub fn comecar_em(&mut self, id: Id) {
        if self.focos[self.camada].is_none() {
            self.por(id);
        }
    }

    pub fn por(&mut self, id: Id) {
        self.focos[self.camada] = Some(id);
        self.seguir = Some(Instant::now());
        self.esperando = true;
    }

    pub fn em(&self, id: Id) -> bool {
        self.focos[self.camada] == Some(id)
    }

    /// Saindo deste grupo para este lado, vai para esta peça.
    pub fn desviar(&mut self, grupo: u8, lado: Lado, para: Id) {
        self.desvios.push((grupo, lado, para));
    }

    pub fn esquecer(&mut self, camada: usize) {
        self.focos[camada] = None;
        self.lugares[camada] = None;
        if camada == PAGINA {
            self.escrevendo = None;
        }
    }

    fn acabar(&mut self, tela: &egui::Context) {
        if self.ativa >= CAMADAS {
            return;
        }
        // A peça em foco sumiu (um jogo removido, por exemplo).
        let camada = self.ativa;
        let existe = self.focos[camada].is_none_or(|id| self.pecas.iter().any(|p| p.camada == camada && p.id == id));
        if std::mem::take(&mut self.esperando) {
            tela.request_repaint();
        } else if !existe {
            if let Some(onde) = self.lugares[camada] {
                let perto = self.pecas.iter().filter(|p| p.camada == camada && p.grupo != BARRA).min_by(|a, b| a.lugar.center().distance(onde.center()).total_cmp(&b.lugar.center().distance(onde.center())));
                self.focos[camada] = perto.map(|p| p.id);
                self.seguir = Some(Instant::now());
                tela.request_repaint();
            }
        }
        if self.seguir.is_some_and(|s| s.elapsed() < ACOMPANHAR) {
            tela.request_repaint();
        }
    }
}

/// Quão longe está uma peça nesta direção; None se ela não está para este lado.
fn distancia(de: Rect, ate: Rect, lado: Lado) -> Option<f32> {
    let vao = |a: egui::Rangef, b: egui::Rangef| (b.min - a.max).max(a.min - b.max).max(0.0);
    let (frente, lado_a_lado, desalinho) = match lado {
        Lado::Cima if ate.center().y < de.center().y && ate.bottom() <= de.center().y => (de.top() - ate.bottom(), vao(de.x_range(), ate.x_range()), (de.left() - ate.left()).abs()),
        Lado::Baixo if ate.center().y > de.center().y && ate.top() >= de.center().y => (ate.top() - de.bottom(), vao(de.x_range(), ate.x_range()), (de.left() - ate.left()).abs()),
        Lado::Esquerda if ate.center().x < de.center().x && ate.right() <= de.center().x => (de.left() - ate.right(), vao(de.y_range(), ate.y_range()) * 3.0, (de.center().y - ate.center().y).abs() * 4.0),
        Lado::Direita if ate.center().x > de.center().x && ate.left() >= de.center().x => (ate.left() - de.right(), vao(de.y_range(), ate.y_range()) * 3.0, (de.center().y - ate.center().y).abs() * 4.0),
        _ => return None,
    };
    Some(frente.max(0.0) + lado_a_lado * 2.0 + desalinho * 0.05)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn setas_acham_a_peca_do_lado() {
        let q = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(100.0, 50.0));
        let grade = [q(0.0, 0.0), q(120.0, 0.0), q(240.0, 0.0), q(0.0, 70.0), q(120.0, 70.0)];
        let ir = |de: usize, lado| grade.iter().enumerate().filter_map(|(i, g)| distancia(grade[de], *g, lado).map(|d| (d, i))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
        assert_eq!(ir(0, Lado::Direita), Some(1));
        assert_eq!(ir(1, Lado::Baixo), Some(4));
        assert_eq!(ir(2, Lado::Baixo), Some(4));
        assert_eq!(ir(4, Lado::Cima), Some(1));
        assert_eq!(ir(4, Lado::Esquerda), Some(3));
        assert_eq!(ir(0, Lado::Cima), None);
        assert_eq!(ir(0, Lado::Esquerda), None);
    }
}
