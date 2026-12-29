//! "Gerenciar": as opções de um jogo, em partes.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::*;
use crate::app::App;
use crate::dados::{tamanho, Jogo};
use crate::motor::{motor, Resposta};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Parte {
    #[default]
    Geral,
    Locais,
    Recursos,
    Saves,
    Proton,
    Downloads,
    Perigo,
}

pub const PARTES: [(Parte, Icone, &str); 7] = [
    (Parte::Geral, Icone::Engrenagem, "Geral"),
    (Parte::Locais, Icone::Pasta, "Localizações"),
    (Parte::Recursos, Icone::Imagem, "Recursos"),
    (Parte::Saves, Icone::Arquivo, "Saves"),
    (Parte::Proton, Icone::Ferramentas, "Proton"),
    (Parte::Downloads, Icone::Baixar, "Downloads"),
    (Parte::Perigo, Icone::Alerta, "Zona de perigo"),
];

const LADO: f32 = 210.0;
const MENOR: f32 = 520.0;

/// Imagens que a pessoa pode trocar: (código no motor, nome, o que escolher, medida ideal, lugar de mostrar).
const IMAGENS: [(&str, &str, &str, &str, Vec2); 4] = [
    ("Cover", "Capa", "Escolha a imagem da capa", "Imagem vertical, de preferência 600 × 900. Usada na biblioteca e na janela de abertura do jogo.", Vec2::new(184.0, 276.0)),
    ("Icon", "Ícone", "Selecionar ícone", "Resolução recomendada: 256x256px", Vec2::new(160.0, 160.0)),
    ("Logo", "Logo", "Selecionar logo", "Resolução recomendada: 640x360px", Vec2::new(400.0, 180.0)),
    ("Hero", "Hero da Biblioteca", "Selecionar imagem hero da biblioteca", "Resolução recomendada: 1920x620px", Vec2::new(500.0, 162.0)),
];

#[derive(Default)]
pub struct Estado {
    pub aberta: bool,
    parte: Parte,
    altura: f32,
    /// O jogo como o motor guarda, com todos os campos.
    jogo: Value,
    pedidos: Vec<(&'static str, Resposta)>,
    titulo: String,
    argumentos: String,
    protons: Vec<(String, String)>,
    forcar: bool,
    tem: [bool; 3],
    prefixo: String,
    na_steam: bool,
    discos: Vec<(String, f64, f64)>,
    destino: String,
    disco: Option<String>,
    /// Andamento de uma mudança de pasta: (parte feita, bytes, velocidade em MB/s, segundos que faltam).
    mudanca: Option<(f32, f64, f64, f64)>,
    imagem: usize,
    tempo: Option<(String, String)>,
    zerar: bool,
    /// Mudou alguma coisa: ler o jogo de novo.
    reler: bool,
}

impl Estado {
    /// Andamento da mudança de pasta: [loja, código, parte, {speed, eta, transferred, total}].
    pub fn andou(&mut self, v: &Value) {
        if v[0] != self.jogo["shop"] || v[1] != self.jogo["objectId"] {
            return;
        }
        let n = |c: &str| v[3][c].as_f64().unwrap_or(0.0);
        self.mudanca = Some((v[2].as_f64().unwrap_or(0.0) as f32, n("transferred"), n("speed"), n("eta")));
    }

    /// Cópia local automática dos saves depois de jogar.
    pub fn automatica(&self) -> bool {
        self.jogo["automaticCloudSync"] == true
    }

    pub fn marcar_automatica(&mut self, sim: bool) {
        self.jogo["automaticCloudSync"] = json!(sim);
    }

    /// O campo do motor para a imagem atual: "customCoverImageUrl" ou, no jogo da pessoa, "iconUrl".
    fn endereco_da_imagem(&self, qual: usize) -> String {
        let (codigo, ..) = IMAGENS[qual];
        let g = &self.jogo;
        let escolhida = g[if codigo == "Icon" { "customIconUrl".into() } else { format!("custom{codigo}ImageUrl") }].as_str().unwrap_or("");
        if !escolhida.is_empty() || g["shop"] != "custom" {
            return escolhida.to_string();
        }
        match codigo {
            "Icon" => g["iconUrl"].as_str(),
            "Logo" => g["logoImageUrl"].as_str(),
            "Hero" => g["libraryHeroImageUrl"].as_str(),
            _ => None,
        }
        .unwrap_or("")
        .to_string()
    }
}

/// Título e explicação de uma seção.
fn parte_das_opcoes(ui: &mut Ui, l: f32, nome: &str, texto: &str) {
    let g = compor(ui.painter(), texto, titulo_medio(14.0), TEXTO, l, 4);
    let q = faixa(ui, l, 34.0 + g.size().y + 10.0);
    escrever(ui.painter(), q.min + vec2(0.0, 13.0), Align2::LEFT_CENTER, nome, titulo(21.0), TEXTO);
    ui.painter().galley(q.min + vec2(0.0, 34.0), g, TEXTO);
}

impl App {
    pub fn abrir_opcoes(&mut self, parte: Parte) {
        let Some((loja, objeto)) = self.jogo.partes().map(|(a, b)| (a.to_string(), b.to_string())) else { return };
        let Some(jogo) = self.achar(&loja, &objeto) else { return };
        let mut e = Estado { aberta: true, parte, titulo: jogo.titulo.clone(), argumentos: jogo.opcoes.clone(), forcar: !jogo.proton.is_empty(), altura: MENOR, ..Default::default() };
        e.pedidos = vec![
            ("jogo", motor().pedir("getGameByObjectId", json!([loja, objeto]))),
            ("protons", motor().pedir("getInstalledProtonVersions", json!([]))),
            ("prefixo", motor().pedir("getDefaultWinePrefixSelectionPath", json!([]))),
            ("gamemode", motor().pedir("isGamemodeAvailable", json!([]))),
            ("mangohud", motor().pedir("isMangohudAvailable", json!([]))),
            ("winetricks", motor().pedir("isWinetricksAvailable", json!([]))),
            ("discos", motor().pedir("getAvailableDrives", json!([]))),
        ];
        if loja != "custom" {
            e.pedidos.push(("steam", motor().pedir("checkSteamShortcut", json!([loja, objeto]))));
        }
        if parte == Parte::Saves {
            self.jogo.saves.comecar();
        }
        self.jogo.opcoes_do_jogo = e;
    }

