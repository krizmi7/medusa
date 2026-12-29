//! Biblioteca: a lista ao lado e as capas, em quatro jeitos de ver.

use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::App;
use crate::dados::{tamanho, tempo_por_extenso, Jogo};
use crate::imagens::Foto;
use crate::motor::motor;
use crate::telas::lateral::{Janela, FAVORITOS};

const ORDENS: [&str; 5] = ["Título (A-Z)", "Jogados Recentemente", "Mais jogados", "Instalados primeiro", "Título (Z-A)"];
const VAO: f32 = 16.0;

#[derive(Clone, Copy, Default, PartialEq)]
enum Jeito {
    #[default]
    Compacta,
    Grade,
    Grande,
    Lista,
}

const JEITOS: [(Jeito, Icone, &str); 4] = [
    (Jeito::Compacta, Icone::Quadrado, "Visualização compacta"),
    (Jeito::Grade, Icone::Apps, "Visualização em grade"),
    (Jeito::Grande, Icone::Linhas, "Visualização grande"),
    (Jeito::Lista, Icone::Lista, "Lista"),
];

/// Do que a lista pronta depende.
type Feita = (Arc<Vec<Jogo>>, String, usize, Option<String>, bool, Value);

#[derive(Default)]
pub struct Estado {
    pub busca: String,
    lido: bool,
    ordem: usize,
    jeito: Jeito,
    /// Escolhendo vários jogos: os marcados.
    marcando: Option<Vec<String>>,
    /// Posições em `jogos`, refeitas só quando algo muda.
    pronta: Vec<usize>,
    feita_com: Option<Feita>,
}

