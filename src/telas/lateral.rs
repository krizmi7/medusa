//! A lista à esquerda da Biblioteca e da página do jogo: coleções e jogos.

use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota};
use crate::dados::Jogo;
use crate::motor::{motor, Resposta};

const MENOR: f32 = 200.0;
const PADRAO: f32 = 250.0;
const MAIOR: f32 = 450.0;
pub const FAVORITOS: &str = "__favorites__";

#[derive(Clone, Default, PartialEq)]
pub struct Colecao {
    pub id: String,
    pub nome: String,
    pub jogos: usize,
}

#[derive(Default)]
pub struct Estado {
    busca: String,
    so_prontos: bool,
    colecoes_fechadas: bool,
    jogos_fechados: bool,
    largura: f32,
    pub colecoes: Vec<Colecao>,
    pedido: Option<Resposta>,
    /// As coleções trancadas estão à mostra até fechar o programa.
    pub destravada: bool,
    pub janela: Option<Janela>,
    /// Posições em `jogos`, já na ordem e filtradas.
    ordem: Vec<usize>,
    feita_com: Option<(Arc<Vec<Jogo>>, String, bool, bool, Value)>,
}

pub enum Janela {
    /// Nome, erro, pedido; e o jogo que entra nela depois de criada.
    Criar(String, String, Option<Resposta>, Option<(String, String, Vec<String>)>),
    Renomear(Colecao, String, Option<Resposta>),
    Excluir(Colecao, Option<Resposta>),
    Jogos(Colecao, String, Vec<String>, Vec<Resposta>),
    Pin(Pin),
    /// Caminho, nome, escolha do arquivo, pedido.
    Novo(String, String, Option<Resposta>, Option<Resposta>),
}

#[derive(Default)]
pub struct Pin {
    modo: ModoDoPin,
    atual: String,
    novo: String,
    de_novo: String,
    erro: &'static str,
    /// Coleção a trancar depois de criar o PIN.
    trancar: Option<String>,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum ModoDoPin {
    #[default]
    Digitar,
    Criar,
    Trocar,
}

impl Estado {
    pub fn envelheceu(&mut self) {
        self.pedido = Some(motor().pedir("getCollections", json!([])));
    }

    pub(super) fn receber(&mut self) {
        if let Some(v) = self.pedido.as_ref().and_then(Resposta::valor) {
            let t = |v: &Value| v.as_str().unwrap_or("").to_string();
            self.colecoes = v.as_array().map(|l| l.iter().map(|c| Colecao { id: t(&c["id"]), nome: t(&c["name"]), jogos: c["gamesCount"].as_u64().unwrap_or(0) as usize }).collect()).unwrap_or_default();
            self.pedido = None;
        }
    }
}

fn resumo_do_pin(pin: &str) -> String {
    sha1_smol::Sha1::from(format!("medusa:{pin}")).digest().to_string()
}

impl App {
    /// (mostrar na biblioteca, mostrar na lateral, trancada)
    pub fn ajustes_da_colecao(&self, id: &str) -> (bool, bool, bool) {
        let v = &self.guardado.pegar("/colecoes")[id];
        (v["biblioteca"].as_bool().unwrap_or(true), v["lateral"].as_bool().unwrap_or(true), v["trancada"].as_bool().unwrap_or(false))
    }

    fn mudar_colecao(&mut self, id: &str, campo: &str, valor: bool) {
        let mut todas = self.guardado.pegar("/colecoes").clone();
        if !todas.is_object() {
            todas = json!({});
        }
        if !todas[id].is_object() {
            todas[id] = json!({});
        }
        todas[id][campo] = json!(valor);
        self.guardado.por("colecoes", todas);
    }

    /// Está numa coleção trancada, e o PIN não foi digitado.
    pub fn jogo_trancado(&self, jogo: &Jogo) -> bool {
        !self.lateral.destravada && jogo.colecoes.iter().any(|c| self.ajustes_da_colecao(c).2)
    }

    /// Esqueceu o PIN: apaga as coleções trancadas, tira os jogos delas da biblioteca e esquece o PIN.
    pub fn apagar_colecoes_trancadas(&mut self) {
        let jogos: Vec<Jogo> = self.jogos.iter().filter(|j| j.colecoes.iter().any(|c| self.ajustes_da_colecao(c).2)).cloned().collect();
        for jogo in jogos {
            self.mandar("removeGameFromLibrary", json!([jogo.loja, jogo.objeto]), "Um jogo não saiu da biblioteca");
        }
        let mut todas = self.guardado.pegar("/colecoes").as_object().cloned().unwrap_or_default();
        let trancadas: Vec<String> = todas.iter().filter(|(_, v)| v["trancada"] == true).map(|(id, _)| id.clone()).collect();
        for id in &trancadas {
            self.mandar("deleteCollection", json!([id]), "Uma coleção não foi apagada");
            todas.remove(id);
        }
        self.guardado.por("colecoes", Value::Object(todas));
        self.guardado.por("pin", Value::Null);
        self.lateral.destravada = false;
        self.lateral.envelheceu();
        self.atualizar_jogos();
        self.recado("PIN e coleções bloqueadas redefinidos.", false);
    }

    pub fn escondido_na_biblioteca(&self, jogo: &Jogo) -> bool {
        jogo.colecoes.iter().any(|c| {
            let (mostra, _, trancada) = self.ajustes_da_colecao(c);
            !mostra || (trancada && !self.lateral.destravada)
        })
    }

