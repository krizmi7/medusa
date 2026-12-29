//! Perfil: foto, nome, nível, vitrines, atividade recente e os números da pessoa.

use std::collections::HashMap;

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota, MARGEM};
use crate::dados::{agora, data_curta, dia_e_mes, milhares, tempo_registrado, Destaque, Jogo, Perfil};
use crate::imagens::Foto;
use crate::motor::{motor, Resposta};

const MAIOR: f32 = 1180.0;
const LADO: f32 = 300.0;
const AZUL_JOGANDO: Color32 = Color32::from_rgb(0x5f, 0xb0, 0xff);
const VITRINE: usize = 6;

/// Do mais comum ao mais raro: (código, nome, cor).
const RARIDADES: [(&str, &str, Color32); 6] = [
    ("comum", "Comum", Color32::from_rgb(0x9f, 0xb0, 0xaa)),
    ("incomum", "Incomum", Color32::from_rgb(0x7f, 0xd6, 0xa8)),
    ("rara", "Rara", Color32::from_rgb(0x5f, 0xb0, 0xff)),
    ("epica", "Épica", Color32::from_rgb(0xb8, 0x8b, 0xff)),
    ("lendaria", "Lendária", Color32::from_rgb(0xff, 0xbf, 0x5c)),
    ("mitica", "Mítica", Color32::from_rgb(0xff, 0x6b, 0x9a)),
];

#[derive(Default, Clone)]
pub struct Progresso {
    pub nivel: u32,
    pub total: f64,
    comeco: f64,
    proximo: f64,
    pub platinas: u32,
    nomes_das_platinas: String,
    raridades: Vec<(usize, u32)>,
}