    fn receber_opcoes(&mut self, jogo: &Jogo) {
        let mut recados: Vec<(String, bool)> = Vec::new();
        let e = &mut self.jogo.opcoes_do_jogo;
        if std::mem::take(&mut e.reler) {
            e.pedidos.push(("jogo", motor().pedir("getGameByObjectId", json!([jogo.loja, jogo.objeto]))));
        }
        let mut pedidos = std::mem::take(&mut e.pedidos);
        let mut novos: Vec<(&'static str, Resposta)> = Vec::new();
        let mut em_uso: Option<String> = None;
        pedidos.retain(|(qual, resposta)| {
            let Some(resultado) = resposta.chegou() else { return true };
            let v = resultado.as_ref().unwrap_or(&Value::Null);
            let caminho = || v["filePaths"][0].as_str().map(String::from);
            match *qual {
                "jogo" => {
                    e.jogo = v.clone();
                }
                "protons" => e.protons = v.as_array().map(|l| l.iter().filter_map(|v| Some((v["name"].as_str()?.to_string(), v["path"].as_str()?.to_string()))).collect()).unwrap_or_default(),
                "prefixo" => e.prefixo = v.as_str().unwrap_or("").to_string(),
                "gamemode" => e.tem[0] = v == true,
                "mangohud" => e.tem[1] = v == true,
                "winetricks" => e.tem[2] = v == true,
                "steam" => e.na_steam = v == true,
                "discos" => e.discos = v.as_array().map(|l| l.iter().map(|d| (d["label"].as_str().filter(|t| !t.is_empty()).or(d["root"].as_str()).unwrap_or("").to_string(), d["free"].as_f64().unwrap_or(0.0), d["total"].as_f64().unwrap_or(0.0))).collect()).unwrap_or_default(),
                "programa" => {
                    if let Some(c) = caminho() {
                        em_uso = Some(c);
                    }
                }
                "destino" => {
                    if let Some(c) = caminho() {
                        e.destino = c;
                        e.disco = None;
                    }
                }
                "pasta-windows" => {
                    if let Some(c) = caminho() {
                        novos.push(("salvo", motor().pedir("selectGameWinePrefix", json!([jogo.loja, jogo.objeto, c]))));
                    }
                }
                "salvo" => {
                    e.reler = true;
                    if let Err(erro) = resultado {
                        recados.push((erro.trim_start_matches("Error: ").to_string(), true));
                    }
                }
                "steam-mudou" => {
                    recados.push(match resultado {
                        Ok(_) => ("Feito. Você pode precisar reiniciar a Steam para ver as alterações.".into(), false),
                        Err(_) => ("Erro ao mudar o atalho da Steam".into(), true),
                    });
                    novos.push(("steam", motor().pedir("checkSteamShortcut", json!([jogo.loja, jogo.objeto]))));
                }
                "mudar" => {
                    e.mudanca = None;
                    e.reler = true;
                    if v["ok"] == true {
                        recados.push((format!("Transferência concluída! {} foi transferido com sucesso.", jogo.titulo), false));
                        e.destino.clear();
                        e.disco = None;
                    } else {
                        recados.push((porque_nao_mudou(v), true));
                    }
                }
                // Uma imagem foi escolhida: copiar para a pasta da Medusa e guardar no jogo.
                "imagem" => {
                    if let Some(c) = caminho() {
                        e.jogo["escolhida"] = json!(c);
                        novos.push(("copiada", motor().pedir("copyCustomGameAsset", json!([c, IMAGENS[e.imagem].0.to_lowercase()]))));
                    }
                }
                "copiada" => {
                    let original = e.jogo["escolhida"].as_str().unwrap_or("").to_string();
                    let endereco = v.as_str().map(|c| format!("local:{}", c.trim_start_matches("local:"))).unwrap_or_else(|| format!("local:{original}"));
                    novos.extend(guardar_imagem(&e.jogo, e.imagem, Some((&endereco, &original))));
                }
                _ => {}
            }
            false
        });
        pedidos.append(&mut novos);
        e.pedidos.append(&mut pedidos);
        if e.reler {
            self.atualizar_jogos();
        }
        if let Some(caminho) = em_uso {
            // O mesmo programa não pode ser de dois jogos.
            match self.jogos.iter().find(|j| j.programa == caminho && j.id != jogo.id) {
                Some(outro) => {
                    let texto = format!("Executável em uso por \"{}\"", outro.titulo);
                    self.recado(texto, true);
                }
                None => {
                    self.mandar("updateExecutablePath", json!([jogo.loja, jogo.objeto, caminho]), "O programa não foi trocado");
                }
            }
        }
        for (texto, ruim) in recados {
            self.recado(texto, ruim);
        }
    }

    pub fn janela_de_opcoes(&mut self, tela: &egui::Context, meu: Option<&Jogo>) {
        if !self.jogo.opcoes_do_jogo.aberta {
            return;
        }
        let Some(jogo) = meu.cloned() else {
            self.jogo.opcoes_do_jogo.aberta = false;
            return;
        };
        self.receber_opcoes(&jogo);
        let espaco = tela.content_rect();
        let moldura = egui::Frame::new().fill(SUPERFICIE).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(16).shadow(egui::epaint::Shadow { offset: [0, 24], blur: 60, spread: 0, color: Color32::from_black_alpha(190) });
        let mut fechar = false;
        let l = 798.0f32.min(espaco.width() - 40.0);
        let r = egui::Modal::new(egui::Id::unique("opcoes")).frame(moldura).backdrop_color(Color32::from_rgba_unmultiplied(3, 6, 5, 168)).show(tela, |ui| {
            let altura = self.jogo.opcoes_do_jogo.altura.clamp(MENOR, (espaco.height() - 120.0).max(MENOR));
            let tudo = faixa(ui, l, 56.0 + altura);
            let p = ui.painter().clone();
            caber(&p, tudo.min + vec2(16.0, 18.0), &jogo.titulo, titulo(16.0), TEXTO, l - 72.0, 1);
            let x = Rect::from_center_size(pos2(tudo.right() - 28.0, tudo.top() + 28.0), vec2(32.0, 32.0));
            let r = ui.interact(x, ui.scope_id().with("fechar"), Sense::click());
            self.kit.icone(&p, Icone::Fechar, x.center(), 24.0, if r.hovered() { TEXTO } else { TEXTO_SUAVE });
            mao(&r, true);
            fechar = r.clicked();
            let baixo = tudo.with_min_y(tudo.top() + 56.0);
            let lado = baixo.with_max_x(baixo.left() + LADO);
            p.rect_filled(lado, egui::CornerRadius { nw: 0, ne: 0, sw: 16, se: 0 }, Color32::from_rgb(0x0b, 0x0f, 0x0e));
            p.vline(lado.right() - 0.5, lado.y_range(), Stroke::new(1.0, LINHA));
            p.hline(tudo.x_range(), baixo.top() - 0.5, Stroke::new(1.0, LINHA));
            for (i, (parte, icone, nome)) in PARTES.into_iter().filter(|p| p.0 != Parte::Proton || !cfg!(windows)).enumerate() {
                let b = Rect::from_min_size(lado.min + vec2(14.0, 17.0 + i as f32 * 44.0), vec2(LADO - 29.0, 36.0));
                let r = ui.interact(b, ui.scope_id().with(nome), Sense::click());
                let aqui = self.jogo.opcoes_do_jogo.parte == parte;
                if aqui || r.hovered() {
                    p.rect_filled(b, 4, branco(if aqui { 26 } else { 14 }));
                }
                self.kit.icone(&p, icone, b.left_center() + vec2(20.0, 0.0), 16.0, TEXTO);
                escrever(&p, b.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, nome, corpo(14.0), TEXTO);
                mao(&r, true);
                if r.clicked() {
                    self.jogo.opcoes_do_jogo.parte = parte;
                    if parte == Parte::Saves {
                        self.jogo.saves.comecar();
                    }
                }
            }
            let painel = Rect::from_min_max(pos2(lado.right(), baixo.top()), baixo.max);
            let mut area = ui.new_child(UiBuilder::new().max_rect(painel).id_salt("painel"));
            area.set_clip_rect(painel.intersect(ui.clip_rect()));
            let parte = self.jogo.opcoes_do_jogo.parte;
            let saida = egui::ScrollArea::vertical().id_salt(("opcoes", parte as usize)).auto_shrink(false).show(&mut area, |ui| {
                let l = painel.width() - 37.0 - 21.0;
                ui.horizontal(|ui| {
                    ui.add_space(37.0);
                    ui.vertical(|ui| {
                        ui.set_width(l);
                        ui.add_space(22.0);
                        match parte {
                            Parte::Geral => self.opcoes_gerais(ui, l, &jogo),
                            Parte::Locais => self.opcoes_de_locais(ui, l, &jogo),
                            Parte::Recursos => self.opcoes_de_imagens(ui, l, &jogo),
                            Parte::Saves => self.opcoes_de_saves(ui, l, &jogo),
                            Parte::Proton => self.opcoes_do_proton(ui, l, &jogo),
                            Parte::Downloads => self.opcoes_de_downloads(ui, l, &jogo),
                            Parte::Perigo => self.opcoes_perigosas(ui, l, &jogo),
                        }
                        ui.add_space(20.0);
                    });
                });
            });
            self.jogo.opcoes_do_jogo.altura = saida.content_size.y;
        });
        // Por cima de tudo: mudar o tempo de jogo.
        self.janela_do_tempo(tela, &jogo);
        if (r.should_close() || fechar) && self.jogo.opcoes_do_jogo.tempo.is_none() && self.confirmacao.is_none() {
            self.guardar_opcoes(&jogo);
            self.jogo.opcoes_do_jogo.aberta = false;
        }
    }

    /// Título e argumentos são guardados ao sair do campo ou fechar a janela.
    fn guardar_opcoes(&mut self, jogo: &Jogo) {
        let e = &self.jogo.opcoes_do_jogo;
        let (titulo, argumentos) = (e.titulo.trim().to_string(), e.argumentos.trim().to_string());
        if !titulo.is_empty() && titulo != jogo.titulo {
            self.jogo.opcoes_do_jogo.jogo["title"] = json!(titulo);
            if jogo.loja == "custom" {
                let g = &self.jogo.opcoes_do_jogo.jogo;
                let mut dados = json!({ "shop": jogo.loja, "objectId": jogo.objeto, "title": titulo });
                for campo in ["iconUrl", "logoImageUrl", "libraryHeroImageUrl"] {
                    if g[campo].as_str().is_some_and(|t| !t.is_empty()) {
                        dados[campo] = g[campo].clone();
                    }
                }
                self.mandar("updateCustomGame", json!([dados]), "O título não foi trocado");
            } else {
                self.mandar("updateGameCustomAssets", json!([{ "shop": jogo.loja, "objectId": jogo.objeto, "title": titulo }]), "O título não foi trocado");
            }
        }
        if argumentos != jogo.opcoes {
            let valor = if argumentos.is_empty() { Value::Null } else { json!(argumentos) };
            self.mandar("updateLaunchOptions", json!([jogo.loja, jogo.objeto, valor]), "As opções não foram salvas");
        }
    }

    fn opcoes_gerais(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        let r = campo_com_nome(&mut self.kit, ui, l, "op-titulo", "Título", &mut self.jogo.opcoes_do_jogo.titulo, "Insira o título", "", 200);
        let mut guardar = r.lost_focus();
        if !jogo.programa.is_empty() {
            ui.add_space(24.0);
            parte_das_opcoes(ui, l, "Atalhos", "Criar atalhos para iniciar este jogo rapidamente");
            let linha = faixa(ui, l, 38.0);
            let p = ui.painter().clone();
            let w = self.kit.largura_do_botao(&p, "Criar atalho na área de trabalho", false, 13.0);
            if self.kit.botao(ui, Rect::from_min_size(linha.min, vec2(w, 38.0)), "atalho", "Criar atalho na área de trabalho", None, Estilo::Contorno, true).clicked() {
                self.mandar_e_avisar("createGameShortcut", json!([jogo.loja, jogo.objeto, "desktop"]), "Atalho criado com sucesso", "Erro ao criar atalho");
            }
            #[cfg(windows)]
            let w = {
                let no_menu = self.kit.largura_do_botao(&p, "Criar atalho no Menu Iniciar", false, 13.0);
                if self.kit.botao(ui, Rect::from_min_size(linha.min + vec2(w + 8.0, 0.0), vec2(no_menu, 38.0)), "atalho-menu", "Criar atalho no Menu Iniciar", None, Estilo::Contorno, true).clicked() {
                    self.mandar_e_avisar("createGameShortcut", json!([jogo.loja, jogo.objeto, "start_menu"]), "Atalho criado com sucesso", "Erro ao criar atalho");
                }
                w + 8.0 + no_menu
            };
            if jogo.loja != "custom" {
                let na_steam = self.jogo.opcoes_do_jogo.na_steam;
                let texto = if na_steam { "Excluir atalho da Steam" } else { "Criar atalho na Steam" };
                let w2 = self.kit.largura_do_botao(&p, texto, true, 13.0);
                let livre = !self.jogo.opcoes_do_jogo.pedidos.iter().any(|q| q.0 == "steam-mudou");
                // Sem espaço ao lado, vai para a linha de baixo.
                let canto = if linha.left() + w + 8.0 + w2 <= linha.right() {
                    pos2(linha.left() + w + 8.0, linha.top())
                } else {
                    ui.add_space(8.0);
                    faixa(ui, l, 38.0).min
                };
                if self.kit.botao(ui, Rect::from_min_size(canto, vec2(w2, 38.0)), "steam", texto, Some(Icone::Controle), if na_steam { Estilo::Perigo } else { Estilo::Contorno }, livre).clicked() {
                    let pedido = if na_steam { motor().pedir("deleteSteamShortcut", json!([jogo.loja, jogo.objeto])) } else { motor().pedir("createSteamShortcut", json!([jogo.loja, jogo.objeto, {}])) };
                    self.jogo.opcoes_do_jogo.pedidos.push(("steam-mudou", pedido));
                }
            }
        }
        ui.add_space(24.0);
        parte_das_opcoes(ui, l, "Opções de Inicialização", "Adicione argumentos de inicialização do jogo ou use %command% para envolver o comando de inicialização.");
        let linha = faixa(ui, l, 40.0);
        let com_limpar = !self.jogo.opcoes_do_jogo.argumentos.is_empty();
        let campo = if com_limpar { linha.with_max_x(linha.right() - 88.0) } else { linha };
        let r = self.kit.campo(ui, campo, "op-argumentos", &mut self.jogo.opcoes_do_jogo.argumentos, "Nenhum parâmetro informado", None);
        guardar |= r.lost_focus();
        if com_limpar && self.kit.botao(ui, Rect::from_min_size(pos2(campo.right() + 8.0, linha.top() + 1.0), vec2(80.0, 38.0)), "limpar", "Limpar", None, Estilo::Contorno, true).clicked() {
            self.jogo.opcoes_do_jogo.argumentos.clear();
            guardar = true;
        }
        if guardar {
            self.guardar_opcoes(jogo);
        }
    }

    fn opcoes_de_locais(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        parte_das_opcoes(ui, l, "Executável", "O caminho do arquivo que será executado ao clicar em \"Jogar\"");
        let p = ui.painter().clone();
        let linha = faixa(ui, l, 40.0);
        let tem = !jogo.programa.is_empty();
        let mut d = linha.right();
        if tem {
            d -= 80.0;
            if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.top() + 1.0), vec2(80.0, 38.0)), "limpar-exe", "Limpar", None, Estilo::Contorno, true).clicked() {
                self.mandar("updateExecutablePath", json!([jogo.loja, jogo.objeto, null]), "O programa não foi tirado");
            }
            d -= 8.0;
        }
        let w = self.kit.largura_do_botao(&p, "Explorar", true, 13.0);
        d -= w;
        let livre = !self.jogo.opcoes_do_jogo.pedidos.iter().any(|q| q.0 == "programa");
        if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.top() + 1.0), vec2(w, 38.0)), "explorar", "Explorar", Some(Icone::Arquivinho), Estilo::Contorno, livre).clicked() {
            let pasta = std::path::Path::new(&jogo.programa).parent().map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.is_empty());
            let pasta = pasta.or_else(|| jogo.baixado.as_ref().map(|d| d.pasta.clone())).unwrap_or_default();
            self.jogo.opcoes_do_jogo.pedidos.push(("programa", motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "defaultPath": pasta, "filters": programas() }]))));
        }
        let campo = linha.with_max_x(d - 8.0);
        p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let (texto, cor) = if tem { (jogo.programa.as_str(), TEXTO) } else { ("Nenhum executável selecionado", TEXTO_FRACO) };
        caber(&p, campo.left_center() + vec2(9.0, -9.5), texto, corpo(14.0), cor, campo.width() - 18.0, 1);
        if !tem {
            return;
        }
        ui.add_space(12.0);
        let linha = faixa(ui, l, 38.0);
        let w = self.kit.largura_do_botao(&p, "Abrir pasta", true, 13.0);
        if self.kit.botao(ui, Rect::from_min_size(linha.min, vec2(w, 38.0)), "abrir-pasta", "Abrir pasta", Some(Icone::Pasta), Estilo::Contorno, true).clicked() {
            self.mandar("openGameExecutablePath", json!([jogo.loja, jogo.objeto]), "A pasta não abriu");
        }
        ui.add_space(24.0);
        self.mudar_de_pasta(ui, l, jogo);
    }

    fn mudar_de_pasta(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        let bytes = jogo.instalado;
        let p = ui.painter().clone();
        if let Some((parte, feitos, velocidade, falta)) = self.jogo.opcoes_do_jogo.mudanca {
            parte_das_opcoes(ui, l, "Transferir jogo", "Movendo arquivos...");
            let q = faixa(ui, l, 44.0);
            p.rect_filled(q.with_max_y(q.top() + 8.0), 4, SUPERFICIE_3);
            p.rect_filled(Rect::from_min_size(q.min, vec2(l * parte.clamp(0.0, 1.0), 8.0)), 4, VERDE);
            let texto = if bytes > 0.0 { format!("{} / {}", tamanho(feitos), tamanho(bytes)) } else { format!("{:.0}%", parte * 100.0) };
            escrever(&p, q.min + vec2(0.0, 26.0), Align2::LEFT_CENTER, &texto, corpo(12.5), TEXTO_FRACO);
            let texto = if velocidade > 0.0 { format!("{velocidade:.1} MB/s{}", if falta > 0.0 { format!(" • {}", crate::dados::falta(falta * 1000.0)) } else { String::new() }) } else { "Calculando...".into() };
            escrever(&p, q.right_top() + vec2(0.0, 26.0), Align2::RIGHT_CENTER, &texto, corpo(12.5), TEXTO_FRACO);
            let linha = faixa(ui, l, 38.0);
            if self.kit.botao(ui, Rect::from_min_size(linha.min, vec2(110.0, 38.0)), "cancelar-mudanca", "Cancelar", Some(Icone::Fechar), Estilo::Perigo, true).clicked() {
                self.mandar("cancelGameTransfer", json!([jogo.loja, jogo.objeto]), "A transferência não foi cancelada");
            }
            return;
        }
        let nome = if bytes > 0.0 { format!("Mova {} ({}) para uma nova unidade ou pasta.", jogo.titulo, tamanho(bytes)) } else { format!("Mova {} para uma nova unidade ou pasta.", jogo.titulo) };
        parte_das_opcoes(ui, l, "Transferir jogo", &nome);
        let discos = self.jogo.opcoes_do_jogo.discos.clone();
        if !discos.is_empty() {
            let t = faixa(ui, l, 20.0);
            espacado(&p, t.min, "Unidades disponíveis", forte(11.0), TEXTO_FRACO, 0.5);
        }
        egui::ScrollArea::vertical().id_salt("discos").max_height(214.0).auto_shrink([false, true]).show(ui, |ui| {
            for (nome, livre, total) in &discos {
                let cabe = *livre >= bytes;
                let marcado = self.jogo.opcoes_do_jogo.disco.as_deref() == Some(nome.as_str());
                let (linha, r) = ui.allocate_exact_size(vec2(l, 54.0), if cabe { Sense::click() } else { Sense::hover() });
                let p = ui.painter().clone();
                let c = Rect::from_min_size(linha.min, vec2(l - 10.0, 48.0));
                p.rect(c, 8, if marcado { com(VERDE, 0.10) } else { Color32::from_rgb(0x0c, 0x10, 0x0f) }, Stroke::new(1.0, if marcado { com(VERDE, 0.6) } else if r.hovered() && cabe { LINHA_FORTE } else { LINHA }), StrokeKind::Inside);
                self.kit.icone(&p, Icone::Disco, c.left_center() + vec2(24.0, 0.0), 18.0, TEXTO_SUAVE);
                caber(&p, c.min + vec2(43.0, 11.0), nome, negrito(13.5), if cabe { TEXTO } else { TEXTO_FRACO }, c.width() * 0.5, 1);
                let texto = if cabe { format!("{} livre / {}", tamanho(*livre), tamanho(*total)) } else { "Espaço insuficiente".into() };
                escrever(&p, pos2(c.right() - 15.0, c.top() + 21.0), Align2::RIGHT_CENTER, &texto, corpo(12.0), if cabe { TEXTO_SUAVE } else { PERIGO });
                let trilho = Rect::from_min_max(pos2(c.left() + 43.0, c.bottom() - 14.0), pos2(c.right() - 15.0, c.bottom() - 11.0));
                let usado = ((total - livre) / total.max(1.0)) as f32;
                p.rect_filled(trilho, 1, SUPERFICIE_3);
                p.rect_filled(trilho.with_max_x(trilho.left() + trilho.width() * usado), 1, branco(110));
                if marcado && bytes > 0.0 {
                    let x = trilho.left() + trilho.width() * usado;
                    p.rect_filled(Rect::from_min_max(pos2(x, trilho.top()), pos2((x + trilho.width() * (bytes / total) as f32).max(x + 2.0).min(trilho.right()), trilho.bottom())), 1, VERDE);
                }
                mao(&r, cabe);
                if r.clicked() {
                    self.jogo.opcoes_do_jogo.disco = Some(nome.clone());
                    self.jogo.opcoes_do_jogo.destino.clear();
                }
            }
        });
        ui.add_space(8.0);
        let linha = faixa(ui, l, 40.0);
        let w = self.kit.largura_do_botao(&p, "Procurar", true, 13.0);
        let campo = linha.with_max_x(linha.right() - w - 8.0);
        if self.kit.campo(ui, campo, "destino", &mut self.jogo.opcoes_do_jogo.destino, "Escolha a pasta de destino (ex.: /mnt/jogos)", None).changed() {
            self.jogo.opcoes_do_jogo.disco = None;
        }
        if self.kit.botao(ui, Rect::from_min_size(pos2(campo.right() + 8.0, linha.top() + 1.0), vec2(w, 38.0)), "procurar", "Procurar", Some(Icone::Pasta), Estilo::Contorno, true).clicked() {
            self.jogo.opcoes_do_jogo.pedidos.push(("destino", motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"] }]))));
        }
        let e = &self.jogo.opcoes_do_jogo;
        let destino = if e.destino.trim().is_empty() { e.disco.clone().unwrap_or_default() } else { e.destino.trim().to_string() };
        let livre = !e.pedidos.iter().any(|q| q.0 == "mudar");
        match botoes(&mut self.kit, ui, l, &[("Limpar", Estilo::Contorno, true), (if livre { "Iniciar transferência" } else { "Preparando..." }, Estilo::Perigo, livre && !destino.is_empty())]) {
            Some(0) => {
                self.jogo.opcoes_do_jogo.destino.clear();
                self.jogo.opcoes_do_jogo.disco = None;
            }
            Some(_) => self.jogo.opcoes_do_jogo.pedidos.push(("mudar", motor().pedir("transferGameFiles", json!([jogo.loja, jogo.objeto, destino])))),
            None => {}
        }
    }

    fn opcoes_de_imagens(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        rotulo(ui, l, "Imagens");
        let linha = faixa(ui, l, 38.0);
        let w = (l - 24.0) / 4.0;
        for (i, (_, nome, ..)) in IMAGENS.into_iter().enumerate() {
            let b = Rect::from_min_size(linha.min + vec2(i as f32 * (w + 8.0), 0.0), vec2(w, 38.0));
            let aqui = self.jogo.opcoes_do_jogo.imagem == i;
            if self.kit.botao(ui, b, ("imagem", i), if i == 3 { "Hero" } else { nome }, None, if aqui { Estilo::Principal } else { Estilo::Contorno }, true).dica(nome).clicked() {
                self.jogo.opcoes_do_jogo.imagem = i;
            }
        }
        ui.add_space(28.0);
        let qual = self.jogo.opcoes_do_jogo.imagem;
        let (codigo, _, dica, medida, espaco) = IMAGENS[qual];
        let g = self.jogo.opcoes_do_jogo.jogo.clone();
        let atual = self.jogo.opcoes_do_jogo.endereco_da_imagem(qual);
        let original = g[if g["shop"] == "custom" && qual > 0 { format!("original{codigo}Path") } else { format!("customOriginal{codigo}Path") }].as_str().unwrap_or("").to_string();
        let mostrar = if original.is_empty() { atual.trim_start_matches("local:").to_string() } else { original };
        let mostrar = if mostrar.starts_with("data:") { String::new() } else { mostrar };
        let p = ui.painter().clone();
        let linha = faixa(ui, l, 40.0);
        let mudada = !atual.is_empty() && !atual.starts_with("data:");
        let w = self.kit.largura_do_botao(&p, "Buscar", true, 13.0);
        let mut d = linha.right();
        let livre = !self.jogo.opcoes_do_jogo.pedidos.iter().any(|q| ["imagem", "copiada", "salvo"].contains(&q.0));
        if mudada {
            d -= 40.0;
            if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.top() + 1.0), vec2(40.0, 38.0)), "tirar", "", Some(Icone::Fechar), Estilo::Contorno, livre).dica("Voltar à imagem original").clicked() {
                let novos = guardar_imagem(&g, qual, None);
                self.jogo.opcoes_do_jogo.pedidos.extend(novos);
            }
            d -= 8.0;
        }
        d -= w;
        if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.top() + 1.0), vec2(w, 38.0)), "buscar", "Buscar", Some(Icone::Imagem), Estilo::Contorno, livre).clicked() {
            let filtros = json!([{ "name": "Imagem", "extensions": ["jpg", "jpeg", "png", "gif", "webp"] }]);
            self.jogo.opcoes_do_jogo.pedidos.push(("imagem", motor().pedir("showOpenDialog", json!([{ "properties": ["openFile"], "filters": filtros }]))));
        }
        let campo = linha.with_max_x(d - 8.0);
        p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
        let (texto, cor) = if mostrar.is_empty() { (dica, TEXTO_FRACO) } else { (mostrar.as_str(), TEXTO) };
        caber(&p, campo.left_center() + vec2(9.0, -9.5), texto, corpo(14.0), cor, campo.width() - 18.0, 1);
        ui.add_space(4.0);
        let t = compor(&p, medida, corpo(12.0), TEXTO_SUAVE, l, 2);
        let linha = faixa(ui, l, t.size().y + 12.0);
        p.galley(linha.min, t, TEXTO_SUAVE);

        // A imagem de agora, sobre o xadrez de transparência.
        let quadro = faixa(ui, l, espaco.y + 16.0);
        let caixa = Rect::from_center_size(quadro.center(), espaco + vec2(16.0, 16.0));
        let arrastando = ui.input(|i| !i.raw.hovered_files.is_empty());
        xadrez(&p, caixa);
        let origem = if atual.is_empty() || atual.starts_with("data:") { [&jogo.capa, &jogo.icone, &jogo.logo, &jogo.heroi][qual].clone() } else { atual };
        if !origem.is_empty() {
            self.kit.logo(&p, caixa.shrink(8.0), Align2::CENTER_CENTER, &origem);
        }
        if arrastando {
            p.rect(caixa, 8, com(VERDE, 0.12), Stroke::new(2.0, VERDE), StrokeKind::Inside);
            escrever(&p, caixa.center(), Align2::CENTER_CENTER, "Solte a imagem aqui", negrito(14.0), TEXTO);
        }
        let solta = ui.input(|i| i.raw.dropped_files.iter().find_map(|a| Some(a.path().to_path_buf()).filter(|c| c.is_absolute())));
        if let Some(caminho) = solta.filter(|_| livre) {
            let caminho = caminho.to_string_lossy().into_owned();
            self.jogo.opcoes_do_jogo.jogo["escolhida"] = json!(caminho);
            self.jogo.opcoes_do_jogo.pedidos.push(("copiada", motor().pedir("copyCustomGameAsset", json!([caminho, codigo.to_lowercase()]))));
        }
    }

    fn opcoes_do_proton(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        let alvo = |v: Value| json!([jogo.loja, jogo.objeto, v]);
        grupo(ui, l, "Compatibilidade");
        let forcado = self.jogo.opcoes_do_jogo.forcar || !jogo.proton.is_empty();
        let linha = linha_de_opcao(ui, l, "Forçar uma versão específica do Proton", "", true, true, !forcado);
        if self.kit.chave(ui, linha.right_center() - vec2(18.0, 0.0), "forcar", forcado).clicked() {
            self.jogo.opcoes_do_jogo.forcar = !forcado;
            let caminho = if forcado { Value::Null } else { self.jogo.opcoes_do_jogo.protons.first().map_or(Value::Null, |p| json!(p.1)) };
            self.mandar("selectGameProtonPath", alvo(caminho), "Falha ao atualizar versão do Proton");
        }
        if forcado {
            let linha = linha_de_opcao(ui, l, "Versão do Proton", "", true, false, true);
            let protons = self.jogo.opcoes_do_jogo.protons.clone();
            let nomes: Vec<String> = protons.iter().map(|(n, _)| if n == "Latest GE-Proton" { "GE-Proton mais recente".into() } else { n.clone() }).collect();
            let textos: Vec<&str> = nomes.iter().map(String::as_str).collect();
            let atual = protons.iter().position(|(_, c)| *c == jogo.proton).unwrap_or(0);
            let campo = Rect::from_min_size(pos2(linha.right() - 18.0 - 260.0, linha.center().y - 19.0), vec2(260.0, 38.0));
            if let Some(i) = lista(&mut self.kit, ui, campo, "protons", &textos, atual) {
                self.mandar("selectGameProtonPath", alvo(json!(protons[i].1)), "Falha ao atualizar versão do Proton");
            }
        }
        ui.add_space(30.0);

        grupo(ui, l, "Desempenho");
        let g = self.jogo.opcoes_do_jogo.jogo.clone();
        for (i, (nome, tudo, texto, campo, canal)) in [
            ("GameMode", "autoRunGamemode", "Deixa o PC mais rápido enquanto você joga.", "autoRunGamemode", "toggleGameGamemode"),
            ("MangoHud", "autoRunMangohud", "Mostra FPS e temperatura por cima do jogo.", "autoRunMangohud", "toggleGameMangohud"),
        ]
        .into_iter()
        .enumerate()
        {
            let tem = self.jogo.opcoes_do_jogo.tem[i];
            let em_todos = self.preferencias[tudo] == true;
            let detalhe = if !tem { "Não instalado." } else if em_todos { "Ligado para todos os jogos, nos Ajustes." } else { texto };
            let ligado = tem && (em_todos || g[campo] == true);
            let linha = linha_de_opcao(ui, l, nome, detalhe, tem, i == 0, i == 1);
            let pode = tem && !em_todos;
            let r = self.kit.chave_com(ui, linha.right_center() - vec2(18.0, 0.0), canal, ligado, pode);
            if r.clicked() && pode {
                self.jogo.opcoes_do_jogo.jogo[campo] = json!(!ligado);
                self.mandar(canal, alvo(json!(!ligado)), "A opção não foi salva");
            }
        }
        ui.add_space(30.0);

        grupo(ui, l, "Avançado");
        let p = ui.painter().clone();
        let escolhido = g["winePrefixPath"].as_str().filter(|c| !c.is_empty()).map(String::from);
        let e = &self.jogo.opcoes_do_jogo;
        let caminho = escolhido.clone().unwrap_or_else(|| if e.prefixo.is_empty() { "Nenhum diretório selecionado".into() } else { format!("{}/{}", e.prefixo, jogo.objeto) });
        let linha = linha_de_opcao(ui, l, "Pasta do Windows deste jogo", &caminho, true, true, false);
        let mut d = linha.right() - 18.0;
        let w = self.kit.largura_do_botao(&p, "Alterar", false, 13.0);
        d -= w;
        if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.center().y - 19.0), vec2(w, 38.0)), "alterar", "Alterar", None, Estilo::Contorno, true).clicked() {
            let de = escolhido.clone().unwrap_or_else(|| self.jogo.opcoes_do_jogo.prefixo.clone());
            self.jogo.opcoes_do_jogo.pedidos.push(("pasta-windows", motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"], "defaultPath": de }]))));
        }
        if escolhido.is_some() {
            d -= 88.0;
            if self.kit.botao(ui, Rect::from_min_size(pos2(d, linha.center().y - 19.0), vec2(80.0, 38.0)), "limpar-pasta", "Limpar", None, Estilo::Contorno, true).clicked() {
                self.jogo.opcoes_do_jogo.pedidos.push(("salvo", motor().pedir("selectGameWinePrefix", alvo(Value::Null))));
            }
        }
        let tem = self.jogo.opcoes_do_jogo.tem[2];
        let linha = linha_de_opcao(ui, l, "Winetricks", if tem { "Instala componentes do Windows." } else { "Não instalado." }, tem, false, true);
        let w = self.kit.largura_do_botao(&p, "Abrir", false, 13.0);
        if self.kit.botao(ui, Rect::from_min_size(pos2(linha.right() - 18.0 - w, linha.center().y - 19.0), vec2(w, 38.0)), "winetricks", "Abrir", None, Estilo::Contorno, tem).clicked() {
            self.mandar_e_avisar("openGameWinetricks", json!([jogo.loja, jogo.objeto]), "Winetricks aberto", "Falha ao abrir Winetricks");
        }
    }

    fn opcoes_de_downloads(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        if jogo.loja == "custom" {
            let t = faixa(ui, l, 24.0);
            escrever(ui.painter(), t.min, Align2::LEFT_TOP, "Esta categoria não está disponível para jogos personalizados.", corpo(14.0), TEXTO_SUAVE);
            return;
        }
        parte_das_opcoes(ui, l, "Downloads", "Confira atualizações ou versões diferentes para este mesmo título");
        let linha = faixa(ui, l, 38.0);
        let p = ui.painter().clone();
        let w = self.kit.largura_do_botao(&p, "Ver opções de download", false, 13.0);
        let baixando = self.andamento.as_ref().is_some_and(|a| a.jogo == jogo.id);
        let pode = !self.jogo.opcoes().is_empty() && !baixando;
        if self.kit.botao(ui, Rect::from_min_size(linha.min, vec2(w, 38.0)), "ver-opcoes", "Ver opções de download", None, Estilo::Contorno, pode).clicked() {
            self.jogo.opcoes_do_jogo.aberta = false;
            self.jogo.ao_chegar = "baixar";
        }
        if jogo.baixado.as_ref().is_some_and(|d| !d.pasta.is_empty()) {
            let w2 = self.kit.largura_do_botao(&p, "Ver arquivos baixados", false, 13.0);
            if self.kit.botao(ui, Rect::from_min_size(pos2(linha.left() + w + 8.0, linha.top()), vec2(w2, 38.0)), "ver-arquivos", "Ver arquivos baixados", None, Estilo::Contorno, true).clicked() {
                self.mandar("openGameInstallerPath", json!([jogo.loja, jogo.objeto]), "A pasta não abriu");
            }
        }
    }

    fn opcoes_perigosas(&mut self, ui: &mut Ui, l: f32, jogo: &Jogo) {
        parte_das_opcoes(ui, l, "Zona de perigo", "Remova o jogo da sua biblioteca ou os arquivos que foram baixados pela Medusa");
        let baixando = self.andamento.as_ref().is_some_and(|a| a.jogo == jogo.id);
        let tem_conquistas = self.jogo.conquistas.iter().any(|c| c.ganha);
        let tem_arquivos = jogo.baixado.as_ref().is_some_and(|d| !d.pasta.is_empty());
        let da_loja = jogo.loja != "custom";
        let p = ui.painter().clone();
        let mut linha = faixa(ui, l, 38.0);
        let mut x = linha.left();
        for (acao, texto, mostrar, ligado) in [
            ("remover", "Remover da biblioteca", true, true),
            ("zerar", "Resetar conquistas", da_loja, tem_conquistas),
            ("tempo", "Modificar tempo de jogo", true, true),
            ("apagar", "Remover arquivos", da_loja, tem_arquivos && !baixando),
        ] {
            if !mostrar {
                continue;
            }
            let w = self.kit.largura_do_botao(&p, texto, false, 13.0);
            if x + w > linha.right() {
                ui.add_space(8.0);
                linha = faixa(ui, l, 38.0);
                x = linha.left();
            }
            if self.kit.botao(ui, Rect::from_min_size(pos2(x, linha.top()), vec2(w, 38.0)), acao, texto, None, Estilo::Perigo, ligado).clicked() {
                match acao {
                    "tempo" => {
                        let minutos = (jogo.tempo / 60_000.0) as u64;
                        self.jogo.opcoes_do_jogo.tempo = Some(((minutos / 60).to_string(), (minutos % 60).to_string()));
                    }
                    "zerar" => self.jogo.opcoes_do_jogo.zerar = true,
                    _ => self.confirmacao = Some((acao, jogo.clone())),
                }
            }
            x += w + 8.0;
        }
    }

    fn janela_do_tempo(&mut self, tela: &egui::Context, jogo: &Jogo) {
        if self.jogo.opcoes_do_jogo.zerar {
            match confirmar(&mut self.kit, tela, "zerar", "Tem certeza?", &format!("Isso irá resetar todas as conquistas de {}", jogo.titulo), "Resetar conquistas", true) {
                Some(true) => {
                    self.jogo.opcoes_do_jogo.zerar = false;
                    self.mandar_e_avisar("resetGameAchievements", json!([jogo.loja, jogo.objeto]), "Conquistas resetadas com sucesso", "Falha ao resetar conquistas");
                    self.jogo.reler_conquistas();
                }
                Some(false) => self.jogo.opcoes_do_jogo.zerar = false,
                None => {}
            }
        }
        let Some((mut horas, mut minutos)) = self.jogo.opcoes_do_jogo.tempo.take() else { return };
        let mut enviar = false;
        let fora = janela_com_titulo(&mut self.kit, tela, "tempo-de-jogo", "Atualizar tempo de jogo", &format!("Atualizar manualmente o tempo de jogo de {}", jogo.titulo), 460.0, |kit, ui, l| {
            let p = ui.painter().clone();
            if !jogo.tempo_manual {
                let t = compor(&p, "As suas horas de jogo serão marcadas como atualizadas manualmente. Esta ação não pode ser desfeita.", corpo(13.0), TEXTO_SUAVE, l - 54.0, 4);
                let q = faixa(ui, l, t.size().y + 24.0);
                p.rect(q, 8, com(LARANJA, 0.08), Stroke::new(1.0, com(LARANJA, 0.35)), StrokeKind::Inside);
                kit.icone(&p, Icone::Alerta, q.min + vec2(22.0, 21.0), 16.0, LARANJA);
                p.galley(q.min + vec2(42.0, 12.0), t, TEXTO_SUAVE);
                ui.add_space(16.0);
            }
            let r = campo_com_nome(kit, ui, l, "horas", "horas", &mut horas, "0", "", 6);
            ui.add_space(12.0);
            let r2 = campo_com_nome(kit, ui, l, "minutos", "minutos", &mut minutos, "0", "", 2);
            horas.retain(|c| c.is_ascii_digit());
            minutos.retain(|c| c.is_ascii_digit());
            if minutos.parse::<u32>().unwrap_or(0) > 59 {
                minutos = "59".into();
            }
            let enter = apertou_enter(ui, &r) || apertou_enter(ui, &r2);
            let pode = !horas.is_empty() || !minutos.is_empty();
            match botoes(kit, ui, l, &[("Cancelar", Estilo::Contorno, true), ("Modificar tempo de jogo", Estilo::Principal, pode)]) {
                Some(0) => return true,
                Some(_) => enviar = true,
                None => enviar = enter && pode,
            }
            false
        });
        if enviar {
            let segundos = horas.parse::<u64>().unwrap_or(0).min(100_000) * 3600 + minutos.parse::<u64>().unwrap_or(0) * 60;
            self.mandar_e_avisar("changeGamePlayTime", json!([jogo.loja, jogo.objeto, segundos]), "Tempo de jogo atualizado com sucesso", "Falha ao atualizar tempo de jogo");
        } else if !fora {
            self.jogo.opcoes_do_jogo.tempo = Some((horas, minutos));
        }
    }
}

