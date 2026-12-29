//! Página de um jogo: a arte, a barra de jogar, a vitrine e os cartões do lado.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota, LARGURA_MAXIMA, MARGEM};
use crate::dados::{agora, medalha, milhares, tempo_atras, tempo_de_jogo, tempo_por_extenso, Item, Jogo, Linux, Opcao, Tom};
use crate::imagens::Foto;
use crate::motor::{motor, Resposta};
use crate::rico::{self, Bloco};
use crate::telas::conquistas::{origem, Conquista};

#[derive(Default)]
pub struct Estado {
    chave: String,
    velho: bool,
    pedidos: Vec<(&'static str, Resposta)>,
    pub ficha: Ficha,
    pub(super) ficha_chegou: bool,
    /// A Steam marca o jogo como só para adultos; pergunta uma vez por visita.
    improprio: bool,
    pub arte: Item,
    opcoes: Vec<Opcao>,
    pub opcoes_chegaram: bool,
    pub(super) linux: Option<Linux>,
    testes: Value,
    ver_testes: bool,
    pub conquistas: Vec<Conquista>,
    pub conquistas_chegaram: bool,
    pub lista_de_conquistas: super::conquistas::Estado,
    /// Como a Medusa acompanha as conquistas deste jogo.
    rastreio: Value,
    rastreio_aberto: bool,
    /// O que mudou no jogo desde a última pergunta (programa, última partida, conquistas).
    rastreado: Option<(String, i64, usize)>,
    trocando_dll: Option<Resposta>,
    avaliacoes: Option<(u32, u64, u32)>,
    pub(super) duracao: Vec<(String, String, String)>,
    drive: Value,
    instalador: bool,
    instalando: Option<Resposta>,
    texto_aberto: bool,
    pub(super) requisitos: usize,
    requisitos_fechados: bool,
    idiomas_fechados: bool,
    duracao_fechada: bool,
    pub midia: super::midia::Estado,
    pub baixar: super::baixar::Estado,
    /// Jogo lido para tirar dele o número de opções novas.
    pub novidades_vistas: Option<(String, Resposta)>,
    pub opcoes_do_jogo: super::opcoes::Estado,
    pub versoes: super::versoes::Estado,
    pub saves: super::saves::Estado,
    pub traducao: super::traducao::Estado,
    /// O que abrir assim que a página estiver pronta: "baixar" ou "gerenciar".
    pub ao_chegar: &'static str,
}

#[derive(Default)]
pub struct Ficha {
    pub nome: String,
    pub(super) resumo: Vec<Bloco>,
    pub(super) sobre: Vec<Bloco>,
    /// Por que não há descrição (jogo que não foi achado na loja).
    motivo: String,
    pub midias: Vec<super::midia::Midia>,
    pub(super) empresa: String,
    pub(super) editora: String,
    pub(super) lancamento: String,
    generos: Vec<String>,
    pub(super) requisitos: [Vec<Bloco>; 2],
    pub(super) idiomas: Vec<(String, bool)>,
    pub idiomas_cru: Value,
}

impl Ficha {
    fn ler(v: &Value) -> Ficha {
        let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
        let sobre = v["about_the_game"].as_str().filter(|t| !t.is_empty()).or(v["detailed_description"].as_str()).unwrap_or("");
        let idiomas = v["supported_languages"].as_str().unwrap_or("");
        Ficha {
            nome: texto(&v["name"]),
            resumo: rico::ler(v["short_description"].as_str().unwrap_or("")),
            sobre: rico::ler(sobre),
            motivo: String::new(),
            midias: super::midia::Midia::lista(v),
            empresa: texto(&v["developers"][0]),
            editora: texto(&v["publishers"][0]),
            lancamento: texto(&v["release_date"]["date"]),
            generos: v["genres"].as_array().map(|l| l.iter().filter_map(|g| g["description"].as_str().or(g["name"].as_str())).filter(|g| !g.is_empty()).take(5).map(String::from).collect()).unwrap_or_default(),
            requisitos: ["minimum", "recommended"].map(|q| rico::ler(v["pc_requirements"][q].as_str().unwrap_or(""))),
            idiomas: idiomas.split("<br>").next().unwrap_or("").split(',').map(|i| (rico::simples(&i.replace("<strong>*</strong>", "")).trim().to_string(), i.contains('*'))).filter(|i| !i.0.is_empty()).collect(),
            idiomas_cru: v["supported_languages"].clone(),
        }
    }
}

impl Estado {
    /// As opções de download deste jogo.
    pub fn opcoes(&self) -> Vec<Opcao> {
        self.opcoes.clone()
    }

    pub fn ficha_pronta(&self) -> bool {
        self.ficha_chegou
    }

    /// (loja, código) do jogo desta página.
    pub fn partes(&self) -> Option<(&str, &str)> {
        self.chave.split_once(':')
    }

    pub fn fechar_janelas(&mut self) {
        self.opcoes_do_jogo = Default::default();
        self.versoes = Default::default();
        self.traducao.aberta = false;
        self.baixar = Default::default();
        self.ver_testes = false;
    }

    pub fn envelheceu(&mut self) {
        self.velho = true;
    }

    pub fn ler_drive(&mut self) {
        if let Some((loja, objeto)) = self.chave.split_once(':') {
            self.pedidos.push(("drive", motor().api("post", "/local/drive/state", json!({ "shop": loja, "objectId": objeto }))));
        }
    }

    fn abrir(&mut self, loja: &str, objeto: &str) {
        let chave = format!("{loja}:{objeto}");
        if self.chave == chave && !self.velho {
            return;
        }
        if self.chave != chave {
            let ao_chegar = self.ao_chegar;
            *self = Estado { chave, ao_chegar, ..Default::default() };
            self.pedidos.push(("ficha", motor().pedir("getGameShopDetails", json!([objeto, loja, "brazilian"]))));
            self.pedidos.push(("conquistas", motor().pedir("getUnlockedAchievements", json!([objeto, loja]))));
            self.ler_drive();
            if loja == "steam" {
                self.pedidos.push(("avaliacoes", motor().pedir("getSteamReviews", json!([objeto, loja]))));
                self.pedidos.push(("duracao", motor().api("get", &format!("/games/steam/{objeto}/how-long-to-beat"), json!({}))));
            }
        }
        self.velho = false;
        self.pedidos.push(("instalador", motor().pedir("getGameInstallerActionType", json!([loja, objeto]))));
        if loja == "steam" {
            self.pedidos.push(("arte", motor().pedir("getGameAssets", json!([objeto, loja]))));
            self.pedidos.push(("opcoes", motor().api("get", &format!("/games/steam/{objeto}/download-sources"), json!({}))));
            // Só interessa a quem está no Linux.
            if !cfg!(windows) {
                self.pedidos.push(("linux", motor().api("get", &format!("/games/steam/{objeto}/linux-support"), json!({}))));
                self.pedidos.push(("testes", motor().api("get", &format!("/games/steam/{objeto}/linux-tests"), json!({}))));
            }
        } else {
            self.opcoes_chegaram = true;
        }
    }

    pub fn chave(&self) -> &str {
        &self.chave
    }

    pub fn reler_conquistas(&mut self) {
        if let Some((loja, objeto)) = self.chave.split_once(':') {
            self.pedidos.push(("conquistas", motor().pedir("getUnlockedAchievements", json!([objeto, loja]))));
        }
    }