    fn escondido_na_lateral(&self, jogo: &Jogo) -> bool {
        jogo.colecoes.iter().any(|c| {
            let (_, mostra, trancada) = self.ajustes_da_colecao(c);
            !mostra || (trancada && !self.lateral.destravada)
        })
    }

    pub fn largura_da_lateral(&mut self) -> f32 {
        if self.lateral.largura == 0.0 {
            self.lateral.largura = (self.guardado.pegar("/lateral").as_f64().unwrap_or(PADRAO as f64) as f32).clamp(MENOR, MAIOR);
        }
        self.lateral.largura
    }

    fn ordenar_lateral(&mut self) {
        let e = &self.lateral;
        let ajustes = self.guardado.pegar("/colecoes");
        if e.feita_com.as_ref().is_some_and(|(j, b, s, d, a)| Arc::ptr_eq(j, &self.jogos) && *b == e.busca && *s == e.so_prontos && *d == e.destravada && a == ajustes) {
            return;
        }
        let busca = e.busca.to_lowercase();
        let mut ordem: Vec<usize> = (0..self.jogos.len())
            .filter(|i| {
                let j = &self.jogos[*i];
                (!e.so_prontos || !j.programa.is_empty()) && (busca.is_empty() || j.titulo.to_lowercase().contains(&busca)) && !self.escondido_na_lateral(j)
            })
            .collect();
        ordem.sort_by(|a, b| self.jogos[*a].titulo.cmp(&self.jogos[*b].titulo));
        let feita = (self.jogos.clone(), e.busca.clone(), e.so_prontos, e.destravada, ajustes.clone());
        self.lateral.ordem = ordem;
        self.lateral.feita_com = Some(feita);
    }

    /// O nome na lista, com o andamento do download.
    fn nome_na_lista(&self, jogo: &Jogo) -> String {
        if let Some(a) = self.andamento.as_ref().filter(|a| a.jogo == jogo.id) {
            return format!("{} ({:.0}% - Baixando…)", jogo.titulo, a.progresso * 100.0);
        }
        match &jogo.baixado {
            Some(d) if d.na_fila && !["complete", "seeding"].contains(&d.situacao.as_str()) => format!("{} (Na fila)", jogo.titulo),
            Some(d) if d.situacao == "paused" => format!("{} (Pausado)", jogo.titulo),
            _ => jogo.titulo.clone(),
        }
    }