/// Sem acentos nem maiúsculas, para a busca e a ordem.
pub fn simples(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// O nome provável de um jogo pelo caminho do programa. Nomes que não dizem nada dão lugar ao da pasta.
pub fn nome_do_programa(caminho: &str) -> String {
    let caminho = std::path::Path::new(caminho);
    let vago = |nome: &str| {
        let nome = simples(nome);
        nome.len() < 3 || ["game", "launcher", "start", "play", "main", "run", "setup", "bin", "win64", "win32", "x64", "x86", "binaries", "nw", "build", "release"].contains(&nome.trim_end_matches(".exe"))
    };
    let limpo = |nome: &str| nome.trim_end_matches("-Win64-Shipping").trim_end_matches("-WinGDK-Shipping").replace('_', " ").trim().to_string();
    let nome = limpo(&caminho.file_stem().unwrap_or_default().to_string_lossy());
    if !vago(&nome) {
        return nome;
    }
    let pasta = caminho.ancestors().skip(1).filter_map(|p| p.file_name()).map(|p| limpo(&p.to_string_lossy())).find(|p| !vago(p));
    pasta.unwrap_or(nome)
}

/// As letras da busca aparecem no nome, nesta ordem ("hk" acha "Hollow Knight").
fn seguidas(busca: &str, nome: &str) -> bool {
    let mut faltam = busca.chars().peekable();
    for c in nome.chars() {
        faltam.next_if_eq(&c);
    }
    faltam.peek().is_none()
}

impl App {
    fn filtrar_biblioteca(&mut self, colecao: Option<&str>) {
        let e = &self.biblioteca;
        let destravada = self.lateral.destravada;
        let ajustes = self.guardado.pegar("/colecoes");
        let igual = e.feita_com.as_ref().is_some_and(|(j, b, o, c, d, a)| Arc::ptr_eq(j, &self.jogos) && *b == e.busca && *o == e.ordem && c.as_deref() == colecao && *d == destravada && a == ajustes);
        if igual {
            return;
        }
        let busca = simples(e.busca.trim());
        let jogos = &self.jogos;
        let mut lista: Vec<usize> = (0..jogos.len())
            .filter(|i| match colecao {
                Some(FAVORITOS) => jogos[*i].favorito,
                Some(c) => jogos[*i].colecoes.iter().any(|d| d == c),
                None => !self.escondido_na_biblioteca(&jogos[*i]),
            })
            .filter(|i| busca.is_empty() || seguidas(&busca, &simples(&jogos[*i].titulo)))
            .collect();
        lista.sort_by_cached_key(|i| simples(&jogos[*i].titulo));
        match e.ordem {
            1 => lista.sort_by_key(|i| -jogos[*i].ultima),
            2 => lista.sort_by(|a, b| jogos[*b].tempo.total_cmp(&jogos[*a].tempo)),
            3 => lista.sort_by_key(|i| jogos[*i].programa.is_empty() && jogos[*i].instalado == 0.0),
            4 => lista.reverse(),
            _ => {}
        }
        let feita = (self.jogos.clone(), e.busca.clone(), e.ordem, colecao.map(String::from), destravada, ajustes.clone());
        self.biblioteca.pronta = lista;
        self.biblioteca.feita_com = Some(feita);
    }

    pub fn tela_biblioteca(&mut self, ui: &mut Ui, colecao: Option<&str>) {
        if !self.biblioteca.lido {
            self.biblioteca.lido = true;
            self.biblioteca.ordem = (self.guardado.pegar("/biblioteca/ordem").as_u64().unwrap_or(0) as usize).min(ORDENS.len() - 1);
            self.biblioteca.jeito = JEITOS[(self.guardado.pegar("/biblioteca/jeito").as_u64().unwrap_or(0) as usize).min(3)].0;
        }
        self.filtrar_biblioteca(colecao);
        let tudo = ui.max_rect();
        let lado = Rect::from_min_size(tudo.min, vec2(self.largura_da_lateral(), tudo.height()));
        self.lateral(ui, lado, None);
        let resto = Rect::from_min_max(pos2(lado.right(), tudo.top()), tudo.max);
        let mut area = ui.new_child(UiBuilder::new().max_rect(resto).id_salt("capas"));
        area.set_clip_rect(resto);
        self.capas(&mut area, colecao);
    }

    fn capas(&mut self, ui: &mut Ui, colecao: Option<&str>) {
        let area = ui.max_rect();
        if !self.jogos_prontos {
            return;
        }
        if self.jogos.is_empty() {
            vazio(&mut self.kit, ui, area, Icone::Livro, "Sua biblioteca está vazia", "Adicione jogos do catálogo ou baixe-os para começar");
            return;
        }
        let nada = self.biblioteca.pronta.is_empty() && self.biblioteca.busca.trim().is_empty();
        rolar(ui, "grade", |ui, largura| {
            self.controles(ui, largura);
            if self.biblioteca.marcando.as_ref().is_some_and(|m| !m.is_empty()) {
                ui.add_space(24.0);
                self.barra_dos_marcados(ui, largura);
            }
            ui.add_space(24.0);
            if nada && colecao.is_some() {
                let (icone, nome, texto) = if colecao == Some(FAVORITOS) {
                    (Icone::Coracao, "Nenhum jogo favorito", "Marque jogos como favoritos para mantê-los à mão aqui.")
                } else {
                    (Icone::Pasta, "Esta coleção está vazia", "Clique com o botão direito em qualquer jogo, abra Coleção e adicione-o aqui.")
                };
                let lugar = faixa(ui, largura, (area.height() - 200.0).max(260.0));
                vazio(&mut self.kit, ui, lugar, icone, nome, texto);
                return;
            }
            // As mesmas colunas da Medusa, pela largura da página.
            let a = area.width();
            let colunas = match self.biblioteca.jeito {
                Jeito::Compacta if a >= 3000.0 => 14,
                Jeito::Compacta if a >= 2600.0 => 12,
                Jeito::Compacta if a >= 2000.0 => 9,
                Jeito::Compacta if a >= 1300.0 => 7,
                Jeito::Compacta if a >= 900.0 => 5,
                Jeito::Compacta => 3,
                Jeito::Grade if a >= 3000.0 => 12,
                Jeito::Grade if a >= 2600.0 => 8,
                Jeito::Grade if a >= 2000.0 => 6,
                Jeito::Grade if a >= 1300.0 => 5,
                Jeito::Grade if a >= 900.0 => 4,
                Jeito::Grade => 2,
                Jeito::Grande if a >= 900.0 => 2,
                _ => 1,
            };
            let (vao, altura) = match self.biblioteca.jeito {
                Jeito::Lista => (8.0, 58.0),
                Jeito::Grande => (VAO, 300.0),
                j => {
                    let l = (largura - VAO * (colunas - 1) as f32) / colunas as f32;
                    (VAO, if j == Jeito::Compacta { l * 320.0 / 215.0 } else { l * 1.5 })
                }
            };
            let l = (largura - vao * (colunas - 1) as f32) / colunas as f32;
            let jogos = self.jogos.clone();
            let ordem = std::mem::take(&mut self.biblioteca.pronta);
            let linhas = ordem.len().div_ceil(colunas);
            let espaco = faixa(ui, largura, (linhas as f32 * (altura + vao) - vao).max(0.0));
            // Só as linhas que aparecem são desenhadas.
            let visivel = ui.clip_rect();
            let primeira = ((visivel.top() - espaco.top()) / (altura + vao)).floor().max(0.0) as usize;
            let ultima = (((visivel.bottom() - espaco.top()) / (altura + vao)).ceil().max(0.0) as usize).min(linhas);
            for linha in primeira..ultima {
                for coluna in 0..colunas {
                    let Some(jogo) = ordem.get(linha * colunas + coluna).and_then(|i| jogos.get(*i)) else { break };
                    let caixa = Rect::from_min_size(espaco.min + vec2(coluna as f32 * (l + vao), linha as f32 * (altura + vao)), vec2(l, altura));
                    let r = ui.interact(caixa, ui.scope_id().with(("jogo", &jogo.id)), Sense::click());
                    match self.biblioteca.jeito {
                        Jeito::Lista => self.linha_do_jogo(ui, caixa, jogo, &r),
                        Jeito::Grande => self.cartao_grande(ui, caixa, jogo, &r),
                        _ => self.cartao_do_jogo(ui, caixa, jogo, &r),
                    }
                    mao(&r, true);
                    if r.clicked() {
                        match &mut self.biblioteca.marcando {
                            Some(m) if m.contains(&jogo.id) => m.retain(|i| *i != jogo.id),
                            Some(m) => m.push(jogo.id.clone()),
                            None => self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo),
                        }
                    }
                    self.menu_do_jogo(&r, jogo);
                }
            }
            if self.biblioteca.pronta.is_empty() {
                self.biblioteca.pronta = ordem;
            }
        });
    }

    fn controles(&mut self, ui: &mut Ui, largura: f32) {
        let barra = faixa(ui, largura, 58.0);
        let p = ui.painter().clone();
        cartao(&p, barra);
        let meio = barra.center().y;
        let t = escrever(&p, barra.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, "Ordenar por", corpo(14.0), Color32::from_rgba_unmultiplied(255, 255, 255, 178));
        let caixa = Rect::from_min_size(pos2(t.right() + 8.0, meio - 20.0), vec2(200.0, 40.0));
        if let Some(ordem) = lista(&mut self.kit, ui, caixa, "ordem", &ORDENS, self.biblioteca.ordem) {
            self.biblioteca.ordem = ordem;
            self.guardar_jeito();
        }

        let mut x = barra.right() - 9.0;
        for (jeito, icone, dica) in JEITOS.into_iter().rev() {
            let b = Rect::from_min_size(pos2(x - 36.0, meio - 18.0), vec2(36.0, 36.0));
            let r = ui.interact(b, ui.scope_id().with(dica), Sense::click());
            let aqui = self.biblioteca.jeito == jeito;
            p.rect_filled(b, 6, if aqui { Color32::WHITE } else if r.hovered() { branco(20) } else { branco(10) });
            let cor = if aqui { Color32::from_black_alpha(230) } else { TEXTO };
            if icone == Icone::Linhas {
                for y in [-4.0, 4.0] {
                    p.rect_stroke(Rect::from_center_size(b.center() + vec2(0.0, y), vec2(15.0, 5.5)), 1, Stroke::new(1.5, cor), StrokeKind::Middle);
                }
            } else {
                self.kit.icone(&p, icone, b.center(), if icone == Icone::Quadrado { 10.7 } else { 16.0 }, cor);
            }
            mao(&r, true);
            if r.on_hover_text(dica).clicked() {
                self.biblioteca.jeito = jeito;
                self.guardar_jeito();
            }
            x -= 44.0;
        }

        let marcando = self.biblioteca.marcando.is_some();
        if self.botao_de_controle(ui, &mut x, meio, if marcando { Icone::Fechar } else { Icone::Tarefas }, if marcando { "Sair da seleção" } else { "Selecionar" }, marcando) {
            self.biblioteca.marcando = if marcando { None } else { Some(Vec::new()) };
        }
        if self.lateral.colecoes.iter().any(|c| self.ajustes_da_colecao(&c.id).2) {
            let destravada = self.lateral.destravada;
            let (icone, nome) = if destravada { (Icone::CadeadoAberto, "Esconder coleções bloqueadas") } else { (Icone::Cadeado, "Mostrar coleções bloqueadas") };
            if self.botao_de_controle(ui, &mut x, meio, icone, nome, false) {
                if destravada {
                    self.lateral.destravada = false;
                } else {
                    self.lateral.janela = Some(Janela::Pin(Default::default()));
                }
            }
        }
    }

    fn guardar_jeito(&mut self) {
        let jeito = JEITOS.iter().position(|j| j.0 == self.biblioteca.jeito).unwrap_or(0);
        self.guardado.por("biblioteca", json!({ "ordem": self.biblioteca.ordem, "jeito": jeito }));
    }

    fn botao_de_controle(&mut self, ui: &mut Ui, x: &mut f32, meio: f32, icone: Icone, nome: &str, ligado: bool) -> bool {
        let p = ui.painter().clone();
        let l = medir(&p, nome, corpo(12.0)).x + 58.0;
        let b = Rect::from_min_size(pos2(*x - l, meio - 17.5), vec2(l, 35.0));
        let r = ui.interact(b, ui.scope_id().with(nome), Sense::click());
        let (fundo, linha, cor) = if ligado { (VERDE, VERDE, Color32::WHITE) } else { (branco(if r.hovered() { 20 } else { 10 }), branco(20), TEXTO_SUAVE) };
        p.rect(b, 8, fundo, Stroke::new(1.0, linha), StrokeKind::Inside);
        self.kit.icone(&p, icone, b.left_center() + vec2(25.0, 0.0), 16.0, cor);
        escrever(&p, b.left_center() + vec2(41.0, 0.0), Align2::LEFT_CENTER, nome, corpo(12.0), cor);
        mao(&r, true);
        *x = b.left() - 8.0;
        r.clicked()
    }

    fn barra_dos_marcados(&mut self, ui: &mut Ui, largura: f32) {
        let marcados = self.biblioteca.marcando.clone().unwrap_or_default();
        let barra = faixa(ui, largura, 72.0);
        let p = ui.painter().clone();
        p.rect(barra, 4, branco(10), Stroke::new(1.0, branco(20)), StrokeKind::Inside);
        let texto = if marcados.len() == 1 { "1 selecionado".into() } else { format!("{} selecionados", marcados.len()) };
        escrever(&p, barra.left_center() + vec2(17.0, 0.0), Align2::LEFT_CENTER, &texto, corpo(13.0), TEXTO);
        let mut x = barra.right() - 17.0;
        let colecoes = self.lateral.colecoes.clone();
        let mut limpar = false;
        for (i, nome) in ["Limpar", "Remover da coleção", "Adicionar à coleção"].into_iter().enumerate() {
            let l = self.kit.largura_do_botao(&p, nome, false, 13.0);
            x -= l;
            let r = self.kit.botao(ui, Rect::from_min_size(pos2(x, barra.center().y - 19.0), vec2(l, 38.0)), nome, nome, None, Estilo::Contorno, i == 0 || !colecoes.is_empty());
            x -= 8.0;
            if i == 0 {
                limpar = r.clicked();
                continue;
            }
            let mut escolhida = None;
            menu(&r, 220.0, |ui, l| {
                for c in &colecoes {
                    if linha_de_menu(&mut self.kit, ui, l, Some(Icone::Pasta), &c.nome, false, TEXTO).clicked() {
                        escolhida = Some(c.id.clone());
                    }
                }
            });
            if let Some(id) = escolhida {
                for j in self.jogos.clone().iter().filter(|j| marcados.contains(&j.id) && j.colecoes.contains(&id) == (i == 1)) {
                    let mut ids = j.colecoes.clone();
                    ids.retain(|c| *c != id);
                    if i == 2 {
                        ids.push(id.clone());
                    }
                    let resposta = motor().pedir("assignGameToCollection", json!([j.loja, j.objeto, ids]));
                    self.vigiar(&resposta, "Não foi possível atualizar a coleção");
                }
                self.recado("Coleção atualizada", false);
                limpar = true;
            }
        }
        if limpar {
            self.biblioteca.marcando = Some(Vec::new());
        }
    }

    /// A marca de escolhido no canto e a borda. Devolve se está escolhendo.
    fn marca(&mut self, p: &egui::Painter, caixa: Rect, raio: u8, jogo: &Jogo) -> bool {
        let Some(marcados) = &self.biblioteca.marcando else { return false };
        let marcado = marcados.contains(&jogo.id);
        if marcado {
            p.rect_stroke(caixa, raio, Stroke::new(2.0, VERDE), StrokeKind::Inside);
        }
        let c = caixa.min + vec2(18.0, 18.0);
        p.circle(c, 9.0, if marcado { VERDE } else { Color32::from_black_alpha(120) }, Stroke::new(1.5, Color32::WHITE));
        if marcado {
            self.kit.icone(p, Icone::Visto, c, 12.0, Color32::WHITE);
        }
        true
    }

    fn cartao_do_jogo(&mut self, ui: &mut Ui, caixa: Rect, jogo: &Jogo, r: &egui::Response) {
        let perto = ui.ctx().animate_bool_with_time(r.id, r.contains_pointer(), 0.16);
        let p = ui.painter().clone();
        let caixa = caixa.expand(perto * 2.0).translate(vec2(0.0, -3.0 * perto));
        let mut sombra = sombra();
        sombra.color = Color32::from_black_alpha(128);
        p.add(sombra.as_shape(caixa, 12));
        capa_do_jogo(&mut self.kit, &p, caixa, 12, jogo);
        // Escurece embaixo, para as conquistas.
        self.escurecer(&p, caixa, 12);
        p.rect_stroke(caixa, 12, Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.38), perto)), StrokeKind::Inside);
        let deslocar = if self.marca(&p, caixa, 12, jogo) { 26.0 } else { 0.0 };
        self.etiqueta_de_tempo(&p, caixa.min + vec2(8.0 + deslocar, 8.0), jogo, false);
        self.barra_de_conquistas(&p, Rect::from_min_max(pos2(caixa.left() + 8.0, caixa.bottom() - 38.0), caixa.max - vec2(8.0, 8.0)), jogo);
    }

    fn escurecer(&mut self, p: &egui::Painter, caixa: Rect, raio: u8) {
        let meio = caixa.bottom() - caixa.height() * 0.2;
        let topo = egui::CornerRadius { nw: raio, ne: raio, sw: 0, se: 0 };
        let base = egui::CornerRadius { nw: 0, ne: 0, sw: raio, se: raio };
        let preto = Color32::from_black_alpha(178);
        self.kit.degrade_reto(p, caixa.with_max_y(meio), topo, NADA, preto, Sentido::Baixo);
        p.rect_filled(caixa.with_min_y(meio), base, preto);
    }

    fn etiqueta_de_tempo(&mut self, p: &egui::Painter, canto: egui::Pos2, jogo: &Jogo, a_direita: bool) {
        let andamento = self.andamento.as_ref().filter(|a| a.jogo == jogo.id).map(|a| a.progresso);
        let (icone, texto, cor) = if self.rodando.contains(&jogo.id) {
            (Icone::Jogar, "Jogando".to_string(), VERDE)
        } else if let Some(progresso) = andamento {
            (Icone::Baixar, format!("{:.0}%", progresso * 100.0), VERDE)
        } else {
            (if jogo.tempo_manual { Icone::AlertaCheio } else { Icone::Relogio }, tempo_por_extenso(jogo.tempo), Color32::from_rgba_unmultiplied(255, 255, 255, 204))
        };
        let l = medir(p, &texto, corpo(12.0)).x + 25.0;
        let quadro = Rect::from_min_size(if a_direita { canto - vec2(l, 0.0) } else { canto }, vec2(l, 26.0));
        p.rect(quadro, 4, Color32::from_black_alpha(120), Stroke::new(1.0, branco(38)), StrokeKind::Inside);
        let cor_do_icone = if jogo.tempo_manual && icone == Icone::AlertaCheio { Color32::from_rgb(0xff, 0xc1, 0x07) } else { cor };
        self.kit.icone(p, icone, quadro.left_center() + vec2(10.5, 0.0), 11.0, cor_do_icone);
        escrever(p, quadro.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, &texto, corpo(12.0), cor);
    }

    fn barra_de_conquistas(&mut self, p: &egui::Painter, lugar: Rect, jogo: &Jogo) {
        let (ganhas, total) = jogo.conquistas;
        if total == 0 {
            return;
        }
        let parte = (ganhas as f32 / total as f32).min(1.0);
        self.kit.icone(p, Icone::Trofeu, lugar.min + vec2(6.5, 9.0), 13.0, Color32::WHITE);
        escrever(p, lugar.min + vec2(21.0, 9.0), Align2::LEFT_CENTER, &format!("{ganhas} / {total}"), corpo(14.0), TEXTO);
        escrever(p, lugar.right_top() + vec2(0.0, 9.0), Align2::RIGHT_CENTER, &format!("{:.0}%", parte * 100.0), corpo(14.0), TEXTO);
        let trilho = Rect::from_min_max(pos2(lugar.left(), lugar.bottom() - 4.0), lugar.max);
        p.rect_filled(trilho, 2, branco(38));
        p.rect_filled(trilho.with_max_x(trilho.left() + trilho.width() * parte), 2, TEXTO);
    }

    fn cartao_grande(&mut self, ui: &mut Ui, caixa: Rect, jogo: &Jogo, r: &egui::Response) {
        let perto = ui.ctx().animate_bool_with_time(r.id, r.contains_pointer(), 0.16);
        let p = ui.painter().clone();
        let caixa = caixa.expand(perto * 2.0).translate(vec2(0.0, -3.0 * perto));
        let mostrou = [&jogo.heroi, &jogo.larga, &jogo.icone].into_iter().any(|o| self.kit.foto(&p, caixa, 12, o));
        if !mostrou {
            let (escura, fim, _) = cores_do_nome(&jogo.titulo);
            self.kit.degrade(&p, caixa, 12, escura, fim, Sentido::Baixo);
        }
        self.escurecer(&p, caixa, 12);
        p.rect_stroke(caixa, 12, Stroke::new(1.0, misturar(LINHA, com(VERDE, 0.38), perto)), StrokeKind::Inside);
        let marcando = self.marca(&p, caixa, 12, jogo);
        self.etiqueta_de_tempo(&p, caixa.right_top() + vec2(-12.0, 12.0), jogo, true);

        // Quanto ocupa no disco: o instalador e o jogo instalado.
        let maior = jogo.instalador.max(jogo.instalado);
        if maior > 0.0 {
            let mut barras = [(Icone::Baixar, jogo.instalador, "Tamanho do instalador"), (Icone::Disco, jogo.instalado, "Tamanho instalado no disco")];
            barras.sort_by(|a, b| b.1.total_cmp(&a.1));
            let barras: Vec<_> = barras.into_iter().filter(|b| b.1 > 0.0).collect();
            let maior_texto = barras.iter().map(|b| (b.1 / maior * 80.0) as f32 + medir(&p, &tamanho(b.1), medio(12.0)).x).fold(0.0, f32::max);
            let quadro = Rect::from_min_size(caixa.min + vec2(12.0 + if marcando { 24.0 } else { 0.0 }, 12.0), vec2(maior_texto + 49.0, 14.0 + 17.0 * barras.len() as f32 + 4.0 * (barras.len() - 1) as f32));
            p.rect(quadro, 4, Color32::from_black_alpha(120), Stroke::new(1.0, branco(38)), StrokeKind::Inside);
            for (n, (icone, bytes, dica)) in barras.into_iter().enumerate() {
                let y = quadro.top() + 15.5 + n as f32 * 21.0;
                self.kit.icone(&p, icone, pos2(quadro.left() + 18.5, y), 11.0, TEXTO);
                let barra = Rect::from_min_size(pos2(quadro.left() + 30.0, y - 2.0), vec2((bytes / maior * 80.0) as f32, 4.0));
                self.kit.degrade(&p, barra, 2, branco(128), branco(204), Sentido::Direita);
                escrever(&p, pos2(barra.right() + 6.0, y), Align2::LEFT_CENTER, &tamanho(bytes), medio(12.0), TEXTO);
                ui.interact(Rect::from_min_max(pos2(quadro.left(), y - 10.0), pos2(quadro.right(), y + 10.0)), ui.scope_id().with((dica, &jogo.id)), Sense::hover()).on_hover_text(dica);
            }
        }

        let meio = Rect::from_center_size(pos2(caixa.left() + 12.0 + 200.0, caixa.center().y), vec2(400.0, 120.0));
        let logo = if jogo.logo.is_empty() { Foto::Falhou } else { self.kit.logo(&p, meio, Align2::LEFT_CENTER, &jogo.logo) };
        if matches!(logo, Foto::Falhou) {
            let nome = compor(&p, &jogo.titulo, titulo_forte(28.0), TEXTO, caixa.width() - 24.0, 2);
            p.galley(pos2(caixa.left() + 12.0, caixa.center().y - nome.size().y / 2.0), nome, TEXTO);
        }
        self.barra_de_conquistas(&p, Rect::from_min_max(pos2(caixa.left() + 12.0, caixa.bottom() - 40.0), caixa.max - vec2(12.0, 12.0)), jogo);
    }

    fn linha_do_jogo(&mut self, ui: &mut Ui, caixa: Rect, jogo: &Jogo, r: &egui::Response) {
        let p = ui.painter().clone();
        let marcado = self.biblioteca.marcando.as_ref().map(|m| m.contains(&jogo.id));
        let linha = if r.hovered() || marcado == Some(true) { com(VERDE, 0.38) } else { LINHA };
        p.rect(caixa, 12, SUPERFICIE, Stroke::new(1.0, linha), StrokeKind::Inside);
        let mut x = caixa.left() + 9.0;
        if let Some(marcado) = marcado {
            self.kit.icone(&p, if marcado { Icone::VistoCheio } else { Icone::Circulo }, pos2(x + 9.0, caixa.center().y), 18.0, VERDE);
            x += 34.0;
        }
        let quadro = Rect::from_min_size(pos2(x, caixa.top() + 9.0), vec2(40.0, 40.0));
        capa(&mut self.kit, &p, quadro, 6, &jogo.titulo, &[&jogo.icone], "");
        x = quadro.right() + 16.0;
        caber(&p, pos2(x, caixa.top() + 9.0), &jogo.titulo, medio(14.0), TEXTO_SUAVE, caixa.right() - x - 16.0, 1);
        let y = caixa.top() + 40.0;
        self.kit.icone(&p, Icone::Relogio, pos2(x + 6.0, y), 12.0, TEXTO);
        let t = escrever(&p, pos2(x + 16.0, y), Align2::LEFT_CENTER, &tempo_por_extenso(jogo.tempo), corpo(12.0), TEXTO);
        let (ganhas, total) = jogo.conquistas;
        if total > 0 {
            self.kit.icone(&p, Icone::Trofeu, pos2(t.right() + 22.0, y), 12.0, TEXTO);
            escrever(&p, pos2(t.right() + 32.0, y), Align2::LEFT_CENTER, &format!("{ganhas} / {total}"), corpo(12.0), TEXTO);
        }
    }
}