    fn receber(&mut self) {
        let mut pedidos = std::mem::take(&mut self.pedidos);
        pedidos.retain(|(nome, resposta)| {
            let Some(resultado) = resposta.chegou() else { return true };
            let v = resultado.as_ref().unwrap_or(&Value::Null);
            let t = |v: &Value| v.as_str().unwrap_or("").to_string();
            match *nome {
                "ficha" => {
                    self.ficha = Ficha::ler(v);
                    self.improprio = v["content_descriptors"]["ids"].as_array().is_some_and(|l| l.iter().any(|i| *i == 3));
                    self.ficha_chegou = true;
                }
                "arte" => self.arte = Item::ler(v),
                "opcoes" => {
                    self.opcoes = v.as_array().map(|l| l.iter().map(Opcao::ler).collect()).unwrap_or_default();
                    self.opcoes_chegaram = true;
                }
                "linux" => self.linux = Linux::ler(v),
                "testes" => self.testes = v.clone(),
                "instalador" => self.instalador = v == "install",
                "drive" => self.drive = v.clone(),
                "rastreio" => self.rastreio = v.clone(),
                "avaliacoes" => {
                    let o = &v["overall"];
                    self.avaliacoes = o["totalReviews"].as_u64().filter(|n| *n > 0).map(|n| (o["score"].as_u64().unwrap_or(0) as u32, n, o["positivePercent"].as_f64().unwrap_or(0.0) as u32));
                }
                "duracao" => {
                    let ler = |c: &Value| (t(&c["title"]), t(&c["duration"]).replace("Hours", "horas").replace("Hour", "hora").replace("Mins", "minutos").replace("Min", "minutos"), t(&c["accuracy"]));
                    self.duracao = v.as_array().map(|l| l.iter().map(ler).collect()).unwrap_or_default();
                }
                "conquistas" => {
                    self.conquistas_chegaram = true;
                    self.conquistas = v
                        .as_array()
                        .map(|l| {
                            l.iter()
                                .map(|c| {
                                    let ganha = c["unlocked"].as_bool().unwrap_or(false);
                                    let cinza = c["icongray"].as_str().filter(|i| !ganha && !i.is_empty());
                                    Conquista {
                                        nome: t(&c["displayName"]),
                                        descricao: t(&c["description"]),
                                        icone: cinza.map(String::from).unwrap_or_else(|| t(&c["icon"])),
                                        ganha,
                                        oculta: c["hidden"].as_bool().unwrap_or(false),
                                        quando: c["unlockTime"].as_f64().map_or(0, |ms| (ms / 1000.0) as i64),
                                        origem: t(&c["origin"]),
                                        jogadores: c["percent"].as_f64().map(|n| n as f32),
                                        progresso: c["progress"]["max"].as_f64().map(|total| (c["progress"]["value"].as_f64().unwrap_or(0.0), total)),
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                }
                _ => {}
            }
            false
        });
        self.pedidos.append(&mut pedidos);
    }
}

/// Notas da Steam, de 1 a 9: o nome e o tom.
fn nome_da_nota(nota: u32) -> (&'static str, Color32) {
    match nota {
        9 => ("Extremamente positivas", VERDE),
        8 => ("Muito positivas", VERDE),
        7 => ("Positivas", VERDE),
        6 => ("Ligeiramente positivas", VERDE),
        5 => ("Neutras", AMARELO),
        4 => ("Ligeiramente negativas", PERIGO),
        3 => ("Negativas", PERIGO),
        2 => ("Muito negativas", PERIGO),
        1 => ("Extremamente negativas", PERIGO),
        _ => ("Poucas análises", TEXTO_FRACO),
    }
}

/// O que um cartão do lado mostra no topo.
struct Topo<'a> {
    icone: Icone,
    nome: &'a str,
    valor: &'a str,
    dica: &'a str,
    /// Texto e se está tudo bem.
    etiqueta: Option<(&'a str, bool)>,
    /// Sem nada para fazer aqui: o ícone fica cinza.
    apagado: bool,
}

impl App {
    /// Pede os dados deste jogo (uma vez) e lê o que chegou.
    pub fn acompanhar_jogo(&mut self, loja: &str, objeto: &str) {
        if motor().ligado.load(std::sync::atomic::Ordering::SeqCst) {
            self.jogo.abrir(loja, objeto);
            self.jogo.receber();
        }
    }

    fn perguntar_se_mostra(&mut self, tela: &egui::Context, nome: &str) {
        let mut resposta = None;
        let fora = janela_com_titulo(&mut self.kit, tela, "improprio", "Este jogo contém conteúdo inapropriado", "", 440.0, |kit, ui, l| {
            let t = compor(ui.painter(), &format!("{nome} contém conteúdo que pode não ser apropriado para todas as idades. Você deseja continuar?"), corpo(14.0), TEXTO_SUAVE, l, 5);
            let q = faixa(ui, l, t.size().y);
            ui.painter().galley(q.min, t, TEXTO_SUAVE);
            resposta = botoes(kit, ui, l, &[("Voltar", Estilo::Contorno, true), ("Continuar", Estilo::Principal, true)]);
            resposta.is_some()
        });
        if fora {
            self.jogo.improprio = false;
            if resposta != Some(1) {
                self.voltar();
            }
        }
    }

    pub fn tela_jogo(&mut self, ui: &mut Ui, loja: &str, objeto: &str, nome: &str) {
        self.acompanhar_jogo(loja, objeto);
        let meu = self.achar(loja, objeto);
        let tudo = ui.max_rect();
        let lado = Rect::from_min_size(tudo.min, vec2(self.largura_da_lateral(), tudo.height()));
        self.lateral(ui, lado, Some(&format!("{loja}:{objeto}")));
        let resto = Rect::from_min_max(pos2(lado.right(), tudo.top()), tudo.max);
        let mut area = ui.new_child(UiBuilder::new().max_rect(resto).id_salt(("pagina", objeto)));
        area.set_clip_rect(resto);

        let titulo_certo = meu.as_ref().map(|j| j.titulo.clone()).or_else(|| [&self.jogo.arte.titulo, &self.jogo.ficha.nome].into_iter().find(|t| !t.is_empty()).cloned()).unwrap_or_else(|| nome.to_string());
        match self.jogo.ao_chegar {
            "gerenciar" if meu.is_some() => {
                self.jogo.ao_chegar = "";
                self.abrir_opcoes(super::opcoes::Parte::Geral);
            }
            "baixar-versao" if self.jogo.opcoes_chegaram => {
                self.jogo.ao_chegar = "";
                self.abrir_versoes_para_baixar(loja, objeto, &titulo_certo, self.jogo.opcoes(), true);
            }
            "baixar" if self.jogo.opcoes_chegaram => {
                self.jogo.ao_chegar = "";
                self.abrir_downloads_de(loja, objeto, &titulo_certo, self.jogo.opcoes());
            }
            _ => {}
        }
        if self.jogo.improprio && self.preferencias["disableNsfwAlert"] != true {
            self.perguntar_se_mostra(ui.ctx(), &titulo_certo);
        }
        self.acompanhar_rastreio(loja, objeto, meu.as_ref());
        self.acompanhar_traducao(loja, objeto, meu.as_ref(), &titulo_certo);

        egui::ScrollArea::vertical().id_salt(("jogo", objeto)).auto_shrink(false).show(&mut area, |ui| {
            ui.set_width(resto.width());
            let l = resto.width().min(LARGURA_MAXIMA) - 2.0 * MARGEM;
            let e = resto.left() + (resto.width() - l) / 2.0;
            self.arte_do_topo(ui, resto, e, l, meu.as_ref(), &titulo_certo);
            ui.horizontal(|ui| {
                ui.add_space(e - resto.left());
                ui.vertical(|ui| {
                    ui.set_width(l);
                    ui.add_space(8.0);
                    self.barra_de_jogar(ui, l, meu.as_ref(), loja, objeto, &titulo_certo);
                    ui.add_space(16.0);
                    // Duas colunas; numa janela estreita, uma embaixo da outra.
                    let largura_da_janela = tudo.width();
                    let coluna = if largura_da_janela >= 1500.0 { 360.0 } else { 320.0 };
                    let uma_so = largura_da_janela <= 1100.0;
                    let principal = if uma_so { l } else { l - coluna - 20.0 };
                    let comeco = ui.cursor().min;
                    let mut esquerda = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(comeco, vec2(principal, f32::INFINITY))).id_salt("esquerda"));
                    self.vitrine(&mut esquerda, principal, meu.as_ref(), loja);
                    self.sobre(&mut esquerda, principal, meu.as_ref(), loja);
                    self.quadro_dos_idiomas(&mut esquerda, principal);
                    let fim = esquerda.min_rect().bottom();
                    let (canto, coluna) = if uma_so { (pos2(comeco.x, fim), l) } else { (comeco + vec2(principal + 20.0, 0.0), coluna) };
                    let mut direita = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(canto, vec2(coluna, f32::INFINITY))).id_salt("direita"));
                    self.quadro_das_conquistas(&mut direita, coluna, meu.as_ref(), loja, objeto, &titulo_certo);
                    self.quadro_da_traducao(&mut direita, coluna);
                    self.quadro_da_nuvem(&mut direita, coluna, meu.is_some());
                    self.quadro_da_duracao(&mut direita, coluna);
                    self.quadro_dos_requisitos(&mut direita, coluna, &titulo_certo);
                    let fim = fim.max(direita.min_rect().bottom());
                    ui.allocate_rect(Rect::from_min_max(comeco, pos2(comeco.x + l, fim)), Sense::hover());
                    ui.add_space(32.0);
                });
            });
        });
        self.janela_de_baixar(ui.ctx());
        self.janela_de_opcoes(ui.ctx(), meu.as_ref());
        self.janela_de_testes(ui.ctx(), meu.as_ref(), &titulo_certo);
        self.janela_da_traducao(ui.ctx());
        self.midia_ampliada(ui.ctx());
    }

    // ---- topo ----

    fn arte_do_topo(&mut self, ui: &mut Ui, resto: Rect, e: f32, l: f32, meu: Option<&Jogo>, nome: &str) {
        let ate = |a: Option<&String>, b: &str| a.filter(|t| !t.is_empty()).cloned().unwrap_or_else(|| b.to_string());
        let heroi = ate(meu.map(|j| &j.heroi), &self.jogo.arte.heroi);
        let logo = ate(meu.map(|j| &j.logo), &self.jogo.arte.logo);
        let larga = ate(meu.map(|j| &j.larga), &self.jogo.arte.larga);
        let altura = (ui.ctx().content_rect().height() * 0.44).clamp(300.0, 500.0);
        let topo = faixa(ui, resto.width(), altura);
        let p = ui.painter().clone();
        let falhou = heroi.is_empty() || matches!(self.kit.imagens.pegar_com_corte(&self.kit.tela.clone(), &heroi, topo.size(), 30), Foto::Falhou);
        if !falhou {
            self.kit.foto_com_corte(&p, topo, 0, &heroi, 1.0, 30);
        } else if !larga.is_empty() {
            self.kit.foto_borrada(&p, topo, 0, &larga, 0.6);
        } else {
            let (escura, ..) = cores_do_nome(nome);
            self.kit.degrade(&p, topo, 0, com(escura, 0.7), FUNDO, Sentido::Direita);
        }
        // A arte se dissolve no fundo da página.
        let f = |a: f32| com(FUNDO, a);
        let y = |parte: f32| topo.bottom() - altura * parte;
        self.kit.degrade_reto(&p, Rect::from_min_max(pos2(topo.left(), y(0.62)), pos2(topo.right(), y(0.30))), 0, f(0.0), f(0.55), Sentido::Baixo);
        self.kit.degrade_reto(&p, topo.with_min_y(y(0.30)), 0, f(0.55), FUNDO, Sentido::Baixo);
        self.kit.degrade_reto(&p, topo.with_max_x(topo.left() + topo.width() * 0.55), 0, f(0.7), f(0.0), Sentido::Direita);

        let lugar = Rect::from_min_max(pos2(e, topo.bottom() - 170.0), pos2(e + 440.0f32.min(l * 0.55), topo.bottom() - 20.0));
        let mostrou = if logo.is_empty() { Foto::Falhou } else { self.kit.logo(&p, lugar, Align2::LEFT_BOTTOM, &logo) };
        if matches!(mostrou, Foto::Falhou) {
            let tamanho = (ui.ctx().content_rect().width() * 0.034).clamp(28.0, 44.0);
            let texto = compor(&p, nome, titulo_forte(tamanho), TEXTO, l * 0.55, 3);
            let onde = pos2(e, topo.bottom() - 20.0 - texto.size().y);
            p.galley_with_override_text_color(onde + vec2(0.0, 2.0), texto.clone(), Color32::from_black_alpha(130));
            p.galley(onde, texto, TEXTO);
        }
        self.selo_do_linux(ui, topo);
    }

    /// O quanto o jogo funciona no Linux, no canto de cima da arte.
    fn selo_do_linux(&mut self, ui: &mut Ui, topo: Rect) {
        let Some(linux) = self.jogo.linux.clone() else { return };
        let p = ui.painter().clone();
        let resultado = linux.resultado.to_uppercase();
        let l = 16.0 + medir(&p, linux.de, medio(12.0)).x + 7.0 + medir(&p, &resultado, negrito(12.0)).x + 26.0;
        let quadro = Rect::from_min_size(pos2(topo.right() - 32.0 - l, topo.top() + 24.0), vec2(l, 38.0));
        let cor = linux.tom.cor();
        let r = ui.interact(quadro, ui.scope_id().with("linux"), Sense::click());
        // Fundo escuro: por baixo pode haver uma arte clara.
        p.add(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(quadro, 8));
        p.rect_filled(quadro, 8, com(FUNDO, 0.84));
        p.rect(quadro, 8, com(cor, if r.hovered() { 0.18 } else { 0.08 }), Stroke::new(1.0, com(cor, 0.55)), StrokeKind::Inside);
        self.kit.luz(&p, quadro.left_center() + vec2(13.0, 0.0), linux.de, linux.resultado, cor, true);
        mao(&r, true);
        if r.dica("Ver os testes").clicked() {
            self.jogo.ver_testes = true;
        }
    }

    /// Botão verde grande da barra de jogar.
    fn botao_principal(&mut self, ui: &mut Ui, canto: egui::Pos2, texto: &str, icone: Icone, ligado: bool) -> (Rect, bool) {
        let l = (medir(ui.painter(), texto, negrito(15.0)).x + 82.0).max(160.0);
        let b = Rect::from_min_size(canto, vec2(l, 46.0));
        let clicou = self.kit.botao(ui, b, "principal", texto, Some(icone), Estilo::Principal, ligado).clicked();
        (b, clicou)
    }

    fn barra_de_jogar(&mut self, ui: &mut Ui, largura: f32, meu: Option<&Jogo>, loja: &str, objeto: &str, nome: &str) {
        let barra = faixa(ui, largura, 72.0);
        let p = ui.painter().clone();
        p.add(egui::epaint::Shadow { offset: [0, 10], blur: 26, spread: 0, color: Color32::from_black_alpha(130) }.as_shape(barra, 16));
        p.rect(barra, 16, SUPERFICIE, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let canto = barra.min + vec2(13.0, 13.0);
        let id = format!("{loja}:{objeto}");
        let andamento = self.andamento.clone().filter(|a| a.jogo == id);
        let rodando = self.rodando.contains(&id);
        let tem_opcoes = !self.jogo.opcoes.is_empty();
        if self.jogo.instalando.as_ref().is_some_and(|r| r.chegou().is_some()) {
            self.jogo.instalando = None;
        }

        let fim_do_botao;
        if let Some(jogo) = meu {
            if rodando {
                let b = Rect::from_min_size(canto, vec2(126.0, 46.0));
                if self.kit.botao(ui, b, "fechar", "Fechar", Some(Icone::FecharCirculo), Estilo::Contorno, true).clicked() {
                    self.mandar("closeGame", json!([loja, objeto]), "O jogo não fechou");
                }
                fim_do_botao = b.right();
            } else if !jogo.programa.is_empty() {
                fim_do_botao = self.jogar_com_versoes(ui, canto, jogo);
            } else if self.jogo.instalador && jogo.baixado.as_ref().is_some_and(|d| d.progresso >= 1.0 && !d.extraindo) {
                let (b, clicou) = self.botao_principal(ui, canto, "Instalar", Icone::Baixar, self.jogo.instalando.is_none());
                if clicou {
                    self.jogo.instalando = Some(self.mandar("openGameInstaller", json!([loja, objeto]), "O instalador não abriu"));
                }
                fim_do_botao = b.right();
            } else {
                let (b, clicou) = self.botao_principal(ui, canto, "Baixar", Icone::Baixar, tem_opcoes && andamento.is_none());
                if clicou {
                    self.abrir_downloads_de(loja, objeto, nome, self.jogo.opcoes());
                }
                fim_do_botao = b.right();
            }
        } else if tem_opcoes {
            let (b, clicou) = self.botao_principal(ui, canto, "Ver opções de download", Icone::Baixar, true);
            if clicou {
                self.abrir_downloads_de(loja, objeto, nome, self.jogo.opcoes());
            }
            fim_do_botao = b.right();
        } else {
            let (b, clicou) = self.botao_principal(ui, canto, "Adicionar à biblioteca", Icone::MaisCirculo, self.jogos_prontos);
            if clicou {
                self.mandar("addGameToLibrary", json!([loja, objeto, nome]), "O jogo não foi adicionado");
            }
            fim_do_botao = b.right();
        }

        // Da direita para a esquerda.
        let mut x = barra.right() - 13.0;
        let meio = barra.center().y;
        let mut lugar = |w: f32| {
            x -= w;
            let r = Rect::from_min_size(pos2(x, meio - 19.0), vec2(w, 38.0));
            x -= 8.0;
            r
        };
        let estreita = largura <= 980.0;
        if let Some(jogo) = meu {
            if self.kit.botao(ui, lugar(124.0), "gerenciar", "Gerenciar", Some(Icone::Engrenagem), Estilo::Contorno, true).clicked() {
                self.abrir_opcoes(super::opcoes::Parte::Geral);
            }
            if !cfg!(windows) && jogo.programa.to_lowercase().ends_with(".exe") && largura > 820.0 {
                let versao = if jogo.proton.is_empty() { "Automático".to_string() } else { jogo.proton.rsplit('/').next().unwrap_or("").trim_end_matches("-x86_64").to_string() };
                let escrito = compor(&p, if estreita { "" } else { &versao }, negrito(12.0), TEXTO, 150.0, 1);
                let l_nome = medir(&p, "Proton", forte(12.0)).x;
                let quadro = lugar(escrito.size().x + l_nome + if estreita { 48.0 } else { 56.0 });
                let r = ui.interact(quadro, ui.scope_id().with("proton"), Sense::click());
                p.rect(quadro, 8, com(branco(255), if r.hovered() { 0.05 } else { 0.0 }), Stroke::new(1.0, LINHA), StrokeKind::Inside);
                self.kit.icone(&p, Icone::Ferramentas, quadro.left_center() + vec2(20.0, 0.0), 14.0, TEXTO_FRACO);
                escrever(&p, quadro.left_center() + vec2(35.0, 0.0), Align2::LEFT_CENTER, "Proton", forte(12.0), TEXTO_FRACO);
                p.galley(pos2(quadro.right() - 13.0 - escrito.size().x, meio - escrito.size().y / 2.0), escrito, TEXTO);
                mao(&r, true);
                if r.dica("Mudar a versão do Proton").clicked() {
                    self.abrir_opcoes(super::opcoes::Parte::Proton);
                }
            }
        }
        if let Some(jogo) = meu {
            let dica = if jogo.favorito { "Remover dos favoritos" } else { "Adicionar aos favoritos" };
            let icone = if jogo.favorito { Icone::CoracaoCheio } else { Icone::Coracao };
            if self.kit.botao(ui, lugar(38.0), "favorito", "", Some(icone), Estilo::Contorno, true).dica(dica).clicked() {
                self.favoritar(jogo);
            }
            if self.kit.botao(ui, lugar(40.0), "lapis", "", Some(Icone::Lapis), Estilo::Contorno, true).dica("Alterar detalhes do jogo").clicked() {
                self.abrir_opcoes(super::opcoes::Parte::Recursos);
            }
        } else if tem_opcoes && self.jogos_prontos {
            let w = self.kit.largura_do_botao(&p, "Adicionar à biblioteca", true, 13.0);
            if self.kit.botao(ui, lugar(w), "adicionar", "Adicionar à biblioteca", Some(Icone::MaisCirculo), Estilo::Contorno, true).clicked() {
                self.mandar("addGameToLibrary", json!([loja, objeto, nome]), "O jogo não foi adicionado");
            }
        }

        // O que está acontecendo com o download, ou o tempo de jogo.
        let e = fim_do_botao + 28.0;
        let baixado = meu.and_then(|j| j.baixado.clone());
        let extraindo = baixado.as_ref().filter(|d| d.extraindo).map(|d| d.extracao);
        let baixando = baixado.as_ref().filter(|d| ["active", "paused"].contains(&d.situacao.as_str()) && d.progresso < 1.0).map(|d| (d.situacao == "paused", andamento.as_ref().map_or(d.progresso, |a| a.progresso)));
        if extraindo.is_some() || baixando.is_some() || meu.is_none() {
            let (cima, elo, parte) = match (meu, extraindo, baixando) {
                (None, ..) => match self.jogo.opcoes.first() {
                    Some(o) => (format!("Atualizado {}", crate::dados::dia(o.data)), String::new(), None),
                    None if self.jogo.opcoes_chegaram => ("Nenhum download disponível".into(), String::new(), None),
                    None => (String::new(), String::new(), None),
                },
                (Some(j), ext, baixa) => {
                    let cima = if j.ultima == 0 { format!("Você ainda não jogou {}", j.titulo) } else if rodando { "Jogando agora".into() } else { format!("Jogou por {}", tempo_por_extenso(j.tempo)) };
                    match (ext, baixa) {
                        (Some(q), _) => (cima, "Extraindo".into(), Some(q)),
                        (_, Some((true, q))) => (cima, "Download pausado".into(), Some(q)),
                        (_, Some((_, q))) => (cima, "Download em andamento".into(), Some(q)),
                        _ => (cima, String::new(), None),
                    }
                }
            };
            caber(&p, pos2(e - 8.0, meio - 19.0), &cima, titulo(14.0), TEXTO, x - e, 1);
            if elo.is_empty() {
                let n = self.jogo.opcoes.len();
                if meu.is_none() && n > 0 {
                    caber(&p, pos2(e - 8.0, meio + 1.0), &if n == 1 { "1 opção de download".into() } else { format!("{n} opções de download") }, corpo(12.5), TEXTO_FRACO, x - e, 1);
                }
            } else {
                let t = medir(&p, &elo, corpo(12.5));
                let onde = Rect::from_min_size(pos2(e - 8.0, meio + 1.0), t);
                let r = ui.interact(onde, ui.scope_id().with("ver-downloads"), Sense::click());
                escrever(&p, onde.min, Align2::LEFT_TOP, &elo, corpo(12.5), if r.hovered() { VERDE_FORTE } else { VERDE });
                let porcento = format!("{}%", (parte.unwrap_or(0.0) * 100.0).floor());
                escrever(&p, pos2(onde.right() + 10.0, onde.top()), Align2::LEFT_TOP, &porcento, corpo(12.5), TEXTO_FRACO);
                mao(&r, true);
                if r.clicked() {
                    self.ir(Rota::Downloads);
                }
            }
            if let Some(q) = parte {
                let pausado = baixando.is_some_and(|b| b.0) && extraindo.is_none();
                let recorte = p.with_clip_rect(barra.with_min_y(barra.bottom() - 4.0).intersect(p.clip_rect()));
                recorte.rect_filled(barra.with_max_x(barra.left() + barra.width() * q.clamp(0.0, 1.0)), 16, if pausado { TEXTO_FRACO } else { VERDE });
            }
            return;
        }
        let Some(jogo) = meu else { return };
        let mut numeros: Vec<(Icone, &str, String)> = vec![(Icone::Relogio, "Tempo de jogo", if jogo.tempo > 0.0 { tempo_de_jogo(jogo.tempo) } else { "Nunca jogado".into() })];
        if rodando {
            numeros.push((Icone::Historico, "Última sessão", "Jogando agora".into()));
        } else if jogo.ultima > 0 {
            numeros.push((Icone::Historico, "Última sessão", tempo_atras(jogo.ultima)));
        }
        let mut e = e;
        for (n, (icone, nome, valor)) in numeros.into_iter().enumerate() {
            let l = medir(&p, &valor, titulo(14.0)).x.max(medir(&p, &nome.to_uppercase(), forte(10.5)).x + nome.chars().count() as f32 * 0.75) + 26.0;
            if e + l + 48.0 > x - 8.0 {
                break;
            }
            if n > 0 {
                p.vline(e + 24.0, meio - 17.0..=meio + 17.0, Stroke::new(1.0, LINHA));
                e += 49.0;
            }
            self.kit.icone(&p, icone, pos2(e + 8.0, meio), 16.0, VERDE);
            espacado(&p, pos2(e + 26.0, meio - 17.0), nome, forte(10.5), TEXTO_FRACO, 0.75);
            escrever(&p, pos2(e + 26.0, meio - 2.0), Align2::LEFT_TOP, &valor, titulo(14.0), TEXTO);
            e += l;
        }
    }

    /// Jogar, com a seta das versões. Devolve onde termina.
    fn jogar_com_versoes(&mut self, ui: &mut Ui, canto: egui::Pos2, jogo: &Jogo) -> f32 {
        let tudo = Rect::from_min_size(canto, vec2(196.0, 46.0));
        let (b, seta) = (tudo.with_max_x(tudo.right() - 36.0), tudo.with_min_x(tudo.right() - 36.0));
        let ligado = self.abrindo.is_none();
        let r = ui.interact(b, ui.scope_id().with("jogar"), if ligado { Sense::click() } else { Sense::hover() });
        let rs = ui.interact(seta, ui.scope_id().with("versoes"), Sense::click());
        let p = ui.painter().clone();
        let perto = ui.ctx().animate_bool_with_time(r.id, r.hovered() && ligado, 0.12);
        let perto_da_seta = ui.ctx().animate_bool_with_time(rs.id, rs.hovered(), 0.12);
        p.add(egui::epaint::Shadow { offset: [0, 8], blur: 20, spread: 0, color: com(VERDE, 0.30 + 0.10 * perto) }.as_shape(tudo.shrink2(vec2(8.0, 0.0)), 12));
        let fundo = |q: f32| if ligado { misturar(VERDE, VERDE_FORTE, q * 0.6) } else { com(VERDE, 0.5) };
        p.rect_filled(b, CornerRadius { nw: 12, sw: 12, ne: 0, se: 0 }, fundo(perto));
        p.rect_filled(seta, CornerRadius { nw: 0, sw: 0, ne: 12, se: 12 }, fundo(perto_da_seta));
        p.vline(seta.left(), tudo.y_range(), Stroke::new(1.0, Color32::from_rgba_unmultiplied(4, 18, 13, 90)));
        let l = medir(&p, "Jogar", negrito(15.0)).x;
        let x = b.center().x - (l + 26.0) / 2.0;
        self.kit.icone(&p, Icone::Jogar, pos2(x + 8.0, b.center().y), 16.0, VERDE_TINTA);
        escrever(&p, pos2(x + 26.0, b.center().y), Align2::LEFT_CENTER, "Jogar", negrito(15.0), VERDE_TINTA);
        self.kit.icone(&p, Icone::Baixo, seta.center(), 16.0, VERDE_TINTA);
        mao(&r, ligado);
        mao(&rs, true);
        if r.clicked() {
            self.jogar(jogo);
        }
        self.menu_de_versoes(&rs, tudo, jogo);
        rs.dica("Versões do jogo");
        tudo.right()
    }

    // ---- coluna principal ----

    fn vitrine(&mut self, ui: &mut Ui, l: f32, meu: Option<&Jogo>, loja: &str) {
        let capsula = [meu.map(|j| j.larga.as_str()).unwrap_or(""), &self.jogo.arte.larga].into_iter().find(|c| !c.is_empty()).unwrap_or("").to_string();
        let capa_dela = meu.map(|j| j.capa.clone()).filter(|c| !c.is_empty()).unwrap_or_default();
        let f = &self.jogo.ficha;
        let resumo = f.resumo.clone();
        let generos = f.generos.clone();
        let mut fatos: Vec<(Icone, &str, String)> = Vec::new();
        for (icone, nome, valor) in [(Icone::Calendario, "Lançamento", &f.lancamento), (Icone::Ferramentas, "Desenvolvedor", &f.empresa), (Icone::Empresa, "Publicador", &f.editora)] {
            if !valor.is_empty() && !(nome == "Publicador" && *valor == f.empresa) {
                fatos.push((icone, nome, valor.clone()));
            }
        }
        let avaliacoes = self.jogo.avaliacoes.filter(|_| self.conectado);
        let tem_painel = !resumo.is_empty() || !fatos.is_empty() || !generos.is_empty() || (!capsula.is_empty() && loja == "steam");
        let tem_midia = !f.midias.is_empty();
        if !self.jogo.ficha_chegou {
            // Enquanto a loja responde, o lugar já fica guardado.
            let q = faixa(ui, l, (l - 356.0 - 26.0) * 9.0 / 16.0 + 97.0);
            cartao(ui.painter(), q);
            crate::app::girar(ui.ctx(), ui.painter(), q.center(), 14.0);
            ui.add_space(16.0);
            return;
        }
        if !tem_painel && !tem_midia && capa_dela.is_empty() {
            return;
        }
        // Estreita: o painel vai para baixo.
        let ao_lado = l > 760.0 && tem_painel;
        let painel = if !tem_painel { 0.0 } else if ao_lado { if l >= 1100.0 { 340.0 } else { 300.0 } } else { l - 26.0 };
        let midia = if ao_lado { l - 26.0 - painel - 16.0 } else { l - 26.0 };
        let altura_da_midia = midia * 9.0 / 16.0;
        let com_miniaturas = altura_da_midia + if tem_midia { 58.0 } else { 0.0 };

        let p = ui.painter().clone();
        let texto = rico::montar(&mut self.kit, &p, &resumo, painel, 13.0);
        let altura_do_texto = texto.altura.min(6.0 * 20.8);
        let n_fatos = fatos.len() + avaliacoes.is_some() as usize;
        let altura_da_capsula = if capsula.is_empty() { 0.0 } else { (painel * 215.0 / 460.0).min(200.0) };
        let mut altura_do_painel = 0.0;
        if tem_painel {
            for a in [altura_da_capsula, altura_do_texto, if n_fatos > 0 { 9.0 + 27.0 * n_fatos as f32 } else { 0.0 }, if generos.is_empty() { 0.0 } else { 24.0 }] {
                altura_do_painel += if a > 0.0 { a + 12.0 } else { 0.0 };
            }
        }
        let dentro = if ao_lado { com_miniaturas.max(altura_do_painel - 12.0) } else { com_miniaturas + if tem_painel { 16.0 + altura_do_painel - 12.0 } else { 0.0 } };
        let q = faixa(ui, l, dentro + 26.0);
        cartao(&p, q);
        let grande = Rect::from_min_size(q.min + vec2(13.0, 13.0), vec2(midia, altura_da_midia));
        if tem_midia {
            self.galeria(ui, grande);
        } else {
            let poster = if capa_dela.is_empty() { &capsula } else { &capa_dela };
            self.kit.foto_borrada(&p, grande, 8, poster, 0.45);
            self.kit.logo(&p, grande.shrink(8.0), Align2::CENTER_CENTER, poster);
        }
        if tem_painel {
            let canto = if ao_lado { pos2(grande.right() + 16.0, grande.top()) } else { pos2(grande.left(), grande.top() + com_miniaturas + 16.0) };
            let mut y = canto.y;
            if altura_da_capsula > 0.0 {
                let c = Rect::from_min_size(canto, vec2((altura_da_capsula * 460.0 / 215.0).min(painel), altura_da_capsula));
                if !self.kit.foto(&p, c, 12, &capsula) {
                    p.rect_filled(c, 12, SUPERFICIE_2);
                }
                p.rect_stroke(c, 12, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                y += altura_da_capsula + 12.0;
            }
            if altura_do_texto > 0.0 {
                let onde = Rect::from_min_size(pos2(canto.x, y), vec2(painel, altura_do_texto));
                texto.desenhar(&p.with_clip_rect(onde.intersect(p.clip_rect())), onde.min);
                y += altura_do_texto + 12.0;
            }
            if n_fatos > 0 {
                p.hline(canto.x..=canto.x + painel, y, Stroke::new(1.0, LINHA));
                y += 9.0;
                for (icone, nome, valor) in fatos {
                    self.kit.icone(&p, icone, pos2(canto.x + 7.0, y + 13.5), 14.0, VERDE);
                    escrever(&p, pos2(canto.x + 22.0, y + 13.5), Align2::LEFT_CENTER, nome, corpo(12.5), TEXTO_FRACO);
                    caber(&p, pos2(canto.x + 124.0, y + 5.0), &valor, corpo(12.5), TEXTO, painel - 124.0, 1);
                    y += 27.0;
                }
                if let Some((nota, total, positivas)) = avaliacoes {
                    let (nome, cor) = nome_da_nota(nota);
                    self.kit.icone(&p, Icone::Joinha, pos2(canto.x + 7.0, y + 13.5), 14.0, VERDE);
                    escrever(&p, pos2(canto.x + 22.0, y + 13.5), Align2::LEFT_CENTER, "Avaliações", corpo(12.5), TEXTO_FRACO);
                    let t = escrever(&p, pos2(canto.x + 124.0, y + 13.5), Align2::LEFT_CENTER, nome, forte(12.5), cor);
                    escrever(&p, pos2(t.right() + 5.0, y + 13.5), Align2::LEFT_CENTER, &format!("({positivas}%)"), corpo(12.5), TEXTO_FRACO);
                    let linha = Rect::from_min_size(pos2(canto.x, y), vec2(painel, 27.0));
                    ui.interact(linha, ui.scope_id().with("nota"), Sense::hover()).dica(format!("{positivas}% de {} análises na Steam são positivas", milhares(total)));
                }
            }
            if !generos.is_empty() {
                // No fim do painel, encostados embaixo.
                let base = q.bottom() - 13.0 - 24.0;
                let mut x = canto.x;
                for g in generos {
                    let w = medir(&p, &g, corpo(11.5)).x + 22.0;
                    if x + w > canto.x + painel {
                        break;
                    }
                    let e = Rect::from_min_size(pos2(x, base), vec2(w, 24.0));
                    p.rect(e, 12, SUPERFICIE_3, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                    escrever(&p, e.center(), Align2::CENTER_CENTER, &g, corpo(11.5), TEXTO_SUAVE);
                    x = e.right() + 6.0;
                }
            }
        }
        ui.add_space(16.0);
    }

    fn sobre(&mut self, ui: &mut Ui, largura: f32, meu: Option<&Jogo>, loja: &str) {
        if !self.jogo.ficha_chegou {
            return;
        }
        let p = ui.painter().clone();
        if self.jogo.ficha.sobre.is_empty() {
            let motivo = match meu {
                Some(j) if loja == "custom" => j.motivo.clone(),
                _ if !self.conectado => "A descrição aparece quando a internet voltar.".into(),
                _ => "Não foi possível obter os detalhes da loja.".into(),
            };
            let motivo = if self.jogo.ficha.motivo.is_empty() { motivo } else { self.jogo.ficha.motivo.clone() };
            if motivo.is_empty() {
                return;
            }
            let texto = compor(&p, &motivo, corpo(14.0), TEXTO_FRACO, largura - 50.0, 6);
            let q = faixa(ui, largura, 76.0 + texto.size().y);
            cartao(&p, q);
            escrever(&p, q.min + vec2(25.0, 21.0), Align2::LEFT_TOP, "Sobre este jogo", titulo(16.0), TEXTO);
            p.galley(q.min + vec2(25.0, 54.0), texto, TEXTO_FRACO);
            ui.add_space(16.0);
            return;
        }
        let blocos = std::mem::take(&mut self.jogo.ficha.sobre);
        let l = (largura - 50.0).min(960.0);
        let montado = rico::montar(&mut self.kit, &p, &blocos, l, 14.0);
        self.jogo.ficha.sobre = blocos;
        let longo = montado.altura > 460.0;
        let aberto = !longo || self.jogo.texto_aberto;
        let mostrar = if aberto { montado.altura } else { 420.0 };
        let q = faixa(ui, largura, 54.0 + mostrar + if longo { 50.0 } else { 17.0 });
        cartao(&p, q);
        escrever(&p, q.min + vec2(25.0, 21.0), Align2::LEFT_TOP, "Sobre este jogo", titulo(16.0), TEXTO);
        let area = Rect::from_min_size(q.min + vec2(25.0, 54.0), vec2(largura - 50.0, mostrar));
        montado.desenhar(&p.with_clip_rect(area.intersect(p.clip_rect())), area.min);
        if longo {
            if !aberto {
                self.kit.degrade_reto(&p, Rect::from_min_max(pos2(area.left(), area.bottom() - 126.0), area.max), 0, com(SUPERFICIE, 0.0), SUPERFICIE, Sentido::Baixo);
            }
            let texto = if aberto { "Mostrar menos" } else { "Ler descrição completa" };
            let b = Rect::from_min_size(pos2(area.left(), area.bottom() + 10.0), vec2(medir(&p, texto, forte(13.0)).x + 24.0, 24.0));
            let r = ui.interact(b, ui.scope_id().with("mais"), Sense::click());
            let cor = if r.hovered() { VERDE_FORTE } else { VERDE };
            self.kit.icone(&p, if aberto { Icone::Cima } else { Icone::Baixo }, b.left_center() + vec2(8.0, 0.0), 16.0, cor);
            escrever(&p, b.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, texto, forte(13.0), cor);
            mao(&r, true);
            if r.clicked() {
                self.jogo.texto_aberto = !aberto;
            }
        }
        ui.add_space(16.0);
    }

    /// Título de um cartão que abre e fecha. Devolve o que sobrou embaixo dele, se está aberto.
    fn cartao_que_fecha(&mut self, ui: &mut Ui, l: f32, nome: &str, fechado: &mut bool, altura: f32) -> Option<Rect> {
        let q = faixa(ui, l, 52.0 + if *fechado { 0.0 } else { altura });
        let p = ui.painter().clone();
        cartao(&p, q);
        let topo = q.with_max_y(q.top() + 52.0);
        let r = ui.interact(topo, ui.scope_id().with(("fecha", nome)), Sense::click());
        self.kit.icone(&p, if *fechado { Icone::Baixo } else { Icone::Cima }, topo.left_center() + vec2(29.0, 0.0), 14.0, TEXTO);
        escrever(&p, topo.left_center() + vec2(45.0, 0.0), Align2::LEFT_CENTER, nome, titulo(14.0), TEXTO);
        mao(&r, true);
        if r.clicked() {
            *fechado = !*fechado;
        }
        if !*fechado {
            p.hline(q.x_range(), topo.bottom() - 0.5, Stroke::new(1.0, LINHA));
        }
        (q.height() > 60.0).then(|| q.with_min_y(topo.bottom()))
    }

    fn quadro_dos_idiomas(&mut self, ui: &mut Ui, l: f32) {
        let idiomas = std::mem::take(&mut self.jogo.ficha.idiomas);
        if idiomas.is_empty() {
            return;
        }
        let grupos = if idiomas.len() > 6 && l > 602.0 { 2 } else { 1 };
        let por_grupo = idiomas.len().div_ceil(grupos);
        let mut fechado = self.jogo.idiomas_fechados;
        if let Some(q) = self.cartao_que_fecha(ui, l, "Idioma", &mut fechado, 43.0 + por_grupo as f32 * 43.0) {
            let p = ui.painter().with_clip_rect(q.intersect(ui.clip_rect()));
            let w = (q.width() - (grupos - 1) as f32) / grupos as f32;
            for (g, lista) in idiomas.chunks(por_grupo).enumerate() {
                let x = q.left() + g as f32 * (w + 1.0);
                let topo = Rect::from_min_size(pos2(x, q.top()), vec2(w, 42.0));
                p.rect_filled(topo, 0, branco(13));
                p.hline(topo.x_range(), topo.bottom(), Stroke::new(1.0, LINHA));
                if g > 0 {
                    p.vline(x - 0.5, q.y_range(), Stroke::new(1.0, branco(13)));
                }
                for (onde, nome) in [(x + 20.0, "Idioma"), (x + w - 151.0, "Legenda"), (x + w - 56.0, "Áudio")] {
                    escrever(&p, pos2(onde, topo.center().y), Align2::LEFT_CENTER, nome, forte(12.0), TEXTO);
                }
                for (i, (nome, tem_audio)) in lista.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x, topo.bottom() + 1.0 + i as f32 * 43.0), vec2(w, 43.0));
                    if ui.rect_contains_pointer(r) {
                        p.rect_filled(r, 0, branco(8));
                    }
                    if i + 1 < lista.len() {
                        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, branco(13)));
                    }
                    let y = r.center().y;
                    caber(&p, pos2(x + 20.0, y - 9.5), nome, medio(14.0), TEXTO_SUAVE, w - 240.0, 1);
                    self.kit.icone(&p, Icone::Visto, pos2(x + w - 93.0, y), 14.0, com(TEXTO_SUAVE, 0.8));
                    self.kit.icone(&p, if *tem_audio { Icone::Visto } else { Icone::Fechar }, pos2(x + w - 33.0, y), 14.0, com(TEXTO_SUAVE, 0.8));
                }
            }
        }
        self.jogo.idiomas_fechados = fechado;
        self.jogo.ficha.idiomas = idiomas;
        ui.add_space(16.0);
    }