    /// `aberto`: o jogo da página atual.
    pub fn lateral(&mut self, ui: &mut Ui, lugar: Rect, aberto: Option<&str>) {
        self.lateral.receber();
        self.ordenar_lateral();
        let p = ui.painter().clone();
        p.rect_filled(lugar, 0, Color32::from_rgb(0x0b, 0x0f, 0x0e));
        p.vline(lugar.right() - 0.5, lugar.y_range(), Stroke::new(1.0, LINHA));
        self.alca(ui, lugar);

        escrever(&p, lugar.min + vec2(16.0, 26.0), Align2::LEFT_CENTER, "Biblioteca", titulo(15.0), TEXTO);
        pilula(&p, pos2(lugar.right() - 17.0, lugar.top() + 26.0), &self.jogos.len().to_string(), negrito(11.0), 24.0, 18.0);

        let resto = Rect::from_min_max(pos2(lugar.left(), lugar.top() + 42.0), pos2(lugar.right() - 1.0, lugar.bottom()));
        let mut area = ui.new_child(UiBuilder::new().max_rect(resto).id_salt("lista"));
        area.set_clip_rect(resto.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("lista-lateral").auto_shrink(false).show(&mut area, |ui| {
            // Como na barra de rolagem de sempre: ela tem o espaço dela, à direita.
            let l = resto.width() - 24.0 - 10.0;
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_width(l);
                    ui.add_space(4.0);
                    self.parte_das_colecoes(ui, l);
                    ui.add_space(24.0);
                    self.parte_dos_jogos(ui, l, aberto);
                    ui.add_space(16.0);
                });
            });
        });
        self.janelas_da_lateral(ui.ctx());
    }

    /// Arrastar a borda muda a largura.
    fn alca(&mut self, ui: &mut Ui, lugar: Rect) {
        let borda = Rect::from_min_max(pos2(lugar.right() - 3.0, lugar.top()), pos2(lugar.right() + 3.0, lugar.bottom()));
        let r = ui.interact(borda, ui.scope_id().with("alca"), Sense::drag());
        if r.hovered() || r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        }
        if let Some(mouse) = r.interact_pointer_pos().filter(|_| r.dragged()) {
            self.lateral.largura = (mouse.x - lugar.left()).round().clamp(MENOR, MAIOR);
        }
        if r.drag_stopped() {
            self.guardado.por("lateral", json!(self.lateral.largura));
        }
    }

    /// Título de uma parte, com a setinha que recolhe. Devolve (recolheu, linha).
    fn titulo_da_parte(&mut self, ui: &mut Ui, l: f32, nome: &str, fechada: bool) -> (bool, Rect) {
        let linha = faixa(ui, l, 26.0);
        let p = ui.painter().clone();
        let r = ui.interact(linha.with_max_x(linha.left() + 140.0), ui.scope_id().with(nome), Sense::click());
        self.kit.icone(&p, if fechada { Icone::Direita } else { Icone::Baixo }, linha.left_center() + vec2(13.0, 0.0), 14.0, TEXTO);
        espacado(&p, linha.left_center() + vec2(26.0, -7.0), nome, titulo(11.0), TEXTO_FRACO, 1.1);
        mao(&r, true);
        (r.clicked(), linha)
    }

    fn botaozinho(&mut self, ui: &mut Ui, centro: egui::Pos2, icone: Icone, dica: &str, ligado: bool) -> bool {
        let lugar = Rect::from_center_size(centro, vec2(26.0, 26.0));
        let r = ui.interact(lugar, ui.scope_id().with(dica), Sense::click());
        let p = ui.painter().clone();
        if ligado || r.hovered() {
            p.rect_filled(lugar, 7, if ligado { com(VERDE, 0.12) } else { branco(15) });
        }
        self.kit.icone(&p, icone, centro, 16.0, if ligado { VERDE } else if r.hovered() { TEXTO } else { TEXTO_FRACO });
        mao(&r, true);
        r.on_hover_text(dica).clicked()
    }

    fn parte_das_colecoes(&mut self, ui: &mut Ui, l: f32) {
        let fechada = self.lateral.colecoes_fechadas;
        let (recolheu, linha) = self.titulo_da_parte(ui, l, "Coleções", fechada);
        if recolheu {
            self.lateral.colecoes_fechadas = !fechada;
        }
        if self.botaozinho(ui, linha.right_center() - vec2(17.0, 0.0), Icone::Mais, "Criar coleção", false) {
            self.lateral.janela = Some(Janela::Criar(String::new(), String::new(), None, None));
        }
        let tem_trancada = self.lateral.colecoes.iter().any(|c| self.ajustes_da_colecao(&c.id).2);
        if tem_trancada {
            let destravada = self.lateral.destravada;
            let (icone, dica) = if destravada { (Icone::CadeadoAberto, "Esconder coleções bloqueadas") } else { (Icone::Cadeado, "Mostrar coleções bloqueadas") };
            if self.botaozinho(ui, linha.right_center() - vec2(51.0, 0.0), icone, dica, false) {
                if destravada {
                    self.lateral.destravada = false;
                } else {
                    self.lateral.janela = Some(Janela::Pin(Pin::default()));
                }
            }
        }
        if fechada {
            return;
        }
        ui.add_space(8.0);
        let mut lista = vec![Colecao { id: FAVORITOS.into(), nome: "Favoritos".into(), jogos: self.jogos.iter().filter(|j| j.favorito).count() }];
        lista.extend(self.lateral.colecoes.iter().filter(|c| self.lateral.destravada || !self.ajustes_da_colecao(&c.id).2).cloned());
        for c in lista {
            let (linha, r) = ui.allocate_exact_size(vec2(l, 34.0), Sense::click());
            let caixa = linha.with_max_y(linha.bottom() - 2.0);
            let aqui = self.rota == Rota::Colecao(c.id.clone());
            self.fundo_da_linha(ui, caixa, aqui, r.hovered());
            let p = ui.painter().clone();
            let cor = if aqui || r.hovered() { TEXTO } else { TEXTO_SUAVE };
            let favoritos = c.id == FAVORITOS;
            self.kit.icone(&p, if favoritos { Icone::Coracao } else { Icone::Pasta }, caixa.left_center() + vec2(20.0, 0.0), 16.0, cor);
            caber(&p, caixa.left_center() + vec2(38.0, -9.0), &c.nome, corpo(13.0), cor, l - 84.0, 1);
            pilula(&p, caixa.right_center() - vec2(10.0, 0.0), &c.jogos.to_string(), forte(10.0), 18.0, 18.0);
            mao(&r, true);
            if r.clicked() {
                self.ir(Rota::Colecao(c.id.clone()));
            }
            if !favoritos {
                self.menu_da_colecao(&r, &c);
            }
        }
    }

    fn fundo_da_linha(&mut self, ui: &Ui, caixa: Rect, aqui: bool, perto: bool) {
        let p = ui.painter().clone();
        if aqui {
            self.kit.degrade(&p, caixa, 8, com(VERDE, 0.14), com(VERDE, 0.02), Sentido::Direita);
            let barra = Rect::from_min_max(caixa.min + vec2(0.0, 7.0), pos2(caixa.left() + 3.0, caixa.bottom() - 7.0));
            p.add(egui::epaint::Shadow { offset: [0, 0], blur: 10, spread: 0, color: com(VERDE, 0.7) }.as_shape(barra, 3));
            p.rect_filled(barra, egui::CornerRadius { nw: 0, ne: 3, sw: 0, se: 3 }, VERDE);
        } else if perto {
            p.rect_filled(caixa, 8, branco(12));
        }
    }

    fn menu_da_colecao(&mut self, r: &egui::Response, c: &Colecao) {
        let (na_biblioteca, na_lateral, trancada) = self.ajustes_da_colecao(&c.id);
        let tem_pin = self.guardado.pegar("/pin").is_string();
        let mut escolha = 0;
        menu_de_contexto(r, 232.0, |ui, l| {
            let kit = &mut self.kit;
            let olho = |sim: bool| if sim { Icone::Olho } else { Icone::OlhoFechado };
            let visto = |sim: bool| sim.then_some(Icone::Visto);
            if item(kit, ui, l, olho(na_biblioteca), "Mostrar na biblioteca", visto(na_biblioteca), true, false) {
                escolha = 1;
            }
            if item(kit, ui, l, olho(na_lateral), "Mostrar na barra lateral", visto(na_lateral), true, false) {
                escolha = 2;
            }
            let mut fecha = |ui: &mut Ui, clicou: bool, qual: i32| {
                if clicou {
                    escolha = qual;
                    ui.close();
                }
            };
            let clicou = item(kit, ui, l, if trancada { Icone::CadeadoAberto } else { Icone::Cadeado }, if trancada { "Desbloquear" } else { "Bloquear coleção" }, None, true, false);
            fecha(ui, clicou, 3);
            if tem_pin {
                let clicou = item(kit, ui, l, Icone::Chave, "Trocar PIN", None, true, false);
                fecha(ui, clicou, 4);
            }
            risco(ui, l);
            for (qual, icone, nome) in [(5, Icone::Lista, "Gerenciar jogos"), (6, Icone::Lapis, "Renomear coleção"), (7, Icone::Lixeira, "Excluir coleção")] {
                let clicou = item(kit, ui, l, icone, nome, None, true, qual == 7);
                fecha(ui, clicou, qual);
            }
        });
        match escolha {
            1 => self.mudar_colecao(&c.id, "biblioteca", !na_biblioteca),
            2 => self.mudar_colecao(&c.id, "lateral", !na_lateral),
            3 if trancada => self.mudar_colecao(&c.id, "trancada", false),
            3 if tem_pin => self.mudar_colecao(&c.id, "trancada", true),
            3 => self.lateral.janela = Some(Janela::Pin(Pin { modo: ModoDoPin::Criar, trancar: Some(c.id.clone()), ..Default::default() })),
            4 => self.lateral.janela = Some(Janela::Pin(Pin { modo: ModoDoPin::Trocar, ..Default::default() })),
            5 => {
                let dentro = self.jogos.iter().filter(|j| j.colecoes.contains(&c.id)).map(|j| j.id.clone()).collect();
                self.lateral.janela = Some(Janela::Jogos(c.clone(), String::new(), dentro, Vec::new()));
            }
            6 => self.lateral.janela = Some(Janela::Renomear(c.clone(), c.nome.clone(), None)),
            7 => self.lateral.janela = Some(Janela::Excluir(c.clone(), None)),
            _ => {}
        }
    }

    fn parte_dos_jogos(&mut self, ui: &mut Ui, l: f32, aberto: Option<&str>) {
        let fechados = self.lateral.jogos_fechados;
        let (recolheu, linha) = self.titulo_da_parte(ui, l, "Jogos", fechados);
        if recolheu {
            self.lateral.jogos_fechados = !fechados;
        }
        if self.botaozinho(ui, linha.right_center() - vec2(51.0, 0.0), Icone::Mais, "Adicionar jogo personalizado", false) {
            self.adicionar_do_pc();
        }
        let so_prontos = self.lateral.so_prontos;
        if self.botaozinho(ui, linha.right_center() - vec2(17.0, 0.0), Icone::Jogar, "Mostrar apenas jogáveis", so_prontos) {
            self.lateral.so_prontos = !so_prontos;
        }
        if fechados {
            return;
        }
        ui.add_space(8.0);
        let campo = faixa(ui, l, 40.0);
        self.kit.campo(ui, campo, "busca-lateral", &mut self.lateral.busca, "Buscar", None);
        ui.add_space(8.0);

        // Só as linhas que aparecem são desenhadas.
        const A: f32 = 36.0;
        let ordem = std::mem::take(&mut self.lateral.ordem);
        let espaco = faixa(ui, l, ordem.len() as f32 * A);
        let visivel = ui.clip_rect();
        let primeira = ((visivel.top() - espaco.top()) / A).floor().max(0.0) as usize;
        let ultima = (((visivel.bottom() - espaco.top()) / A).ceil().max(0.0) as usize).min(ordem.len());
        let jogos = self.jogos.clone();
        let com_novidades = self.preferencias["enableNewDownloadOptionsBadges"] != false;
        for (n, i) in ordem.iter().enumerate().take(ultima).skip(primeira) {
            let Some(jogo) = jogos.get(*i) else { continue };
            let caixa = Rect::from_min_size(espaco.min + vec2(0.0, n as f32 * A), vec2(l, A - 2.0));
            let r = ui.interact(caixa, ui.scope_id().with(("jogo", &jogo.id)), Sense::click());
            let aqui = aberto == Some(jogo.id.as_str());
            self.fundo_da_linha(ui, caixa, aqui, r.hovered());
            let p = ui.painter().clone();
            let quadro = Rect::from_center_size(caixa.left_center() + vec2(22.0, 0.0), vec2(20.0, 20.0));
            capa(&mut self.kit, &p, quadro, 6, &jogo.titulo, &[&jogo.icone], "");
            let mut fim = caixa.right() - 10.0;
            if com_novidades && jogo.novidades > 0 {
                let texto = format!("+{}", jogo.novidades);
                let largura = medir(&p, &texto, forte(10.0)).x + 14.0;
                let e = Rect::from_min_size(pos2(fim - largura, caixa.center().y - 11.0), vec2(largura, 22.0));
                p.rect(e, 6, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.35)), StrokeKind::Inside);
                escrever(&p, e.center(), Align2::CENTER_CENTER, &texto, forte(10.0), VERDE_FORTE);
                fim = e.left() - 8.0;
            }
            let cor = if aqui || r.hovered() { TEXTO } else { TEXTO_SUAVE };
            caber(&p, caixa.left_center() + vec2(42.0, -9.0), &self.nome_na_lista(jogo), corpo(13.0), cor, fim - caixa.left() - 42.0, 1);
            mao(&r, true);
            if r.double_clicked() {
                if jogo.programa.is_empty() {
                    self.recado("Este jogo ainda não tem um programa escolhido", true);
                } else if !self.rodando.contains(&jogo.id) {
                    self.jogar(jogo);
                }
            } else if r.clicked() {
                self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
            }
            self.menu_do_jogo(&r, jogo);
        }
        if self.lateral.ordem.is_empty() {
            self.lateral.ordem = ordem;
        }
    }

    /// Adicionar um jogo que já está no PC.
    pub fn adicionar_do_pc(&mut self) {
        self.lateral.janela = Some(Janela::Novo(String::new(), String::new(), None, None));
    }

    // ---- janelas ----

    pub fn janelas_da_lateral(&mut self, tela: &egui::Context) {
        let Some(mut j) = self.lateral.janela.take() else { return };
        let fechar = match &mut j {
            Janela::Criar(nome, erro, pedido, depois) => {
                if let Some(resultado) = pedido.as_ref().and_then(Resposta::chegou).cloned() {
                    *pedido = None;
                    match resultado {
                        Ok(v) => {
                            self.recado("Coleção criada", false);
                            self.lateral.envelheceu();
                            if let Some((loja, objeto, mut ids)) = depois.take() {
                                ids.push(v["id"].as_str().unwrap_or("").to_string());
                                self.mandar("assignGameToCollection", json!([loja, objeto, ids]), "O jogo não entrou na coleção");
                            }
                            return;
                        }
                        Err(e) => *erro = erro_da_colecao(&e),
                    }
                }
                let mut enviar = false;
                let fora = janela_com_titulo(&mut self.kit, tela, "criar-colecao", "Criar coleção", "Crie uma nova coleção para organizar seus jogos", 440.0, |kit, ui, l| {
                    let r = campo_com_nome(kit, ui, l, "nome-da-colecao", "Nome da coleção", nome, "Insira o nome da coleção", erro, 60);
                    let enter = apertou_enter(ui, &r);
                    let pode = !nome.trim().is_empty() && pedido.is_none();
                    match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), ("Criar", Estilo::Principal, pode)]) {
                        Some(0) => return true,
                        Some(_) => enviar = true,
                        None => enviar = enter && pode,
                    }
                    false
                });
                if enviar {
                    erro.clear();
                    *pedido = Some(motor().pedir("createCollection", json!([nome.trim()])));
                }
                fora
            }
            Janela::Renomear(c, nome, pedido) => {
                if let Some(resultado) = pedido.as_ref().and_then(Resposta::chegou).cloned() {
                    *pedido = None;
                    match resultado {
                        Ok(_) => {
                            self.recado("Coleção renomeada", false);
                            self.lateral.envelheceu();
                            return;
                        }
                        Err(e) => self.recado(erro_da_colecao(&e), true),
                    }
                }
                let mut enviar = false;
                let fora = janela_com_titulo(&mut self.kit, tela, "renomear-colecao", "Renomear coleção", "Escolha um novo nome para esta coleção.", 440.0, |kit, ui, l| {
                    let r = campo_com_nome(kit, ui, l, "nome-da-colecao", "Nome da coleção", nome, "Insira o nome da coleção", "", 60);
                    let enter = apertou_enter(ui, &r);
                    let pode = !nome.trim().is_empty() && pedido.is_none();
                    match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), ("Renomear coleção", Estilo::Principal, pode)]) {
                        Some(0) => return true,
                        Some(_) => enviar = true,
                        None => enviar = enter && pode,
                    }
                    false
                });
                if enviar && nome.trim() == c.nome {
                    return;
                }
                if enviar {
                    *pedido = Some(motor().pedir("renameCollection", json!([c.id, nome.trim()])));
                }
                fora
            }
            Janela::Excluir(c, pedido) => {
                if let Some(resultado) = pedido.as_ref().and_then(Resposta::chegou).cloned() {
                    match resultado {
                        Ok(_) => {
                            self.recado("Coleção excluída", false);
                            if self.rota == Rota::Colecao(c.id.clone()) {
                                self.rota = Rota::Biblioteca;
                            }
                        }
                        Err(e) => self.recado(erro_da_colecao(&e), true),
                    }
                    self.lateral.envelheceu();
                    self.atualizar_jogos();
                    return;
                }
                let texto = format!("Tem certeza de que deseja excluir \"{}\"? Os jogos permanecerão na sua biblioteca e serão removidos apenas desta coleção.", c.nome);
                match confirmar(&mut self.kit, tela, "excluir-colecao", "Excluir coleção?", &texto, "Excluir coleção", pedido.is_none()) {
                    Some(true) => {
                        *pedido = Some(motor().pedir("deleteCollection", json!([c.id])));
                        false
                    }
                    Some(false) => true,
                    None => false,
                }
            }
            Janela::Jogos(c, busca, dentro, pedidos) => {
                if !pedidos.is_empty() && pedidos.iter().all(|p| p.chegou().is_some()) {
                    if pedidos.iter().all(|p| p.valor().is_some()) {
                        self.recado("Coleção atualizada", false);
                    } else {
                        self.recado("Não foi possível atualizar a coleção", true);
                    }
                    self.lateral.envelheceu();
                    self.atualizar_jogos();
                    return;
                }
                let jogos = self.jogos.clone();
                let mut enviar = false;
                let fora = janela_com_titulo(&mut self.kit, tela, "jogos-da-colecao", "Gerenciar jogos", &c.nome, 480.0, |kit, ui, l| {
                    let campo = faixa(ui, l, 40.0);
                    kit.campo(ui, campo, "busca-da-colecao", busca, "Buscar", None);
                    ui.add_space(12.0);
                    let procurado = super::biblioteca::simples(busca.trim());
                    let mut lista: Vec<&Jogo> = jogos.iter().filter(|j| procurado.is_empty() || super::biblioteca::simples(&j.titulo).contains(&procurado)).collect();
                    lista.sort_by_cached_key(|j| super::biblioteca::simples(&j.titulo));
                    let altura = (ui.ctx().content_rect().height() - 340.0).clamp(150.0, 400.0);
                    egui::ScrollArea::vertical().id_salt("jogos").max_height(altura).auto_shrink([false, true]).show_rows(ui, 34.0, lista.len(), |ui, linhas| {
                        for j in &lista[linhas] {
                            let marcado = dentro.contains(&j.id);
                            if caixinha(kit, ui, l - 12.0, 34.0, &j.titulo, marcado) {
                                if marcado {
                                    dentro.retain(|i| *i != j.id);
                                } else {
                                    dentro.push(j.id.clone());
                                }
                            }
                        }
                    });
                    match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), ("Aplicar", Estilo::Principal, pedidos.is_empty())]) {
                        Some(0) => return true,
                        Some(_) => enviar = true,
                        None => {}
                    }
                    false
                });
                if enviar {
                    for j in jogos.iter().filter(|j| dentro.contains(&j.id) != j.colecoes.contains(&c.id)) {
                        let mut ids = j.colecoes.clone();
                        ids.retain(|i| *i != c.id);
                        if dentro.contains(&j.id) {
                            ids.push(c.id.clone());
                        }
                        pedidos.push(motor().pedir("assignGameToCollection", json!([j.loja, j.objeto, ids])));
                    }
                    if pedidos.is_empty() {
                        return;
                    }
                }
                fora
            }
            Janela::Pin(pin) => self.janela_do_pin(tela, pin),
            Janela::Novo(caminho, nome, escolha, pedido) => {
                if let Some(resultado) = escolha.as_ref().and_then(Resposta::chegou).cloned() {
                    *escolha = None;
                    if let Some(novo) = resultado.ok().and_then(|v| v["filePaths"][0].as_str().map(String::from)) {
                        *nome = super::biblioteca::nome_do_programa(&novo);
                        *caminho = novo;
                    }
                }
                if let Some(resultado) = pedido.as_ref().and_then(Resposta::chegou).cloned() {
                    *pedido = None;
                    match resultado {
                        Ok(jogo) => {
                            self.recado("Jogo personalizado adicionado com sucesso", false);
                            self.atualizar_jogos();
                            let (objeto, titulo) = (jogo["objectId"].as_str().unwrap_or(""), jogo["title"].as_str().unwrap_or(""));
                            self.abrir_jogo("custom", objeto, titulo);
                            return;
                        }
                        Err(e) if e.contains("already exists") => self.recado("Este jogo já está na biblioteca", true),
                        Err(e) => self.recado(format!("Falha ao adicionar jogo personalizado: {}", e.trim_start_matches("Error: ")), true),
                    }
                }
                let (mut procurar, mut enviar) = (false, false);
                let descricao = "Adicione um jogo personalizado à sua biblioteca selecionando um arquivo executável";
                let fora = janela_com_titulo(&mut self.kit, tela, "novo-jogo", "Adicionar jogo personalizado", descricao, 600.0, |kit, ui, l| {
                    procurar = campo_de_arquivo(kit, ui, l, "Caminho do Executável", caminho, "Selecionar arquivo executável", "Buscar", escolha.is_none());
                    ui.add_space(16.0);
                    let r = campo_com_nome(kit, ui, l, "nome-do-jogo", "Título", nome, "Insira o título", "", 200);
                    let enter = apertou_enter(ui, &r);
                    let pode = pedido.is_none() && !nome.trim().is_empty() && !caminho.is_empty();
                    match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), (if pedido.is_some() { "Adicionando..." } else { "Adicionar Jogo" }, Estilo::Principal, pode)]) {
                        Some(0) => return true,
                        Some(_) => enviar = true,
                        None => enviar = enter && pode,
                    }
                    false
                });
                if procurar {
                    *escolha = Some(motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": programas() }])));
                }
                if enviar {
                    *pedido = Some(motor().pedir("addCustomGameToLibrary", json!([nome.trim(), caminho, "", "", ""])));
                }
                fora
            }
        };
        if !fechar && self.lateral.janela.is_none() {
            self.lateral.janela = Some(j);
        }
    }

    fn janela_do_pin(&mut self, tela: &egui::Context, pin: &mut Pin) -> bool {
        let (nome, descricao, botao) = match pin.modo {
            ModoDoPin::Criar => ("Criar PIN", "Crie um PIN para bloquear e esconder coleções.", "Criar PIN"),
            ModoDoPin::Digitar => ("Digite o PIN", "Digite seu PIN para mostrar as coleções bloqueadas.", "Mostrar"),
            ModoDoPin::Trocar => ("Trocar PIN", "Digite o PIN atual e depois o novo.", "Trocar PIN"),
        };
        let mut enviar = false;
        let fora = janela_com_titulo(&mut self.kit, tela, "pin", nome, descricao, 420.0, |kit, ui, l| {
            let mut ultimo = None;
            if pin.modo != ModoDoPin::Criar {
                let erro = if pin.erro == "PIN incorreto" { pin.erro } else { "" };
                ultimo = Some(campo_secreto(kit, ui, l, "pin-atual", if pin.modo == ModoDoPin::Trocar { "PIN atual" } else { "PIN" }, &mut pin.atual, erro));
                ui.add_space(12.0);
            }
            if pin.modo != ModoDoPin::Digitar {
                campo_secreto(kit, ui, l, "pin-novo", if pin.modo == ModoDoPin::Trocar { "Novo PIN" } else { "PIN" }, &mut pin.novo, "");
                ui.add_space(12.0);
                let erro = if pin.erro == "PIN incorreto" { "" } else { pin.erro };
                ultimo = Some(campo_secreto(kit, ui, l, "pin-de-novo", "Confirmar PIN", &mut pin.de_novo, erro));
            }
            let enter = ultimo.is_some_and(|r| apertou_enter(ui, &r));
            let pode = (pin.modo == ModoDoPin::Criar || !pin.atual.is_empty()) && (pin.modo == ModoDoPin::Digitar || (pin.novo.chars().count() >= 4 && !pin.de_novo.is_empty()));
            match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), (botao, Estilo::Principal, pode)]) {
                Some(0) => return true,
                Some(_) => enviar = true,
                None => enviar = enter && pode,
            }
            false
        });
        if enviar {
            if pin.modo != ModoDoPin::Criar && self.guardado.pegar("/pin") != &json!(resumo_do_pin(&pin.atual)) {
                pin.erro = "PIN incorreto";
                return fora;
            }
            if pin.modo != ModoDoPin::Digitar {
                if pin.novo != pin.de_novo {
                    pin.erro = "Os PINs não são iguais";
                    return fora;
                }
                self.guardado.por("pin", json!(resumo_do_pin(&pin.novo)));
            }
            self.lateral.destravada = true;
            if let Some(id) = pin.trancar.take() {
                self.mudar_colecao(&id, "trancada", true);
            }
            return true;
        }
        fora
    }

    // ---- menu de um jogo ----

    /// Menu do botão direito em cima de um jogo (lista, biblioteca).
    pub fn menu_do_jogo(&mut self, r: &egui::Response, jogo: &Jogo) {
        let alvo = json!([jogo.loja, jogo.objeto]);
        let rodando = self.rodando.contains(&jogo.id);
        let baixando = self.andamento.as_ref().is_some_and(|a| a.jogo == jogo.id);
        let tem_programa = !jogo.programa.is_empty();
        let tem_arquivos = jogo.baixado.as_ref().is_some_and(|d| !d.pasta.is_empty());
        let mut acao = "";
        let mut colecoes: Option<Vec<String>> = None;
        menu_de_contexto(r, 230.0, |ui, l| {
            let kit = &mut self.kit;
            let mut fecha = |ui: &mut Ui, clicou: bool, qual: &'static str| {
                if clicou {
                    acao = qual;
                    ui.close();
                }
            };
            let (icone, nome, qual) = match (rodando, tem_programa) {
                (true, _) => (Icone::Fechar, "Fechar", "fechar"),
                (_, true) => (Icone::Jogar, "Jogar", "jogar"),
                _ => (Icone::Baixar, "Baixar", "baixar"),
            };
            let c = item(kit, ui, l, icone, nome, None, true, false);
            fecha(ui, c, qual);
            let c = item(kit, ui, l, if jogo.favorito { Icone::CoracaoCheio } else { Icone::Coracao }, if jogo.favorito { "Remover dos favoritos" } else { "Adicionar aos favoritos" }, None, true, false);
            fecha(ui, c, "favorito");

            submenu(kit, ui, l, Icone::Pasta, "Coleção", 220.0, |kit, ui, l| {
                if item(kit, ui, l, if jogo.favorito { Icone::CoracaoCheio } else { Icone::Coracao }, "Favoritos", jogo.favorito.then_some(Icone::VistoCheio), true, false) {
                    colecoes = None;
                    ui.data_mut(|d| d.insert_temp(egui::Id::unique("favoritar"), true));
                }
                for c in &self.lateral.colecoes {
                    let dentro = jogo.colecoes.contains(&c.id);
                    if item(kit, ui, l, Icone::Pasta, &c.nome, dentro.then_some(Icone::VistoCheio), true, false) {
                        let mut novas = jogo.colecoes.clone();
                        if dentro {
                            novas.retain(|i| *i != c.id);
                        } else {
                            novas.push(c.id.clone());
                        }
                        colecoes = Some(novas);
                    }
                }
                if !self.lateral.colecoes.is_empty() {
                    risco(ui, l);
                }
                let c = item(kit, ui, l, Icone::Mais, "Criar coleção", None, true, false);
                fecha(ui, c, "nova-colecao");
            });
            if tem_programa {
                submenu(kit, ui, l, Icone::Elo, "Criar atalho", 200.0, |kit, ui, l| {
                    let c = item(kit, ui, l, Icone::Elo, "Criar atalho", None, true, false);
                    fecha(ui, c, "atalho");
                    let c = item(kit, ui, l, Icone::Controle, "Criar atalho na Steam", None, true, false);
                    fecha(ui, c, "atalho-steam");
                });
            }
            submenu(kit, ui, l, Icone::Engrenagem, "Gerenciar", 236.0, |kit, ui, l| {
                if tem_programa {
                    let c = item(kit, ui, l, Icone::Pasta, "Abrir pasta", None, true, false);
                    fecha(ui, c, "pasta");
                    let c = item(kit, ui, l, Icone::Jogar, "Ver opções de download", None, !baixando && jogo.loja == "steam", false);
                    fecha(ui, c, "baixar");
                }
                if tem_arquivos {
                    let c = item(kit, ui, l, Icone::Pasta, "Ver arquivos baixados", None, true, false);
                    fecha(ui, c, "arquivos");
                }
                risco(ui, l);
                let c = item(kit, ui, l, Icone::Fechar, "Remover da biblioteca", None, true, true);
                fecha(ui, c, "remover");
                if tem_arquivos {
                    let c = item(kit, ui, l, Icone::Lixeira, "Remover arquivos", None, !baixando, true);
                    fecha(ui, c, "apagar");
                }
            });
            risco(ui, l);
            let c = item(kit, ui, l, Icone::Lapis, "Propriedades", None, true, false);
            fecha(ui, c, "propriedades");
        });
        if r.ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("favoritar"))).is_some() {
            acao = "favorito";
        }
        if let Some(novas) = colecoes {
            self.mandar("assignGameToCollection", json!([jogo.loja, jogo.objeto, novas]), "Não foi possível atualizar a coleção");
            self.lateral.envelheceu();
        }
        match acao {
            "jogar" => self.jogar(jogo),
            "fechar" => {
                self.mandar("closeGame", alvo, "O jogo não fechou");
            }
            "favorito" => self.favoritar(jogo),
            "nova-colecao" => self.lateral.janela = Some(Janela::Criar(String::new(), String::new(), None, Some((jogo.loja.clone(), jogo.objeto.clone(), jogo.colecoes.clone())))),
            "atalho" => {
                self.mandar_e_avisar("createGameShortcut", json!([jogo.loja, jogo.objeto, "desktop"]), "Atalho criado com sucesso", "Erro ao criar atalho");
            }
            "atalho-steam" => {
                self.mandar_e_avisar("createSteamShortcut", alvo, "Atalho criado. Talvez seja preciso reiniciar a Steam.", "Erro ao criar atalho");
            }
            "pasta" => {
                self.mandar("openGameExecutablePath", alvo, "A pasta não abriu");
            }
            "arquivos" => {
                self.mandar("openGameInstallerPath", alvo, "A pasta não abriu");
            }
            "baixar" | "propriedades" => {
                self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
                self.jogo.ao_chegar = if acao == "baixar" { "baixar" } else { "gerenciar" };
            }
            "remover" | "apagar" => self.confirmacao = Some((acao, jogo.clone())),
            _ => {}
        }
    }

    pub fn favoritar(&mut self, jogo: &Jogo) {
        let (canal, texto) = if jogo.favorito { ("removeGameFromFavorites", "Jogo removido dos favoritos") } else { ("addGameToFavorites", "Jogo adicionado aos favoritos") };
        self.mandar_e_avisar(canal, json!([jogo.loja, jogo.objeto]), texto, "Falha ao atualizar favoritos");
    }

    /// "Tem certeza?" antes de tirar um jogo da biblioteca ou apagar os arquivos dele.
    pub fn janela_de_confirmacao(&mut self, tela: &egui::Context) {
        let Some((acao, jogo)) = self.confirmacao.take() else { return };
        let (nome, texto) = if acao == "remover" {
            ("Tem certeza?", format!("Isso irá remover {} da sua biblioteca", jogo.titulo))
        } else {
            ("Remover arquivos", "Isso irá remover todos os arquivos de instalação do seu computador".to_string())
        };
        match confirmar(&mut self.kit, tela, "confirmar-jogo", nome, &texto, "Remover", true) {
            None => self.confirmacao = Some((acao, jogo)),
            Some(false) => {}
            Some(true) if acao == "remover" => {
                if self.andamento.as_ref().is_some_and(|a| a.jogo == jogo.id) {
                    self.mandar("cancelGameDownload", json!([jogo.loja, jogo.objeto]), "O download não foi cancelado");
                }
                self.mandar_e_avisar("removeGameFromLibrary", json!([jogo.loja, jogo.objeto]), "Jogo removido da biblioteca", "Falha ao remover da biblioteca");
            }
            Some(true) => {
                self.mandar_e_avisar("deleteGameFolder", json!([jogo.loja, jogo.objeto]), "Arquivos removidos com sucesso", "Falha ao remover arquivos");
            }
        }
    }
}

fn erro_da_colecao(erro: &str) -> String {
    match erro {
        e if e.contains("limit-reached") => "Limite de coleções atingido",
        e if e.contains("already-in-use") => "Nome de coleção já em uso",
        e if e.contains("name-required") => "O nome da coleção é obrigatório",
        _ => "Não foi possível salvar a coleção",
    }
    .into()
}

/// Etiqueta arredondada com um número, encostada à direita.
fn pilula(p: &egui::Painter, direita: egui::Pos2, texto: &str, letra: egui::FontId, menor: f32, altura: f32) {
    let l = (medir(p, texto, letra.clone()).x + 12.0).max(menor);
    let caixa = Rect::from_min_size(direita - vec2(l, altura / 2.0), vec2(l, altura));
    p.rect_filled(caixa, (altura / 2.0) as u8, SUPERFICIE_3);
    escrever(p, caixa.center(), Align2::CENTER_CENTER, texto, letra, TEXTO_SUAVE);
}
