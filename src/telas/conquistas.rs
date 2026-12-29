//! Conquistas: a página com todos os jogos e a lista de um jogo só.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota};
use crate::dados::{data_curta, dia, mes_e_ano, milhares, tempo_registrado};
use crate::imagens::Foto;
use crate::motor::{motor, Resposta};
use crate::telas::biblioteca::simples;

#[derive(Clone, Default)]
pub struct Conquista {
    pub nome: String,
    pub descricao: String,
    pub icone: String,
    pub ganha: bool,
    /// Escondida até ser ganha.
    pub oculta: bool,
    /// Segundos.
    pub quando: i64,
    pub origem: String,
    pub jogadores: Option<f32>,
    pub progresso: Option<(f64, f64)>,
}

#[derive(Default)]
pub struct Estado {
    filtro: usize,
    ordem: usize,
    busca: String,
}

/// De onde veio a prova. São diferentes na tela de propósito.
pub fn origem(qual: &str) -> Option<(&'static str, &'static str)> {
    Some(match qual {
        "medusa-local" => ("Local da Medusa", "Comprovada pelo save ou avisada pelo próprio jogo."),
        "goldberg" => ("Goldberg", "Registrada pelo emulador Goldberg. Não vai para a sua conta Steam."),
        "emulador" => ("Emulador", "Lida do arquivo de um emulador. Não vai para a sua conta Steam."),
        "steam-importado" => ("Steam", "Cópia do que a Steam guarda no PC."),
        _ => return None,
    })
}

/// Etiqueta de onde veio a conquista. Devolve o lugar dela.
pub fn etiqueta_de_origem(p: &egui::Painter, canto: egui::Pos2, texto: &str, tamanho: f32) -> Rect {
    let medida = medir(p, texto, corpo(tamanho));
    let caixa = Rect::from_min_size(canto, medida + vec2(14.0, 4.0));
    p.rect(caixa, 12, NADA, Stroke::new(1.0, branco(46)), StrokeKind::Inside);
    escrever(p, caixa.center(), Align2::CENTER_CENTER, texto, corpo(tamanho), Color32::from_rgba_unmultiplied(255, 255, 255, 153));
    caixa
}

// ---- todas ---------------------------------------------------------------------------------------

/// Da mais rara à mais comum: (código, nome, cor, o que quer dizer).
const RARIDADES: [(&str, &str, Color32, &str); 7] = [
    ("mitica", "Mítica", Color32::from_rgb(0xff, 0x6b, 0x9a), "menos de 1% dos jogadores"),
    ("lendaria", "Lendária", Color32::from_rgb(0xff, 0xbf, 0x5c), "de 1% a 3%"),
    ("epica", "Épica", Color32::from_rgb(0xb8, 0x8b, 0xff), "de 3% a 10%"),
    ("rara", "Rara", Color32::from_rgb(0x5f, 0xb0, 0xff), "de 10% a 25%"),
    ("incomum", "Incomum", Color32::from_rgb(0x7f, 0xd6, 0xa8), "de 25% a 50%"),
    ("comum", "Comum", Color32::from_rgb(0x9f, 0xb0, 0xaa), "mais de 50%"),
    ("desconhecida", "Sem dados", Color32::from_rgb(0x6f, 0x7d, 0x78), "sem % pública"),
];

#[derive(Clone, Default)]
pub struct Uma {
    /// Posição do jogo em `jogos`.
    pub jogo: usize,
    pub nome: String,
    pub descricao: String,
    pub icone: String,
    /// Milissegundos; 0 enquanto falta.
    pub quando: i64,
    porcento: Option<f32>,
    raridade: usize,
    xp: Option<(u64, bool)>,
    oculta: bool,
    procurar: String,
}

#[derive(Clone, Default)]
pub struct DoJogo {
    pub id: String,
    pub loja: String,
    pub objeto: String,
    pub titulo: String,
    pub total: u32,
    pub ganhas: u32,
    xp: u64,
    pub origens: Vec<String>,
}

#[derive(Default)]
pub struct Geral {
    pedido: Option<Resposta>,
    pedido_progresso: Option<Resposta>,
    chegou: bool,
    pub jogos: Vec<DoJogo>,
    pub ganhas: Vec<Uma>,
    faltam: Vec<Uma>,
    progresso: Value,
    parte: usize,
    busca: String,
    limite: usize,
}

impl Geral {
    pub fn atualizar(&mut self) {
        self.pedido = Some(motor().api("get", "/local/achievements/overview", json!({})));
        self.pedido_progresso = Some(motor().api("get", "/local/progression", json!({})));
        self.limite = self.limite.max(60);
    }

    pub fn receber(&mut self) {
        if let Some(v) = self.pedido_progresso.as_ref().and_then(Resposta::valor).cloned() {
            self.progresso = v;
            self.pedido_progresso = None;
        }
        let Some(resultado) = self.pedido.as_ref().and_then(Resposta::chegou).cloned() else { return };
        self.pedido = None;
        self.chegou = true;
        let v = resultado.unwrap_or(Value::Null);
        let t = |v: &Value| v.as_str().unwrap_or("").to_string();
        self.jogos.clear();
        let mut todas = Vec::new();
        for (i, j) in v.as_array().into_iter().flatten().enumerate() {
            let titulo = t(&j["title"]);
            for c in j["achievements"].as_array().into_iter().flatten() {
                let nome = t(&c["displayName"]);
                todas.push(Uma {
                    jogo: i,
                    procurar: simples(&format!("{titulo}\n{nome}")),
                    nome,
                    descricao: t(&c["description"]),
                    icone: t(&c["icon"]),
                    quando: c["unlockTime"].as_f64().unwrap_or(0.0) as i64,
                    porcento: c["percent"].as_f64().map(|n| n as f32),
                    raridade: RARIDADES.iter().position(|r| c["tier"] == r.0).unwrap_or(6),
                    xp: c["xp"].as_f64().map(|n| (n as u64, c["xpSource"] == "estimado")),
                    oculta: c["hidden"].as_bool().unwrap_or(false),
                });
            }
            self.jogos.push(DoJogo {
                id: t(&j["key"]),
                loja: t(&j["shop"]),
                objeto: t(&j["objectId"]),
                titulo,
                total: j["total"].as_u64().unwrap_or(0) as u32,
                ganhas: j["unlocked"].as_u64().unwrap_or(0) as u32,
                xp: j["xp"].as_f64().unwrap_or(0.0) as u64,
                origens: j["origins"].as_array().map(|l| l.iter().map(t).collect()).unwrap_or_default(),
            });
        }
        (self.ganhas, self.faltam) = todas.into_iter().partition(|c| c.quando > 0);
        self.ganhas.sort_by_key(|c| -c.quando);
        self.faltam.sort_by(|a, b| b.porcento.unwrap_or(-1.0).total_cmp(&a.porcento.unwrap_or(-1.0)));
    }
}

