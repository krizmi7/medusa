//! Downloads: o que está baixando agora, a fila e os concluídos.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, MARGEM};
use crate::dados::{tamanho, Andamento, Jogo};
use crate::imagens::Foto;
use crate::motor::{motor, Resposta};

#[derive(Default)]
pub struct Estado {
    /// Uma velocidade por segundo do download atual, e a maior delas.
    pub velocidades: Vec<f64>,
    pub pico: f64,
    de_quem: String,
    contada: Option<std::time::Instant>,
    /// Ordem da fila e dos pausados, do motor.
    ordem: Vec<String>,
    pedido_ordem: Option<Resposta>,
    /// Quem tem instalador para abrir (o resto só tem pasta).
    instaladores: Vec<(String, Option<bool>, Option<Resposta>)>,
    abrindo: Option<Resposta>,
    sem_programa: bool,
    /// Download que a pessoa pediu para cancelar, ou instalador para apagar.
    cancelar: Option<Jogo>,
    apagar: Option<Vec<Jogo>>,
    marcando: Option<Vec<String>>,
    /// Arquivos já extraídos, que podem sair do disco.
    extraidos: Vec<String>,
    pub visto: bool,
}

impl Estado {
    /// Cada notícia do motor sobre o download atual.
    pub fn anotar(&mut self, a: Option<&Andamento>) {
        let Some(a) = a else { return };
        if self.de_quem != a.jogo {
            *self = Estado { de_quem: a.jogo.clone(), ordem: std::mem::take(&mut self.ordem), instaladores: std::mem::take(&mut self.instaladores), extraidos: std::mem::take(&mut self.extraidos), marcando: self.marcando.take(), ..Default::default() };
        }
        self.pico = self.pico.max(a.velocidade);
        if self.contada.is_none_or(|c| c.elapsed().as_millis() >= 950) {
            self.contada = Some(std::time::Instant::now());
            self.velocidades.push(a.velocidade);
            if self.velocidades.len() > 260 {
                self.velocidades.remove(0);
            }
        }
    }

    /// A lista de downloads mudou: conferir a ordem e o que dá para instalar.
    pub fn envelheceu(&mut self) {
        self.visto = false;
        for i in &mut self.instaladores {
            i.2 = None;
            i.1 = None;
        }
    }

