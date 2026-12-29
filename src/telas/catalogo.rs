//! Catálogo: filtros à esquerda, busca e os jogos das fontes da pessoa.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Key, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, LARGURA_MAXIMA, MARGEM};
use crate::dados::{dia_mes_ano, milhares, Item, Linux};
use crate::motor::{motor, Resposta};

pub(super) const PAGINA: usize = 30;
pub(super) const ORDENS: [(&str, &str, &str); 8] = [
    ("Popularidade", "popularity", "desc"),
    ("Mais recentes", "releaseDate", "desc"),
    ("Mais antigos", "releaseDate", "asc"),
    ("Título (A-Z)", "alphabetical", "asc"),
    ("Título (Z-A)", "alphabetical", "desc"),
    ("Mais bem avaliados", "hydraScore", "desc"),
    ("Pior avaliados", "hydraScore", "asc"),
    ("Compatibilidade", "linuxSupport", "desc"),
];
const NIVEIS: [(&str, &str, Icone, &str); 3] = [
    ("Nativo", "native", Icone::Nativo, "Tem versão para Linux."),
    ("Verificado", "great", Icone::Verificado, "Funciona pelo Proton sem ajustes."),
    ("Jogável", "tweaks", Icone::Jogavel, "Funciona pelo Proton, mas pode pedir ajustes."),
];
const PRIMEIRO_ANO: i32 = 1970;

/// Cor da bolinha de cada tipo de filtro.
const COR_DO_ANO: Color32 = Color32::from_rgb(153, 114, 51);
const COR_DAS_MARCAS: Color32 = Color32::from_rgb(46, 77, 26);
const COR_DAS_FONTES: Color32 = Color32::from_rgb(153, 97, 51);

/// Uma lista de marcar: marcas da Steam ou fontes de download.
#[derive(Default)]
pub struct Escolhas {
    /// (código no motor, nome)
    pub(super) itens: Vec<(Value, String)>,
    pub(super) marcados: Vec<Value>,
    pub(super) busca: String,
    pub(super) fechada: bool,
}

pub struct Estado {
    pub busca: String,
    pub(super) ordem: usize,
    pub(super) nivel: Option<usize>,
    pub(super) anos: (i32, i32),
    pub(super) marcas: Escolhas,
    pub(super) fontes: Escolhas,
    pub(super) nivel_fechado: bool,
    pub(super) ano_fechado: bool,
    pub(super) pedido_fontes: Option<Resposta>,
    pub(super) pedido_marcas: Option<Resposta>,
    pub(super) itens: Vec<Item>,
    pub(super) total: Option<usize>,
    /// Quanto da compatibilidade do catálogo já foi conferido.
    pub(super) conferido: Option<f64>,
    pub(super) pedido: Option<Resposta>,
    /// O que já foi pedido; muda quando a pessoa mexe na busca, nos filtros ou na página.
    pub(super) pedida: Option<Value>,
    pub(super) filtro_pedido: Option<Value>,
    pub(super) mudou: f64,
    pub(super) velho: bool,
    pub(super) pagina: usize,
    /// "…" virou um campo para escrever o número da página.
    pub(super) indo: Option<String>,
    pub(super) adicionando: Vec<String>,
    pub(super) topo: bool,
    pub(super) marcando: Option<Vec<String>>,
    pub(super) em_grade: Option<bool>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            busca: String::new(),
            ordem: 0,
            nivel: None,
            anos: (PRIMEIRO_ANO, ultimo_ano()),
            marcas: Escolhas::default(),
            fontes: Escolhas::default(),
            nivel_fechado: false,
            ano_fechado: false,
            pedido_fontes: None,
            pedido_marcas: None,
            itens: Vec::new(),
            total: None,
            conferido: None,
            pedido: None,
            pedida: None,
            filtro_pedido: None,
            mudou: 0.0,
            velho: true,
            pagina: 0,
            indo: None,
            adicionando: Vec::new(),
            topo: false,
            marcando: None,
            em_grade: None,
        }
    }
}

fn ultimo_ano() -> i32 {
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    crate::dados::ano(agora)
}

impl Estado {
    /// Para o passeio de teste.
    pub fn quantos(&self) -> Option<usize> {
        self.total
    }

    pub fn buscar(&mut self, texto: &str) {
        self.busca = texto.into();
    }

    /// Vindo dos Ajustes: só os jogos de uma fonte.
    pub fn so_desta_fonte(&mut self, marca: &str, nome: &str) {
        self.limpar();
        self.busca.clear();
        self.fontes.marcados.push(json!(marca));
        if !self.fontes.itens.iter().any(|i| i.0 == marca) {
            self.fontes.itens.push((json!(marca), nome.into()));
            self.velho = true;
        }
    }

    pub fn envelheceu(&mut self) {
        self.velho = true;
    }

    fn tem_ano(&self) -> bool {
        self.anos != (PRIMEIRO_ANO, ultimo_ano())
    }

    fn quantos_filtros(&self) -> usize {
        self.nivel.is_some() as usize + self.tem_ano() as usize + self.marcas.marcados.len() + self.fontes.marcados.len()
    }

    fn limpar(&mut self) {
        self.nivel = None;
        self.anos = (PRIMEIRO_ANO, ultimo_ano());
        self.marcas.marcados.clear();
        self.fontes.marcados.clear();
    }

    fn filtro(&self) -> Value {
        let (_, por, sentido) = ORDENS[self.ordem];
        let mut v = json!({
            "title": self.busca.trim(), "sortBy": por, "sortOrder": sentido, "genres": [], "publishers": [], "developers": [],
            "tags": self.marcas.marcados, "downloadSourceFingerprints": self.fontes.marcados, "linuxSupport": null,
        });
        if let Some(nivel) = self.nivel {
            v["linuxSupport"] = json!(NIVEIS[nivel].1);
        }
        if self.tem_ano() {
            let mut anos = json!({});
            if self.anos.0 > PRIMEIRO_ANO {
                anos["gte"] = json!(self.anos.0);
            }
            if self.anos.1 < ultimo_ano() {
                anos["lte"] = json!(self.anos.1);
            }
            v["releaseYear"] = anos;
        }
        v
    }