fn porcento(valor: f32) -> String {
    if valor < 1.0 { format!("{valor:.1}%").replace('.', ",") } else { format!("{valor:.0}%") }
}

/// Uma casa depois da vírgula: "27,5%".
fn porcento_exato(valor: f32) -> String {
    format!("{valor:.1}%").replace('.', ",")
}

/// Colunas de pelo menos `menor` que cabem na largura: (quantas, largura de cada uma).
pub fn colunas(l: f32, menor: f32, vao: f32) -> (usize, f32) {
    let n = ((l + vao) / (menor + vao)).floor().max(1.0);
    (n as usize, (l - vao * (n - 1.0)) / n)
}

impl App {
    pub fn tela_conquistas(&mut self, ui: &mut Ui) {
        if self.entrou {
            self.geral.atualizar();
        }
        self.geral.receber();
        let g = std::mem::take(&mut self.geral);
        // Coleções trancadas continuam escondidas.
        let escondidos: Vec<bool> = g
            .jogos
            .iter()
            .map(|j| self.jogos.iter().find(|m| m.id == j.id).is_some_and(|m| m.colecoes.iter().any(|c| self.ajustes_da_colecao(c).2 && !self.lateral.destravada)))
            .collect();
        self.geral = g;
        rolar(ui, "conquistas", |ui, l| {
            self.topo_das_conquistas(ui, l, &escondidos);
            ui.add_space(16.0);
            let visiveis = escondidos.iter().filter(|e| !**e).count();
            self.abas_das_conquistas(ui, l, visiveis, &escondidos);
            ui.add_space(16.0);
            if !self.geral.chegou {
                let q = faixa(ui, l, 120.0);
                crate::app::girar(ui.ctx(), ui.painter(), q.center(), 13.0);
                return;
            }
            if visiveis == 0 {
                let q = faixa(ui, l, 260.0);
                vazio(&mut self.kit, ui, q, Icone::Trofeu, "Nenhuma conquista ainda", "As conquistas aparecem aqui quando um jogo da biblioteca tiver conquistas registradas.");
                return;
            }
            match self.geral.parte {
                0 => self.conquistas_por_jogo(ui, l, &escondidos),
                1 => self.conquistas_por_raridade(ui, l, &escondidos),
                2 => self.conquistas_recentes(ui, l, &escondidos),
                3 => self.conquistas_que_faltam(ui, l, &escondidos),
                _ => self.conquistas_do_perfil(ui, l),
            }
        });
    }

    fn topo_das_conquistas(&mut self, ui: &mut Ui, l: f32, escondidos: &[bool]) {
        let g = &self.geral;
        let jogos = || g.jogos.iter().zip(escondidos).filter(|(_, e)| !**e).map(|(j, _)| j);
        let (total, feitas) = (jogos().map(|j| j.total).sum::<u32>(), jogos().map(|j| j.ganhas).sum::<u32>());
        let (quantos, com_progresso) = (jogos().count(), jogos().filter(|j| j.ganhas > 0).count());
        let rara = g.ganhas.iter().filter(|c| !escondidos[c.jogo] && c.porcento.is_some()).min_by(|a, b| a.porcento.unwrap().total_cmp(&b.porcento.unwrap())).cloned();
        let titulo_da_rara = rara.as_ref().map(|c| g.jogos[c.jogo].titulo.clone()).unwrap_or_default();
        let progresso = g.progresso.clone();
        let parte = if total > 0 { feitas as f32 / total as f32 } else { 0.0 };

        let q = faixa(ui, l, 112.0);
        let p = ui.painter().clone();
        p.rect_filled(q, 16, SUPERFICIE);
        self.kit.degrade(&p, q.with_max_x(q.left() + 520.0f32.min(l * 0.5)), 16, com(VERDE, 0.09), NADA, Sentido::Direita);
        p.rect_stroke(q, 16, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let quadro = Rect::from_center_size(q.left_center() + vec2(48.0, 0.0), vec2(46.0, 46.0));
        p.rect(quadro, 12, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.25)), StrokeKind::Inside);
        self.kit.icone(&p, Icone::Trofeu, quadro.center(), 24.0, VERDE);
        escrever(&p, pos2(quadro.right() + 16.0, q.center().y - 12.0), Align2::LEFT_CENTER, "Conquistas", titulo(24.0), TEXTO);
        let texto = format!("{feitas} de {total} desbloqueadas em {quantos} {}", if quantos == 1 { "jogo" } else { "jogos" });
        escrever(&p, pos2(quadro.right() + 16.0, q.center().y + 18.0), Align2::LEFT_CENTER, &texto, corpo(13.0), TEXTO_FRACO);

        let n = |c: &str| progresso[c].as_f64();
        let mut x = q.right() - 25.0;
        if progresso.is_object() {
            let (xp, nivel) = (n("total").unwrap_or(0.0), progresso["level"].as_u64().unwrap_or(0));
            let comeco = n("levelStart").unwrap_or(xp - n("xpInLevel").unwrap_or(0.0));
            let proximo = n("nextLevelAt").unwrap_or(comeco + n("xpForNext").unwrap_or(1.0));
            x -= 200.0;
            let t = escrever(&p, pos2(x, q.top() + 33.0), Align2::LEFT_CENTER, "Nível", corpo(13.0), TEXTO_SUAVE);
            escrever(&p, pos2(t.right() + 5.0, q.top() + 32.0), Align2::LEFT_CENTER, &nivel.to_string(), titulo(18.0), TEXTO);
            let trilho = Rect::from_min_size(pos2(x, q.top() + 49.0), vec2(200.0, 6.0));
            p.rect_filled(trilho, 3, SUPERFICIE_3);
            let quanto = (((xp - comeco) / (proximo - comeco).max(1.0)) as f32).clamp(0.0, 1.0);
            self.kit.degrade_reto(&p, trilho.with_max_x(trilho.left() + (200.0 * quanto).max(2.0)), 3, VERDE, VERDE_FORTE, Sentido::Direita);
            let texto = format!("{} / {} XP · faltam {} para o nível {}", milhares(xp as u64), milhares(proximo as u64), milhares((proximo - xp).max(0.0) as u64), nivel + 1);
            caber(&p, pos2(x, q.top() + 61.0), &texto, corpo(11.5), TEXTO_FRACO, 200.0, 2);
            x -= 20.0;
        }
        anel(&p, pos2(x - 32.0, q.center().y), 32.0, 6.0, parte);
        escrever(&p, pos2(x - 32.0, q.center().y), Align2::CENTER_CENTER, &format!("{:.0}%", parte * 100.0), titulo(15.0), TEXTO);
        ui.add_space(16.0);