/// Guarda (ou tira) uma imagem escolhida, mantendo as outras como estão.
fn guardar_imagem(g: &Value, qual: usize, nova: Option<(&str, &str)>) -> Vec<(&'static str, Resposta)> {
    let mut pedidos = Vec::new();
    let codigo = IMAGENS[qual].0;
    let personalizado = g["shop"] == "custom";
    let campo = |c: &str| if c == "Icon" { "customIconUrl".to_string() } else { format!("custom{c}ImageUrl") };
    let mut dados = json!({ "shop": g["shop"], "objectId": g["objectId"], "title": g["title"] });
    if personalizado && codigo != "Cover" {
        for (c, chave) in [("Icon", "iconUrl"), ("Logo", "logoImageUrl"), ("Hero", "libraryHeroImageUrl")] {
            let original = format!("original{c}Path");
            let (valor, caminho) = if c == codigo { (nova.map(|n| n.0), nova.map(|n| n.1)) } else { (g[chave].as_str(), g[&original].as_str()) };
            // Sem imagem de topo, a Medusa desenha um degradê com as cores do nome.
            if let Some(v) = valor.filter(|v| !v.is_empty()) {
                dados[chave] = json!(v);
            }
            if let Some(v) = caminho.filter(|v| !v.is_empty()) {
                dados[&original] = json!(v);
            }
        }
        pedidos.push(("salvo", motor().pedir("updateCustomGame", json!([dados]))));
        return pedidos;
    }
    for (c, ..) in IMAGENS {
        if personalizado && c != "Cover" {
            continue;
        }
        let original = format!("customOriginal{c}Path");
        if c == codigo {
            dados[campo(c)] = nova.map_or(Value::Null, |n| json!(n.0));
            match nova {
                Some(n) => dados[&original] = json!(n.1),
                None if c == "Cover" => dados[&original] = Value::Null,
                None => {}
            }
        } else {
            dados[campo(c)] = g[campo(c)].as_str().filter(|v| !v.is_empty()).map_or(Value::Null, |v| json!(v));
            if let Some(v) = g[&original].as_str().filter(|v| !v.is_empty()) {
                dados[&original] = json!(v);
            }
        }
    }
    pedidos.push(("salvo", motor().pedir("updateGameCustomAssets", json!([dados]))));
    pedidos
}