/// A capa vertical de um jogo da biblioteca. Sem ela, a imagem larga ou o ícone sobre um fundo desfocado, sem esticar.
pub fn capa_do_jogo(kit: &mut Kit, p: &egui::Painter, lugar: Rect, raio: u8, jogo: &Jogo) {
    if !p.clip_rect().intersects(lugar) {
        return;
    }
    let falhou = |kit: &mut Kit, origem: &str, medida: Vec2| origem.is_empty() || matches!(kit.imagens.pegar(&kit.tela.clone(), origem, medida), Foto::Falhou);
    let nome_embaixo = |p: &egui::Painter, y: f32| {
        let nome = compor(p, &jogo.titulo, negrito(13.0), Color32::from_rgba_unmultiplied(255, 255, 255, 230), lugar.width() * 0.86, 2);
        let mut centro = nome;
        // Duas linhas: cada uma no meio.
        if centro.rows.len() > 1 {
            let mut trabalho = egui::text::LayoutJob::simple(jogo.titulo.clone(), negrito(13.0), TEXTO, lugar.width() * 0.86);
            trabalho.halign = egui::Align::Center;
            trabalho.wrap.max_rows = 2;
            centro = p.layout_job(trabalho);
            p.galley(pos2(lugar.center().x, y), centro, TEXTO);
        } else {
            p.galley(pos2(lugar.center().x - centro.size().x / 2.0, y), centro, TEXTO);
        }
    };
    if !falhou(kit, &jogo.capa, lugar.size()) {
        if jogo.capa_escolhida {
            // A imagem que a pessoa escolheu aparece inteira.
            kit.foto_borrada(p, lugar, raio, &jogo.capa, 0.55);
            kit.logo(p, lugar, Align2::CENTER_CENTER, &jogo.capa);
        } else if !kit.foto(p, lugar, raio, &jogo.capa) {
            p.rect_filled(lugar, raio, SUPERFICIE_2);
        }
        return;
    }
    let deitada = vec2(lugar.width() * 0.88, lugar.height() * 0.46);
    if !falhou(kit, &jogo.larga, deitada) {
        kit.foto_borrada(p, lugar, raio, &jogo.larga, 0.55);
        let meio = Rect::from_center_size(lugar.center() - vec2(0.0, 14.0), deitada);
        kit.logo(p, meio, Align2::CENTER_CENTER, &jogo.larga);
        nome_embaixo(p, meio.center().y + deitada.x * 0.24 + 10.0);
        return;
    }
    if !falhou(kit, &jogo.icone, Vec2::splat(64.0)) {
        kit.foto_borrada(p, lugar, raio, &jogo.icone, 0.55);
        let quadro = Rect::from_center_size(lugar.center() - vec2(0.0, 15.0), Vec2::splat(64.0));
        kit.foto(p, quadro, 14, &jogo.icone);
        nome_embaixo(p, quadro.bottom() + 12.0);
        return;
    }
    capa(kit, p, lugar, raio, &jogo.titulo, &[], "");
}

#[cfg(test)]
mod testes {
    #[test]
    fn nomes_de_programas() {
        assert_eq!(super::nome_do_programa("/jogos/Hollow Knight/hollow_knight.exe"), "hollow knight");
        assert_eq!(super::nome_do_programa("/jogos/Black Souls/Game.exe"), "Black Souls");
        assert_eq!(super::nome_do_programa("/jogos/Tekken 8/Binaries/Win64/Polaris-Win64-Shipping.exe"), "Polaris");
    }

    #[test]
    fn busca_sem_acentos() {
        assert_eq!(super::simples("Ação É JÁ"), "acao e ja");
        assert!(super::seguidas("hk", "hollow knight"));
        assert!(!super::seguidas("kx", "hollow knight"));
    }
}