        // Números.
        let linha = faixa(ui, l, 104.0);
        let w = (l - 36.0) / 5.0;
        let platinas = progresso["platinums"].as_u64().unwrap_or(0);
        for (i, (icone, valor, resto, nome)) in [
            (Icone::Trofeu, feitas.to_string(), format!(" / {total}"), "Conquistas"),
            (Icone::Pilha, com_progresso.to_string(), String::new(), "Jogos com progresso"),
            (Icone::EstrelaCheia, platinas.to_string(), String::new(), "Platinados"),
        ]
        .into_iter()
        .enumerate()
        {
            let c = Rect::from_min_size(linha.min + vec2(i as f32 * (w + 12.0), 0.0), vec2(w, 104.0));
            cartao(&p, c);
            self.kit.icone(&p, icone, c.min + vec2(26.0, 24.0), 18.0, VERDE);
            let t = escrever(&p, c.min + vec2(17.0, 55.0), Align2::LEFT_CENTER, &valor, titulo(22.0), TEXTO);
            escrever(&p, pos2(t.right(), t.bottom() - 4.0), Align2::LEFT_BOTTOM, &resto, titulo(14.0), TEXTO_FRACO);
            escrever(&p, c.min + vec2(17.0, 81.0), Align2::LEFT_CENTER, nome, corpo(12.0), TEXTO_FRACO);
        }
        let c = Rect::from_min_max(linha.min + vec2(3.0 * (w + 12.0), 0.0), linha.max);
        cartao(&p, c);
        self.kit.icone(&p, Icone::Raio, c.min + vec2(26.0, 24.0), 18.0, VERDE);
        match rara {
            Some(r) => {
                caber(&p, c.min + vec2(17.0, 41.0), &r.nome, titulo(17.0), TEXTO, c.width() - 34.0, 1);
                let texto = format!("Mais rara · {} dos jogadores · {}", porcento(r.porcento.unwrap_or(0.0)), titulo_da_rara);
                caber(&p, c.min + vec2(17.0, 66.0), &texto, corpo(12.0), TEXTO_FRACO, c.width() - 34.0, 1);
                ui.interact(c, ui.scope_id().with("rara"), Sense::hover()).on_hover_text(&r.descricao);
            }
            None => {
                escrever(&p, c.min + vec2(17.0, 55.0), Align2::LEFT_CENTER, "—", titulo(22.0), TEXTO);
                escrever(&p, c.min + vec2(17.0, 81.0), Align2::LEFT_CENTER, "Mais rara", corpo(12.0), TEXTO_FRACO);
            }
        }
    }

    fn abas_das_conquistas(&mut self, ui: &mut Ui, l: f32, jogos: usize, escondidos: &[bool]) {
        let linha = faixa(ui, l, 49.0);
        let p = ui.painter().clone();
        p.hline(linha.x_range(), linha.bottom() - 0.5, Stroke::new(1.0, LINHA));
        let conta = |lista: &[Uma]| lista.iter().filter(|c| !escondidos[c.jogo]).count();
        let (ganhas, faltam) = (conta(&self.geral.ganhas), conta(&self.geral.faltam));
        let mut x = linha.left();
        for (i, (icone, nome, quantas)) in [
            (Icone::Pilha, "Jogos", Some(jogos)),
            (Icone::Raio, "Raridade", None),
            (Icone::Relogio, "Recentes", Some(ganhas)),
            (Icone::Cadeado, "Faltando", Some(faltam)),
            (Icone::Pessoa, "Perfil", None),
        ]
        .into_iter()
        .enumerate()
        {
            let aqui = self.geral.parte == i;
            let conta = quantas.map(|n| n.to_string());
            let l_conta = conta.as_ref().map_or(0.0, |c| medir(&p, c, forte(11.0)).x + 14.0 + 7.0);
            let l_nome = medir(&p, nome, forte(13.0)).x;
            let caixa = Rect::from_min_size(pos2(x, linha.top()), vec2(50.0 + l_nome + l_conta, 36.0));
            let r = ui.interact(caixa, ui.scope_id().with(nome), Sense::click());
            if aqui {
                p.rect(caixa, 10, com(VERDE, 0.12), Stroke::new(1.0, com(VERDE, 0.38)), StrokeKind::Inside);
            } else if r.hovered() {
                p.rect_filled(caixa, 10, SUPERFICIE_2);
            }
            let cor = if aqui { VERDE_FORTE } else if r.hovered() { TEXTO } else { TEXTO_SUAVE };
            self.kit.icone(&p, icone, caixa.left_center() + vec2(21.5, 0.0), 15.0, cor);
            escrever(&p, caixa.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, nome, forte(13.0), cor);
            if let Some(c) = conta {
                let e = Rect::from_min_size(pos2(caixa.left() + 43.0 + l_nome, caixa.center().y - 9.0), vec2(l_conta - 7.0, 18.0));
                p.rect_filled(e, 9, if aqui { com(VERDE, 0.14) } else { branco(15) });
                escrever(&p, e.center(), Align2::CENTER_CENTER, &c, forte(11.0), if aqui { VERDE_FORTE } else { TEXTO_FRACO });
            }
            mao(&r, true);
            if r.clicked() {
                self.geral.parte = i;
                self.geral.limite = 60;
            }
            x = caixa.right() + 4.0;
        }
        if self.geral.parte != 4 {
            let campo = Rect::from_min_size(pos2(linha.right() - 260.0, linha.top()), vec2(260.0, 36.0));
            campo_redondo(&mut self.kit, ui, campo, "busca-conquistas", &mut self.geral.busca, "Buscar jogo ou conquista");
        }
    }

    fn conquistas_por_jogo(&mut self, ui: &mut Ui, l: f32, escondidos: &[bool]) {
        let busca = simples(self.geral.busca.trim());
        let lista: Vec<(usize, DoJogo)> = self
            .geral
            .jogos
            .iter()
            .enumerate()
            .filter(|(i, j)| !escondidos[*i] && (busca.is_empty() || simples(&j.titulo).contains(&busca)))
            .map(|(i, j)| (i, j.clone()))
            .collect();
        if lista.is_empty() {
            return nada_encontrado(ui, l);
        }
        let (n, w) = colunas(l, 330.0, 12.0);
        const A: f32 = 129.0;
        let espaco = faixa(ui, l, lista.len().div_ceil(n) as f32 * (A + 12.0) - 12.0);
        let p = ui.painter().clone();
        for (k, (i, j)) in lista.into_iter().enumerate() {
            let c = Rect::from_min_size(espaco.min + vec2((k % n) as f32 * (w + 12.0), (k / n) as f32 * (A + 12.0)), vec2(w, A));
            if !p.clip_rect().intersects(c) {
                continue;
            }
            let r = ui.interact(c, ui.scope_id().with(("jogo", &j.id)), Sense::click());
            let c = if r.hovered() { c.translate(vec2(0.0, -1.0)) } else { c };
            p.rect(c, 14, if r.hovered() { SUPERFICIE_2 } else { SUPERFICIE }, Stroke::new(1.0, if r.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
            let meu = self.jogos.iter().find(|m| m.id == j.id).cloned();
            let arte = Rect::from_min_size(c.min + vec2(11.0, 11.0), vec2(132.0, 88.0));
            p.rect_filled(arte, 10, Color32::from_rgb(0x0c, 0x10, 0x0f));
            let mostrou = meu.as_ref().is_some_and(|m| [&m.larga, &m.heroi, &m.capa].into_iter().any(|o| self.kit.foto(&p, arte, 10, o)));
            if !mostrou {
                self.kit.icone(&p, Icone::Trofeu, arte.center(), 24.0, TEXTO_FRACO);
            }
            if j.total > 0 && j.ganhas == j.total {
                let e = Rect::from_min_size(pos2(arte.left() + 6.0, arte.bottom() - 25.0), vec2(82.0, 19.0));
                p.rect_filled(e, 10, Color32::from_rgb(0xd9, 0xe4, 0xf0));
                self.kit.icone(&p, Icone::EstrelaCheia, e.left_center() + vec2(13.0, 0.0), 12.0, Color32::from_rgb(0x0c, 0x10, 0x0f));
                escrever(&p, e.left_center() + vec2(23.0, 0.0), Align2::LEFT_CENTER, "Platinado", negrito(10.5), Color32::from_rgb(0x0c, 0x10, 0x0f));
            }
            let x = arte.right() + 14.0;
            let largura = c.right() - 11.0 - x;
            caber(&p, pos2(x, c.top() + 11.0), &j.titulo, titulo(14.5), TEXTO, largura, 1);
            let mut y = c.top() + 36.0;
            if !j.origens.is_empty() {
                let mut xx = x;
                for o in &j.origens {
                    if let Some((nome, dica)) = origem(o) {
                        let e = etiqueta_de_origem(&p, pos2(xx, y), nome, 10.0);
                        ui.interact(e, ui.scope_id().with((&j.id, o)), Sense::hover()).on_hover_text(dica);
                        xx = e.right() + 4.0;
                    }
                }
                y += 24.0;
            }
            let parte = if j.total > 0 { j.ganhas as f32 / j.total as f32 } else { 0.0 };
            let t = escrever(&p, pos2(x, y), Align2::LEFT_TOP, &format!("{} / {}", j.ganhas, j.total), forte(13.0), TEXTO);
            let mut resto = format!(" · {:.0}%", parte * 100.0);
            if j.xp > 0 {
                resto += &format!(" · {} XP", milhares(j.xp));
            }
            escrever(&p, pos2(t.right(), t.center().y), Align2::LEFT_CENTER, &resto, corpo(11.5), TEXTO_FRACO);
            let trilho = Rect::from_min_size(pos2(x, y + 23.0), vec2(largura, 6.0));
            p.rect_filled(trilho, 3, SUPERFICIE_3);
            if parte > 0.0 {
                self.kit.degrade_reto(&p, trilho.with_max_x(x + largura * parte), 3, VERDE, VERDE_FORTE, Sentido::Direita);
            }
            let base = c.bottom() - 11.0;
            let ultimas: Vec<String> = self.geral.ganhas.iter().filter(|c| c.jogo == i).take(5).map(|c| c.icone.clone()).collect();
            for (k, icone) in ultimas.into_iter().enumerate() {
                let q = Rect::from_min_size(pos2(x + k as f32 * 28.0, base - 24.0), vec2(24.0, 24.0));
                self.icone_de_conquista(&p, q, 5, &icone, false);
            }
            if let Some(m) = &meu {
                escrever(&p, pos2(c.right() - 11.0, base - if j.ganhas > 0 { 12.0 } else { 8.0 }), Align2::RIGHT_CENTER, &tempo_registrado(m.tempo), corpo(11.5), TEXTO_FRACO);
            }
            mao(&r, true);
            if r.clicked() {
                self.ir(Rota::ConquistasDoJogo { loja: j.loja, objeto: j.objeto, titulo: j.titulo });
            }
        }
    }

    /// As que combinam com a busca. O nome de uma secreta que falta não aparece nem na busca.
    fn procurar_conquistas(&self, ganhas: bool, escondidos: &[bool]) -> Vec<Uma> {
        let busca = simples(self.geral.busca.trim());
        let lista = if ganhas { &self.geral.ganhas } else { &self.geral.faltam };
        lista
            .iter()
            .filter(|c| {
                let procurar = if c.oculta && c.quando == 0 { c.procurar.split('\n').next().unwrap_or("") } else { &c.procurar };
                !escondidos[c.jogo] && (busca.is_empty() || procurar.contains(&busca))
            })
            .cloned()
            .collect()
    }

    fn conquistas_por_raridade(&mut self, ui: &mut Ui, l: f32, escondidos: &[bool]) {
        let conta = |lista: &[Uma], r: usize| lista.iter().filter(|c| c.raridade == r && !escondidos[c.jogo]).count();
        let grupos: Vec<(usize, usize, usize)> = (0..RARIDADES.len())
            .map(|r| {
                let feitas = conta(&self.geral.ganhas, r);
                (r, feitas, feitas + conta(&self.geral.faltam, r))
            })
            .filter(|g| g.2 > 0)
            .collect();
        resumo_de_raridades(ui, l, &grupos.iter().map(|(r, f, t)| (*r, format!("{f}/{t}"))).collect::<Vec<_>>());
        let achadas = self.procurar_conquistas(true, escondidos);
        if achadas.is_empty() {
            return nada_encontrado(ui, l);
        }
        for (r, _, total) in grupos {
            let lista: Vec<Uma> = achadas.iter().filter(|c| c.raridade == r).cloned().collect();
            if lista.is_empty() {
                continue;
            }
            ui.add_space(22.0);
            let (_, nome, cor, dica) = RARIDADES[r];
            titulo_do_grupo(ui, l, Some(cor), nome, dica, &format!("{} de {total}", lista.len()));
            self.ladrilhos(ui, l, &lista);
        }
    }

    fn conquistas_recentes(&mut self, ui: &mut Ui, l: f32, escondidos: &[bool]) {
        let achadas = self.procurar_conquistas(true, escondidos);
        if achadas.is_empty() {
            return nada_encontrado(ui, l);
        }
        let mut meses: Vec<(String, Vec<Uma>)> = Vec::new();
        for c in achadas {
            let mes = mes_e_ano(c.quando / 1000);
            match meses.last_mut().filter(|m| m.0 == mes) {
                Some(m) => m.1.push(c),
                None => meses.push((mes, vec![c])),
            }
        }
        for (i, (mes, lista)) in meses.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(22.0);
            }
            titulo_do_grupo(ui, l, None, &mes, "", &format!("{} {}", lista.len(), if lista.len() == 1 { "conquista" } else { "conquistas" }));
            self.ladrilhos(ui, l, &lista);
        }
    }

    fn conquistas_que_faltam(&mut self, ui: &mut Ui, l: f32, escondidos: &[bool]) {
        let t = faixa(ui, l, 40.0);
        escrever(ui.painter(), t.min, Align2::LEFT_TOP, "Da mais comum para a mais rara — as primeiras costumam ser as mais fáceis de conseguir.", corpo(13.0), TEXTO_FRACO);
        let mut lista = self.procurar_conquistas(false, escondidos);
        if lista.is_empty() {
            let t = faixa(ui, l, 110.0);
            escrever(ui.painter(), t.center(), Align2::CENTER_CENTER, "Nada faltando aqui.", corpo(13.0), TEXTO_FRACO);
            return;
        }
        let sobram = lista.len().saturating_sub(self.geral.limite);
        lista.truncate(self.geral.limite);
        self.ladrilhos(ui, l, &lista);
        if sobram > 0 {
            ui.add_space(22.0);
            let linha = faixa(ui, l, 36.0);
            let texto = format!("Mostrar mais ({sobram})");
            let w = self.kit.largura_do_botao(ui.painter(), &texto, false, 13.0) + 8.0;
            if self.kit.botao(ui, Rect::from_center_size(linha.center(), vec2(w, 36.0)), "mais", &texto, None, Estilo::Contorno, true).clicked() {
                self.geral.limite += 60;
            }
        }
    }

    fn ladrilhos(&mut self, ui: &mut Ui, l: f32, lista: &[Uma]) {
        let (n, w) = colunas(l, 320.0, 8.0);
        const A: f32 = 62.0;
        let espaco = faixa(ui, l, lista.len().div_ceil(n) as f32 * (A + 8.0) - 8.0);
        let p = ui.painter().clone();
        for (k, c) in lista.iter().enumerate() {
            let q = Rect::from_min_size(espaco.min + vec2((k % n) as f32 * (w + 8.0), (k / n) as f32 * (A + 8.0)), vec2(w, A));
            if !p.clip_rect().intersects(q) {
                continue;
            }
            let (_, raridade, cor, _) = RARIDADES[c.raridade];
            let falta = c.quando == 0;
            let secreta = falta && c.oculta;
            p.rect_filled(q, 12, SUPERFICIE);
            if !falta {
                self.kit.degrade_reto(&p, q.with_max_x(q.left() + w * 0.45), 12, com(cor, 0.09), NADA, Sentido::Direita);
            }
            p.rect_stroke(q, 12, Stroke::new(1.0, LINHA), StrokeKind::Inside);
            let quadro = Rect::from_min_size(q.min + vec2(9.0, 9.0), vec2(44.0, 44.0));
            p.rect_filled(quadro, 9, SUPERFICIE_3);
            if secreta {
                self.kit.icone(&p, Icone::Cadeado, quadro.center(), 18.0, TEXTO_FRACO);
            } else if c.icone.is_empty() || !self.kit.foto_com(&p, quadro, 9, &c.icone, if falta { 0.45 } else { 1.0 }) {
                self.kit.icone(&p, Icone::Trofeu, quadro.center(), 18.0, TEXTO_FRACO);
            }
            p.rect_stroke(quadro, 9, Stroke::new(1.0, com(cor, 0.45)), StrokeKind::Inside);

            let mut y = q.center().y - 17.0;
            let fim = q.right() - 13.0;
            let mut largo = espacado(&p, pos2(fim - medir(&p, &raridade.to_uppercase(), negrito(10.5)).x - raridade.chars().count() as f32 * 0.4, y - 7.0), raridade, negrito(10.5), cor, 0.4).width();
            let mut linhas = Vec::new();
            if let Some(v) = c.porcento {
                linhas.push(porcento(v));
            }
            if let Some((xp, estimado)) = c.xp {
                linhas.push(format!("{}{xp} XP{}", if falta { "" } else { "+" }, if estimado { "*" } else { "" }));
            }
            for texto in linhas {
                y += 17.0;
                largo = largo.max(escrever(&p, pos2(fim, y), Align2::RIGHT_CENTER, &texto, corpo(11.5), TEXTO_FRACO).width());
            }
            let x = quadro.right() + 12.0;
            let largura = fim - largo - 12.0 - x;
            let nome = if secreta { "Conquista secreta" } else { &c.nome };
            caber(&p, pos2(x, q.center().y - 18.0), nome, negrito(13.0), if falta { TEXTO_SUAVE } else { TEXTO }, largura, 1);
            let detalhe = if !falta {
                dia(c.quando / 1000).replace(" de ", " ")
            } else if secreta {
                "Detalhes revelados ao desbloquear".into()
            } else if c.descricao.is_empty() {
                "Bloqueada".into()
            } else {
                c.descricao.clone()
            };
            let jogo = self.geral.jogos.get(c.jogo).map(|j| j.titulo.as_str()).unwrap_or("");
            caber(&p, pos2(x, q.center().y + 1.0), &format!("{jogo} · {detalhe}"), corpo(11.5), TEXTO_FRACO, largura, 1);
            if !c.descricao.is_empty() && !secreta {
                ui.interact(q, ui.scope_id().with(("ladrilho", k, &c.nome)), Sense::hover()).on_hover_text(&c.descricao);
            }
        }
    }

    fn conquistas_do_perfil(&mut self, ui: &mut Ui, l: f32) {
        let r = titulo_do_grupo(ui, l, None, "Vitrine do perfil", "", "");
        let b = Rect::from_min_max(pos2(r.right() - 110.0, r.top()), r.max);
        let rb = ui.interact(b, ui.scope_id().with("editar"), Sense::click());
        escrever(ui.painter(), pos2(b.right(), r.top() + 10.0), Align2::RIGHT_CENTER, "Editar no perfil", forte(12.5), if rb.hovered() { VERDE_FORTE } else { VERDE });
        mao(&rb, true);
        if rb.clicked() {
            self.ir(Rota::Perfil);
        }
        let p = ui.painter().clone();
        let nota = |ui: &mut Ui, texto: &str| {
            let t = faixa(ui, l, 20.0);
            escrever(ui.painter(), t.min, Align2::LEFT_TOP, texto, corpo(13.0), TEXTO_FRACO);
        };
        let destaques = self.cabecalho.perfil.destaques.clone();
        if destaques.is_empty() {
            nota(ui, "Nenhuma conquista em destaque. Escolha até 6 em “Editar perfil”.");
        } else {
            let (n, w) = colunas(l, 150.0, 10.0);
            let espaco = faixa(ui, l, destaques.len().div_ceil(n) as f32 * 162.0 - 10.0);
            for (k, d) in destaques.iter().enumerate() {
                let q = Rect::from_min_size(espaco.min + vec2((k % n) as f32 * (w + 10.0), (k / n) as f32 * 162.0), vec2(w, 152.0));
                cartao(&p, q);
                self.icone_de_conquista(&p, Rect::from_center_size(pos2(q.center().x, q.top() + 48.0), vec2(64.0, 64.0)), 12, &d.icone, false);
                let nome = compor(&p, &d.nome, negrito(13.0), TEXTO, w - 20.0, 1);
                p.galley(pos2(q.center().x - nome.size().x / 2.0, q.top() + 90.0), nome, TEXTO);
                let jogo = compor(&p, &d.jogo, corpo(11.5), TEXTO_FRACO, w - 20.0, 1);
                p.galley(pos2(q.center().x - jogo.size().x / 2.0, q.top() + 114.0), jogo, TEXTO_FRACO);
                ui.interact(q, ui.scope_id().with(&d.id), Sense::hover()).on_hover_text(&d.descricao);
            }
        }

        let progresso = self.geral.progresso.clone();
        ui.add_space(22.0);
        titulo_do_grupo(ui, l, None, "Jogos platinados", "", &progresso["platinums"].as_u64().unwrap_or(0).to_string());
        let platinas = progresso["platinumGames"].as_array().cloned().unwrap_or_default();
        if platinas.is_empty() {
            nota(ui, "Desbloqueie todas as conquistas de um jogo para platiná-lo.");
        } else {
            let cor = Color32::from_rgb(0xd9, 0xe4, 0xf0);
            let mut linha = faixa(ui, l, 42.0);
            let mut x = linha.left();
            for g in platinas {
                let nome = g["title"].as_str().unwrap_or("");
                let n = g["count"].as_u64().unwrap_or(0);
                let texto = format!("{n} {} · +{} XP", if n == 1 { "conquista" } else { "conquistas" }, milhares(g["xp"].as_f64().unwrap_or(0.0) as u64));
                let (a, b) = (medir(&p, nome, negrito(14.0)).x, medir(&p, &texto, corpo(11.5)).x);
                let w = a + b + 60.0;
                if x + w > linha.right() && x > linha.left() {
                    ui.add_space(8.0);
                    linha = faixa(ui, l, 42.0);
                    x = linha.left();
                }
                let q = Rect::from_min_size(pos2(x, linha.top()), vec2(w, 42.0));
                p.rect(q, 12, SUPERFICIE, Stroke::new(1.0, com(cor, 0.25)), StrokeKind::Inside);
                self.kit.icone(&p, Icone::EstrelaCheia, q.left_center() + vec2(22.0, 0.0), 14.0, cor);
                escrever(&p, q.left_center() + vec2(37.0, 0.0), Align2::LEFT_CENTER, nome, negrito(14.0), cor);
                escrever(&p, q.left_center() + vec2(45.0 + a, 0.0), Align2::LEFT_CENTER, &texto, corpo(11.5), TEXTO_FRACO);
                x = q.right() + 8.0;
            }
        }
        if progresso.is_object() {
            ui.add_space(22.0);
            titulo_do_grupo(ui, l, None, "Conquistas por raridade (XP)", "", &format!("Nível {}", progresso["level"].as_u64().unwrap_or(0)));
            let grupos: Vec<_> = RARIDADES.iter().enumerate().filter_map(|(i, r)| progresso["tiers"][r.0].as_u64().filter(|n| *n > 0).map(|n| (i, n.to_string()))).collect();
            resumo_de_raridades(ui, l, &grupos);
        }
    }

    // ---- de um jogo ----

    pub fn tela_conquistas_do_jogo(&mut self, ui: &mut Ui, loja: &str, objeto: &str, nome: &str) {
        self.acompanhar_jogo(loja, objeto);
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, SUPERFICIE);
        let todas = self.jogo.conquistas.clone();
        let ganhas = todas.iter().filter(|c| c.ganha).count();
        let meu = self.achar(loja, objeto);
        let heroi = meu.as_ref().map(|j| j.heroi.clone()).filter(|h| !h.is_empty()).unwrap_or_else(|| self.jogo.arte.heroi.clone());
        let logo = meu.as_ref().map(|j| j.logo.clone()).filter(|h| !h.is_empty()).unwrap_or_else(|| self.jogo.arte.logo.clone());
        egui::ScrollArea::vertical().id_salt(("conquistas-de", objeto)).auto_shrink(false).show(ui, |ui| {
            let l = area.width();
            let topo = faixa(ui, l, 150.0);
            let p = ui.painter().clone();
            if self.kit.foto_com_corte(&p, topo.with_max_y(topo.bottom() + 68.0), 0, &heroi, 0.55, 30) {
                self.kit.degrade_reto(&p, topo.with_max_y(topo.bottom() + 68.0), 0, com(SUPERFICIE, 0.35), SUPERFICIE, Sentido::Baixo);
            }
            let lugar = Rect::from_min_size(topo.min + vec2(18.0, 24.0), vec2(200.0, 84.0));
            let r = ui.interact(lugar, ui.scope_id().with("logo"), Sense::click());
            let mostrou = if logo.is_empty() { Foto::Falhou } else { self.kit.logo(&p, lugar, Align2::LEFT_CENTER, &logo) };
            if matches!(mostrou, Foto::Falhou) {
                let t = compor(&p, nome, titulo_forte(28.0), TEXTO, l - 48.0, 1);
                p.galley(pos2(lugar.left(), lugar.center().y - t.size().y / 2.0), t, TEXTO);
            }
            mao(&r, true);
            if r.clicked() {
                self.abrir_jogo(loja, objeto, nome);
            }

            let linha = faixa(ui, l, 68.0);
            let (e, d) = (linha.left() + 24.0, linha.right() - 24.0);
            let total = todas.len();
            let parte = if total > 0 { ganhas as f32 / total as f32 } else { 0.0 };
            self.kit.icone(&p, Icone::Trofeu, pos2(e + 6.5, linha.top() + 27.0), 13.0, TEXTO);
            escrever(&p, pos2(e + 21.0, linha.top() + 27.0), Align2::LEFT_CENTER, &format!("{ganhas} / {total}"), corpo(14.0), TEXTO);
            escrever(&p, pos2(d, linha.top() + 27.0), Align2::RIGHT_CENTER, &porcento_exato(parte * 100.0).replace(",0%", "%"), corpo(14.0), TEXTO);
            let trilho = Rect::from_min_max(pos2(e, linha.top() + 44.0), pos2(d, linha.top() + 52.0));
            p.rect_filled(trilho, 4, branco(30));
            if parte > 0.0 {
                p.rect_filled(trilho.with_max_x(e + trilho.width() * parte), 4, VERDE);
            }

            let barra = faixa(ui, l, 58.0);
            p.rect_filled(barra, 0, Color32::from_rgb(0x0b, 0x0f, 0x0e));
            p.hline(barra.x_range(), barra.bottom() - 0.5, Stroke::new(1.0, LINHA));
            let mut x = barra.left() + 16.0;
            for (i, texto) in [format!("Todas ({total})"), format!("Desbloqueadas ({ganhas})"), format!("Bloqueadas ({})", total - ganhas)].into_iter().enumerate() {
                let w = medir(&p, &texto, corpo(13.0)).x + 28.0;
                let q = Rect::from_min_size(pos2(x, barra.center().y - 16.0), vec2(w, 32.0));
                let r = ui.interact(q, ui.scope_id().with(("filtro", i)), Sense::click());
                let aqui = self.jogo.lista_de_conquistas.filtro == i;
                p.rect(q, 16, if aqui { branco(38) } else if r.hovered() { branco(14) } else { NADA }, Stroke::new(1.0, if aqui { branco(110) } else { LINHA }), StrokeKind::Inside);
                escrever(&p, q.center(), Align2::CENTER_CENTER, &texto, corpo(13.0), if aqui { TEXTO } else { TEXTO_SUAVE });
                mao(&r, true);
                if r.clicked() {
                    self.jogo.lista_de_conquistas.filtro = i;
                }
                x = q.right() + 6.0;
            }
            let ordem = Rect::from_min_size(pos2(barra.right() - 16.0 - 170.0, barra.center().y - 17.0), vec2(170.0, 34.0));
            if let Some(i) = lista(&mut self.kit, ui, ordem, "ordem-das-conquistas", &["Recentes primeiro", "Mais raras primeiro", "Nome (A–Z)"], self.jogo.lista_de_conquistas.ordem) {
                self.jogo.lista_de_conquistas.ordem = i;
            }
            let campo = Rect::from_min_size(pos2(ordem.left() - 8.0 - 222.0, ordem.top()), vec2(222.0, 34.0));
            if campo.left() > x {
                self.kit.campo(ui, campo, "busca-nas-conquistas", &mut self.jogo.lista_de_conquistas.busca, "Procurar conquista", Some(Icone::Busca));
            }

            let e = &self.jogo.lista_de_conquistas;
            let busca = simples(e.busca.trim());
            let mut visiveis: Vec<&Conquista> = todas
                .iter()
                .filter(|c| (e.filtro != 1 || c.ganha) && (e.filtro != 2 || !c.ganha))
                .filter(|c| busca.is_empty() || simples(&format!("{} {}", c.nome, c.descricao)).contains(&busca))
                .collect();
            match e.ordem {
                1 => visiveis.sort_by(|a, b| a.jogadores.unwrap_or(101.0).total_cmp(&b.jogadores.unwrap_or(101.0))),
                2 => visiveis.sort_by_cached_key(|c| simples(&c.nome)),
                _ => {}
            }
            if visiveis.is_empty() {
                let t = faixa(ui, l, 120.0);
                if self.jogo.conquistas_chegaram {
                    escrever(&p, t.center(), Align2::CENTER_CENTER, "Nenhuma conquista encontrada.", corpo(14.0), TEXTO_FRACO);
                } else {
                    crate::app::girar(ui.ctx(), &p, t.center(), 13.0);
                }
            }
            ui.add_space(26.0);
            const A: f32 = 92.0;
            let espaco = faixa(ui, l, visiveis.len() as f32 * A + 16.0);
            for (k, c) in visiveis.into_iter().enumerate() {
                let q = Rect::from_min_size(espaco.min + vec2(16.0, k as f32 * A), vec2(l - 32.0, A - 16.0));
                if p.clip_rect().intersects(q) {
                    self.linha_de_conquista(ui, q, c, k);
                }
            }
        });
    }

    fn linha_de_conquista(&mut self, ui: &mut Ui, q: Rect, c: &Conquista, k: usize) {
        let p = ui.painter().clone();
        if ui.interact(q, ui.scope_id().with(("linha", k)), Sense::hover()).hovered() {
            p.rect_filled(q, 4, branco(20));
        }
        let quadro = Rect::from_min_size(q.min + vec2(8.0, 8.0), vec2(60.0, 60.0));
        p.rect(quadro, 4, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let icone = if c.ganha { c.icone.clone() } else { format!("cinza:{}", c.icone) };
        if c.icone.is_empty() || !self.kit.foto_com(&p, quadro, 4, &icone, if c.ganha { 1.0 } else { 0.55 }) {
            self.kit.icone(&p, Icone::Trofeu, quadro.center(), 24.0, com(TEXTO_FRACO, 0.7));
        }
        let mut x = quadro.right() + 16.0;
        let cor = if c.ganha { TEXTO } else { com(TEXTO, 0.75) };
        let y = q.top() + 18.0;
        if c.oculta {
            self.kit.icone(&p, Icone::OlhoFechado, pos2(x + 6.0, y), 12.0, TEXTO_FRACO);
            x += 18.0;
        }
        let t = compor(&p, &c.nome, titulo(14.0), cor, q.width() * 0.6, 1);
        let fim_do_nome = x + t.size().x;
        p.galley(pos2(x, y - t.size().y / 2.0), t, cor);
        x = quadro.right() + 16.0;
        if let Some((texto, cor)) = match c.jogadores {
            Some(v) if v < 5.0 => Some(("Ultra rara", Color32::from_rgb(0xff, 0xbf, 0x5c))),
            Some(v) if v < 10.0 => Some(("Rara", Color32::from_rgb(0x5f, 0xb0, 0xff))),
            _ => None,
        } {
            let w = medir(&p, texto, forte(11.0)).x + 16.0;
            let e = Rect::from_min_size(pos2(fim_do_nome + 8.0, y - 9.0), vec2(w, 18.0));
            p.rect(e, 9, com(cor, 0.12), Stroke::new(1.0, com(cor, 0.4)), StrokeKind::Inside);
            escrever(&p, e.center(), Align2::CENTER_CENTER, texto, forte(11.0), cor);
        }
        let texto = if c.oculta && !c.ganha && c.descricao.is_empty() { "Conquista oculta — continue jogando para revelar." } else { &c.descricao };
        caber(&p, pos2(x, y + 9.0), texto, corpo(14.0), if c.ganha { TEXTO_SUAVE } else { com(TEXTO_SUAVE, 0.9) }, q.width() - 300.0, 1);
        let barra = |x: &mut f32, parte: f32, texto: &str, cor: Color32| {
            let trilho = Rect::from_min_size(pos2(*x, q.bottom() - 16.0), vec2(120.0, 4.0));
            p.rect_filled(trilho, 2, branco(20));
            p.rect_filled(trilho.with_max_x(trilho.left() + 120.0 * parte.clamp(0.0, 1.0)), 2, cor);
            *x = escrever(&p, trilho.right_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, texto, corpo(11.5), TEXTO_FRACO).right() + 20.0;
        };
        if let Some((feito, total)) = c.progresso.filter(|p| p.1 > 0.0) {
            barra(&mut x, (feito / total) as f32, &format!("{} de {}", milhares(feito as u64), milhares(total as u64)), VERDE);
        }
        if let Some(v) = c.jogadores {
            barra(&mut x, v / 100.0, &format!("{} dos jogadores", porcento_exato(v)), branco(150));
        }
        let d = q.right() - 8.0;
        if c.ganha {
            let texto = if c.quando > 0 { data_curta(c.quando * 1000) } else { "Desbloqueada".into() };
            if let Some((nome, dica)) = origem(&c.origem) {
                let w = medir(&p, nome, corpo(11.0)).x + 14.0;
                let e = etiqueta_de_origem(&p, pos2(d - w, q.center().y - 22.0), nome, 11.0);
                ui.interact(e, ui.scope_id().with(("origem", k)), Sense::hover()).on_hover_text(dica);
                escrever(&p, pos2(d, q.center().y + 11.0), Align2::RIGHT_CENTER, &texto, corpo(11.5), TEXTO_FRACO);
            } else {
                escrever(&p, pos2(d, q.center().y), Align2::RIGHT_CENTER, &texto, corpo(11.5), TEXTO_FRACO);
            }
        } else {
            escrever(&p, pos2(d, q.center().y), Align2::RIGHT_CENTER, "Bloqueada", corpo(11.5), TEXTO_FRACO);
        }
    }
}