    // ---- coluna do lado ----

    fn topo_do_cartao(&mut self, p: &egui::Painter, q: Rect, t: &Topo) {
        let quadro = Rect::from_min_size(q.min + vec2(17.0, 17.0), vec2(34.0, 34.0));
        p.rect_filled(quadro, 8, if t.apagado { branco(13) } else { com(VERDE, 0.12) });
        self.kit.icone(p, t.icone, quadro.center(), 16.0, if t.apagado { TEXTO_FRACO } else { VERDE });
        let x = quadro.right() + 12.0;
        let mut fim = q.right() - 17.0;
        if let Some((texto, bom)) = t.etiqueta {
            let cor = if bom { VERDE } else { Color32::from_rgb(0xff, 0x9a, 0x8b) };
            let l = medir(p, texto, negrito(11.0)).x + 20.0;
            let e = Rect::from_center_size(pos2(fim - l / 2.0, q.top() + 44.0), vec2(l, 19.0));
            p.rect(e, 10, com(cor, 0.12), Stroke::new(1.0, com(cor, 0.3)), StrokeKind::Inside);
            escrever(p, e.center(), Align2::CENTER_CENTER, texto, negrito(11.0), cor);
            fim = e.left() - 8.0;
        }
        espacado(p, pos2(x, q.top() + 17.0), t.nome, forte(11.0), TEXTO_FRACO, 0.66);
        caber(p, pos2(x, q.top() + 33.0), t.valor, titulo(15.0), TEXTO, fim - x, 1);
        let dica = compor(p, t.dica, corpo(12.0), TEXTO_FRACO, fim - x, 3);
        p.galley(pos2(x, q.top() + 54.0), dica, TEXTO_FRACO);
    }