    pub fn perguntar_dos_extraidos(&mut self, v: &Value) {
        self.extraidos.extend(v.as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)));
    }

    fn atualizar(&mut self, terminados: &[Jogo]) {
        if !self.visto {
            self.visto = true;
            self.pedido_ordem = Some(motor().pedir("getDownloadLayoutState", json!([])));
        }
        if let Some(r) = self.pedido_ordem.as_ref().and_then(Resposta::chegou) {
            let lista = |c: &str| r.as_ref().ok().and_then(|v| v[c].as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>();
            self.ordem = lista("queueOrder");
            self.ordem.extend(lista("pausedOrder"));
            self.pedido_ordem = None;
        }
        self.instaladores.retain(|i| terminados.iter().any(|j| j.id == i.0));
        for j in terminados {
            match self.instaladores.iter_mut().find(|i| i.0 == j.id) {
                None => self.instaladores.push((j.id.clone(), None, Some(motor().pedir("getGameInstallerActionType", json!([j.loja, j.objeto]))))),
                Some(i) => {
                    if let Some(r) = i.2.as_ref().and_then(Resposta::chegou) {
                        i.1 = Some(r.as_ref().is_ok_and(|v| v == "install"));
                        i.2 = None;
                    } else if i.1.is_none() && i.2.is_none() {
                        i.2 = Some(motor().pedir("getGameInstallerActionType", json!([j.loja, j.objeto])));
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Grupo {
    Baixando,
    Fila,
    Concluido,
}

pub fn porcento(parte: f32) -> String {
    let p = parte as f64 * 100.0;
    let t = format!("{p:.2}");
    if t.ends_with(".00") { format!("{}%", p.round()) } else { format!("{}%", crate::ingles::numero(t.replace('.', ","))) }
}

/// "em 5 minutos", "em cerca de 2 horas".
pub fn quanto_falta(ms: f64) -> Option<String> {
    if !(ms > 0.0 && ms.is_finite()) {
        return None;
    }
    let minutos = (ms / 60_000.0).round() as u64;
    Some(match minutos {
        0 => "em menos de um minuto".into(),
        1 => "em 1 minuto".into(),
        2..=44 => format!("em {minutos} minutos"),
        45..=89 => "em cerca de 1 hora".into(),
        90..=1439 => format!("em cerca de {} horas", (ms / 3_600_000.0).round()),
        1440..=2519 => "em 1 dia".into(),
        _ => format!("em {} dias", (ms / 86_400_000.0).round()),
    })
}

pub fn nome_do_meio(meio: i64) -> &'static str {
    match meio {
        0 => "Real-Debrid",
        1 => "Torrent",
        2 => "Gofile",
        3 => "PixelDrain",
        4 => "Datanodes",
        5 => "Mediafire",
        6 => "TorBox",
        7 => "Nimbus",
        9 => "FuckingFast",
        10 => "VikingFile",
        11 => "Rootz",
        12 => "Premiumize",
        13 => "AllDebrid",
        _ => "Download",
    }
}

impl App {
    fn grupo(&self, jogo: &Jogo) -> Option<Grupo> {
        let d = jogo.baixado.as_ref()?;
        let vivo = self.andamento.as_ref().is_some_and(|a| a.jogo == jogo.id) && d.situacao == "active";
        if vivo || d.extraindo || d.situacao == "active" {
            return Some(Grupo::Baixando);
        }
        match d.situacao.as_str() {
            "seeding" => Some(Grupo::Concluido),
            "complete" => {
                if d.dispensado {
                    return None;
                }
                // Pronto para jogar e já aberto (ou depois de um dia), sai sozinho.
                let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                let fica = jogo.programa.is_empty() || jogo.ultima <= d.terminou && agora - d.terminou < 86_400;
                fica.then_some(Grupo::Concluido)
            }
            "removed" => None,
            _ => Some(Grupo::Fila),
        }
    }

    /// Um número como 1,2 MB/s ou 9.6 Mbps, conforme os Ajustes.
    pub fn velocidade(&self, bytes: f64) -> String {
        if self.preferencias["showDownloadSpeedInMegabytes"] == true {
            format!("{}/s", tamanho(bytes))
        } else {
            format!("{} Mbps", crate::ingles::numero(((bytes * 8.0 / 1e6 * 10.0).trunc() / 10.0).to_string().replace('.', ",")))
        }
    }

    /// Os downloads separados: o de agora, a fila (com os pausados) e os concluídos.
    pub(super) fn separar_downloads(&mut self) -> [Vec<Jogo>; 3] {
        let jogos = self.jogos.clone();
        let mut grupos: [Vec<Jogo>; 3] = Default::default();
        for jogo in jogos.iter() {
            if let Some(grupo) = self.grupo(jogo) {
                grupos[grupo as usize].push(jogo.clone());
            }
        }
        self.downloads.atualizar(&grupos[Grupo::Concluido as usize]);
        if let Some(r) = self.downloads.abrindo.as_ref().and_then(Resposta::chegou).cloned() {
            self.downloads.abrindo = None;
            self.downloads.sem_programa = r.is_ok_and(|v| v == false);
            self.atualizar_jogos();
        }
        let ordem = self.downloads.ordem.clone();
        grupos[Grupo::Fila as usize].sort_by_key(|j| (ordem.iter().position(|o| *o == j.id).unwrap_or(usize::MAX), j.baixado.as_ref().map_or(0, |d| d.terminou)));
        grupos
    }

    pub fn tela_downloads(&mut self, ui: &mut Ui) {
        let grupos = self.separar_downloads();
        let area = ui.max_rect();
        if grupos.iter().all(Vec::is_empty) {
            if self.jogos_prontos {
                let p = ui.painter();
                let c = area.center();
                p.circle_filled(c - vec2(0.0, 48.0), 30.0, branco(15));
                self.kit.icone(p, Icone::SetaBaixo, c - vec2(0.0, 48.0), 24.0, TEXTO_SUAVE);
                escrever(p, c + vec2(0.0, 14.0), Align2::CENTER_CENTER, "Nada por aqui…", titulo(21.0), TEXTO);
                escrever(p, c + vec2(0.0, 42.0), Align2::CENTER_CENTER, "Você ainda não baixou nada pela Medusa, mas nunca é tarde para começar.", corpo(14.0), TEXTO_SUAVE);
            }
            self.janelas_dos_downloads(ui.ctx());
            return;
        }
        egui::ScrollArea::vertical().id_salt("downloads").auto_shrink(false).show(ui, |ui| {
            ui.set_width(area.width());
            if let Some(jogo) = grupos[0].first() {
                let l = area.width().min(1632.0);
                ui.horizontal_top(|ui| {
                    ui.add_space((area.width() - l) / 2.0);
                    self.baixando(ui, l, jogo);
                });
            }
            let largura = area.width().min(LARGURA_MAXIMA) - 2.0 * MARGEM;
            let largura = largura.min(1584.0f32.max(largura.min(1584.0)));
            ui.horizontal(|ui| {
                ui.add_space((area.width() - largura) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(largura);
                    for (qual, nome) in [(Grupo::Fila, "Na fila"), (Grupo::Concluido, "Concluído")] {
                        let lista = &grupos[qual as usize];
                        if lista.is_empty() {
                            continue;
                        }
                        ui.add_space(24.0);
                        self.topo_do_grupo(ui, largura, nome, lista, qual);
                        for (i, jogo) in lista.iter().enumerate() {
                            self.linha_do_download(ui, largura, jogo, qual, i, lista.len());
                            ui.add_space(16.0);
                        }
                    }
                    ui.add_space(8.0);
                });
            });
        });
        self.janelas_dos_downloads(ui.ctx());
    }

    /// O download atual, com a arte do jogo, o andamento e o gráfico da velocidade.
    fn baixando(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        let d = jogo.baixado.clone().unwrap_or_default();
        let a = self.andamento.clone().filter(|a| a.jogo == jogo.id && !d.extraindo);
        let janela = ui.ctx().content_rect().width();
        let (logo_l, logo_a, letra) = match janela {
            w if w >= 1500.0 => (400.0, 130.0, 44.0),
            w if w >= 1200.0 => (340.0, 115.0, 38.0),
            _ => (280.0, 95.0, 32.0),
        };
        let com_pares = a.as_ref().is_some_and(|a| a.semeadores + a.pares > 0);
        let alto = if com_pares { 154.0 } else { 122.0 };
        let q = faixa(ui, l, 64.0 + logo_a + 40.0 + 60.0 + 32.0 + alto + 8.0);
        let p = ui.painter().with_clip_rect(q.intersect(ui.clip_rect()));
        // A arte some para baixo.
        let arte = if jogo.heroi.is_empty() { jogo.larga.clone() } else { jogo.heroi.clone() };
        let fundo = q.with_max_y(q.top() + q.height() * 1.2);
        p.rect_filled(q, 0, Color32::from_rgb(5, 5, 5));
        self.kit.foto_com_corte(&p, fundo, 0, &arte, 1.0, 20);
        let meio = q.top() + fundo.height() * 0.7;
        self.kit.degrade_reto(&p, fundo.with_max_y(meio), 0, Color32::from_black_alpha(77), Color32::from_rgb(5, 5, 5), Sentido::Baixo);
        self.kit.degrade_reto(&p, fundo.with_min_y(meio), 0, Color32::from_rgb(5, 5, 5), FUNDO, Sentido::Baixo);

        let (e, w) = (q.left() + 32.0, l - 64.0);
        let lugar = Rect::from_min_size(pos2(e, q.top() + 64.0), vec2(logo_l, logo_a));
        let r = ui.interact(lugar, ui.scope_id().with("logo-do-download"), Sense::click());
        let maior = lugar.scale_from_center(1.0 + 0.05 * ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.2));
        if jogo.logo.is_empty() || matches!(self.kit.logo(&p, maior, Align2::LEFT_CENTER, &jogo.logo), Foto::Falhou) {
            caber(&p, lugar.left_center() - vec2(0.0, letra * 0.62), &jogo.titulo, titulo_forte(letra), Color32::WHITE, w, 1);
        }
        mao(&r, true);
        if r.clicked() {
            self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
        }

        // Andamento.
        let baixando = a.is_some();
        let conferindo = a.as_ref().is_some_and(|a| a.conferindo);
        let progresso = if d.extraindo { d.extracao } else { a.as_ref().map_or(d.progresso, |a| a.progresso) }.clamp(0.0, 1.0);
        let y = lugar.bottom() + 40.0;
        let mut fim = q.right() - 32.0;
        if !d.extraindo {
            let alvo = json!([jogo.loja, jogo.objeto]);
            if self.botao_de_vidro(ui, &p, &mut fim, y + 20.0, Icone::FecharCirculo, "Cancelar") {
                self.downloads.cancelar = Some(jogo.clone());
            }
            fim -= 8.0;
            if baixando {
                if self.botao_de_vidro(ui, &p, &mut fim, y + 20.0, Icone::Pausa, "Pausar") {
                    self.mandar("pauseGameDownload", alvo, "O download não pausou");
                }
            } else if self.botao_de_vidro(ui, &p, &mut fim, y + 20.0, Icone::Jogar, "Retomar") {
                self.mandar("resumeGameDownload", alvo, "O download não continuou");
            }
            fim -= 16.0;
        }
        let forte13 = branco(230);
        if d.extraindo || conferindo {
            espacado(&p, pos2(e, y), if d.extraindo { "Extraindo arquivos…" } else { "Verificando arquivos…" }, forte(13.0), forte13, 0.5);
        } else {
            let (feitos, total) = a.as_ref().map_or((d.baixados, d.tamanho), |a| (a.baixados, if a.total > 0.0 { a.total } else { d.tamanho }));
            let texto = format!("{} / {}", tamanho(feitos), if total > 0.0 { tamanho(total) } else { "N/A".into() });
            self.kit.icone(&p, Icone::Baixar, pos2(e + 7.0, y + 9.0), 14.0, forte13);
            escrever(&p, pos2(e + 22.0, y + 9.0), Align2::LEFT_CENTER, &texto, forte(13.0), forte13);
            if let Some(a) = &a {
                self.kit.icone(&p, Icone::Relogio, pos2(e + 7.0, y + 31.0), 14.0, TEXTO);
                let texto = if a.buscando { "Procurando os dados do download…".into() } else { quanto_falta(a.falta).unwrap_or_else(|| "Calculando tempo restante…".into()) };
                escrever(&p, pos2(e + 22.0, y + 31.0), Align2::LEFT_CENTER, &texto, corpo(13.0), TEXTO);
            }
        }
        escrever(&p, pos2(fim, y + 31.0), Align2::RIGHT_CENTER, &porcento(progresso), negrito(14.0), Color32::WHITE);
        let trilho = Rect::from_min_max(pos2(e, y + 48.0), pos2(fim, y + 56.0));
        p.rect_filled(trilho, 4, branco(20));
        let suave = ui.ctx().animate_value_with_time(ui.scope_id().with(("parte", &jogo.id)), progresso, 0.3);
        if suave > 0.0 {
            p.rect_filled(trilho.with_max_x(trilho.left() + (trilho.width() * suave).max(8.0)), 4, Color32::WHITE);
        }

        // Números e gráfico.
        let quadro = Rect::from_min_size(pos2(e, y + 60.0 + 32.0), vec2(w, alto));
        p.rect(quadro, 12, Color32::from_rgba_unmultiplied(26, 26, 26, 26), Stroke::new(1.0, branco(26)), StrokeKind::Inside);
        let cor = self.kit.imagens.cor_de(&arte).filter(|c| distante_do_fundo(*c)).unwrap_or(Color32::WHITE);
        let agora = a.as_ref().map_or(0.0, |a| a.velocidade);
        let (x, mut y) = (quadro.left() + 17.0, quadro.top() + 25.0);
        for (icone, nome, valor) in [(Icone::Baixar, "Rede:", agora), (Icone::Grafico, "Pico:", self.downloads.pico.max(agora))] {
            self.kit.icone(&p, icone, pos2(x + 8.0, y), 16.0, com(cor, 0.8));
            espacado(&p, pos2(x + 24.0, y - 6.0), nome, forte(10.0), branco(153), 0.5);
            let texto = if valor > 0.0 { self.velocidade(valor) } else { "0 B/s".into() };
            escrever(&p, pos2(x + 200.0, y), Align2::RIGHT_CENTER, &texto, negrito(11.0), Color32::WHITE);
            y += 32.0;
        }
        if let Some(a) = a.as_ref().filter(|a| a.semeadores + a.pares > 0) {
            let r = espacado(&p, pos2(x, y - 6.0), "Seeds:", forte(10.0), branco(153), 0.5);
            let r = escrever(&p, pos2(r.right() + 4.0, y), Align2::LEFT_CENTER, &a.semeadores.to_string(), negrito(11.0), Color32::WHITE);
            let r = espacado(&p, pos2(r.right(), y - 6.0), ", Peers:", forte(10.0), branco(153), 0.5);
            escrever(&p, pos2(r.right() + 4.0, y), Align2::LEFT_CENTER, &a.pares.to_string(), negrito(11.0), Color32::WHITE);
            y += 32.0;
        }
        etiqueta_do_meio(&p, pos2(x, y - 8.0), nome_do_meio(d.meio));
        p.vline(x + 217.0, quadro.top() + 17.0..=quadro.bottom() - 17.0, Stroke::new(1.0, branco(26)));
        let grafico = Rect::from_min_max(pos2(x + 250.0, quadro.center().y - 40.0), pos2(quadro.right() - 17.0, quadro.center().y + 40.0));
        let barras = ((grafico.width() + 10.0) / 14.0).floor().max(1.0) as usize;
        let v = &self.downloads.velocidades;
        let v = &v[v.len().saturating_sub(barras)..];
        for i in 0..barras {
            let b = Rect::from_min_size(pos2(grafico.left() + i as f32 * 14.0, grafico.top()), vec2(4.0, 80.0));
            p.rect_filled(b, 2, branco(20));
            if let Some(v) = v.get(i).filter(|v| **v > 0.0) {
                let a = ((v / self.downloads.pico.max(1.0)) as f32 * 80.0).clamp(2.0, 80.0);
                let b = b.with_min_y(b.bottom() - a);
                // Baixinha demais para o degradê, que sairia branco.
                if a < 6.0 { p.rect_filled(b, 1, com(cor, 0.85)); } else { self.kit.degrade(&p, b, 2, cor, com(cor, 0.7), Sentido::Baixo); }
            }
        }
    }

    fn botao_de_vidro(&mut self, ui: &mut Ui, p: &egui::Painter, direita: &mut f32, topo: f32, icone: Icone, nome: &str) -> bool {
        let w = medir(p, nome, medio(14.0)).x + 56.0;
        let b = Rect::from_min_size(pos2(*direita - w, topo - 4.0), vec2(w, 40.0));
        let r = ui.interact(b, ui.scope_id().with(("vidro", nome)), Sense::click());
        p.rect(b, 8, branco(if r.hovered() { 51 } else { 26 }), Stroke::new(1.0, branco(51)), StrokeKind::Inside);
        self.kit.icone(p, icone, b.left_center() + vec2(24.0, 0.0), 14.0, Color32::WHITE);
        escrever(p, b.left_center() + vec2(39.0, 0.0), Align2::LEFT_CENTER, nome, medio(14.0), Color32::WHITE);
        mao(&r, true);
        *direita = b.left();
        r.clicked()
    }

    fn topo_do_grupo(&mut self, ui: &mut Ui, l: f32, nome: &str, lista: &[Jogo], qual: Grupo) {
        let q = faixa(ui, l, 31.0);
        let p = ui.painter().clone();
        let r = escrever(&p, q.left_center(), Align2::LEFT_CENTER, nome, titulo_forte(20.0), branco(242));
        let n = lista.len().to_string();
        let w = (medir(&p, &n, forte(12.0)).x + 16.0).max(24.0);
        let e = Rect::from_min_size(pos2(r.right() + 8.0, q.center().y - 12.0), vec2(w, 24.0));
        p.rect_filled(e, 6, branco(26));
        escrever(&p, e.center(), Align2::CENTER_CENTER, &n, forte(12.0), branco(179));
        if qual == Grupo::Concluido {
            let marcando = self.downloads.marcando.is_some();
            let texto = if marcando { "Sair da seleção" } else { "Selecionar" };
            let w = medir(&p, texto, corpo(12.0)).x + 46.0;
            let b = Rect::from_min_size(pos2(q.right() - w, q.top()), vec2(w, 31.0));
            let r = ui.interact(b, ui.scope_id().with("selecionar"), Sense::click());
            let (fundo, linha, cor) = if marcando { (VERDE, VERDE, Color32::WHITE) } else { (branco(if r.hovered() { 20 } else { 10 }), branco(20), TEXTO_SUAVE) };
            p.rect(b, 4, fundo, Stroke::new(1.0, linha), StrokeKind::Inside);
            self.kit.icone(&p, if marcando { Icone::FecharCirculo } else { Icone::Tarefas }, b.left_center() + vec2(20.0, 0.0), 14.0, cor);
            escrever(&p, b.left_center() + vec2(33.0, 0.0), Align2::LEFT_CENTER, texto, corpo(12.0), cor);
            mao(&r, true);
            if r.clicked() {
                self.downloads.marcando = if marcando { None } else { Some(Vec::new()) };
            }
        }
        ui.add_space(16.0);
        let marcados: Vec<Jogo> = lista.iter().filter(|j| self.downloads.marcando.as_ref().is_some_and(|m| m.contains(&j.id))).cloned().collect();
        if qual != Grupo::Concluido || marcados.is_empty() {
            return;
        }
        let q = faixa(ui, l, 56.0);
        p.rect(q, 4, branco(10), Stroke::new(1.0, branco(20)), StrokeKind::Inside);
        let texto = if marcados.len() == 1 { "1 selecionado".into() } else { format!("{} selecionados", marcados.len()) };
        escrever(&p, q.left_center() + vec2(17.0, 0.0), Align2::LEFT_CENTER, &texto, corpo(13.0), TEXTO);
        let mut x = q.right() - 17.0;
        for (icone, nome) in [(None, "Limpar"), (Some(Icone::Lixeira), "Remover instalador"), (Some(Icone::Pasta), "Extrair arquivos")] {
            let w = self.kit.largura_do_botao(&p, nome, icone.is_some(), 13.0);
            x -= w;
            if self.kit.botao(ui, Rect::from_min_size(pos2(x, q.center().y - 19.0), vec2(w, 38.0)), nome, nome, icone, Estilo::Contorno, true).clicked() {
                match nome {
                    "Limpar" => self.downloads.marcando = Some(Vec::new()),
                    "Remover instalador" => self.downloads.apagar = Some(marcados.clone()),
                    _ => {
                        for j in marcados.iter().filter(|j| j.baixado.as_ref().is_some_and(|d| d.progresso >= 1.0 && !d.extraindo)) {
                            self.mandar("extractGameDownload", json!([j.loja, j.objeto]), "Os arquivos não foram extraídos");
                        }
                        self.downloads.marcando = Some(Vec::new());
                    }
                }
            }
            x -= 8.0;
        }
        ui.add_space(16.0);
    }

    fn linha_do_download(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo, grupo: Grupo, posicao: usize, total: usize) {
        let q = faixa(ui, l, 102.0);
        let p = ui.painter().clone();
        cartao(&p, q);
        let d = jogo.baixado.clone().unwrap_or_default();
        let alvo = json!([jogo.loja, jogo.objeto]);
        let mut x = q.left() + 1.0;
        if let Some(marcados) = self.downloads.marcando.as_mut().filter(|_| grupo == Grupo::Concluido) {
            let c = pos2(x + 20.0, q.center().y);
            let r = ui.interact(Rect::from_center_size(c, vec2(40.0, 60.0)), ui.scope_id().with(("marcar", &jogo.id)), Sense::click());
            let marcado = marcados.contains(&jogo.id);
            self.kit.icone(&p, if marcado { Icone::VistoCheio } else { Icone::Circulo }, c, 20.0, Color32::WHITE);
            mao(&r, true);
            if r.clicked() {
                if marcado { marcados.retain(|m| *m != jogo.id) } else { marcados.push(jogo.id.clone()) }
            }
            x += 40.0;
        }
        let foto = Rect::from_min_size(pos2(x, q.top() + 1.0), vec2(200.0, 100.0));
        let r = ui.interact(foto, ui.scope_id().with(("abrir", &jogo.id)), Sense::click());
        p.rect_filled(foto, 6, Color32::from_black_alpha(77));
        self.kit.foto_com(&p, foto, CornerRadius { nw: 13, sw: 13, ne: 6, se: 6 }, &jogo.larga, if r.hovered() { 0.9 } else { 1.0 });
        mao(&r, true);
        let mut abrir = r.clicked();

        // Da direita para a esquerda: menu, ação principal e o andamento.
        let meio = q.center().y;
        let menu_dele = Rect::from_min_size(pos2(q.right() - 51.0, meio - 19.0), vec2(50.0, 38.0));
        self.menu_do_download(ui, menu_dele, jogo, grupo, posicao, total);
        let mut fim = menu_dele.left() - 8.0;
        if d.progresso >= 1.0 {
            let instala = self.downloads.instaladores.iter().find(|i| i.0 == jogo.id).and_then(|i| i.1) == Some(true);
            let (texto, icone) = if instala { ("Instalar", Icone::Baixar) } else { ("Abrir pasta", Icone::Pasta) };
            let w = (medir(&p, texto, forte(13.0)).x + 58.0).max(120.0);
            let b = Rect::from_min_size(pos2(fim - w, meio - 19.0), vec2(w, 38.0));
            if self.kit.botao(ui, b, ("instalar", &jogo.id), texto, Some(icone), Estilo::Principal, self.downloads.abrindo.is_none()).clicked() {
                self.downloads.abrindo = Some(motor().pedir("openGameInstaller", alvo.clone()));
            }
            fim = b.left() - 16.0;
        } else if grupo == Grupo::Fila {
            let b = Rect::from_min_size(pos2(fim - 50.0, meio - 19.0), vec2(50.0, 38.0));
            if self.kit.botao(ui, b, ("retomar", &jogo.id), "", Some(Icone::Baixar), Estilo::Principal, true).dica("Retomar").clicked() {
                self.mandar("resumeGameDownload", alvo.clone(), "O download não continuou");
            }
            fim = b.left() - 16.0;
        }
        if grupo == Grupo::Fila {
            let trilho = Rect::from_min_size(pos2(fim - 200.0, meio + 6.0), vec2(200.0, 6.0));
            escrever(&p, pos2(fim, meio - 8.0), Align2::RIGHT_CENTER, &porcento(d.progresso), forte(12.0), branco(204));
            p.rect_filled(trilho, 3, branco(20));
            if d.progresso > 0.0 {
                p.rect_filled(trilho.with_max_x(trilho.left() + (200.0 * d.progresso.min(1.0)).max(6.0)), 3, Color32::WHITE);
            }
            fim = trilho.left() - 16.0;
        }

        let e = foto.right() + 16.0;
        let t = caber(&p, pos2(e, q.top() + 10.0), &jogo.titulo, titulo(16.0), Color32::WHITE, fim - e, 1);
        let r = ui.interact(t, ui.scope_id().with(("titulo", &jogo.id)), Sense::click());
        mao(&r, true);
        abrir |= r.clicked();
        etiqueta_do_meio(&p, pos2(e, q.top() + 39.0), nome_do_meio(d.meio));
        let y = q.top() + 84.0;
        let r = if d.extraindo {
            escrever(&p, pos2(e, y), Align2::LEFT_CENTER, &format!("Extraindo arquivos… ({:.0}%)", d.extracao * 100.0), medio(13.0), TEXTO)
        } else {
            self.kit.icone(&p, Icone::Baixar, pos2(e + 7.0, y), 14.0, TEXTO);
            escrever(&p, pos2(e + 18.0, y), Align2::LEFT_CENTER, &if d.tamanho > 0.0 { tamanho(d.tamanho) } else { "N/A".into() }, medio(13.0), TEXTO)
        };
        if d.progresso >= 1.0 && (d.situacao == "seeding" || self.semeando.iter().any(|s| s.0 == jogo.id)) {
            espacado(&p, pos2(r.right() + 16.0, y - 7.0), "Semeando", forte(11.0), Color32::from_rgb(0x4a, 0xde, 0x80), 0.5);
        } else if d.situacao == "error" {
            escrever(&p, pos2(r.right() + 16.0, y), Align2::LEFT_CENTER, "O download falhou", medio(12.5), PERIGO);
        }
        if abrir {
            self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
        }
    }

    fn menu_do_download(&mut self, ui: &mut Ui, lugar: Rect, jogo: &Jogo, grupo: Grupo, posicao: usize, total: usize) {
        let r = self.kit.botao(ui, lugar, ("menu", &jogo.id), "", None, Estilo::Contorno, true);
        for y in [-5.0, 0.0, 5.0] {
            ui.painter().circle_filled(lugar.center() + vec2(0.0, y), 1.4, TEXTO_SUAVE);
        }
        let d = jogo.baixado.clone().unwrap_or_default();
        let semeando = d.situacao == "seeding" || self.semeando.iter().any(|s| s.0 == jogo.id);
        let torrent = d.meio == 1;
        let mut itens: Vec<(&str, Icone, &str, bool)> = Vec::new();
        if grupo == Grupo::Concluido {
            itens.push(("extrair", Icone::Pasta, "Extrair arquivos", !d.extraindo));
            if torrent {
                itens.push(if semeando { ("parar", Icone::Elo, "Parar de semear", true) } else { ("semear", Icone::Elo, "Semear", true) });
            }
            itens.push(("dispensar", Icone::FecharCirculo, "Tirar da lista", !d.extraindo));
            itens.push(("apagar", Icone::Lixeira, "Remover instalador", true));
        } else {
            itens.push(("retomar", Icone::Jogar, "Retomar", true));
            if posicao > 0 && d.na_fila {
                itens.push(("up", Icone::SetaCima, "Mover para cima", true));
            }
            if posicao + 1 < total && d.na_fila {
                itens.push(("down", Icone::SetaBaixo, "Mover para baixo", true));
            }
            itens.push(("cancelar", Icone::FecharCirculo, "Cancelar", true));
        }
        let mut acao = "";
        let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(8).inner_margin(egui::Margin::symmetric(0, 4)).shadow(sombra());
        egui::Popup::menu(&r).align(egui::RectAlign::BOTTOM_END).gap(5.0).frame(moldura).show(|ui| {
            const L: f32 = 210.0;
            ui.set_width(L);
            for (id, icone, nome, ligado) in &itens {
                if item(&mut self.kit, ui, L, *icone, nome, None, *ligado, false) {
                    acao = id;
                }
            }
        });
        let alvo = json!([jogo.loja, jogo.objeto]);
        match acao {
            "" => {}
            "extrair" => {
                self.mandar("extractGameDownload", alvo, "Os arquivos não foram extraídos");
            }
            "parar" => {
                self.mandar("pauseGameSeed", alvo, "O torrent continuou semeando");
            }
            "semear" => {
                self.mandar("resumeGameSeed", alvo, "O torrent não voltou a semear");
            }
            "dispensar" => {
                self.mandar("dismissDownload", alvo, "O download continuou na lista");
            }
            "retomar" => {
                self.mandar("resumeGameDownload", alvo, "O download não continuou");
            }
            "up" | "down" => {
                self.mandar("updateDownloadQueuePosition", json!([jogo.loja, jogo.objeto, acao]), "A fila não mudou");
                self.downloads.visto = false;
            }
            "apagar" => self.downloads.apagar = Some(vec![jogo.clone()]),
            _ => self.downloads.cancelar = Some(jogo.clone()),
        }
    }

    fn janelas_dos_downloads(&mut self, tela: &egui::Context) {
        if let Some(jogo) = self.downloads.cancelar.clone() {
            match confirmar(&mut self.kit, tela, "cancelar-download", "Cancelar download?", "Tem certeza de que deseja cancelar este download? Todos os arquivos baixados serão excluídos.", "Sim, cancelar", true) {
                Some(sim) => {
                    self.downloads.cancelar = None;
                    if sim {
                        self.mandar("cancelGameDownload", json!([jogo.loja, jogo.objeto]), "O download não foi cancelado");
                    }
                }
                None => {}
            }
        }
        if let Some(jogos) = self.downloads.apagar.clone() {
            let texto = if jogos.len() == 1 { "Isso removerá todos os arquivos de instalação do seu computador".to_string() } else { format!("Remover os instaladores baixados de {} jogos selecionados? Isso não pode ser desfeito.", jogos.len()) };
            if let Some(sim) = confirmar(&mut self.kit, tela, "apagar-instalador", "Tem certeza?", &texto, "Remover instalador", true) {
                self.downloads.apagar = None;
                if sim {
                    for j in jogos {
                        motor().pedir("pauseGameSeed", json!([j.loja, j.objeto]));
                        self.mandar("deleteGameFolder", json!([j.loja, j.objeto]), "O instalador não foi removido");
                    }
                    if self.downloads.marcando.is_some() {
                        self.downloads.marcando = Some(Vec::new());
                    }
                }
            }
        }
        if self.downloads.sem_programa {
            let fora = janela_com_titulo(&mut self.kit, tela, "sem-programa", "O instalador não abriu", "", 440.0, |kit, ui, l| {
                let t = compor(ui.painter(), "Não há nada instalado que abra este arquivo. Instale uma versão do Proton em Ajustes › Proton e tente de novo.", corpo(14.0), TEXTO_SUAVE, l, 6);
                let q = faixa(ui, l, t.size().y);
                ui.painter().galley(q.min, t, TEXTO_SUAVE);
                botoes(kit, ui, l, &[("Entendi", Estilo::Contorno, true)]).is_some()
            });
            self.downloads.sem_programa = !fora;
        }
    }

    /// Depois de extrair: o arquivo baixado ainda serve para alguma coisa? Vale em qualquer página.
    pub fn janela_dos_extraidos(&mut self, tela: &egui::Context) {
        let Some(arquivo) = self.downloads.extraidos.first() else { return };
        // Um jogo em muitos pedaços: uma pergunta só.
        let quantos = self.downloads.extraidos.len();
        let nome = if quantos > 1 { format!("{quantos} arquivos") } else { arquivo.rsplit(['/', '\\']).next().unwrap_or(arquivo).to_string() };
        let texto = if quantos > 1 { "Os arquivos foram extraídos com sucesso e não são mais necessários." } else { "O arquivo foi extraído com sucesso e não é mais necessário." };
        let mut resposta = None;
        let fora = janela_com_titulo(&mut self.kit, tela, "extraido", &format!("Deseja deletar {nome}?"), "", 460.0, |kit, ui, l| {
            let t = compor(ui.painter(), texto, corpo(14.0), TEXTO_SUAVE, l, 4);
            let q = faixa(ui, l, t.size().y);
            ui.painter().galley(q.min, t, TEXTO_SUAVE);
            resposta = botoes(kit, ui, l, &[("Não", Estilo::Contorno, true), ("Sim", Estilo::Principal, true)]);
            resposta.is_some()
        });
        if fora {
            for arquivo in std::mem::take(&mut self.downloads.extraidos).into_iter().filter(|_| resposta == Some(1)) {
                self.mandar("deleteArchive", json!([arquivo]), "O arquivo não foi apagado");
            }
        }
    }
}

pub fn etiqueta_do_meio(p: &egui::Painter, onde: egui::Pos2, nome: &str) {
    let w = medir(p, nome, corpo(10.0)).x + 18.0;
    let q = Rect::from_min_size(onde, vec2(w, 24.0));
    p.rect(q, 6, branco(26), Stroke::new(1.0, branco(51)), StrokeKind::Inside);
    escrever(p, q.center(), Align2::CENTER_CENTER, nome, corpo(10.0), TEXTO);
}

/// Cores quase iguais ao fundo não servem para o gráfico.
fn distante_do_fundo(c: Color32) -> bool {
    let d = |a: u8| (a as f32 - 26.0).powi(2);
    (d(c.r()) + d(c.g()) + d(c.b())).sqrt() >= 28.0
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn textos_do_andamento() {
        assert_eq!([porcento(0.0), porcento(0.5), porcento(0.12345), porcento(1.0)], ["0%", "50%", "12,35%", "100%"]);
        assert_eq!(quanto_falta(300_000.0).as_deref(), Some("em 5 minutos"));
        assert_eq!(quanto_falta(7_300_000.0).as_deref(), Some("em cerca de 2 horas"));
        assert!(quanto_falta(-1.0).is_none() && quanto_falta(f64::INFINITY).is_none());
    }

    #[test]
    fn grafico_recomeca_com_outro_jogo() {
        let mut e = Estado::default();
        let a = |jogo: &str, v: f64| Andamento { jogo: jogo.into(), velocidade: v, ..Default::default() };
        e.anotar(Some(&a("x", 10.0)));
        e.anotar(Some(&a("x", 30.0)));
        assert_eq!((e.velocidades.len(), e.pico), (1, 30.0));
        e.anotar(Some(&a("y", 5.0)));
        assert_eq!((e.velocidades.as_slice(), e.pico), ([5.0].as_slice(), 5.0));
    }
}