fn nada_encontrado(ui: &mut Ui, l: f32) {
    let t = faixa(ui, l, 116.0);
    escrever(ui.painter(), t.center(), Align2::CENTER_CENTER, "Nada encontrado.", corpo(13.0), TEXTO_FRACO);
}

fn titulo_do_grupo(ui: &mut Ui, l: f32, cor: Option<Color32>, nome: &str, dica: &str, fim: &str) -> Rect {
    let linha = faixa(ui, l, 33.0);
    let p = ui.painter();
    let y = linha.top() + 10.0;
    let mut x = linha.left();
    if let Some(cor) = cor {
        p.add(egui::epaint::Shadow { offset: [0, 0], blur: 10, spread: 0, color: com(cor, 0.8) }.as_shape(Rect::from_center_size(pos2(x + 5.0, y), vec2(10.0, 10.0)), 5));
        p.circle_filled(pos2(x + 5.0, y), 5.0, cor);
        x += 20.0;
    }
    let t = escrever(p, pos2(x, y), Align2::LEFT_CENTER, nome, titulo(16.0), TEXTO);
    escrever(p, pos2(t.right() + 10.0, y + 1.0), Align2::LEFT_CENTER, dica, corpo(12.0), TEXTO_FRACO);
    escrever(p, pos2(linha.right(), y), Align2::RIGHT_CENTER, fim, forte(12.5), TEXTO_FRACO);
    linha
}