fn porque_nao_mudou(v: &Value) -> String {
    let motivo = v["error"].as_str().or(v["code"].as_str()).or(v["reason"].as_str()).unwrap_or("");
    match motivo {
        m if m.contains("cancel") => "Transferência cancelada.",
        m if m.contains("space") => "Espaço em disco insuficiente.",
        m if m.contains("same") => "Já está neste local.",
        m if m.contains("inside") => "O destino não pode ficar dentro da pasta atual do jogo.",
        m if m.contains("exists") => "A pasta de destino já existe.",
        m if m.contains("unavailable") => "Não foi possível acessar a pasta de destino.",
        m if m.contains("root") => "Não foi possível determinar a pasta raiz do jogo.",
        _ => "Falha na transferência.",
    }
    .into()
}

/// Fundo xadrez, para ver o que é transparente.
fn xadrez(p: &egui::Painter, q: Rect) {
    p.rect_filled(q, 4, Color32::from_rgb(0x2b, 0x2f, 0x2d));
    let r = p.with_clip_rect(q.intersect(p.clip_rect()));
    let lado = 8.0;
    for i in 0..(q.width() / lado).ceil() as i32 {
        for j in 0..(q.height() / lado).ceil() as i32 {
            if (i + j) % 2 == 0 {
                r.rect_filled(Rect::from_min_size(q.min + vec2(i as f32 * lado, j as f32 * lado), Vec2::splat(lado)), 0, Color32::from_rgb(0x1c, 0x20, 0x1e));
            }
        }
    }
}