    pub(super) fn atualizar(&mut self, tempo: f64) {
        if self.velho && self.pedido_fontes.is_none() {
            self.velho = false;
            self.pedido_fontes = Some(motor().pedir("getDownloadSources", json!([])));
            self.pedido_marcas = Some(motor().pedir("getCatalogueTags", json!([])));
            self.pedida = None;
        }
        if let Some(lista) = self.pedido_fontes.as_ref().and_then(Resposta::chegou) {
            let lista = lista.as_ref().ok().and_then(Value::as_array).cloned().unwrap_or_default();
            self.fontes.itens = lista.iter().filter(|f| f["fingerprint"].is_string()).map(|f| (f["fingerprint"].clone(), f["name"].as_str().unwrap_or("").to_string())).collect();
            let itens = &self.fontes.itens;
            self.fontes.marcados.retain(|m| itens.iter().any(|i| i.0 == *m));
            self.pedido_fontes = None;
        }
        if let Some(lista) = self.pedido_marcas.as_ref().and_then(Resposta::chegou) {
            let lista = lista.as_ref().ok().and_then(Value::as_object).cloned().unwrap_or_default();
            self.marcas.itens = lista.into_iter().map(|(nome, codigo)| (codigo, nome)).collect();
            self.marcas.itens.sort_by_key(|i| super::biblioteca::simples(&i.1));
            self.pedido_marcas = None;
        }
        let filtro = self.filtro();
        if self.filtro_pedido.as_ref() != Some(&filtro) && self.filtro_pedido.is_some() {
            self.pagina = 0;
        }
        let mut pesquisa = filtro.clone();
        pesquisa["take"] = json!(PAGINA);
        pesquisa["skip"] = json!(self.pagina * PAGINA);
        if self.pedida.as_ref() != Some(&pesquisa) {
            // Enquanto a pessoa digita ou arrasta, espera uma pausa curta.
            let so_pagina = self.filtro_pedido.as_ref() == Some(&filtro);
            if self.mudou == 0.0 {
                self.mudou = tempo;
            }
            if so_pagina || self.pedida.is_none() || tempo - self.mudou > 0.16 {
                self.mudou = 0.0;
                self.topo = self.pedida.is_some();
                self.filtro_pedido = Some(filtro);
                self.pedido = Some(motor().api("post", "/catalogue/search", pesquisa.clone()));
                self.pedida = Some(pesquisa);
            }
        }
        if let Some(resultado) = self.pedido.as_ref().and_then(Resposta::chegou) {
            match resultado {
                Ok(v) => {
                    self.itens = Item::lista(&v["edges"]);
                    self.total = v["count"].as_u64().map(|n| n as usize);
                    self.conferido = v["linuxIndex"]["total"].as_f64().filter(|t| *t > 0.0).map(|t| v["linuxIndex"]["done"].as_f64().unwrap_or(0.0) / t);
                }
                Err(_) if self.total.is_none() => self.total = Some(0),
                Err(_) => {}
            }
            self.pedido = None;
        }
    }
}

/// O que uma nota da Steam (1 a 9) quer dizer.
fn nome_da_nota(nota: u32) -> &'static str {
    match nota {
        9 => "Extremamente positivas",
        8 => "Muito positivas",
        7 => "Positivas",
        6 => "Ligeiramente positivas",
        5 => "Neutras",
        4 => "Ligeiramente negativas",
        3 => "Negativas",
        2 => "Muito negativas",
        1 => "Extremamente negativas",
        _ => "Avaliações",
    }
}

/// (porcentagem, nome, cor, dica)
fn avaliacao(item: &Item) -> Option<(u32, &'static str, Color32, String)> {
    let (parte, quantas, nota) = item.analises.filter(|a| a.1 > 0)?;
    let nota = if nota > 0 { nota } else { match parte { 80.. => 8, 70.. => 6, 40.. => 5, _ => 3 } };
    let cor = match nota {
        7.. => VERDE,
        5.. => AMARELO,
        _ => PERIGO,
    };
    Some((parte, nome_da_nota(nota), cor, format!("{} · {parte}% de {} análises na Steam", nome_da_nota(nota), milhares(quantas))))
}

fn data_de(item: &Item) -> String {
    if item.data > 315_532_800 {
        dia_mes_ano(item.data)
    } else if item.ano.is_empty() {
        "—".into()
    } else {
        item.ano.clone()
    }
}

/// Faixa de título de uma página, com o ícone e um brilho verde à direita.
pub fn cabecalho_da_pagina(kit: &mut Kit, ui: &mut Ui, q: Rect, icone: Icone, nome: &str, texto: &str, raio: Vec2) {
    let p = ui.painter().clone();
    p.rect_filled(q, 16, Color32::from_rgb(0x0e, 0x14, 0x12));
    kit.degrade_reto(&p, q, 16, Color32::from_rgb(0x10, 0x18, 0x16), Color32::from_rgb(0x0b, 0x10, 0x0e), Sentido::Direita);
    let recorte = p.with_clip_rect(q.shrink(1.0).intersect(p.clip_rect()));
    clarao(&recorte, pos2(q.left() + q.width() * 0.92, q.center().y), raio * 0.7, com(VERDE, 0.18));
    arredondar(&p, q, 16.0, FUNDO);
    p.rect_stroke(q, 16, Stroke::new(1.0, LINHA), StrokeKind::Inside);
    let recuo = if q.height() > 90.0 { 25.0 } else { 21.0 };
    let quadro = Rect::from_center_size(q.left_center() + vec2(recuo + 23.0, 0.0), vec2(46.0, 46.0));
    p.rect(quadro, 12, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.25)), StrokeKind::Inside);
    kit.icone(&p, icone, quadro.center(), 22.0, VERDE);
    let x = quadro.right() + 16.0;
    escrever(&p, pos2(x, q.center().y - 11.0), Align2::LEFT_CENTER, nome, titulo(if q.height() > 90.0 { 24.0 } else { 22.0 }), TEXTO);
    escrever(&p, pos2(x, q.center().y + 16.0), Align2::LEFT_CENTER, texto, corpo(13.0), TEXTO_FRACO);
}

impl App {
    pub fn tela_catalogo(&mut self, ui: &mut Ui) {
        if motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            self.catalogo.atualizar(ui.input(|i| i.time));
        }
        if self.catalogo.mudou > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        if self.catalogo.em_grade.is_none() {
            self.catalogo.em_grade = Some(self.guardado.pegar("/catalogo/grade") == true);
        }
        let tudo = ui.max_rect();
        let largura = tudo.width().min(LARGURA_MAXIMA + 2.0 * MARGEM) - 2.0 * MARGEM;
        let largura = largura.min(LARGURA_MAXIMA);
        let e = tudo.left() + (tudo.width() - largura) / 2.0;
        let estreita = tudo.width() <= 980.0;
        let lado = if estreita { 0.0 } else if tudo.width() >= 1700.0 { 296.0 } else { 272.0 };
        let vao = if estreita { 0.0 } else { 20.0 };
        let l = largura - lado - vao;