fn resumo_de_raridades(ui: &mut Ui, l: f32, grupos: &[(usize, String)]) {
    let linha = faixa(ui, l, 32.0);
    let p = ui.painter();
    let mut x = linha.left();
    for (r, texto) in grupos {
        let (_, nome, cor, dica) = RARIDADES[*r];
        let a = medir(p, nome, negrito(12.5)).x;
        let q = Rect::from_min_size(pos2(x, linha.top()), vec2(a + medir(p, texto, corpo(12.5)).x + 48.0, 31.0));
        p.rect(q, 16, SUPERFICIE, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        p.circle_filled(q.left_center() + vec2(17.0, 0.0), 4.0, cor);
        escrever(p, q.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, nome, negrito(12.5), cor);
        escrever(p, q.left_center() + vec2(35.0 + a, 0.0), Align2::LEFT_CENTER, texto, corpo(12.5), TEXTO_FRACO);
        ui.interact(q, ui.scope_id().with(("raridade", r)), Sense::hover()).on_hover_text(dica);
        x = q.right() + 8.0;
    }
}

/// Anel de progresso.
pub fn anel(p: &egui::Painter, centro: egui::Pos2, raio: f32, grossura: f32, parte: f32) {
    let r = raio - grossura / 2.0;
    p.circle_stroke(centro, r, Stroke::new(grossura, SUPERFICIE_3));
    if parte > 0.0 {
        let n = (64.0 * parte).ceil().max(2.0) as usize;
        let pontos: Vec<egui::Pos2> = (0..=n).map(|i| centro + r * egui::Vec2::angled(-std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * parte * i as f32 / n as f32)).collect();
        p.line(pontos, Stroke::new(grossura, VERDE));
    }
}