    /// Quanto a explicação de um cartão ocupa além de uma linha.
    fn sobra_da_dica(&self, p: &egui::Painter, l: f32, dica: &str, etiqueta: &str) -> f32 {
        let e = if etiqueta.is_empty() { 0.0 } else { medir(p, etiqueta, negrito(11.0)).x + 28.0 };
        (compor(p, dica, corpo(12.0), TEXTO_FRACO, l - 80.0 - e, 3).size().y - 17.0).max(0.0)
    }

    fn acompanhar_rastreio(&mut self, loja: &str, objeto: &str, meu: Option<&Jogo>) {
        let Some(jogo) = meu else { return };
        let agora_e = (jogo.programa.clone(), jogo.ultima, self.jogo.conquistas.iter().filter(|c| c.ganha).count() * 2 + self.jogo.conquistas_chegaram as usize);
        let voltou = self.voltou_ao_foco;
        if self.jogo.rastreado.as_ref() != Some(&agora_e) || voltou {
            // Uma partida terminou: podem ter chegado conquistas.
            if self.jogo.rastreado.as_ref().is_some_and(|a| a.1 != agora_e.1) {
                self.jogo.reler_conquistas();
                self.jogo.ler_drive();
            }
            self.jogo.rastreado = Some(agora_e);
            self.jogo.pedidos.push(("rastreio", motor().api("post", "/local/achievements/tracking", json!({ "shop": loja, "objectId": objeto }))));
        }
        if self.jogo.trocando_dll.as_ref().is_some_and(|r| r.chegou().is_some()) {
            self.jogo.trocando_dll = None;
            self.jogo.rastreado = None;
        }
    }