        let mut rolagem = egui::ScrollArea::vertical().id_salt("catalogo").auto_shrink(false);
        if std::mem::take(&mut self.catalogo.topo) {
            rolagem = rolagem.vertical_scroll_offset(0.0);
        }
        rolagem.show(ui, |ui| {
            ui.set_width(tudo.width());
            ui.horizontal(|ui| {
                ui.add_space(e - tudo.left() + lado + vao);
                ui.vertical(|ui| {
                    ui.set_width(l);
                    ui.add_space(20.0);
                    let q = faixa(ui, l, 85.0);
                    cabecalho_da_pagina(&mut self.kit, ui, q, Icone::Apps, "Catálogo", "Os jogos das suas fontes de download, prontos para adicionar à biblioteca.", vec2(480.0, 160.0));
                    ui.add_space(16.0);
                    self.ferramentas_do_catalogo(ui, l);
                    self.resumo_do_catalogo(ui, l);
                    self.marcados_do_catalogo(ui, l);
                    self.filtros_ativos(ui, l);
                    if estreita {
                        self.filtros(ui, l);
                        ui.add_space(16.0);
                    }
                    self.resultados(ui, l);
                    self.paginas(ui, l);
                    ui.add_space(32.0);
                });
            });
        });
        if !estreita {
            // Os filtros ficam parados enquanto a lista rola.
            let area = Rect::from_min_max(pos2(e, tudo.top()), pos2(e + lado, tudo.bottom()));
            let mut dentro = ui.new_child(UiBuilder::new().max_rect(area).id_salt("filtros"));
            dentro.set_clip_rect(area);
            egui::ScrollArea::vertical().id_salt("filtros").auto_shrink(false).show(&mut dentro, |ui| {
                ui.add_space(20.0);
                self.filtros(ui, lado - 2.0);
                ui.add_space(32.0);
            });
        }
    }

    // ---- filtros ----

    fn filtros(&mut self, ui: &mut Ui, l: f32) {
        let q = faixa(ui, l, 48.0);
        let p = ui.painter().clone();
        cartao(&p, q);
        self.kit.icone(&p, Icone::Filtro, q.left_center() + vec2(25.0, 0.0), 16.0, VERDE);
        escrever(&p, q.left_center() + vec2(43.0, 0.0), Align2::LEFT_CENTER, "Filtros", titulo(15.0), TEXTO);
        let n = self.catalogo.quantos_filtros();
        if n > 0 {
            let texto = format!("Limpar ({n})");
            let w = medir(&p, &texto, forte(12.0)).x;
            let r = ui.interact(Rect::from_min_size(pos2(q.right() - 17.0 - w, q.center().y - 10.0), vec2(w, 20.0)), ui.scope_id().with("limpar"), Sense::click());
            escrever(&p, r.rect.left_center(), Align2::LEFT_CENTER, &texto, forte(12.0), if r.hovered() { VERDE_FORTE } else { VERDE });
            mao(&r, true);
            if r.clicked() {
                self.catalogo.limpar();
            }
        }
        ui.add_space(12.0);

        // Compatibilidade.
        let mut fechado = self.catalogo.nivel_fechado;
        let conferindo = self.catalogo.conferido.filter(|c| *c < 1.0);
        let altura = 103.0 + if conferindo.is_some() { 26.0 } else { 0.0 };
        let quadro = if cfg!(windows) { None } else { self.quadro_de_filtro(ui, l, "Compatibilidade", VERDE, None, &mut fechado, altura) };
        if let Some(q) = quadro {
            let p = ui.painter().clone();
            for (i, (nome, _, icone, sobre)) in NIVEIS.into_iter().enumerate() {
                let b = Rect::from_min_size(q.min + vec2(0.0, i as f32 * 35.0), vec2(q.width(), 33.0));
                let r = ui.interact(b, ui.scope_id().with(nome), Sense::click());
                let marcado = self.catalogo.nivel == Some(i);
                if marcado || r.hovered() {
                    p.rect_filled(b, 6, branco(if marcado { 26 } else { 13 }));
                }
                self.kit.icone(&p, icone, b.left_center() + vec2(18.0, 0.0), 16.0, if i == 2 { AMARELO } else { VERDE });
                escrever(&p, b.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, nome, corpo(14.0), if marcado { TEXTO } else { TEXTO_SUAVE });
                mao(&r, true);
                if r.dica(sobre).clicked() {
                    self.catalogo.nivel = if marcado { None } else { Some(i) };
                }
            }
            if let Some(c) = conferindo {
                escrever(&p, q.min + vec2(10.0, 116.0), Align2::LEFT_CENTER, &format!("Verificando: {:.0}%", c * 100.0), corpo(12.0), TEXTO_FRACO);
            }
        }
        self.catalogo.nivel_fechado = fechado;
        if !cfg!(windows) {
            ui.add_space(12.0);
        }

        // Ano de lançamento.
        let mut fechado = self.catalogo.ano_fechado;
        if let Some(q) = self.quadro_de_filtro(ui, l, "Ano de lançamento", COR_DO_ANO, None, &mut fechado, 106.0) {
            let p = ui.painter().clone();
            p.rect_filled(q, 0, Color32::from_rgb(0x0b, 0x0f, 0x0e));
            let dentro = q.shrink2(vec2(16.0, 16.0));
            if self.linha_de_limpar(ui, dentro.min, "ano", self.catalogo.tem_ano(), "Filtrar por ano de lançamento") {
                self.catalogo.anos = (PRIMEIRO_ANO, ultimo_ano());
            }
            let (a, b) = self.catalogo.anos;
            let y = dentro.top() + 37.0;
            escrever(&p, pos2(dentro.left(), y), Align2::LEFT_CENTER, &a.to_string(), forte(12.0), branco(219));
            escrever(&p, pos2(dentro.right(), y), Align2::RIGHT_CENTER, &b.to_string(), forte(12.0), branco(219));
            let trilho = Rect::from_min_max(pos2(dentro.left(), y + 21.0), pos2(dentro.right(), y + 25.0));
            let (de, ate) = (trilho.left() + 8.0, trilho.right() - 8.0);
            let fim = ultimo_ano();
            let onde = |ano: i32| de + (ate - de) * (ano - PRIMEIRO_ANO) as f32 / (fim - PRIMEIRO_ANO) as f32;
            p.rect_filled(trilho, 2, branco(31));
            p.rect_filled(trilho.with_min_x(onde(a)).with_max_x(onde(b)), 2, COR_DO_ANO);
            // Com os dois no fim, o do começo fica por cima para poder voltar.
            let ordem = if a == fim { [1, 0] } else { [0, 1] };
            for qual in ordem {
                let x = onde(if qual == 0 { a } else { b });
                let c = pos2(x, trilho.center().y);
                let r = ui.interact(Rect::from_center_size(c, vec2(22.0, 26.0)), ui.scope_id().with(("ano", qual)), Sense::drag());
                p.add(egui::epaint::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(128) }.as_shape(Rect::from_center_size(c, vec2(16.0, 16.0)), 8));
                p.circle_filled(c, 8.0, Color32::WHITE);
                mao(&r, true);
                if let Some(m) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                    let ano = (PRIMEIRO_ANO as f32 + (m.x - de) / (ate - de) * (fim - PRIMEIRO_ANO) as f32).round() as i32;
                    let ano = ano.clamp(PRIMEIRO_ANO, fim);
                    if qual == 0 {
                        self.catalogo.anos.0 = ano.min(b);
                    } else {
                        self.catalogo.anos.1 = ano.max(a);
                    }
                }
            }
        }
        self.catalogo.ano_fechado = fechado;

        let mut marcas = std::mem::take(&mut self.catalogo.marcas);
        self.lista_de_marcar(ui, l, "Marcadores", COR_DAS_MARCAS, &mut marcas);
        self.catalogo.marcas = marcas;
        let mut fontes = std::mem::take(&mut self.catalogo.fontes);
        self.lista_de_marcar(ui, l, "Fontes de download", COR_DAS_FONTES, &mut fontes);
        self.catalogo.fontes = fontes;
    }

    /// "Limpar" quando há algo escolhido; senão, só a explicação. Devolve true quando clicaram.
    fn linha_de_limpar(&mut self, ui: &mut Ui, onde: egui::Pos2, id: &str, ativo: bool, texto: &str) -> bool {
        let p = ui.painter().clone();
        if !ativo {
            escrever(&p, onde + vec2(0.0, 8.5), Align2::LEFT_CENTER, texto, corpo(12.0), TEXTO_SUAVE);
            return false;
        }
        let q = escrever(&p, onde + vec2(0.0, 8.5), Align2::LEFT_CENTER, "Limpar", corpo(12.0), TEXTO_SUAVE);
        p.hline(q.x_range(), q.bottom() - 1.0, Stroke::new(1.0, TEXTO_SUAVE));
        let r = ui.interact(q, ui.scope_id().with(("limpar", id)), Sense::click());
        mao(&r, true);
        r.clicked()
    }

    /// Um cartão de filtro que abre e fecha. Devolve o espaço de dentro.
    #[allow(clippy::too_many_arguments)]
    fn quadro_de_filtro(&mut self, ui: &mut Ui, l: f32, nome: &str, cor: Color32, quantos: Option<usize>, fechado: &mut bool, altura: f32) -> Option<Rect> {
        let topo = if quantos.is_some() { 65.0 } else { 61.0 };
        let q = faixa(ui, l, 26.0 + topo + if *fechado { 0.0 } else { altura });
        let p = ui.painter().clone();
        cartao(&p, q);
        let b = Rect::from_min_size(q.min + vec2(17.0, 13.0), vec2(l - 34.0, topo));
        let r = ui.interact(b, ui.scope_id().with(("abre", nome)), Sense::click());
        if r.hovered() {
            p.rect_filled(b, 0, branco(26));
        }
        self.kit.icone(&p, if *fechado { Icone::Baixo } else { Icone::Cima }, b.left_center() + vec2(24.0, 0.0), 16.0, TEXTO);
        p.circle_filled(b.left_center() + vec2(45.0, 0.0), 5.0, cor);
        let mut fim = b.right() - 16.0;
        if let Some(n) = quantos {
            let texto = milhares(n as u64);
            let w = (medir(&p, &texto, forte(12.0)).x + 16.0).max(24.0);
            let e = Rect::from_min_size(pos2(fim - w, b.center().y - 12.5), vec2(w, 25.0));
            p.rect_filled(e, 6, branco(26));
            escrever(&p, e.center(), Align2::CENTER_CENTER, &texto, forte(12.0), branco(179));
            fim = e.left() - 8.0;
        }
        let t = compor(&p, nome, titulo(16.0), TEXTO, fim - b.left() - 58.0, 1);
        p.galley(pos2(b.left() + 58.0, b.center().y - t.size().y / 2.0), t, TEXTO);
        mao(&r, true);
        if r.clicked() {
            *fechado = !*fechado;
        }
        (q.height() > 100.0).then(|| Rect::from_min_size(b.left_bottom(), vec2(b.width(), altura)))
    }

    fn lista_de_marcar(&mut self, ui: &mut Ui, l: f32, nome: &str, cor: Color32, e: &mut Escolhas) {
        if e.itens.is_empty() {
            return;
        }
        ui.add_space(12.0);
        let busca = super::biblioteca::simples(e.busca.trim());
        let visiveis: Vec<usize> = (0..e.itens.len()).filter(|i| busca.is_empty() || super::biblioteca::simples(&e.itens[*i].1).contains(&busca)).collect();
        let altura_da_lista = visiveis.len().min(10) as f32 * 28.0;
        let altura = 32.0 + 17.0 + 12.0 + 40.0 + 12.0 + altura_da_lista;
        let quantos = if e.marcados.is_empty() { e.itens.len() } else { e.marcados.len() };
        let Some(q) = self.quadro_de_filtro(ui, l, nome, cor, Some(quantos), &mut e.fechada, altura) else { return };
        ui.painter().rect_filled(q, 0, Color32::from_rgb(0x0b, 0x0f, 0x0e));
        let dentro = q.shrink2(vec2(16.0, 16.0));
        if self.linha_de_limpar(ui, dentro.min, nome, !e.marcados.is_empty(), &format!("{} disponíveis", milhares(e.itens.len() as u64))) {
            e.marcados.clear();
        }
        self.kit.campo(ui, Rect::from_min_size(dentro.min + vec2(0.0, 29.0), vec2(dentro.width(), 40.0)), nome, &mut e.busca, "Filtrar…", None);
        let area = Rect::from_min_size(dentro.min + vec2(0.0, 81.0), vec2(dentro.width() + 12.0, altura_da_lista));
        let mut filho = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("lista", nome)));
        filho.set_clip_rect(area.intersect(ui.clip_rect()));
        filho.spacing_mut().item_spacing.y = 8.0;
        egui::ScrollArea::vertical().id_salt(("lista", nome)).auto_shrink(false).show_rows(&mut filho, 20.0, visiveis.len(), |ui, quais| {
            for i in quais {
                let (codigo, texto) = &e.itens[visiveis[i]];
                let marcado = e.marcados.contains(codigo);
                if caixinha(&mut self.kit, ui, dentro.width() - 4.0, 20.0, texto, marcado) {
                    if marcado {
                        e.marcados.retain(|m| m != codigo);
                    } else {
                        e.marcados.push(codigo.clone());
                    }
                }
            }
        });
    }

    // ---- barra de cima da lista ----

    fn ferramentas_do_catalogo(&mut self, ui: &mut Ui, l: f32) {
        let q = faixa(ui, l, 42.0);
        let p = ui.painter().clone();
        let y = q.center().y;
        let curto = ui.ctx().content_rect().width() <= 1280.0;
        let marcando = self.catalogo.marcando.is_some();
        let texto = if marcando { "Sair da seleção" } else { "Selecionar" };
        let w = if curto { 42.0 } else { medir(&p, texto, corpo(13.0)).x + 48.0 };
        let b = Rect::from_min_size(pos2(q.right() - w, y - 19.0), vec2(w, 38.0));
        let r = ui.interact(b, ui.scope_id().with("selecionar"), Sense::click());
        let cor = if marcando { VERDE } else if r.hovered() { TEXTO } else { TEXTO_SUAVE };
        p.rect(b, 8, if marcando { com(VERDE, 0.12) } else { NADA }, Stroke::new(1.0, if marcando || r.hovered() { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
        self.kit.icone(&p, if marcando { Icone::Fechar } else { Icone::Tarefas }, b.left_center() + vec2(21.0, 0.0), 16.0, cor);
        if !curto {
            escrever(&p, b.left_center() + vec2(35.0, 0.0), Align2::LEFT_CENTER, texto, corpo(13.0), cor);
        }
        mao(&r, true);
        if r.dica(if marcando { "Sair da seleção" } else { "Selecionar vários" }).clicked() {
            self.catalogo.marcando = if marcando { None } else { Some(Vec::new()) };
        }
        let mut x = b.left() - 8.0;
        let grade = self.catalogo.em_grade == Some(true);
        for (icone, em_grade, dica) in [(Icone::Lista, false, "Visualização em lista"), (Icone::Apps, true, "Visualização em grade")] {
            let b = Rect::from_min_size(pos2(x - 36.0, y - 18.0), vec2(36.0, 36.0));
            let r = ui.interact(b, ui.scope_id().with(dica), Sense::click());
            let aqui = grade == em_grade;
            if aqui {
                p.rect(b, 6, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.3)), StrokeKind::Inside);
            } else {
                p.rect_filled(b, 6, branco(if r.hovered() { 20 } else { 10 }));
            }
            self.kit.icone(&p, icone, b.center(), 16.0, if aqui { VERDE } else { TEXTO });
            mao(&r, true);
            if r.dica(dica).clicked() {
                self.catalogo.em_grade = Some(em_grade);
                self.guardado.por("catalogo", json!({ "grade": em_grade }));
            }
            x -= 44.0;
        }
        x -= 16.0;
        let caixa = Rect::from_min_size(pos2(x - 174.0, y - 20.0), vec2(174.0, 40.0));
        let nomes: Vec<&str> = ORDENS.iter().map(|o| o.0).collect();
        if let Some(ordem) = lista(&mut self.kit, ui, caixa, "ordem-catalogo", &nomes, self.catalogo.ordem) {
            self.catalogo.ordem = ordem;
        }
        let t = medir(&p, "Ordenar por", corpo(13.0)).x;
        escrever(&p, pos2(caixa.left() - 8.0 - t, y), Align2::LEFT_CENTER, "Ordenar por", corpo(13.0), TEXTO_FRACO);

        // A busca ocupa o resto.
        let campo = q.with_max_x(caixa.left() - 8.0 - t - 12.0);
        let chave = egui::Id::unique("busca-catalogo");
        let focado = ui.memory(|m| m.has_focus(chave));
        if focado {
            p.rect_stroke(campo.expand(1.5), 13, Stroke::new(3.0, com(VERDE, 0.1)), StrokeKind::Middle);
        }
        p.rect(campo, 12, SUPERFICIE, Stroke::new(1.0, if focado { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
        self.kit.icone(&p, Icone::Busca, campo.left_center() + vec2(25.0, 0.0), 16.0, TEXTO_FRACO);
        let mut dentro = Rect::from_min_max(campo.min + vec2(43.0, 0.0), campo.max - vec2(13.0, 0.0));
        if !self.catalogo.busca.is_empty() {
            dentro.max.x -= 32.0;
            let c = campo.right_center() - vec2(26.0, 0.0);
            let r = ui.interact(Rect::from_center_size(c, vec2(26.0, 26.0)), ui.scope_id().with("limpar-busca"), Sense::click());
            if r.hovered() {
                p.circle_filled(c, 13.0, branco(15));
            }
            self.kit.icone(&p, Icone::Fechar, c, 14.0, if r.hovered() { TEXTO } else { TEXTO_FRACO });
            mao(&r, true);
            if r.clicked() {
                self.catalogo.busca.clear();
            }
        }
        let entrada = egui::TextEdit::singleline(&mut self.catalogo.busca)
            .id(chave)
            .font(corpo(14.0))
            .text_color(TEXTO)
            .hint_text(egui::RichText::new(tr("Buscar no catálogo (nome, sigla ou apelido)")).font(corpo(14.0)).color(TEXTO_FRACO))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER);
        let r = colocar(ui, dentro, entrada);
        // "/" ou Ctrl+F vão direto para a busca.
        let quer = ui.input(|i| i.key_pressed(Key::F) && i.modifiers.command || i.key_pressed(Key::Slash) && !i.modifiers.any());
        if quer && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        ui.add_space(12.0);
    }

    fn resumo_do_catalogo(&mut self, ui: &mut Ui, l: f32) {
        let q = faixa(ui, l, 18.0);
        let p = ui.painter().clone();
        if let Some(n) = self.catalogo.total {
            let r = escrever(&p, q.left_center(), Align2::LEFT_CENTER, &if n == 1 { "1 resultado".into() } else { format!("{} resultados", milhares(n as u64)) }, corpo(13.0), TEXTO_FRACO);
            let mut x = r.right();
            let busca = self.catalogo.busca.trim();
            if !busca.is_empty() {
                let r = escrever(&p, pos2(x + 4.0, q.center().y), Align2::LEFT_CENTER, "para ", corpo(13.0), TEXTO_FRACO);
                x = caber(&p, pos2(r.right() + 2.0, q.center().y - 9.0), &format!("“{busca}”"), forte(13.0), TEXTO, l * 0.5, 1).right();
            }
            if self.catalogo.pedido.is_some() {
                escrever(&p, pos2(x + 12.0, q.center().y), Align2::LEFT_CENTER, "Carregando…", corpo(12.0), VERDE);
            }
        }
        ui.add_space(16.0);
    }

    fn marcados_do_catalogo(&mut self, ui: &mut Ui, l: f32) {
        let Some(marcados) = self.catalogo.marcando.clone().filter(|m| !m.is_empty()) else { return };
        let q = faixa(ui, l, 56.0);
        let p = ui.painter().clone();
        p.rect(q, 12, SUPERFICIE, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let texto = if marcados.len() == 1 { "1 selecionado".into() } else { format!("{} selecionados", marcados.len()) };
        escrever(&p, q.left_center() + vec2(13.0, 0.0), Align2::LEFT_CENTER, &texto, corpo(12.5), TEXTO_FRACO);
        let mut x = q.right() - 13.0;
        for nome in ["Limpar", "Remover da biblioteca", "Adicionar à biblioteca"] {
            let w = self.kit.largura_do_botao(&p, nome, false, 13.0);
            x -= w;
            if self.kit.botao(ui, Rect::from_min_size(pos2(x, q.center().y - 19.0), vec2(w, 38.0)), nome, nome, None, Estilo::Contorno, true).clicked() {
                if nome != "Limpar" {
                    let tirar = nome.starts_with('R');
                    let itens: Vec<Item> = self.catalogo.itens.iter().filter(|i| marcados.contains(&chave_de(i))).cloned().collect();
                    for item in itens {
                        let tem = self.jogos.iter().any(|j| j.objeto == item.objeto && j.loja == item.loja);
                        if tem && tirar {
                            self.mandar("removeGameFromLibrary", json!([item.loja, item.objeto]), "Falha ao atualizar a biblioteca");
                        } else if !tem && !tirar {
                            self.mandar("addGameToLibrary", json!([item.loja, item.objeto, item.titulo]), "Falha ao atualizar a biblioteca");
                        }
                    }
                    self.recado(if tirar { "Jogos removidos da biblioteca" } else { "Jogos adicionados à biblioteca" }, false);
                }
                self.catalogo.marcando = Some(Vec::new());
            }
            x -= 8.0;
        }
        ui.add_space(16.0);
    }

    fn filtros_ativos(&mut self, ui: &mut Ui, l: f32) {
        let c = &self.catalogo;
        let mut ativos: Vec<(String, Color32, u8, Value)> = Vec::new();
        for (lista, cor, qual) in [(&c.marcas, COR_DAS_MARCAS, 2u8), (&c.fontes, COR_DAS_FONTES, 3)] {
            for m in &lista.marcados {
                if let Some(i) = lista.itens.iter().find(|i| i.0 == *m) {
                    ativos.push((i.1.clone(), cor, qual, m.clone()));
                }
            }
        }
        if let Some(n) = c.nivel {
            ativos.push((NIVEIS[n].0.into(), VERDE, 0, Value::Null));
        }
        if c.tem_ano() {
            ativos.push((format!("{} – {}", c.anos.0, c.anos.1), COR_DO_ANO, 1, Value::Null));
        }
        if ativos.is_empty() {
            return;
        }
        let p = ui.painter().clone();
        let comeco = 13.0 + medir(&p, "Filtros ativos", corpo(12.5)).x + 12.0;
        let limpar = self.kit.largura_do_botao(&p, "Limpar", false, 13.0);
        let fim = l - 13.0 - limpar - 12.0;
        // Quantas linhas os filtros ocupam.
        let larguras: Vec<f32> = ativos.iter().map(|a| medir(&p, &a.0, corpo(12.0)).x.min(220.0) + 63.0).collect();
        let mut lugares = Vec::new();
        let (mut x, mut linha) = (comeco, 0);
        for w in &larguras {
            if x + w > fim && x > comeco {
                x = comeco;
                linha += 1;
            }
            lugares.push((x, linha as f32 * 38.0));
            x += w + 6.0;
        }
        let q = faixa(ui, l, 38.0 * (linha + 1) as f32 - 6.0 + 24.0);
        p.rect(q, 12, SUPERFICIE, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        escrever(&p, q.left_center() + vec2(13.0, 0.0), Align2::LEFT_CENTER, "Filtros ativos", corpo(12.5), TEXTO_FRACO);
        let mut tirar = None;
        for (i, ((nome, cor, _, _), (x, y))) in ativos.iter().zip(&lugares).enumerate() {
            let b = Rect::from_min_size(q.min + vec2(*x, 12.0 + y), vec2(larguras[i], 32.0));
            p.rect(b, 8, misturar(SUPERFICIE, *cor, 0.16), Stroke::new(1.0, misturar(LINHA_FORTE, *cor, 0.3)), StrokeKind::Inside);
            p.circle_filled(b.left_center() + vec2(15.0, 0.0), 4.5, *cor);
            caber(&p, b.left_center() + vec2(27.0, -8.5), nome, corpo(12.0), TEXTO_SUAVE, 220.0, 1);
            let c = b.right_center() - vec2(18.0, 0.0);
            let r = ui.interact(Rect::from_center_size(c, vec2(24.0, 28.0)), ui.scope_id().with(("ativo", i)), Sense::click());
            self.kit.icone(&p, Icone::Fechar, c, 13.0, if r.hovered() { TEXTO } else { TEXTO_SUAVE });
            mao(&r, true);
            if r.clicked() {
                tirar = Some(i);
            }
        }
        if self.kit.botao(ui, Rect::from_min_size(pos2(q.right() - 13.0 - limpar, q.center().y - 16.0), vec2(limpar, 32.0)), "limpar-ativos", "Limpar", None, Estilo::Contorno, true).clicked() {
            self.catalogo.limpar();
        }
        if let Some(i) = tirar {
            let (_, _, qual, codigo) = &ativos[i];
            match qual {
                0 => self.catalogo.nivel = None,
                1 => self.catalogo.anos = (PRIMEIRO_ANO, ultimo_ano()),
                2 => self.catalogo.marcas.marcados.retain(|m| m != codigo),
                _ => self.catalogo.fontes.marcados.retain(|m| m != codigo),
            }
        }
        ui.add_space(16.0);
    }

    // ---- resultados ----

    fn resultados(&mut self, ui: &mut Ui, l: f32) {
        let grade = self.catalogo.em_grade == Some(true);
        if self.catalogo.total.is_none() {
            let t = (ui.input(|i| i.time) * 2.2).sin() as f32 * 0.5 + 0.5;
            for _ in 0..8 {
                let q = faixa(ui, l, 98.0);
                ui.add_space(8.0);
                ui.painter().rect_filled(q, 12, misturar(Color32::from_rgb(0x14, 0x1a, 0x18), Color32::from_rgb(0x1f, 0x29, 0x25), t));
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        if self.catalogo.itens.is_empty() {
            let q = faixa(ui, l, 320.0);
            let texto = if self.catalogo.fontes.itens.is_empty() { "Adicione uma fonte de downloads nos Ajustes." } else { "Tente outro nome ou tire algum filtro." };
            vazio(&mut self.kit, ui, q, Icone::Busca, "Nenhum jogo encontrado", texto);
            return;
        }
        let itens = std::mem::take(&mut self.catalogo.itens);
        if grade {
            let (n, w) = super::conquistas::colunas(l, 240.0, 12.0);
            for linha in itens.chunks(n) {
                let foto = (w - 2.0) * 215.0 / 460.0;
                let altura = linha.iter().map(|i| altura_na_grade(i, foto)).fold(0.0, f32::max);
                let q = faixa(ui, l, altura);
                ui.add_space(12.0);
                if ui.is_rect_visible(q) {
                    for (i, item) in linha.iter().enumerate() {
                        self.jogo_na_grade(ui, Rect::from_min_size(q.min + vec2(i as f32 * (w + 12.0), 0.0), vec2(w, altura)), item, foto);
                    }
                }
            }
        } else {
            for item in &itens {
                let q = faixa(ui, l, 100.0);
                ui.add_space(8.0);
                if ui.is_rect_visible(q) {
                    self.jogo_na_lista(ui, q, item);
                }
            }
        }
        self.catalogo.itens = itens;
    }

    /// Clique num resultado: abre o jogo ou, na seleção, marca. Desenha a moldura e devolve se está marcado.
    fn moldura_do_resultado(&mut self, ui: &mut Ui, q: Rect, item: &Item) {
        let r = ui.interact(q, ui.scope_id().with(("resultado", &item.loja, &item.objeto)), Sense::click());
        let perto = ui.ctx().animate_bool_with_time(r.id, r.contains_pointer(), 0.16);
        let p = ui.painter();
        let marcado = self.catalogo.marcando.as_ref().is_some_and(|m| m.contains(&chave_de(item)));
        let linha = if marcado { Stroke::new(2.0, VERDE) } else { Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.38), perto)) };
        p.rect(q, 12, misturar(SUPERFICIE, SUPERFICIE_2, perto), linha, StrokeKind::Inside);
        mao(&r, true);
        if r.clicked() {
            match &mut self.catalogo.marcando {
                Some(m) if marcado => m.retain(|c| *c != chave_de(item)),
                Some(m) => m.push(chave_de(item)),
                None => self.abrir_jogo(&item.loja, &item.objeto, &item.titulo),
            }
        }
    }

    fn marca_do_resultado(&mut self, p: &egui::Painter, q: Rect, item: &Item) {
        if let Some(m) = &self.catalogo.marcando {
            let c = q.min + vec2(21.0, 21.0);
            p.circle_filled(c, 11.0, Color32::from_rgba_unmultiplied(9, 12, 11, 191));
            let icone = if m.contains(&chave_de(item)) { Icone::VistoCheio } else { Icone::Circulo };
            self.kit.icone(p, icone, c, 20.0, VERDE);
        }
    }

    fn jogo_na_lista(&mut self, ui: &mut Ui, q: Rect, item: &Item) {
        self.moldura_do_resultado(ui, q, item);
        let p = ui.painter().clone();
        let janela = ui.ctx().content_rect().width();
        let miudo = janela <= 1180.0;
        let foto = Rect::from_min_size(q.min + vec2(7.0, 7.0), if miudo { vec2(150.0, 70.0) } else { vec2(184.0, 86.0) });
        self.imagem_do_item(&p, foto, CornerRadius::same(8), item);
        self.marca_do_resultado(&p, q, item);

        let mut fim = q.right() - 13.0;
        if self.catalogo.marcando.is_none() {
            let w = if miudo { 40.0 } else { 128.0 };
            let b = Rect::from_min_size(pos2(fim - w, q.center().y - 18.0), vec2(w, 36.0));
            self.adicionar_do_catalogo(ui, b, item, !miudo);
            fim = b.left() - 12.0;
        }
        let com_fontes = janela > 1500.0;
        if com_fontes {
            let col = Rect::from_min_max(pos2(fim - 150.0, q.top()), pos2(fim, q.bottom()));
            etiquetas_das_fontes(&p, col, item, true);
            fim = col.left() - 16.0;
        }
        if !miudo {
            let nota = pos2(fim - 156.0, q.center().y);
            match avaliacao(item) {
                Some((parte, nome, cor, dica)) => {
                    escrever(&p, nota - vec2(0.0, 7.5), Align2::LEFT_CENTER, &format!("{parte}%"), titulo(15.0), cor);
                    escrever(&p, nota + vec2(0.0, 9.5), Align2::LEFT_CENTER, nome, corpo(11.5), TEXTO_FRACO);
                    ui.interact(Rect::from_min_size(nota - vec2(0.0, 18.0), vec2(150.0, 36.0)), ui.scope_id().with(("nota", &item.objeto)), Sense::hover()).dica(dica);
                }
                None => {
                    escrever(&p, nota, Align2::LEFT_CENTER, "Sem avaliações", corpo(11.5), TEXTO_FRACO);
                }
            }
            escrever(&p, pos2(nota.x - 124.0, nota.y), Align2::LEFT_CENTER, &data_de(item), corpo(12.5), TEXTO_SUAVE);
            fim = nota.x - 124.0 - 16.0;
        }

        let x = foto.right() + 16.0;
        let l = fim - x;
        let com_linux = item.linux.is_some();
        let mut y = q.center().y - if com_linux { 35.5 } else { 22.5 };
        caber(&p, pos2(x, y), &item.titulo, titulo(15.0), TEXTO, l, 1);
        y += 27.0;
        generos(&p, pos2(x, y), l, item);
        y += 24.0;
        if let Some(linux) = &item.linux {
            self.luz_do_linux(ui, pos2(x, y + 9.0), linux, &item.objeto);
        }
        if miudo {
            let x = x + l * 0.55;
            let mut t = data_de(item);
            if let Some((parte, nome, ..)) = avaliacao(item) {
                t += &format!("   {parte}% {nome}");
            }
            caber(&p, pos2(x, y), &t, corpo(11.5), TEXTO_FRACO, fim - x, 1);
        }
    }

    fn luz_do_linux(&mut self, ui: &mut Ui, onde: egui::Pos2, linux: &Linux, id: &str) {
        let p = ui.painter().clone();
        let l = self.kit.luz(&p, onde, linux.de, linux.resultado, linux.tom.cor(), false);
        let dica = crate::dados::medalha(&linux.medalha).filter(|_| linux.de == "ProtonDB").map(|m| m.1);
        let dica = dica.unwrap_or(match linux.resultado {
            "Nativo" => "Tem versão para Linux.",
            "Verificado" => "Funciona pelo Proton sem ajustes.",
            "Jogável" => "Funciona pelo Proton, mas pode pedir ajustes.",
            _ => "Não funciona bem no Linux.",
        });
        ui.interact(Rect::from_min_size(onde - vec2(0.0, 9.0), vec2(l, 18.0)), ui.scope_id().with(("linux", id)), Sense::hover()).dica(dica);
    }

    fn adicionar_do_catalogo(&mut self, ui: &mut Ui, b: Rect, item: &Item, com_nome: bool) {
        let p = ui.painter().clone();
        let tem = self.jogos.iter().any(|j| j.objeto == item.objeto && j.loja == item.loja);
        if tem {
            self.catalogo.adicionando.retain(|a| *a != item.objeto);
        }
        let parado = tem || self.catalogo.adicionando.contains(&item.objeto);
        let r = ui.interact(b, ui.scope_id().with(("adicionar", &item.objeto)), if parado { Sense::hover() } else { Sense::click() });
        let redondo = b.width() == 34.0;
        let raio = if redondo { 17 } else { 8 };
        let aceso = r.hovered() && !parado;
        let cor = if parado { TEXTO_FRACO } else if aceso { VERDE_TINTA } else { VERDE };
        let fundo = if aceso { VERDE } else if redondo { Color32::from_rgba_unmultiplied(9, 12, 11, 204) } else { NADA };
        p.rect(b, raio, fundo, Stroke::new(1.0, if parado { LINHA } else { com(VERDE, 0.38) }), StrokeKind::Inside);
        let icone = if tem { Icone::Visto } else { Icone::Mais };
        if com_nome {
            let nome = if tem { "Na biblioteca" } else { "Adicionar" };
            let l = medir(&p, nome, forte(13.0)).x + 22.0;
            let x = b.center().x - l / 2.0;
            self.kit.icone(&p, icone, pos2(x + 8.0, b.center().y), 16.0, cor);
            escrever(&p, pos2(x + 22.0, b.center().y), Align2::LEFT_CENTER, nome, forte(13.0), cor);
        } else {
            self.kit.icone(&p, icone, b.center(), 16.0, cor);
        }
        mao(&r, !parado);
        if r.clicked() {
            self.catalogo.adicionando.push(item.objeto.clone());
            self.mandar("addGameToLibrary", json!([item.loja, item.objeto, item.titulo]), "O jogo não foi adicionado");
        }
        r.dica(if tem { "Já está na biblioteca" } else { "Adicionar à biblioteca" });
    }

    fn jogo_na_grade(&mut self, ui: &mut Ui, q: Rect, item: &Item, foto: f32) {
        self.moldura_do_resultado(ui, q, item);
        let p = ui.painter().clone();
        let imagem = Rect::from_min_size(q.min + vec2(1.0, 1.0), vec2(q.width() - 2.0, foto));
        self.imagem_do_item(&p, imagem, CornerRadius { nw: 11, ne: 11, sw: 0, se: 0 }, item);
        self.marca_do_resultado(&p, q, item);
        if self.catalogo.marcando.is_none() {
            self.adicionar_do_catalogo(ui, Rect::from_min_size(pos2(q.right() - 43.0, q.top() + 9.0), vec2(34.0, 34.0)), item, false);
        }
        let (x, l) = (q.left() + 13.0, q.width() - 26.0);
        let mut y = imagem.bottom() + 8.0;
        caber(&p, pos2(x, y), &item.titulo, titulo(15.0), TEXTO, l, 1);
        y += 27.0;
        generos(&p, pos2(x, y), l, item);
        y += 24.0;
        if let Some(linux) = &item.linux {
            self.luz_do_linux(ui, pos2(x, y + 9.0), linux, &item.objeto);
            y += 24.0;
        }
        let data = escrever(&p, pos2(x, y + 9.0), Align2::LEFT_CENTER, &data_de(item), corpo(12.5), TEXTO_SUAVE);
        // Num cartão estreito, o nome da nota sai para não cair em cima da data.
        let cabe = |t: &str, resto: f32| data.right() + 10.0 + p.layout_no_wrap(crate::ingles::tr(t).into_owned(), corpo(11.5), TEXTO).size().x + resto <= x + l;
        match avaliacao(item) {
            Some((parte, nome, cor, _)) => {
                let fim = if cabe(nome, 46.0) { escrever(&p, pos2(x + l, y + 9.0), Align2::RIGHT_CENTER, nome, corpo(11.5), TEXTO_FRACO).left() - 6.0 } else { x + l };
                escrever(&p, pos2(fim, y + 9.0), Align2::RIGHT_CENTER, &format!("{parte}%"), titulo(15.0), cor);
            }
            None if cabe("Sem avaliações", 0.0) => {
                escrever(&p, pos2(x + l, y + 9.0), Align2::RIGHT_CENTER, "Sem avaliações", corpo(11.5), TEXTO_FRACO);
            }
            None => {}
        }
        y += 25.0;
        etiquetas_das_fontes(&p, Rect::from_min_size(pos2(x, y), vec2(l, 24.0)), item, false);
    }

    fn paginas(&mut self, ui: &mut Ui, l: f32) {
        let total = self.catalogo.total.unwrap_or(0).div_ceil(PAGINA);
        if total <= 1 {
            return;
        }
        let atual = self.catalogo.pagina + 1;
        #[derive(Clone, Copy, PartialEq)]
        enum B {
            Primeira,
            Volta,
            Numero(usize),
            Ir,
            Avanca,
            Ultima,
        }
        let no_fim = total > 3 && atual + 2 >= total;
        let (de, ate) = if no_fim {
            (total.saturating_sub(2).max(1), total)
        } else {
            let de = atual.saturating_sub(1).max(1);
            if de + 2 > total { (total.saturating_sub(2).max(1), total) } else { (de, de + 2) }
        };
        let mut botoes = Vec::new();
        if de > 1 {
            botoes.push(B::Primeira);
        }
        botoes.push(B::Volta);
        if no_fim && de > 1 {
            botoes.extend([B::Numero(1), B::Ir]);
        }
        botoes.extend((de..=ate).map(B::Numero));
        if !no_fim && atual + 1 < total {
            botoes.extend([B::Ir, B::Numero(total)]);
        }
        botoes.push(B::Avanca);
        if ate < total {
            botoes.push(B::Ultima);
        }
        ui.add_space(16.0);
        let q = faixa(ui, l, 40.0);
        let mut x = q.center().x - (botoes.len() as f32 * 44.0 - 4.0) / 2.0;
        let mut ir = None;
        for b in botoes {
            let c = Rect::from_min_size(pos2(x, q.top()), vec2(40.0, 40.0));
            x += 44.0;
            if let (B::Ir, Some(texto)) = (b, &mut self.catalogo.indo) {
                let r = self.kit.campo(ui, c, "ir-para-pagina", texto, "", None);
                texto.retain(|c| c.is_ascii_digit());
                let enter = apertou_enter(ui, &r);
                if enter {
                    ir = texto.parse::<usize>().ok();
                }
                if r.lost_focus() {
                    self.catalogo.indo = None;
                } else if !r.has_focus() {
                    r.request_focus();
                }
                continue;
            }
            let p = ui.painter().clone();
            let (texto, icone, ligado, dica) = match b {
                B::Primeira => (String::new(), Some(Icone::Esquerda), true, "Ir para a primeira página"),
                B::Volta => (String::new(), Some(Icone::Esquerda), atual > 1, "Ir para a página anterior"),
                B::Numero(n) => (milhares(n as u64), None, true, ""),
                B::Ir => ("...".into(), None, true, "Ir para a página"),
                B::Avanca => (String::new(), Some(Icone::Direita), atual < total, "Ir para a próxima página"),
                B::Ultima => (String::new(), Some(Icone::Direita), true, "Ir para a última página"),
            };
            let aqui = b == B::Numero(atual);
            let r = self.kit.botao(ui, c, ("pagina", texto.as_str(), dica), "", None, if aqui { Estilo::Principal } else { Estilo::Contorno }, ligado);
            let cor = if aqui { VERDE_TINTA } else if ligado { TEXTO_SUAVE } else { com(TEXTO_SUAVE, 0.4) };
            if let Some(icone) = icone {
                // Dois traços: vai até a ponta.
                let dobrado = matches!(b, B::Primeira | B::Ultima);
                self.kit.icone(&p, icone, c.center() - vec2(if dobrado { 3.0 } else { 0.0 }, 0.0), 16.0, cor);
                if dobrado {
                    self.kit.icone(&p, icone, c.center() + vec2(3.0, 0.0), 16.0, cor);
                }
            } else {
                escrever(&p, c.center(), Align2::CENTER_CENTER, &texto, forte(13.0), cor);
            }
            if r.clicked() {
                match b {
                    B::Primeira => ir = Some(1),
                    B::Volta => ir = Some(atual - 1),
                    B::Numero(n) => ir = Some(n),
                    B::Ir => self.catalogo.indo = Some(String::new()),
                    B::Avanca => ir = Some(atual + 1),
                    B::Ultima => ir = Some(total),
                }
            }
            if !dica.is_empty() {
                r.dica(dica);
            }
        }
        if let Some(n) = ir {
            self.catalogo.pagina = n.clamp(1, total) - 1;
        }
    }
}

fn chave_de(item: &Item) -> String {
    format!("{}:{}", item.loja, item.objeto)
}

fn altura_na_grade(item: &Item, foto: f32) -> f32 {
    let fontes = if item.fontes.is_empty() { 0.0 } else { 24.0 };
    2.0 + foto + 8.0 + 27.0 + 24.0 + if item.linux.is_some() { 24.0 } else { 0.0 } + 25.0 + fontes + 12.0
}

/// Até três gêneros, em etiquetas; ou "Sem categorias".
fn generos(p: &egui::Painter, onde: egui::Pos2, l: f32, item: &Item) {
    if item.generos.is_empty() {
        escrever(p, onde + vec2(0.0, 8.5), Align2::LEFT_CENTER, "Sem categorias", corpo(12.0), TEXTO_FRACO);
        return;
    }
    let mut x = onde.x;
    for g in item.generos.split(", ") {
        let w = medir(p, g, corpo(11.5)).x + 20.0;
        if x + w > onde.x + l {
            break;
        }
        let q = Rect::from_min_size(pos2(x, onde.y - 2.0), vec2(w, 21.0));
        p.rect(q, 10, SUPERFICIE_3, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        escrever(p, q.center(), Align2::CENTER_CENTER, g, corpo(11.5), TEXTO_SUAVE);
        x = q.right() + 6.0;
    }
}

/// As fontes que têm o jogo. `no_meio`: várias linhas, centralizadas na altura.
fn etiquetas_das_fontes(p: &egui::Painter, lugar: Rect, item: &Item, no_meio: bool) {
    let mut lugares = Vec::new();
    let (mut x, mut linha) = (0.0, 0);
    for fonte in &item.fontes {
        let w = (medir(p, fonte, corpo(10.0)).x + 18.0).min(lugar.width());
        if x + w > lugar.width() && x > 0.0 {
            x = 0.0;
            linha += 1;
        }
        if linha > if no_meio { 2 } else { 0 } {
            break;
        }
        lugares.push((x, linha, w, fonte));
        x += w + 4.0;
    }
    let linhas = lugares.last().map_or(0, |l| l.1 + 1) as f32;
    let topo = if no_meio { lugar.center().y - (linhas * 28.0 - 4.0) / 2.0 } else { lugar.top() };
    for (x, linha, w, fonte) in lugares {
        let q = Rect::from_min_size(pos2(lugar.left() + x, topo + linha as f32 * 28.0), vec2(w, 24.0));
        p.rect(q, 6, branco(26), Stroke::new(1.0, branco(51)), StrokeKind::Inside);
        let t = compor(p, fonte, corpo(10.0), TEXTO, w - 16.0, 1);
        p.galley(q.center() - t.size() / 2.0, t, TEXTO);
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn filtro_so_leva_o_que_foi_escolhido() {
        let mut e = super::Estado::default();
        assert!(e.filtro()["releaseYear"].is_null() && e.filtro()["linuxSupport"].is_null());
        e.anos.0 = 2010;
        e.nivel = Some(1);
        assert_eq!(e.filtro()["releaseYear"], serde_json::json!({ "gte": 2010 }));
        assert_eq!((e.filtro()["linuxSupport"].as_str(), e.quantos_filtros()), (Some("great"), 2));
        e.limpar();
        assert_eq!(e.quantos_filtros(), 0);
    }
}