impl Progresso {
    fn ler(v: &Value) -> Progresso {
        let n = |c: &str| v[c].as_f64();
        let total = n("total").unwrap_or(0.0);
        let comeco = n("levelStart").unwrap_or(total - n("xpInLevel").unwrap_or(0.0));
        Progresso {
            nivel: v["level"].as_u64().unwrap_or(0) as u32,
            total,
            comeco,
            proximo: n("nextLevelAt").unwrap_or(comeco + n("xpForNext").unwrap_or(1.0)),
            platinas: v["platinums"].as_u64().unwrap_or(0) as u32,
            nomes_das_platinas: v["platinumGames"].as_array().map(|l| l.iter().filter_map(|g| g["title"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
            raridades: RARIDADES.iter().enumerate().filter_map(|(i, r)| v["tiers"][r.0].as_u64().filter(|n| *n > 0).map(|n| (i, n as u32))).collect(),
        }
    }
}

#[derive(Default)]
pub struct Estado {
    pedidos: Vec<(&'static str, Resposta)>,
    lido: f64,
    pub ganhas: Vec<Destaque>,
    totais: HashMap<String, u32>,
    pub progresso: Option<Progresso>,
    drive: bool,
    recado: String,
    ocupado: Option<(bool, Resposta)>,
    edicao: Option<Edicao>,
}

struct Edicao {
    nome: String,
    bio: String,
    favorito: String,
    /// None: não mexeu; Some(vazio): tirou; Some(caminho): escolheu outra.
    imagens: [Option<String>; 3],
    escura: bool,
    vitrine: Vec<String>,
    busca: String,
    escolha: Option<(usize, Resposta)>,
    enviado: Option<Resposta>,
    erro: String,
}

const CAMPOS: [&str; 3] = ["avatarPath", "bannerPath", "backgroundPath"];

/// "steam:883710" de "steam:883710:ACH_1".
fn jogo_da_conquista(id: &str) -> &str {
    let mut dois = id.match_indices(':').map(|(i, _)| i);
    dois.next();
    dois.next().map_or(id, |i| &id[..i])
}

fn cor_do_nivel(nivel: u32, brilho: f32, forca: f32) -> Color32 {
    const TONS: [f32; 7] = [158.0, 196.0, 268.0, 32.0, 340.0, 222.0, 96.0];
    hsl(TONS[(nivel / 10) as usize % TONS.len()], forca, brilho)
}

impl App {
    fn ler_do_perfil(&mut self, tempo: f64) {
        let e = &mut self.perfil;
        if tempo - e.lido > 15.0 || e.lido == 0.0 {
            e.lido = tempo.max(0.001);
            e.pedidos.push(("progresso", motor().api("get", "/local/progression", json!({}))));
            e.pedidos.push(("ganhas", motor().api("get", "/local/profile/achievements", json!({}))));
            e.pedidos.push(("totais", motor().api("get", "/local/profile/achievement-totals", json!({}))));
            e.pedidos.push(("ajustes", motor().api("get", "/local/preferences", json!({}))));
        }
        let mut pedidos = std::mem::take(&mut e.pedidos);
        pedidos.retain(|(qual, resposta)| {
            let Some(resultado) = resposta.chegou() else { return true };
            if let Ok(v) = resultado {
                match *qual {
                    "progresso" => e.progresso = Some(Progresso::ler(v)),
                    "ganhas" => e.ganhas = Destaque::lista(v),
                    "totais" => e.totais = v.as_object().map(|m| m.iter().map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0) as u32)).collect()).unwrap_or_default(),
                    _ => e.drive = v["drive"].as_bool().unwrap_or(false),
                }
            }
            false
        });
        e.pedidos.append(&mut pedidos);
        if let Some((enviando, resultado)) = e.ocupado.as_ref().and_then(|(q, r)| r.chegou().cloned().map(|r| (*q, r))) {
            e.ocupado = None;
            match resultado {
                Ok(v) if enviando => self.perfil_salvo(&v),
                Ok(v) => {
                    self.perfil.recado = match v.as_str().unwrap_or("") {
                        "baixado" => "Perfil do Google Drive carregado.",
                        "enviado" => "Não havia PERFIL no Drive: o perfil deste PC foi enviado.",
                        _ => "O perfil já estava em dia.",
                    }
                    .into();
                    self.cabecalho.ler_perfil();
                }
                Err(erro) => self.perfil.recado = erro.trim_start_matches("Error: ").to_string(),
            }
        }
    }

    fn perfil_salvo(&mut self, v: &Value) {
        self.cabecalho.perfil = Perfil::ler(&v["profile"]);
        self.perfil.recado = match v["drive"]["status"].as_str().unwrap_or("") {
            "enviado" => "Perfil salvo neste PC e enviado ao Google Drive.".into(),
            "erro" => format!("Perfil salvo neste PC. Falha ao enviar ao Drive: {}", v["drive"]["message"].as_str().unwrap_or("")),
            "pendente" => "Perfil salvo neste PC. Sem internet agora: será enviado ao Drive quando a conexão voltar.".into(),
            _ => "Perfil salvo neste PC.".into(),
        };
    }

    /// Conquistas de um jogo: (as ganhas, quantas, total conhecido ou 0).
    fn conquistas_de(&self, jogo: &Jogo) -> (Vec<Destaque>, u32, u32) {
        let ganhas: Vec<Destaque> = self.perfil.ganhas.iter().filter(|c| jogo_da_conquista(&c.id) == jogo.id).cloned().collect();
        let feitas = jogo.conquistas.0.max(ganhas.len() as u32);
        let total = jogo.conquistas.1.max(self.perfil.totais.get(&jogo.id).copied().unwrap_or(0));
        (ganhas, feitas, if total >= feitas { total } else { 0 })
    }

    pub fn tela_perfil(&mut self, ui: &mut Ui) {
        self.ler_do_perfil(ui.input(|i| i.time));
        let area = ui.max_rect();
        let perfil = self.cabecalho.perfil.clone();
        if perfil.nome.is_empty() {
            crate::app::girar(ui.ctx(), ui.painter(), area.center(), 14.0);
            return;
        }
        let com_fundo = !perfil.fundo.is_empty();
        if com_fundo {
            ui.painter().rect_filled(area, 0, Color32::from_rgb(3, 4, 4));
        }
        egui::ScrollArea::vertical().id_salt("perfil").auto_shrink(false).show(ui, |ui| {
            let comeco = ui.cursor().min;
            let l = (area.width() - 2.0 * MARGEM).min(MAIOR);
            // A imagem de fundo ocupa a página e some embaixo; ela rola junto.
            if com_fundo {
                let p = ui.painter().clone();
                let lugar = Rect::from_min_size(comeco, vec2(area.width(), area.height().max(1400.0)));
                if self.kit.foto_com_corte(&p, lugar, 0, &perfil.fundo, 0.92, 0) {
                    let fundo = Color32::from_rgb(3, 4, 4);
                    self.kit.degrade_reto(&p, lugar.with_max_y(lugar.top() + lugar.height() * 0.6), 0, Color32::from_black_alpha(15), Color32::from_black_alpha(76), Sentido::Baixo);
                    self.kit.degrade_reto(&p, lugar.with_min_y(lugar.top() + lugar.height() * 0.6), 0, Color32::from_black_alpha(76), fundo, Sentido::Baixo);
                }
            }
            ui.horizontal(|ui| {
                ui.add_space((area.width() - l) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(l);
                    ui.add_space(20.0);
                    self.cabeca_do_perfil(ui, l, &perfil);
                    ui.add_space(16.0);
                    let estreita = area.width() <= 1080.0;
                    let principal = if estreita { l } else { l - LADO - 16.0 };
                    let comeco = ui.cursor().min;
                    let mut esquerda = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(comeco, vec2(principal, f32::INFINITY))).id_salt("principal"));
                    self.vitrine_do_jogo(&mut esquerda, principal, &perfil);
                    self.vitrine_das_conquistas(&mut esquerda, principal, &perfil);
                    self.atividade(&mut esquerda, principal, com_fundo);
                    let mut fim = esquerda.min_rect().bottom();
                    let canto = if estreita { pos2(comeco.x, fim + 16.0) } else { comeco + vec2(principal + 16.0, 0.0) };
                    let lado = if estreita { l } else { LADO };
                    let mut direita = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(canto, vec2(lado, f32::INFINITY))).id_salt("lado"));
                    self.quadro_do_drive(&mut direita, lado, &perfil);
                    self.numeros(&mut direita, lado, com_fundo);
                    fim = fim.max(direita.min_rect().bottom());
                    ui.allocate_rect(Rect::from_min_max(comeco, pos2(comeco.x + l, fim)), Sense::hover());
                    ui.add_space(32.0);
                });
            });
        });
        self.janela_de_edicao(ui.ctx(), &perfil);
    }

    fn quadro_do_perfil(&self, p: &egui::Painter, lugar: Rect) {
        let com_fundo = !self.cabecalho.perfil.fundo.is_empty();
        let (fundo, linha) = if com_fundo { (Color32::from_rgba_unmultiplied(13, 18, 16, 206), branco(20)) } else { (SUPERFICIE, LINHA) };
        p.rect(lugar, 14, fundo, Stroke::new(1.0, linha), StrokeKind::Inside);
    }

    fn cabeca_do_perfil(&mut self, ui: &mut Ui, l: f32, perfil: &Perfil) {
        let estreita = l < 1000.0;
        let foto = if estreita { 120.0 } else { 164.0 };
        let lugar = faixa(ui, l, 256.0);
        let p = ui.painter().clone();
        p.rect_filled(lugar, 18, SUPERFICIE);
        let mostrou = !perfil.faixa.is_empty() && self.kit.foto_com(&p, lugar, 18, &perfil.faixa, if perfil.faixa_escura { 0.55 } else { 1.0 });
        if perfil.faixa.is_empty() {
            self.kit.degrade(&p, lugar, 18, com(VERDE, 0.16), NADA, Sentido::Direita);
        }
        if perfil.faixa_escura && mostrou {
            self.escurecer_faixa(&p, lugar, 18);
        }
        p.rect_stroke(lugar, 18, Stroke::new(1.0, LINHA), StrokeKind::Inside);

        // Foto, com o contorno verde (azul quando um jogo está aberto).
        let jogando = self.jogos.iter().find(|j| self.rodando.contains(&j.id)).cloned();
        let cor = if jogando.is_some() { AZUL_JOGANDO } else { VERDE };
        let quadro = Rect::from_min_size(pos2(lugar.left() + 28.0, lugar.bottom() - 26.0 - foto), Vec2::splat(foto));
        p.add(egui::epaint::Shadow { offset: [0, 16], blur: 32, spread: 0, color: Color32::from_black_alpha(190) }.as_shape(quadro, 20));
        p.rect_filled(quadro.expand(1.0), 21, Color32::from_black_alpha(100));
        p.rect_filled(quadro, 20, SUPERFICIE_2);
        self.kit.degrade(&p, quadro, 20, cor, com(cor, 0.4), Sentido::Baixo);
        let dentro = quadro.shrink(3.0);
        p.rect_filled(dentro, 17, SUPERFICIE_2);
        if perfil.foto.is_empty() || !self.kit.foto(&p, dentro, 17, &perfil.foto) {
            self.kit.icone(&p, Icone::Pessoa, quadro.center(), 56.0, TEXTO_FRACO);
        }

        // Nível, à direita.
        let caixa = Rect::from_min_size(pos2(lugar.right() - 28.0 - LADO, lugar.bottom() - 26.0 - 160.0), vec2(LADO, 160.0));
        p.rect(caixa, 14, Color32::from_rgba_unmultiplied(9, 12, 11, if perfil.faixa_escura { 200 } else { 224 }), Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let progresso = self.perfil.progresso.clone().unwrap_or_default();
        let t = escrever(&p, caixa.min + vec2(17.0, 37.0), Align2::LEFT_CENTER, "Nível", titulo(24.0), TEXTO);
        let anel = cor_do_nivel(progresso.nivel, 0.60, 0.70);
        let texto = progresso.nivel.to_string();
        let largura = (medir(&p, &texto, titulo(18.0)).x + 18.0).max(40.0);
        let r = Rect::from_min_size(pos2(t.right() + 12.0, caixa.top() + 17.0), vec2(largura, 40.0));
        p.add(egui::epaint::Shadow { offset: [0, 0], blur: 14, spread: 0, color: com(anel, 0.5) }.as_shape(r.shrink(2.0), 20));
        p.rect(r, 20, Color32::from_rgb(9, 12, 11), Stroke::new(2.0, anel), StrokeKind::Inside);
        escrever(&p, r.center(), Align2::CENTER_CENTER, &texto, titulo(18.0), TEXTO);
        let trilho = Rect::from_min_size(caixa.min + vec2(17.0, 69.0), vec2(LADO - 34.0, 6.0));
        p.rect_filled(trilho, 3, SUPERFICIE_3);
        let quanto = (((progresso.total - progresso.comeco) / (progresso.proximo - progresso.comeco).max(1.0)) as f32).clamp(0.0, 1.0);
        if quanto > 0.0 {
            let cheio = trilho.with_max_x(trilho.left() + (trilho.width() * quanto).max(3.0));
            self.kit.degrade_reto(&p, cheio, 3, cor_do_nivel(progresso.nivel, 0.45, 0.70), cor_do_nivel(progresso.nivel, 0.62, 0.75), Sentido::Direita);
        }
        if self.perfil.progresso.is_some() {
            let falta = (progresso.proximo - progresso.total).max(0.0) as u64;
            let texto = format!("{} / {} XP · faltam {} para o nível {}", milhares(progresso.total as u64), milhares(progresso.proximo as u64), milhares(falta), progresso.nivel + 1);
            caber(&p, caixa.min + vec2(17.0, 80.0), &texto, corpo(11.5), TEXTO_FRACO, LADO - 34.0, 1);
        }
        let b = Rect::from_min_size(caixa.min + vec2(17.0, 107.0), vec2(LADO - 34.0, 36.0));
        if self.botao_que_acende(ui, b, "editar-perfil", Icone::Lapis, "Editar perfil") {
            self.abrir_edicao(perfil);
        }

        // Nome e a frase, com uma sombra atrás para dar para ler sobre qualquer imagem.
        let x = quadro.right() + 28.0;
        let largura = (caixa.left() - 28.0 - x).max(100.0);
        let nome = compor(&p, &perfil.nome, titulo_forte(34.0), TEXTO, largura, 1);
        let bio = compor(&p, &perfil.bio, corpo(14.0), TEXTO_SUAVE, largura.min(560.0), 4);
        let altura_da_bio = if perfil.bio.is_empty() { 34.0 } else { bio.size().y };
        let base = lugar.bottom() - 32.0;
        let y_bio = base - altura_da_bio;
        let y_presenca = y_bio - 12.0 - if jogando.is_some() { 26.0 } else { 0.0 };
        let y_nome = y_presenca - nome.size().y + 2.0;
        if mostrou && !perfil.faixa_escura {
            let largo = nome.size().x.max(bio.size().x);
            let sombra = Rect::from_min_max(pos2(x - 14.0, y_nome - 4.0), pos2(x + largo + 22.0, base + 2.0));
            let recorte = p.with_clip_rect(lugar.intersect(p.clip_rect()));
            recorte.add(egui::epaint::Shadow { offset: [0, 0], blur: 60, spread: 8, color: Color32::from_rgba_unmultiplied(9, 12, 11, 205) }.as_shape(sombra, 40));
        }
        p.galley(pos2(x, y_nome), nome, TEXTO);
        if let Some(jogo) = &jogando {
            let y = y_presenca + 14.0;
            p.circle_filled(pos2(x + 4.0, y), 4.0, AZUL_JOGANDO);
            let t = escrever(&p, pos2(x + 15.0, y), Align2::LEFT_CENTER, "Jogando agora", forte(13.0), AZUL_JOGANDO);
            caber(&p, pos2(t.right() + 7.0, y - 9.0), &jogo.titulo, forte(13.0), TEXTO, largura - 120.0, 1);
        }
        if perfil.bio.is_empty() {
            let texto = "Escreva algo sobre você…";
            let caixa = Rect::from_min_size(pos2(x, y_bio), vec2(medir(&p, texto, corpo(13.0)).x + 22.0, 32.0));
            let r = ui.interact(caixa, ui.scope_id().with("bio"), Sense::click());
            p.rect_stroke(caixa, 8, Stroke::new(1.0, if r.hovered() { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
            escrever(&p, caixa.center(), Align2::CENTER_CENTER, texto, corpo(13.0), if r.hovered() { TEXTO } else { TEXTO_FRACO });
            mao(&r, true);
            if r.clicked() {
                self.abrir_edicao(perfil);
            }
        } else {
            p.galley(pos2(x, y_bio), bio, TEXTO_SUAVE);
        }
    }

    /// Escurece uma imagem de fundo do jeito da "Imagem escurecida".
    fn escurecer_faixa(&mut self, p: &egui::Painter, lugar: Rect, raio: u8) {
        let f = |a: u8| Color32::from_rgba_unmultiplied(9, 12, 11, a);
        let meio = lugar.left() + lugar.width() * 0.55;
        self.kit.degrade_reto(p, lugar.with_max_x(meio), CornerRadius { nw: raio, sw: raio, ne: 0, se: 0 }, f(209), f(89), Sentido::Direita);
        self.kit.degrade_reto(p, lugar.with_min_x(meio), CornerRadius { nw: 0, sw: 0, ne: raio, se: raio }, f(89), f(191), Sentido::Direita);
        self.kit.degrade_reto(p, lugar, raio, f(25), f(234), Sentido::Baixo);
    }

    /// Botão escuro que fica verde com o mouse em cima.
    fn botao_que_acende(&mut self, ui: &mut Ui, lugar: Rect, id: &str, icone: Icone, texto: &str) -> bool {
        let r = ui.interact(lugar, ui.scope_id().with(id), Sense::click());
        let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
        let p = ui.painter().clone();
        p.rect(lugar, 10, misturar(SUPERFICIE_3, VERDE, perto), Stroke::new(1.0, misturar(LINHA_FORTE, VERDE, perto)), StrokeKind::Inside);
        let cor = misturar(TEXTO, VERDE_TINTA, perto);
        let l = medir(&p, texto, forte(13.0)).x + 22.0;
        let x = lugar.center().x - l / 2.0;
        self.kit.icone(&p, icone, pos2(x + 7.0, lugar.center().y), 14.0, cor);
        escrever(&p, pos2(x + 22.0, lugar.center().y), Align2::LEFT_CENTER, texto, forte(13.0), cor);
        mao(&r, true);
        r.clicked()
    }

    fn vitrine_do_jogo(&mut self, ui: &mut Ui, l: f32, perfil: &Perfil) {
        let escolhido = perfil.favorito.as_ref().and_then(|(id, _)| self.jogos.iter().find(|j| j.id == *id));
        let (jogo, nome) = match escolhido {
            Some(j) => (j.clone(), "Jogo em destaque"),
            None => match self.jogos.iter().max_by(|a, b| a.tempo.total_cmp(&b.tempo)).filter(|j| j.tempo > 0.0) {
                Some(j) => (j.clone(), "Mais jogado"),
                None => return,
            },
        };
        let q = faixa(ui, l, 296.0);
        let p = ui.painter().clone();
        self.quadro_do_perfil(&p, q);
        escrever(&p, q.min + vec2(19.0, 26.0), Align2::LEFT_CENTER, nome, titulo(15.0), TEXTO);
        let arte = Rect::from_min_size(q.min + vec2(19.0, 50.0), vec2(l - 38.0, 229.0));
        let r = ui.interact(arte, ui.scope_id().with("destaque"), Sense::click());
        p.rect_filled(arte, 12, Color32::from_rgb(0x0c, 0x10, 0x0f));
        for origem in [&jogo.heroi, &jogo.larga, &jogo.capa] {
            if self.kit.foto(&p, arte, 12, origem) {
                break;
            }
        }
        let f = |a: u8| Color32::from_rgba_unmultiplied(9, 12, 11, a);
        self.kit.degrade_reto(&p, arte.with_max_x(arte.left() + arte.width() * 0.45), CornerRadius { nw: 12, sw: 12, ne: 0, se: 0 }, f(230), f(115), Sentido::Direita);
        self.kit.degrade_reto(&p, Rect::from_min_max(pos2(arte.left() + arte.width() * 0.45, arte.top()), pos2(arte.left() + arte.width() * 0.75, arte.bottom())), 0, f(115), f(0), Sentido::Direita);
        self.kit.degrade_reto(&p, arte.with_min_y(arte.top() + arte.height() * 0.45), CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }, f(0), f(191), Sentido::Baixo);
        p.rect_stroke(arte, 12, Stroke::new(1.0, if r.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
        mao(&r, true);
        if r.clicked() {
            self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
        }

        let (_, feitas, total) = self.conquistas_de(&jogo);
        let mut numeros = vec![(tempo_registrado(jogo.tempo), "registradas")];
        if feitas > 0 || total > 0 {
            numeros.push((if total > 0 { format!("{feitas}/{total}") } else { feitas.to_string() }, "conquistas"));
        }
        if jogo.ultima > 0 {
            numeros.push((dia_e_mes(jogo.ultima), "última sessão"));
        }
        let mut x = arte.left() + 22.0;
        let y = arte.bottom() - 64.0;
        for (valor, nome) in numeros {
            let a = escrever(&p, pos2(x, y), Align2::LEFT_TOP, &valor, titulo(20.0), Color32::WHITE);
            let b = espacado(&p, pos2(x, y + 28.0), nome, corpo(11.0), Color32::from_rgba_unmultiplied(255, 255, 255, 166), 0.66);
            x = a.right().max(b.right()) + 26.0;
        }
        let logo = Rect::from_min_max(pos2(arte.left() + 22.0, y - 16.0 - 86.0), pos2(arte.left() + 22.0 + 320.0f32.min(arte.width() * 0.6), y - 16.0));
        let mostrou = if jogo.logo.is_empty() { Foto::Falhou } else { self.kit.logo(&p, logo, Align2::LEFT_BOTTOM, &jogo.logo) };
        if matches!(mostrou, Foto::Falhou) {
            let nome = compor(&p, &jogo.titulo, titulo_forte(28.0), Color32::WHITE, arte.width() - 44.0, 2);
            p.galley(pos2(logo.left(), logo.bottom() - nome.size().y), nome, Color32::WHITE);
        }
        ui.add_space(16.0);
    }

    fn vitrine_das_conquistas(&mut self, ui: &mut Ui, l: f32, perfil: &Perfil) {
        let lista: Vec<Destaque> = if perfil.destaques.is_empty() { self.perfil.ganhas.iter().take(VITRINE).cloned().collect() } else { perfil.destaques.clone() };
        let progresso = self.perfil.progresso.clone().unwrap_or_default();
        let com_raridades = !progresso.raridades.is_empty();
        let q = faixa(ui, l, 132.0 + if com_raridades { 38.0 } else { 0.0 });
        let p = ui.painter().clone();
        self.quadro_do_perfil(&p, q);
        escrever(&p, q.min + vec2(19.0, 26.0), Align2::LEFT_CENTER, if perfil.destaques.is_empty() { "Conquistas recentes" } else { "Vitrine de conquistas" }, titulo(15.0), TEXTO);
        let ver = Rect::from_min_max(pos2(q.right() - 104.0, q.top() + 13.0), pos2(q.right() - 16.0, q.top() + 41.0));
        let r = ui.interact(ver, ui.scope_id().with("ver-todas"), Sense::click());
        let cor = if r.hovered() { VERDE } else { TEXTO_FRACO };
        self.kit.icone(&p, Icone::Direita, pos2(ver.right() - 9.0, ver.center().y), 14.0, cor);
        escrever(&p, pos2(ver.right() - 18.0, ver.center().y), Align2::RIGHT_CENTER, "Ver todas", forte(12.5), cor);
        mao(&r, true);
        if r.clicked() {
            self.ir(Rota::Conquistas);
        }

        let meio = q.top() + 82.0;
        let mut x = q.left() + 19.0;
        for (numero, nome) in [(self.perfil.ganhas.len() as u32, "Conquistas"), (progresso.platinas, "Platinados")] {
            let largura = medir(&p, nome, corpo(11.5)).x;
            escrever(&p, pos2(x + largura / 2.0, meio - 9.0), Align2::CENTER_CENTER, &numero.to_string(), titulo(30.0), TEXTO);
            escrever(&p, pos2(x + largura / 2.0, meio + 17.0), Align2::CENTER_CENTER, nome, corpo(11.5), TEXTO_FRACO);
            x += largura + 22.0;
        }
        p.vline(x, meio - 24.0..=meio + 24.0, Stroke::new(1.0, LINHA));
        x += 22.0;
        if lista.is_empty() {
            escrever(&p, pos2(x, meio), Align2::LEFT_CENTER, "Nenhuma conquista desbloqueada ainda.", corpo(13.0), TEXTO_FRACO);
        }
        for (i, c) in lista.iter().enumerate() {
            let caixa = Rect::from_min_size(pos2(x, meio - 32.0), vec2(64.0, 64.0));
            if caixa.right() > q.right() - 16.0 {
                break;
            }
            let r = ui.interact(caixa, ui.scope_id().with(("trofeu", i)), Sense::hover());
            let caixa = if r.hovered() { caixa.translate(vec2(0.0, -2.0)) } else { caixa };
            self.icone_de_conquista(&p, caixa, 12, &c.icone, r.hovered());
            let dica = format!("{} — {}{}", c.nome, c.jogo, if c.descricao.is_empty() { String::new() } else { format!("\n{}", c.descricao) });
            r.on_hover_text(dica);
            x += 74.0;
        }
        if com_raridades {
            let mut x = q.left() + 19.0;
            let y = q.bottom() - 30.0;
            for (i, quantas) in &progresso.raridades {
                let (_, nome, cor) = RARIDADES[*i];
                let (a, b) = (medir(&p, nome, corpo(11.5)).x, medir(&p, &quantas.to_string(), negrito(11.5)).x);
                let caixa = Rect::from_min_size(pos2(x, y - 12.0), vec2(a + b + 38.0, 24.0));
                p.rect(caixa, 12, branco(10), Stroke::new(1.0, LINHA), StrokeKind::Inside);
                p.circle_filled(pos2(x + 13.5, y), 3.5, cor);
                escrever(&p, pos2(x + 23.0, y), Align2::LEFT_CENTER, nome, corpo(11.5), TEXTO_SUAVE);
                escrever(&p, pos2(x + 29.0 + a, y), Align2::LEFT_CENTER, &quantas.to_string(), negrito(11.5), cor);
                x = caixa.right() + 6.0;
            }
        }
        ui.add_space(16.0);
    }

    pub fn icone_de_conquista(&mut self, p: &egui::Painter, caixa: Rect, raio: u8, icone: &str, perto: bool) {
        p.rect_filled(caixa, raio, SUPERFICIE_2);
        if icone.is_empty() || !self.kit.foto(p, caixa, raio, icone) {
            self.kit.icone(p, Icone::Trofeu, caixa.center(), caixa.width() * 0.36, VERDE);
        }
        p.rect_stroke(caixa, raio, Stroke::new(1.0, if perto { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
    }

    fn atividade(&mut self, ui: &mut Ui, l: f32, com_fundo: bool) {
        let mut recentes: Vec<Jogo> = self.jogos.iter().filter(|j| j.ultima > 0).cloned().collect();
        recentes.sort_by_key(|j| -j.ultima);
        let ultimamente = recentes.iter().filter(|j| agora() - j.ultima < 14 * 86_400).count();
        recentes.truncate(3);
        let dados: Vec<_> = recentes.iter().map(|j| self.conquistas_de(j)).collect();
        let altura_do_jogo = |i: usize| if dados[i].1 > 0 || dados[i].2 > 0 { 156.0 } else { 102.0 };
        let lista: f32 = if recentes.is_empty() { 30.0 } else { (0..recentes.len()).map(|i| altura_do_jogo(i) + 10.0).sum::<f32>() - 10.0 };
        let q = faixa(ui, l, 46.0 + 17.0 + lista + 14.0 + 18.0 + 18.0);
        let p = ui.painter().clone();
        self.quadro_do_perfil(&p, q);
        let topo = q.with_max_y(q.top() + 46.0);
        let raio = CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 };
        p.rect_filled(topo.shrink2(vec2(1.0, 0.0)), raio, SUPERFICIE_2);
        self.kit.degrade_reto(&p, topo.with_max_x(topo.left() + l * 0.6), CornerRadius { ne: 0, ..raio }, com(VERDE, 0.08), NADA, Sentido::Direita);
        p.hline(topo.x_range(), topo.bottom(), Stroke::new(1.0, LINHA));
        escrever(&p, topo.left_center() + vec2(19.0, 0.0), Align2::LEFT_CENTER, "Atividade recente", titulo(15.0), TEXTO);
        let resumo = match ultimamente {
            0 => format!("{} no total", tempo_registrado(self.jogos.iter().map(|j| j.tempo).sum())),
            1 => "1 jogo nas últimas 2 semanas".into(),
            n => format!("{n} jogos nas últimas 2 semanas"),
        };
        escrever(&p, topo.right_center() - vec2(19.0, 0.0), Align2::RIGHT_CENTER, &resumo, corpo(13.0), TEXTO_SUAVE);
        let _ = com_fundo;

        let mut y = topo.bottom() + 17.0;
        if recentes.is_empty() {
            escrever(&p, pos2(q.left() + 19.0, y), Align2::LEFT_TOP, "Os jogos abertos pela Medusa aparecem aqui.", corpo(13.0), TEXTO_FRACO);
        }
        for (i, jogo) in recentes.iter().enumerate() {
            let (ganhas, feitas, total) = &dados[i];
            let caixa = Rect::from_min_size(pos2(q.left() + 19.0, y), vec2(l - 38.0, altura_do_jogo(i)));
            let cima = caixa.with_max_y(caixa.top() + 102.0);
            let r = ui.interact(cima, ui.scope_id().with(("atividade", &jogo.id)), Sense::click());
            p.rect_filled(caixa, 12, SUPERFICIE_2);
            if r.hovered() {
                let base = if caixa.height() > 110.0 { 0 } else { 12 };
                p.rect_filled(cima, CornerRadius { nw: 12, ne: 12, sw: base, se: base }, SUPERFICIE_3);
            }
            let capsula = Rect::from_min_size(caixa.min + vec2(11.0, 11.0), vec2(168.0, 80.0));
            p.rect_filled(capsula, 8, Color32::from_rgb(0x0c, 0x10, 0x0f));
            if ![&jogo.larga, &jogo.heroi, &jogo.capa].into_iter().any(|o| self.kit.foto(&p, capsula, 8, o)) {
                escrever(&p, capsula.center(), Align2::CENTER_CENTER, &jogo.titulo.chars().next().unwrap_or(' ').to_string(), titulo(26.0), TEXTO_FRACO);
            }
            caber(&p, pos2(capsula.right() + 16.0, caixa.top() + 11.0), &jogo.titulo, titulo(15.0), if r.hovered() { VERDE_FORTE } else { TEXTO }, caixa.width() - 215.0, 1);
            escrever(&p, pos2(caixa.right() - 11.0, caixa.top() + 63.0), Align2::RIGHT_CENTER, &format!("{} registradas", tempo_registrado(jogo.tempo)), corpo(12.5), TEXTO_FRACO);
            escrever(&p, pos2(caixa.right() - 11.0, caixa.top() + 82.0), Align2::RIGHT_CENTER, &quando_jogou(jogo.ultima), corpo(12.5), TEXTO_FRACO);
            mao(&r, true);
            if r.clicked() {
                self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
            }
            if caixa.height() > 110.0 {
                let base = caixa.with_min_y(cima.bottom());
                p.rect_filled(base, CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }, Color32::from_black_alpha(46));
                p.hline(base.x_range(), base.top(), Stroke::new(1.0, LINHA));
                self.kit.icone(&p, Icone::Trofeu, base.left_center() + vec2(21.0, 0.0), 16.0, VERDE);
                let mut x = base.right() - 13.0;
                for c in ganhas.iter().take(6).rev() {
                    x -= 34.0;
                    let quadro = Rect::from_min_size(pos2(x, base.center().y - 17.0), vec2(34.0, 34.0));
                    self.icone_de_conquista(&p, quadro, 7, &c.icone, false);
                    ui.interact(quadro, ui.scope_id().with(("da-atividade", &c.id)), Sense::hover()).on_hover_text(&c.nome);
                    x -= 6.0;
                }
                let trilho = Rect::from_min_max(pos2(base.left() + 41.0, base.center().y + 9.0), pos2(x - 6.0, base.center().y + 15.0));
                let texto = match (*total, *feitas) {
                    (0, 1) => "1 conquista".into(),
                    (0, n) => format!("{n} conquistas"),
                    (t, n) => format!("{n} / {t} conquistas"),
                };
                escrever(&p, pos2(trilho.left(), base.center().y - 6.0), Align2::LEFT_CENTER, &texto, forte(12.5), TEXTO);
                p.rect_filled(trilho, 3, SUPERFICIE_3);
                let parte = if *total > 0 { *feitas as f32 / *total as f32 } else { 1.0 };
                if parte > 0.0 {
                    self.kit.degrade_reto(&p, trilho.with_max_x(trilho.left() + trilho.width() * parte), 3, VERDE, VERDE_FORTE, Sentido::Direita);
                }
            }
            p.rect_stroke(caixa, 12, Stroke::new(1.0, LINHA), StrokeKind::Inside);
            y = caixa.bottom() + 10.0;
        }

        let mut x = q.right() - 19.0;
        for (nome, rota) in [("Conquistas", Rota::Conquistas), ("Biblioteca", Rota::Biblioteca)] {
            let l = medir(&p, nome, forte(12.5)).x;
            let lugar = Rect::from_min_max(pos2(x - l, q.bottom() - 40.0), pos2(x, q.bottom() - 14.0));
            let r = ui.interact(lugar, ui.scope_id().with(nome), Sense::click());
            escrever(&p, lugar.center(), Align2::CENTER_CENTER, nome, forte(12.5), if r.hovered() { VERDE } else { TEXTO_FRACO });
            mao(&r, true);
            if r.clicked() {
                self.ir(rota);
            }
            x = lugar.left() - 14.0;
        }
    }

    fn quadro_do_drive(&mut self, ui: &mut Ui, l: f32, perfil: &Perfil) {
        let ligado = self.perfil.drive;
        let em_dia = ligado && perfil.sincronizado > 0 && perfil.sincronizado == perfil.mudado;
        let jogando = self.jogos.iter().find(|j| self.rodando.contains(&j.id)).cloned();
        let p = ui.painter().clone();
        let recado = compor(&p, &self.perfil.recado, corpo(13.0), TEXTO_FRACO, l - 38.0, 5);
        let mut altura = 34.0 + 42.0;
        altura += if jogando.is_some() { 56.0 } else { 0.0 } + if ligado { 44.0 } else { 0.0 } + if self.perfil.recado.is_empty() { 0.0 } else { recado.size().y + 10.0 };
        let q = faixa(ui, l, altura);
        self.quadro_do_perfil(&p, q);
        let (e, d) = (q.left() + 19.0, q.right() - 19.0);
        let mut y = q.top() + 17.0;
        if let Some(jogo) = jogando {
            let caixa = Rect::from_min_max(pos2(e, y), pos2(d, y + 46.0));
            let r = ui.interact(caixa, ui.scope_id().with("jogando"), Sense::click());
            p.rect(caixa, 10, com(AZUL_JOGANDO, 0.1), Stroke::new(1.0, com(AZUL_JOGANDO, 0.3)), StrokeKind::Inside);
            self.kit.foto(&p, Rect::from_min_size(caixa.min + vec2(10.0, 9.0), vec2(28.0, 28.0)), 6, &jogo.icone);
            escrever(&p, caixa.min + vec2(48.0, 14.0), Align2::LEFT_CENTER, "Jogando agora", forte(11.0), AZUL_JOGANDO);
            caber(&p, caixa.min + vec2(48.0, 22.0), &jogo.titulo, forte(13.0), TEXTO, caixa.width() - 58.0, 1);
            mao(&r, true);
            if r.clicked() {
                self.abrir_jogo(&jogo.loja, &jogo.objeto, &jogo.titulo);
            }
            y += 56.0;
        }
        let quadro = Rect::from_min_size(pos2(e, y), vec2(42.0, 42.0));
        if em_dia {
            p.add(egui::epaint::Shadow { offset: [0, 0], blur: 14, spread: 0, color: com(VERDE, 0.35) }.as_shape(quadro.shrink(3.0), 12));
        }
        p.rect_filled(quadro, 12, SUPERFICIE);
        p.rect(quadro, 12, if em_dia { com(VERDE, 0.12) } else { SUPERFICIE_3 }, Stroke::new(1.0, if em_dia { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
        self.kit.icone(&p, Icone::Nuvem, quadro.center(), 20.0, if em_dia { VERDE } else { TEXTO_FRACO });
        if em_dia {
            let c = quadro.max - vec2(5.0, 5.0);
            p.circle(c, 8.0, VERDE, Stroke::new(2.0, SUPERFICIE));
            self.kit.icone(&p, Icone::Visto, c, 10.0, VERDE_TINTA);
        }
        let (nome, detalhe) = if !ligado {
            ("Só neste PC", "Ative “Salvar no Drive” nos Ajustes".to_string())
        } else if em_dia {
            ("Sincronizado com o Drive", data_curta(perfil.sincronizado))
        } else {
            ("Alterações para enviar", "O perfil ainda não foi enviado ao Google Drive".to_string())
        };
        caber(&p, pos2(e + 54.0, y + 1.0), nome, titulo(15.0), if em_dia { VERDE } else { TEXTO }, d - e - 54.0, 1);
        caber(&p, pos2(e + 54.0, y + 22.0), &detalhe, corpo(12.0), TEXTO_FRACO, d - e - 54.0, 1);
        y += 52.0;
        if ligado {
            let metade = (d - e - 8.0) / 2.0;
            let livre = self.perfil.ocupado.is_none();
            if self.kit.botao(ui, Rect::from_min_size(pos2(e, y), vec2(metade, 34.0)), "enviar-perfil", "Enviar", Some(Icone::Enviar), Estilo::Contorno, livre).clicked() {
                self.perfil.recado = "Enviando o PERFIL ao Google Drive…".into();
                self.perfil.ocupado = Some((true, motor().api("post", "/local/profile", json!({}))));
            }
            if self.kit.botao(ui, Rect::from_min_size(pos2(e + metade + 8.0, y), vec2(metade, 34.0)), "baixar-perfil", "Baixar", Some(Icone::Baixar), Estilo::Contorno, livre).clicked() {
                self.perfil.recado = "Procurando o PERFIL no Google Drive…".into();
                self.perfil.ocupado = Some((false, motor().api("post", "/local/profile/pull", json!({ "force": true }))));
            }
            y += 44.0;
        }
        if !self.perfil.recado.is_empty() {
            p.galley(pos2(e, y), recado, TEXTO_FRACO);
        }
        ui.add_space(16.0);
    }

    fn numeros(&mut self, ui: &mut Ui, l: f32, _com_fundo: bool) {
        let progresso = self.perfil.progresso.clone();
        let platinas = progresso.as_ref().map_or(0, |p| p.platinas);
        let mut linhas: Vec<(&str, String, Option<Rota>)> = vec![
            ("Jogos", self.jogos.len().to_string(), Some(Rota::Biblioteca)),
            ("Conquistas", self.perfil.ganhas.len().to_string(), Some(Rota::Conquistas)),
            ("Platinados", platinas.to_string(), Some(Rota::Conquistas)),
            ("Tempo de jogo", tempo_registrado(self.jogos.iter().map(|j| j.tempo).sum()), None),
        ];
        if let Some(p) = &progresso {
            linhas.push(("XP total", milhares(p.total as u64), None));
        }
        let q = faixa(ui, l, 20.0 + linhas.len() as f32 * 44.0);
        let p = ui.painter().clone();
        self.quadro_do_perfil(&p, q);
        for (i, (nome, valor, rota)) in linhas.into_iter().enumerate() {
            let linha = Rect::from_min_size(q.min + vec2(9.0, 10.0 + i as f32 * 44.0), vec2(l - 18.0, 42.0));
            let r = ui.interact(linha, ui.scope_id().with(nome), if rota.is_some() { Sense::click() } else { Sense::hover() });
            let perto = r.hovered() && rota.is_some();
            if perto {
                p.rect_filled(linha, 8, SUPERFICIE_2);
            }
            let t = escrever(&p, linha.left_center() + vec2(10.0, 1.0), Align2::LEFT_CENTER, nome, corpo(14.0), if perto { TEXTO } else { TEXTO_SUAVE });
            escrever(&p, pos2(t.right() + 10.0, linha.center().y), Align2::LEFT_CENTER, &valor, titulo_fino(20.0), if perto { VERDE } else { TEXTO_FRACO });
            mao(&r, rota.is_some());
            let clicou = r.clicked();
            if nome == "Platinados" && progresso.as_ref().is_some_and(|p| !p.nomes_das_platinas.is_empty()) {
                r.on_hover_text(&progresso.as_ref().unwrap().nomes_das_platinas);
            }
            if let Some(rota) = rota.filter(|_| clicou) {
                self.ir(rota);
            }
        }
    }

    // ---- edição ----

    fn abrir_edicao(&mut self, perfil: &Perfil) {
        self.perfil.edicao = Some(Edicao {
            nome: perfil.nome.clone(),
            bio: perfil.bio.clone(),
            favorito: perfil.favorito.as_ref().map(|f| f.0.clone()).unwrap_or_default(),
            imagens: [None, None, None],
            escura: perfil.faixa_escura,
            vitrine: perfil.destaques.iter().map(|d| d.id.clone()).collect(),
            busca: String::new(),
            escolha: None,
            enviado: None,
            erro: String::new(),
        });
    }

    fn janela_de_edicao(&mut self, tela: &egui::Context, perfil: &Perfil) {
        let Some(mut e) = self.perfil.edicao.take() else { return };
        if let Some((qual, resultado)) = e.escolha.as_ref().and_then(|(q, r)| r.chegou().cloned().map(|r| (*q, r))) {
            e.escolha = None;
            if let Some(caminho) = resultado.ok().and_then(|v| v["filePaths"][0].as_str().map(String::from)) {
                e.imagens[qual] = Some(caminho);
            }
        }
        if let Some(resultado) = e.enviado.as_ref().and_then(Resposta::chegou).cloned() {
            e.enviado = None;
            match resultado {
                Ok(v) => {
                    self.perfil_salvo(&v);
                    return;
                }
                Err(erro) => e.erro = erro.trim_start_matches("Error: ").to_string(),
            }
        }
        let previa = |i: usize, atual: &str| match &e.imagens[i] {
            None => atual.to_string(),
            Some(c) if c.is_empty() => String::new(),
            Some(c) => format!("local:{c}"),
        };
        let (foto, banner, fundo) = (previa(0, &perfil.foto), previa(1, &perfil.faixa), previa(2, &perfil.fundo));
        // As da vitrine que vieram de outro PC continuam na lista.
        let mut opcoes: Vec<Destaque> = perfil.destaques.iter().filter(|d| !self.perfil.ganhas.iter().any(|g| g.id == d.id)).cloned().collect();
        opcoes.extend(self.perfil.ganhas.iter().cloned());
        let procurado = super::biblioteca::simples(e.busca.trim());
        opcoes.retain(|d| procurado.is_empty() || super::biblioteca::simples(&format!("{} {}", d.nome, d.jogo)).contains(&procurado));
        opcoes.truncate(200);
        let mut nomes: Vec<(String, String)> = self.jogos.iter().map(|j| (j.id.clone(), j.titulo.clone())).collect();
        if let Some(f) = perfil.favorito.as_ref().filter(|f| !nomes.iter().any(|n| n.0 == f.0)) {
            nomes.push(f.clone());
        }
        nomes.sort_by_cached_key(|n| super::biblioteca::simples(&n.1));
        let mut escolher = None;
        let mut enviar = false;
        let fora = janela_com_titulo(&mut self.kit, tela, "editar-perfil", "Editar perfil", "", 800.0, |kit, ui, l| {
            let p = ui.painter().clone();
            // Banner com a foto por cima.
            let faixa_de_cima = faixa(ui, l, 176.0);
            let quadro = faixa_de_cima.with_max_y(faixa_de_cima.top() + 140.0);
            kit.degrade(&p, quadro, 8, Color32::from_rgb(0x25, 0x35, 0x66), Color32::from_rgb(0x13, 0x5e, 0x50), Sentido::Direita);
            if banner.is_empty() || !kit.foto(&p, quadro, 8, &banner) {
                if banner.is_empty() {
                    escrever(&p, quadro.right_top() + vec2(-14.0, 20.0), Align2::RIGHT_CENTER, "Sem banner", corpo(12.0), TEXTO_SUAVE);
                }
            }
            p.rect_stroke(quadro, 8, Stroke::new(1.0, LINHA), StrokeKind::Inside);
            let c = pos2(quadro.left() + 56.0, quadro.bottom() - 4.0);
            p.circle_filled(c, 40.0, SUPERFICIE);
            if foto.is_empty() || !kit.foto(&p, Rect::from_center_size(c, Vec2::splat(74.0)), 37, &foto) {
                p.circle_filled(c, 37.0, Color32::from_rgb(0x0b, 0x0f, 0x0e));
                kit.icone(&p, Icone::Pessoa, c, 32.0, TEXTO_SUAVE);
            }
            ui.add_space(10.0);
            let mut x = ui.cursor().left();
            let linha = faixa(ui, l, 38.0);
            for (i, nome, icone, mostrar, tirar) in [
                (0, "Trocar avatar", Icone::Pessoa, true, false),
                (0, "Remover avatar", Icone::Lixeira, !foto.is_empty(), true),
                (1, "Trocar banner", Icone::Imagem, true, false),
                (1, "Remover banner", Icone::Lixeira, !banner.is_empty(), true),
            ] {
                if !mostrar {
                    continue;
                }
                let w = kit.largura_do_botao(&p, nome, true, 13.0);
                if kit.botao(ui, Rect::from_min_size(pos2(x, linha.top()), vec2(w, 38.0)), nome, nome, Some(icone), Estilo::Contorno, e.escolha.is_none()).clicked() {
                    if tirar {
                        e.imagens[i] = Some(String::new());
                    } else {
                        escolher = Some(i);
                    }
                }
                x += w + 8.0;
            }
            ui.add_space(16.0);

            if !banner.is_empty() {
                rotulo(ui, l, "Aparência do banner");
                let linha = faixa(ui, l, 142.0);
                let w = (l - 12.0) / 2.0;
                for (i, (nome, dica)) in [("Imagem original", "Mostra as cores e o brilho da imagem."), ("Imagem escurecida", "Deixa a imagem discreta, atrás do texto.")].into_iter().enumerate() {
                    let caixa = Rect::from_min_size(linha.min + vec2(i as f32 * (w + 12.0), 0.0), vec2(w, 142.0));
                    let r = ui.interact(caixa, ui.scope_id().with(nome), Sense::click());
                    let amostra = caixa.with_max_y(caixa.top() + 84.0);
                    let cantos = CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 };
                    p.rect_filled(amostra, cantos, FUNDO);
                    kit.foto_com(&p, amostra, cantos, &banner, if i == 1 { 0.35 } else { 1.0 });
                    let t = compor(&p, &e.nome, negrito(15.0), Color32::WHITE, w - 36.0, 1);
                    let onde = pos2(amostra.left() + 16.0, amostra.bottom() - 34.0);
                    if i == 0 {
                        p.rect_filled(Rect::from_min_size(onde - vec2(8.0, 2.0), t.size() + vec2(16.0, 4.0)), 8, Color32::from_rgba_unmultiplied(9, 12, 11, 189));
                    }
                    p.galley(onde, t, Color32::WHITE);
                    escrever(&p, amostra.left_bottom() + vec2(12.0, 19.0), Align2::LEFT_CENTER, nome, negrito(14.0), TEXTO);
                    escrever(&p, amostra.left_bottom() + vec2(12.0, 39.0), Align2::LEFT_CENTER, dica, corpo(12.0), TEXTO_SUAVE);
                    p.rect_stroke(caixa, 10, Stroke::new(2.0, if e.escura == (i == 1) { VERDE } else if r.hovered() { branco(64) } else { LINHA }), StrokeKind::Inside);
                    mao(&r, true);
                    if r.clicked() {
                        e.escura = i == 1;
                    }
                }
                ui.add_space(16.0);
            }

            // Fundo da página.
            let caixa = faixa(ui, l, 76.0);
            p.rect(caixa, 12, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
            let amostra = Rect::from_min_size(caixa.min + vec2(10.0, 10.0), vec2(96.0, 56.0));
            p.rect_filled(amostra, 8, Color32::from_rgb(0x0c, 0x10, 0x0f));
            if fundo.is_empty() || !kit.foto(&p, amostra, 8, &fundo) {
                kit.icone(&p, Icone::Imagem, amostra.center(), 16.0, TEXTO_FRACO);
            }
            let mut d = caixa.right() - 10.0;
            for (nome, icone, tirar) in [("Remover", Icone::Lixeira, true), (if fundo.is_empty() { "Escolher fundo" } else { "Trocar fundo" }, Icone::Imagem, false)] {
                if tirar && fundo.is_empty() {
                    continue;
                }
                let w = kit.largura_do_botao(&p, nome, true, 13.0);
                d -= w;
                if kit.botao(ui, Rect::from_min_size(pos2(d, caixa.center().y - 19.0), vec2(w, 38.0)), ("fundo", tirar), nome, Some(icone), Estilo::Contorno, e.escolha.is_none()).clicked() {
                    if tirar {
                        e.imagens[2] = Some(String::new());
                    } else {
                        escolher = Some(2);
                    }
                }
                d -= 8.0;
            }
            escrever(&p, caixa.min + vec2(120.0, 24.0), Align2::LEFT_CENTER, "Fundo do perfil", negrito(14.0), TEXTO);
            caber(&p, caixa.min + vec2(120.0, 36.0), "Imagem ou GIF (até 20 MB) que cobre a página toda, atrás do perfil.", corpo(12.0), TEXTO_FRACO, d - caixa.left() - 126.0, 2);
            ui.add_space(16.0);

            campo_com_nome(kit, ui, l, "perfil-nome", "Nickname", &mut e.nome, "", "", 64);
            ui.add_space(16.0);
            let t = faixa(ui, l, 26.0);
            escrever(&p, t.min, Align2::LEFT_TOP, "Sobre mim", forte(13.0), TEXTO_SUAVE);
            escrever(&p, t.right_top(), Align2::RIGHT_TOP, &format!("{}/200", e.bio.chars().count()), corpo(12.0), TEXTO_FRACO);
            let campo = faixa(ui, l, 40.0);
            kit.campo(ui, campo, "perfil-bio", &mut e.bio, "Uma frase sobre você (aparece embaixo do nickname)", None);
            if e.bio.chars().count() > 200 {
                e.bio = e.bio.chars().take(200).collect();
            }
            ui.add_space(16.0);
            rotulo(ui, l, "Jogo em destaque");
            let campo = faixa(ui, l, 40.0);
            let mut textos = vec!["Automático — o mais jogado"];
            textos.extend(nomes.iter().map(|n| n.1.as_str()));
            let atual = nomes.iter().position(|n| n.0 == e.favorito).map_or(0, |i| i + 1);
            if let Some(i) = lista(kit, ui, campo, "jogo-em-destaque", &textos, atual) {
                e.favorito = if i == 0 { String::new() } else { nomes[i - 1].0.clone() };
            }
            ui.add_space(16.0);

            let t = faixa(ui, l, 28.0);
            kit.icone(&p, Icone::Trofeu, t.left_center() + vec2(8.0, 0.0), 16.0, TEXTO_SUAVE);
            escrever(&p, t.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, "Vitrine de conquistas", titulo(14.0), TEXTO);
            escrever(&p, t.right_center(), Align2::RIGHT_CENTER, &format!("{}/{VITRINE}", e.vitrine.len()), corpo(12.0), TEXTO_FRACO);
            let campo = faixa(ui, l, 40.0);
            kit.campo(ui, campo, "perfil-busca", &mut e.busca, "Procurar conquista ou jogo", Some(Icone::Busca));
            ui.add_space(8.0);
            if opcoes.is_empty() {
                let texto = if procurado.is_empty() { "Nenhuma conquista desbloqueada ainda. Jogue e volte aqui!" } else { "Nada encontrado." };
                let t = faixa(ui, l, 24.0);
                escrever(&p, t.left_center(), Align2::LEFT_CENTER, texto, corpo(13.0), TEXTO_FRACO);
            } else {
                let w = (l - 12.0 - 16.0) / 3.0;
                egui::ScrollArea::vertical().id_salt("opcoes").max_height(280.0).auto_shrink([false, true]).show_rows(ui, 68.0, opcoes.len().div_ceil(3), |ui, linhas| {
                    for n in linhas {
                        let linha = faixa(ui, l, 68.0);
                        for (c, d) in opcoes.iter().skip(n * 3).take(3).enumerate() {
                            let caixa = Rect::from_min_size(linha.min + vec2(c as f32 * (w + 8.0), 0.0), vec2(w, 60.0));
                            let r = ui.interact(caixa, ui.scope_id().with(&d.id), Sense::click());
                            let marcada = e.vitrine.contains(&d.id);
                            let p = ui.painter().clone();
                            p.rect(caixa, 8, if marcada { com(VERDE, 0.10) } else { branco(if r.hovered() { 14 } else { 7 }) }, Stroke::new(1.0, if marcada { VERDE } else { LINHA }), StrokeKind::Inside);
                            let quadro = Rect::from_min_size(caixa.min + vec2(8.0, 10.0), vec2(40.0, 40.0));
                            p.rect_filled(quadro, 6, SUPERFICIE_3);
                            if d.icone.is_empty() || !kit.foto(&p, quadro, 6, &d.icone) {
                                kit.icone(&p, Icone::Trofeu, quadro.center(), 16.0, VERDE);
                            }
                            caber(&p, caixa.min + vec2(56.0, 11.0), &d.nome, negrito(13.0), TEXTO, w - 88.0, 1);
                            caber(&p, caixa.min + vec2(56.0, 31.0), &d.jogo, corpo(11.5), TEXTO_FRACO, w - 88.0, 1);
                            kit.icone(&p, if marcada { Icone::VistoCheio } else { Icone::VistoCirculo }, caixa.right_center() - vec2(18.0, 0.0), 16.0, if marcada { VERDE } else { TEXTO_FRACO });
                            mao(&r, true);
                            if r.clicked() {
                                if marcada {
                                    e.vitrine.retain(|i| *i != d.id);
                                } else if e.vitrine.len() < VITRINE {
                                    e.vitrine.push(d.id.clone());
                                }
                            }
                            r.on_hover_text(&d.descricao);
                        }
                    }
                });
            }
            if !e.erro.is_empty() {
                let t = compor(&p, &e.erro, corpo(13.0), PERIGO, l, 3);
                ui.add_space(8.0);
                let lugar = faixa(ui, l, t.size().y);
                p.galley(lugar.min, t, PERIGO);
            }
            let livre = e.enviado.is_none();
            match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, livre), (if livre { "Salvar perfil" } else { "Salvando…" }, Estilo::Principal, livre && !e.nome.trim().is_empty())]) {
                Some(0) => return true,
                Some(_) => enviar = true,
                None => {}
            }
            false
        });
        if let Some(i) = escolher {
            let filtros = json!([{ "name": "Imagem", "extensions": ["png", "jpg", "jpeg", "gif", "webp"] }]);
            e.escolha = Some((i, motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": filtros }]))));
        }
        if enviar {
            let mut dados = json!({
                "nickname": e.nome, "bio": e.bio, "favoriteGame": if e.favorito.is_empty() { Value::Null } else { json!(e.favorito) },
                "featured": e.vitrine, "bannerStyle": if e.escura { "escuro" } else { "original" },
            });
            for (campo, imagem) in CAMPOS.into_iter().zip(&e.imagens) {
                if let Some(caminho) = imagem {
                    dados[campo] = if caminho.is_empty() { Value::Null } else { json!(caminho) };
                }
            }
            e.erro.clear();
            e.enviado = Some(motor().api("post", "/local/profile", dados));
        }
        if !fora {
            self.perfil.edicao = Some(e);
        }
    }
}

fn quando_jogou(quando: i64) -> String {
    match (agora() - quando).max(0) / 86_400 {
        0 => "jogado hoje".into(),
        1 => "jogado ontem".into(),
        _ => format!("jogado pela última vez em {}", dia_e_mes(quando)),
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn jogo_de_uma_conquista() {
        assert_eq!(super::jogo_da_conquista("steam:883710:ACH_1:B"), "steam:883710");
        assert_eq!(super::jogo_da_conquista("custom:abc"), "custom:abc");
    }
}