    fn quadro_das_conquistas(&mut self, ui: &mut Ui, l: f32, meu: Option<&Jogo>, loja: &str, objeto: &str, nome: &str) {
        let total = self.jogo.conquistas.len();
        if total == 0 {
            return;
        }
        let ganhas = self.jogo.conquistas.iter().filter(|c| c.ganha).count();
        let parte = ganhas as f32 / total as f32;
        let p = ui.painter().clone();
        // Primeiro as ganhas, da mais nova para a mais velha.
        let mut ordem: Vec<usize> = (0..total).collect();
        ordem.sort_by_key(|i| {
            let c = &self.jogo.conquistas[*i];
            (!c.ganha, if c.ganha { -c.quando } else { 0 })
        });
        ordem.truncate(12);
        let (n, w) = super::conquistas::colunas(l - 34.0, 40.0, 8.0);
        let altura_dos_icones = ordem.len().div_ceil(n) as f32 * (w + 8.0) - 8.0;
        let rastreio = self.medir_rastreio(&p, l - 34.0, meu.is_some());
        let q = faixa(ui, l, 87.0 + altura_dos_icones + 12.0 + if rastreio > 0.0 { rastreio + 12.0 } else { 0.0 } + 17.0 + 17.0);
        cartao(&p, q);
        let quadro = Rect::from_min_size(q.min + vec2(17.0, 17.0), vec2(34.0, 34.0));
        p.rect_filled(quadro, 8, com(VERDE, 0.12));
        self.kit.icone(&p, Icone::Trofeu, quadro.center(), 16.0, VERDE);
        espacado(&p, pos2(quadro.right() + 12.0, q.top() + 17.0), "Conquistas", forte(11.0), TEXTO_FRACO, 0.66);
        let t = escrever(&p, pos2(quadro.right() + 12.0, q.top() + 46.0), Align2::LEFT_CENTER, &ganhas.to_string(), titulo(20.0), TEXTO);
        escrever(&p, pos2(t.right() + 5.0, t.bottom() - 3.5), Align2::LEFT_BOTTOM, &format!("/ {total}"), titulo(14.0), TEXTO_FRACO);
        escrever(&p, pos2(q.right() - 17.0, q.top() + 25.0), Align2::RIGHT_CENTER, &format!("{:.0}%", parte * 100.0), titulo(13.0), TEXTO_SUAVE);
        let trilho = Rect::from_min_size(q.min + vec2(17.0, 70.0), vec2(l - 34.0, 5.0));
        p.rect_filled(trilho, 3, branco(20));
        if parte > 0.0 {
            self.kit.degrade_reto(&p, trilho.with_max_x(trilho.left() + trilho.width() * parte), 3, VERDE, VERDE_FORTE, Sentido::Direita);
        }
        let destino = Rota::ConquistasDoJogo { loja: loja.into(), objeto: objeto.into(), titulo: nome.into() };
        let mut abrir = false;
        for (k, i) in ordem.into_iter().enumerate() {
            let c = &self.jogo.conquistas[i];
            let (icone, dica, ganha) = (c.icone.clone(), c.nome.clone(), c.ganha);
            let caixa = Rect::from_min_size(q.min + vec2(17.0 + (k % n) as f32 * (w + 8.0), 87.0 + (k / n) as f32 * (w + 8.0)), vec2(w, w));
            let r = ui.interact(caixa, ui.scope_id().with(("conquista", i)), Sense::click());
            p.rect_filled(caixa, 8, SUPERFICIE_2);
            let icone = if ganha || icone.is_empty() { icone } else { format!("cinza:{icone}") };
            if icone.is_empty() || !self.kit.foto_com(&p, caixa.shrink(3.0), 6, &icone, if ganha { 1.0 } else { 0.55 }) {
                self.kit.icone(&p, Icone::Trofeu, caixa.center(), 16.0, com(TEXTO_FRACO, 0.7));
            }
            p.rect_stroke(caixa, 8, Stroke::new(1.0, if r.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
            mao(&r, true);
            abrir |= r.clicked();
            r.dica(dica);
        }
        let mut y = q.top() + 87.0 + altura_dos_icones + 12.0;
        if rastreio > 0.0 {
            self.rastreio(ui, Rect::from_min_size(pos2(q.left() + 17.0, y), vec2(l - 34.0, rastreio)), loja, objeto);
            y += rastreio + 12.0;
        }
        let elo = Rect::from_min_size(pos2(q.left() + 17.0, y), vec2(medir(&p, "Ver todas as conquistas", forte(12.5)).x, 17.0));
        let r = ui.interact(elo.expand(3.0), ui.scope_id().with("todas"), Sense::click());
        escrever(&p, elo.left_center(), Align2::LEFT_CENTER, "Ver todas as conquistas", forte(12.5), if r.hovered() { VERDE_FORTE } else { VERDE });
        mao(&r, true);
        if abrir || r.clicked() {
            self.ir(destino);
        }
        ui.add_space(12.0);
    }

    /// As linhas da caixa que diz como as conquistas são acompanhadas: (texto, letra, cor, recuo).
    fn linhas_do_rastreio(&self) -> Vec<(String, egui::FontId, Color32)> {
        let v = &self.jogo.rastreio;
        let mut linhas = Vec::new();
        let aberto = self.jogo.rastreio_aberto;
        let t = |v: &Value| v.as_str().unwrap_or("").to_string();
        if aberto || v["asksUser"] == true {
            linhas.push((t(&v["detail"]), corpo(12.0), TEXTO_FRACO));
        }
        if !aberto {
            return linhas;
        }
        if let Some(edicao) = v["edition"].as_str() {
            linhas.push((format!("Versão: {edicao}"), corpo(12.0), TEXTO));
            linhas.push((format!("Quem registra: {}", v["receiver"].as_str().unwrap_or("Ninguém")), corpo(12.0), TEXTO));
        }
        let lista = |v: &Value| v.as_array().cloned().unwrap_or_default();
        for m in lista(&v["emulatorSetup"]["changes"]) {
            linhas.push((format!("Ajustado: {}", t(&m)), corpo(12.0), VERDE));
        }
        for m in lista(&v["emulatorSetup"]["problems"]).into_iter().chain(lista(&v["emulatorSetup"]["notes"])) {
            linhas.push((t(&m), corpo(12.0), Color32::from_rgb(0xe6, 0xc3, 0x5c)));
        }
        let ids: Vec<String> = lista(&v["appIds"]).iter().map(|a| t(&a["id"])).collect();
        if !ids.is_empty() {
            linhas.push((format!("AppID: {}", ids.join(" · ")), corpo(11.5), TEXTO_FRACO));
        }
        let fontes = lista(&v["sources"]);
        let achadas = fontes.iter().any(|f| f["found"] == true);
        for f in fontes.iter().filter(|f| !achadas || f["found"] == true).take(6) {
            let falta = if f["found"] == true { "" } else { " (ainda não existe)" };
            linhas.push((format!("{}: {}{falta}", t(&f["label"]), t(&f["path"])), corpo(11.5), TEXTO_FRACO));
        }
        linhas
    }

    fn medir_rastreio(&self, p: &egui::Painter, l: f32, na_biblioteca: bool) -> f32 {
        if !na_biblioteca || !self.jogo.rastreio.is_object() {
            return 0.0;
        }
        let linhas: f32 = self.linhas_do_rastreio().iter().map(|(t, f, c)| compor(p, t, f.clone(), *c, l - 38.0, 6).size().y + 8.0).sum();
        let dll = self.jogo.rastreio_aberto && self.jogo.rastreio["modDll"].is_string();
        35.0 + if linhas > 0.0 { linhas + 2.0 } else { 0.0 } + if dll { 42.0 } else { 0.0 }
    }

    fn rastreio(&mut self, ui: &mut Ui, q: Rect, loja: &str, objeto: &str) {
        let v = self.jogo.rastreio.clone();
        let p = ui.painter().clone();
        p.rect(q, 8, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let topo = q.with_max_y(q.top() + 35.0);
        let r = ui.interact(topo, ui.scope_id().with("rastreio"), Sense::click());
        let cor = match v["status"].as_str().unwrap_or("") {
            "tracking" => VERDE,
            "waiting" => Color32::from_rgb(0xe6, 0xc3, 0x5c),
            "no-executable" => Color32::from_rgb(0xe0, 0x8a, 0x5f),
            _ => TEXTO_FRACO,
        };
        let c = topo.left_center() + vec2(15.0, 0.0);
        p.circle_filled(c, 7.0, com(cor, 0.22));
        p.circle_filled(c, 4.0, cor);
        let aberto = self.jogo.rastreio_aberto;
        self.kit.icone(&p, if aberto { Icone::Cima } else { Icone::Baixo }, topo.right_center() - vec2(18.0, 0.0), 14.0, TEXTO_FRACO);
        let mut fim = topo.right() - 33.0;
        if let Some((nome, dica)) = v["origin"].as_str().and_then(origem) {
            let w = medir(&p, nome, corpo(11.0)).x + 18.0;
            let e = Rect::from_center_size(pos2(fim - w / 2.0, topo.center().y), vec2(w, 20.0));
            p.rect(e, 10, NADA, Stroke::new(1.0, LINHA_FORTE), StrokeKind::Inside);
            escrever(&p, e.center(), Align2::CENTER_CENTER, nome, corpo(11.0), TEXTO_FRACO);
            ui.interact(e, ui.scope_id().with("origem"), Sense::hover()).dica(dica);
            fim = e.left() - 8.0;
        }
        caber(&p, topo.left_center() + vec2(27.0, -8.5), v["title"].as_str().unwrap_or(""), forte(12.5), TEXTO, fim - topo.left() - 27.0, 1);
        mao(&r, true);
        if r.clicked() {
            self.jogo.rastreio_aberto = !aberto;
        }
        let mut y = topo.bottom();
        for (texto, letra, cor) in self.linhas_do_rastreio() {
            let t = compor(&p, &texto, letra, cor, q.width() - 38.0, 6);
            let a = t.size().y;
            p.galley(pos2(q.left() + 27.0, y), t, cor);
            y += a + 8.0;
        }
        if let (true, Some(dll)) = (aberto, v["modDll"].as_str()) {
            let texto = if dll == "applied" { "Voltar à DLL original" } else { "Usar o Goldberg" };
            let w = self.kit.largura_do_botao(&p, texto, false, 13.0);
            if self.kit.botao(ui, Rect::from_min_size(pos2(q.left() + 27.0, y), vec2(w, 32.0)), "dll", texto, None, Estilo::Verde, self.jogo.trocando_dll.is_none()).clicked() {
                let resposta = motor().api("post", "/local/mod-dll/game", json!({ "shop": loja, "objectId": objeto, "use": dll == "off" }));
                self.vigiar(&resposta, "Não foi possível trocar a DLL");
                self.jogo.trocando_dll = Some(resposta);
            }
        }
    }

    fn quadro_da_traducao(&mut self, ui: &mut Ui, l: f32) {
        let Some(r) = self.jogo.traducao.resumo() else { return };
        let p = ui.painter().clone();
        let sobra = self.sobra_da_dica(&p, l, &r.dica, if r.ativo { "Ativo" } else { "" });
        let andamento = self.jogo.traducao.andamento();
        let q = faixa(ui, l, 87.0 + sobra + if andamento.is_some() { 17.0 } else { 0.0 } + if r.acao.is_empty() { 0.0 } else { 49.0 });
        let clique = ui.interact(q, ui.scope_id().with("traducao"), if r.abre { Sense::click() } else { Sense::hover() });
        p.rect(q, 14, SUPERFICIE, Stroke::new(1.0, if r.abre && clique.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
        self.topo_do_cartao(&p, q, &Topo { icone: Icone::Globo, nome: "Tradução", valor: &r.valor, dica: &r.dica, etiqueta: r.ativo.then_some(("Ativo", true)), apagado: !r.ativo && r.acao.is_empty() });
        let mut y = q.top() + 83.0 + sobra;
        if let Some(a) = andamento {
            let trilho = Rect::from_min_size(pos2(q.left() + 17.0, y), vec2(l - 34.0, 5.0));
            p.rect_filled(trilho, 3, branco(20));
            p.rect_filled(trilho.with_max_x(trilho.left() + trilho.width() * a), 3, VERDE);
            y += 17.0;
        }
        if !r.acao.is_empty() {
            let b = Rect::from_min_size(pos2(q.left() + 17.0, y), vec2(l - 34.0, 37.0));
            p.rect_filled(b, 8, if clique.hovered() { VERDE_FORTE } else { VERDE });
            escrever(&p, b.center(), Align2::CENTER_CENTER, r.acao, negrito(13.0), VERDE_TINTA);
        }
        mao(&clique, r.abre);
        if r.abre && clique.clicked() {
            self.jogo.traducao.abrir();
        }
        ui.add_space(12.0);
    }

    fn quadro_da_nuvem(&mut self, ui: &mut Ui, l: f32, na_biblioteca: bool) {
        let d = &self.jogo.drive;
        let mensagem = d["message"].as_str().unwrap_or("").to_string();
        let gerenciar = "Gerenciar saves e cópias de segurança";
        let (valor, dica, etiqueta): (&str, &str, Option<(&str, bool)>) = if !d.is_object() {
            ("Saves do jogo", gerenciar, None)
        } else if d["enabled"] != true {
            ("Só neste PC", gerenciar, None)
        } else if d["online"] == false {
            ("Google Drive ligado", "Sem internet: o save será enviado quando a conexão voltar", None)
        } else if d["status"] == "erro" {
            ("Erro no Google Drive", &mensagem, Some(("Erro", false)))
        } else if d["isPending"] == true {
            ("O último save não foi enviado", "Ele está guardado neste PC, e a Medusa tenta de novo sozinha", Some(("Erro", false)))
        } else if d["status"] == "desconhecido" {
            ("Google Drive ligado", "Conferindo a conexão…", None)
        } else {
            ("Google Drive ligado", "Sincroniza ao abrir e ao fechar o jogo", Some(("Ativo", true)))
        };
        let p = ui.painter().clone();
        let sobra = self.sobra_da_dica(&p, l, dica, etiqueta.map_or("", |e| e.0));
        let q = faixa(ui, l, 88.0 + sobra);
        let r = ui.interact(q, ui.scope_id().with("nuvem"), Sense::click());
        p.rect(q, 14, SUPERFICIE, Stroke::new(1.0, if r.hovered() { com(VERDE, 0.38) } else { LINHA }), StrokeKind::Inside);
        self.topo_do_cartao(&p, q, &Topo { icone: Icone::Arquivo, nome: "Salvar na nuvem", valor, dica, etiqueta, apagado: false });
        mao(&r, true);
        if r.clicked() && na_biblioteca {
            self.abrir_opcoes(super::opcoes::Parte::Saves);
        }
        ui.add_space(12.0);
    }

    fn quadro_da_duracao(&mut self, ui: &mut Ui, l: f32) {
        let lista = self.jogo.duracao.clone();
        if lista.is_empty() {
            return;
        }
        let mut fechado = self.jogo.duracao_fechada;
        if let Some(q) = self.cartao_que_fecha(ui, l, "HowLongToBeat", &mut fechado, 16.0 + lista.len() as f32 * 76.0) {
            let p = ui.painter().clone();
            for (i, (nome, tempo, certeza)) in lista.iter().enumerate() {
                let c = Rect::from_min_size(q.min + vec2(17.0, 16.0 + i as f32 * 76.0), vec2(l - 34.0, 66.0));
                p.rect(c, 8, SUPERFICIE_2, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                caber(&p, c.min + vec2(12.0, 11.0), nome, negrito(13.0), TEXTO, c.width() - 24.0, 1);
                escrever(&p, c.min + vec2(12.0, 44.0), Align2::LEFT_CENTER, tempo, corpo(13.0), TEXTO_SUAVE);
                if !certeza.is_empty() && certeza != "00" {
                    escrever(&p, pos2(c.right() - 12.0, c.top() + 44.0), Align2::RIGHT_CENTER, &format!("{certeza}% de precisão"), corpo(11.5), TEXTO_FRACO);
                }
            }
        }
        self.jogo.duracao_fechada = fechado;
        ui.add_space(12.0);
    }

    fn quadro_dos_requisitos(&mut self, ui: &mut Ui, l: f32, nome: &str) {
        if !self.jogo.ficha_chegou || self.jogo.ficha.requisitos.iter().all(Vec::is_empty) {
            return;
        }
        let qual = self.jogo.requisitos;
        let mut blocos = self.jogo.ficha.requisitos[qual].clone();
        if blocos.is_empty() {
            blocos = rico::ler(&tr(&format!("Sem requisitos {} informados para {nome}.", if qual == 0 { "mínimos" } else { "recomendados" })));
        }
        let p = ui.painter().clone();
        let texto = rico::montar(&mut self.kit, &p, &blocos, l - 34.0, 14.0);
        let mut fechado = self.jogo.requisitos_fechados;
        if let Some(q) = self.cartao_que_fecha(ui, l, "Requisitos de sistema", &mut fechado, 38.0 + texto.altura + 36.0) {
            for (i, nome) in ["Mínimos", "Recomendados"].into_iter().enumerate() {
                let b = Rect::from_min_size(q.min + vec2(1.0 + i as f32 * (l / 2.0 - 1.0), 0.0), vec2(l / 2.0 - 1.0, 38.0));
                let r = ui.interact(b, ui.scope_id().with(("requisitos", i)), Sense::click());
                let aqui = qual == i;
                p.rect(b, 8, if aqui { if r.hovered() { VERDE_FORTE } else { VERDE } } else if r.hovered() { branco(10) } else { NADA }, Stroke::new(1.0, if aqui { NADA } else { LINHA_FORTE }), StrokeKind::Inside);
                escrever(&p, b.center(), Align2::CENTER_CENTER, nome, forte(13.0), if aqui { VERDE_TINTA } else { TEXTO_SUAVE });
                mao(&r, true);
                if r.clicked() {
                    self.jogo.requisitos = i;
                }
            }
            texto.desenhar(&p, q.min + vec2(17.0, 55.0));
        }
        self.jogo.requisitos_fechados = fechado;
        ui.add_space(12.0);
    }

    // ---- compatibilidade ----

    /// "Ver os testes": Steam Deck, SteamOS e ProtonDB, com o que foi testado em cada um.
    fn janela_de_testes(&mut self, tela: &egui::Context, meu: Option<&Jogo>, nome: &str) {
        if !self.jogo.ver_testes {
            return;
        }
        let Some(linux) = self.jogo.linux.clone() else { return };
        // Cada parte: quem avaliou, resultado, explicação, cor, ícone, as linhas de teste e se o resultado é "não".
        type Parte = (&'static str, &'static str, String, Tom, Icone, Vec<(bool, &'static str)>, bool);
        let mut partes: Vec<Parte> = Vec::new();
        if linux.nivel == "native" {
            let windows = meu.is_some_and(|j| j.programa.to_lowercase().ends_with(".exe"));
            let texto = if windows { "Tem versão para Linux, mas a sua cópia é a do Windows: ela abre pelo Proton." } else { "Tem versão para Linux." };
            partes.push(("Linux", "Nativo", texto.into(), Tom::Verde, Icone::Nativo, Vec::new(), false));
        }
        let deck = &self.jogo.testes["deck"];
        if deck.is_object() {
            let categoria = deck["category"].as_u64().unwrap_or(0);
            let (nome, texto, tom, icone) = match categoria {
                3 => ("Verificado", "Funciona muito bem, sem ajustes.", Tom::Verde, Icone::Verificado),
                2 => ("Jogável", "Funciona, mas pode pedir ajustes.", Tom::Amarelo, Icone::Jogavel),
                1 => ("Não compatível", "Não funciona no Steam Deck.", Tom::Vermelho, Icone::Proibido),
                _ => ("Não testado", "A Valve ainda não testou este jogo.", Tom::Cinza, Icone::Tracejado),
            };
            partes.push(("Steam Deck", nome, texto.into(), tom, icone, linhas_de_teste(&deck["items"]), categoria == 1));
        }
        let steamos = &self.jogo.testes["steamos"];
        match steamos["category"].as_u64().unwrap_or(0) {
            2 => partes.push(("SteamOS", "Compatível", "Funciona no SteamOS, o Linux da Steam.".into(), Tom::Verde, Icone::Verificado, linhas_de_teste(&steamos["items"]), false)),
            1 => partes.push(("SteamOS", "Não compatível", "Não funciona no SteamOS, o Linux da Steam.".into(), Tom::Vermelho, Icone::Proibido, linhas_de_teste(&steamos["items"]), true)),
            _ => {}
        }
        if let Some((nome, texto, tom)) = medalha(&linux.medalha) {
            partes.push(("ProtonDB", nome, format!("{texto} {} relatos de jogadores.", linux.relatos), tom, Icone::Circulo, Vec::new(), false));
        }
        let sem_testes = self.jogo.testes.is_null();
        let fora = janela_com_titulo(&mut self.kit, tela, "testes-do-linux", "Compatibilidade com Linux", nome, 494.0, |kit, ui, l| {
            for (de, resultado, texto, tom, icone, testes, ruim) in &partes {
                let p = ui.painter().clone();
                let cor = tom.cor();
                let texto = compor(&p, texto, corpo(13.0), TEXTO_SUAVE, l - 82.0, 4);
                let linhas: Vec<_> = testes.iter().map(|(ok, t)| (*ok, compor(&p, t, corpo(13.0), TEXTO_SUAVE, l - 60.0, 3))).collect();
                let topo = 14.0 + 16.0 + 24.0 + 4.0 + texto.size().y + 14.0;
                let lista: f32 = linhas.iter().map(|(_, t)| t.size().y + 9.0).sum();
                let q = faixa(ui, l, topo + if linhas.is_empty() { 0.0 } else { lista + 19.0 });
                p.rect_filled(q, 10, branco(6));
                kit.degrade_reto(&p, Rect::from_min_max(q.min, pos2(q.left() + l * 0.7, q.top() + topo)), CornerRadius { nw: 10, sw: if linhas.is_empty() { 10 } else { 0 }, ne: 0, se: 0 }, com(cor, 0.14), NADA, Sentido::Direita);
                p.rect_stroke(q, 10, Stroke::new(1.0, LINHA), StrokeKind::Inside);
                let c = pos2(q.left() + 33.0, q.top() + topo / 2.0);
                if *icone == Icone::Circulo {
                    p.add(egui::epaint::Shadow { offset: [0, 0], blur: 16, spread: 0, color: com(cor, 0.8) }.as_shape(Rect::from_center_size(c, vec2(18.0, 18.0)), 9));
                    p.circle_filled(c, 9.0, cor);
                } else {
                    kit.icone(&p, *icone, c, 34.0, cor);
                }
                let x = q.left() + 65.0;
                espacado(&p, pos2(x, q.top() + 14.0), de, forte(11.0), TEXTO, 0.66);
                escrever(&p, pos2(x, q.top() + 42.0), Align2::LEFT_CENTER, resultado, titulo(18.0), cor);
                p.galley(pos2(x, q.top() + 58.0), texto, TEXTO_SUAVE);
                if !linhas.is_empty() {
                    let mut y = q.top() + topo;
                    p.hline(q.x_range(), y, Stroke::new(1.0, LINHA));
                    y += 14.0;
                    for (ok, t) in linhas {
                        let (icone, cor) = if ok { (Icone::Visto, VERDE) } else if *ruim { (Icone::Fechar, Tom::Vermelho.cor()) } else { (Icone::Triangulo, AMARELO) };
                        kit.icone(&p, icone, pos2(q.left() + 24.0, y + 9.0), 15.0, cor);
                        let a = t.size().y;
                        p.galley(pos2(q.left() + 42.0, y), t, TEXTO_SUAVE);
                        y += a + 9.0;
                    }
                }
                ui.add_space(12.0);
            }
            if sem_testes {
                let t = faixa(ui, l, 20.0);
                escrever(ui.painter(), t.min, Align2::LEFT_TOP, "Os testes da Valve não carregaram. Confira a internet.", corpo(13.0), TEXTO);
            }
            false
        });
        self.jogo.ver_testes = !fora;
        let _ = agora();
    }
}

/// Os testes da Valve em poucas palavras. true: passou; false: tem algum porém.
fn linhas_de_teste(itens: &Value) -> Vec<(bool, &'static str)> {
    let mut linhas = Vec::new();
    for item in itens.as_array().into_iter().flatten() {
        let nome = item[1].as_str().unwrap_or("").replace("MatchDevice", "MatchDeckDevice");
        let linha = match nome.as_str() {
            "GameStartupFunctional" => (true, "O jogo abre e funciona."),
            "DefaultControllerConfigFullyFunctional" => (true, "Dá para jogar tudo com o controle."),
            "DefaultControllerConfigNotFullyFunctional" => (false, "Parte do jogo não funciona só com o controle."),
            "ControllerGlyphsMatchDeckDevice" => (true, "Mostra os botões certos do controle."),
            "ControllerGlyphsDoNotMatchDeckDevice" => (false, "Pode mostrar teclas ou botões de outro controle."),
            "InterfaceTextIsLegible" => (true, "Os textos são fáceis de ler."),
            "InterfaceTextIsNotLegible" => (false, "Alguns textos ficam pequenos em telas pequenas."),
            "DefaultConfigurationIsPerformant" => (true, "Roda bem com os gráficos iniciais."),
            "DefaultConfigurationIsNotPerformant" => (false, "Precisa baixar os gráficos para rodar bem."),
            "NativeResolutionNotDefault" => (false, "A resolução precisa ser escolhida nas opções do jogo."),
            "NativeResolutionNotSupported" => (false, "Não tem a resolução da tela do Steam Deck."),
            "DisplayOutputNotCorrectlyScaled" => (false, "A imagem pode ficar no tamanho errado."),
            "LauncherInteractionIssues" => (false, "O launcher do jogo pode pedir mouse ou teclado."),
            "TextInputDoesNotAutomaticallyInvokesKeyboard" => (false, "O teclado na tela não aparece sozinho."),
            "GamepadNotEnabledByDefault" => (false, "O controle precisa ser ligado nas opções do jogo."),
            "ExternalControllersNotSupportedPrimaryPlayer" => (false, "O jogador principal não pode usar controle externo."),
            "ExternalControllersNotSupportedLocalMultiplayer" => (false, "Sem controles externos para jogar no mesmo PC."),
            "FirstTimeSetupRequiresActiveInternetConnection" => (false, "Precisa de internet na primeira vez."),
            "SingleplayerGameplayRequiresActiveInternetConnection" => (false, "Precisa de internet mesmo jogando sozinho."),
            "ResumeFromSleepNotFunctional" => (false, "Pode falhar ao voltar da suspensão."),
            "UnsupportedAntiCheatConfiguration" | "UnsupportedAntiCheat_Other" => (false, "O anti-cheat não funciona no Linux."),
            "AuxFunctionalityNotAccessible" => (false, "Alguns extras não funcionam com o controle."),
            "CrossPlatformCloudSavesNotSupported" => (false, "A Steam não passa os saves do Windows para o Linux."),
            "SteamOSDoesNotSupport_Retired" => (false, "O jogo foi encerrado."),
            "UnsupportedGraphicsPerformance" => (false, "Fica lento no Steam Deck mesmo com os gráficos baixos."),
            _ if item[0] == 4 => continue,
            _ => (false, "Outro ponto apontado pela Valve."),
        };
        if !linhas.contains(&linha) {
            linhas.push(linha);
        }
    }
    linhas
}
