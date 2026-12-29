//! Ajustes: as opções do dia a dia, para mudar do sofá. O resto fica nos Ajustes da janela normal.

use super::*;
use crate::avisos;
use crate::telas::ajustes::LUGAR_DO_AVISO;
use crate::dados::milhares;

const LINHAS: u8 = 1;
const ABAS_DELES: u8 = 2;
/// A última é a do Proton, que só existe no Linux.
const PARTES: &[&str] = if cfg!(windows) { &["Geral", "Downloads", "Avisos", "Conteúdo", "Integrações"] } else { &["Geral", "Downloads", "Avisos", "Conteúdo", "Integrações", "Compatibilidade"] };

#[derive(Default)]
pub struct Estado {
    parte: usize,
    pastas: Vec<(String, Resposta)>,
    apagar_fontes: bool,
}

/// O que está sendo montado, de cima para baixo.
struct Coluna {
    x: f32,
    l: f32,
    y: f32,
}

impl App {
    pub(super) fn tv_ajustes(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas) {
        let (d, px) = (m.d, m.px);
        if !self.ajustes.pedida {
            self.ajustes.ler_tudo();
        }
        self.receber_ajustes();
        let (lt, rt) = (std::mem::take(&mut tv.foco.t.lt), std::mem::take(&mut tv.foco.t.rt));
        let antes = tv.ajustes.parte;
        if tv.foco.ativa == PAGINA {
            tv.ajustes.parte = (antes + (rt && antes + 1 < PARTES.len()) as usize) - (lt && antes > 0) as usize;
        }

        let area = m.area.with_min_y(m.topo());
        let rolou = tv.comecar_rolagem(ui, "ajustes", area);
        tv.rolou = rolou > 8.0;
        let comeco = area.top() - rolou;
        let p = ui.painter().clone();
        // As partes, no meio, com os gatilhos nas pontas.
        let meio = comeco + 38.0 * d;
        let nomes: Vec<f32> = PARTES.iter().map(|n| medir(&p, n, medio(16.0 * px)).x).collect();
        let vao = 32.0 * d + 4.0;
        let total = nomes.iter().sum::<f32>() + vao * (PARTES.len() - 1) as f32;
        let mut x = area.center().x - total / 2.0;
        let gatilho = |p: &egui::Painter, centro: f32, nome: &str| {
            let g = p.layout_no_wrap(tr(nome).into_owned(), negrito(13.0 * px), VERDE_TINTA);
            let q = Rect::from_center_size(pos2(centro, meio + 3.0 * d), vec2((g.size().x + 16.0 * d).max(26.0 * d), 24.0 * d));
            p.rect_filled(q, (6.0 * d) as u8, VERDE);
            p.galley(q.center() - g.size() / 2.0, g, VERDE_TINTA);
        };
        gatilho(&p, x - 52.0 * d, Botao::Lt.nome());
        gatilho(&p, x + total + 52.0 * d, Botao::Rt.nome());
        for (i, nome) in PARTES.iter().enumerate() {
            let q = Rect::from_center_size(pos2(x + nomes[i] / 2.0, meio), vec2(nomes[i] + 12.0 * d, 40.0 * d));
            let t = tv.foco.peca(ui, Id::unique(("tv-parte", i)), q, ABAS_DELES);
            let aqui = i == tv.ajustes.parte;
            escrever(&p, q.center(), Align2::CENTER_CENTER, nome, if aqui { negrito(18.0 * px) } else { medio(16.0 * px) }, if aqui || t.foco { TEXTO } else if t.mouse { TEXTO_SUAVE } else { com(TEXTO_SUAVE, 0.8) });
            if t.foco {
                p.rect_stroke(q, (8.0 * d) as u8, Stroke::new(3.0, VERDE), StrokeKind::Outside);
            }
            if t.tocou() {
                tv.ajustes.parte = i;
            }
            x += nomes[i] + vao;
        }
        if tv.ajustes.parte != antes {
            tv.foco.esquecer(PAGINA);
            tv.rolagens.remove("ajustes");
        }

        let l = (820.0 * d).min(area.width() - 64.0 * d);
        let mut c = Coluna { x: area.center().x - l / 2.0, l, y: comeco + 88.0 * d };
        match tv.ajustes.parte {
            0 => self.ajustes_gerais_na_tv(ui, tv, m, &mut c),
            1 => self.ajustes_de_downloads_na_tv(ui, tv, m, &mut c),
            2 => {
                self.secao_da_tv(ui, m, &mut c, "Biblioteca", "Quais avisos da biblioteca aparecem.");
                self.ligar_na_tv(ui, tv, m, &mut c, &[("downloadNotificationsEnabled", "Avisar quando um download terminar", false), ("repackUpdatesNotificationsEnabled", "Avisar quando sair uma versão nova nas fontes", false)]);
                self.secao_da_tv(ui, m, &mut c, "Conquistas", "Como os avisos de conquista aparecem.");
                self.ligar_na_tv(ui, tv, m, &mut c, &[("achievementNotificationsEnabled", "Avisar quando desbloquear uma conquista", true), ("achievementCustomNotificationsEnabled", "Usar o aviso da Medusa", true)]);
                if self.ligada("achievementNotificationsEnabled", true) {
                    if self.ligada("achievementCustomNotificationsEnabled", true) {
                        if let Some(("lugar-do-aviso", i)) = tv.escolha {
                            tv.escolha = None;
                            self.preferir(LUGAR_DO_AVISO, json!(avisos::LUGARES[i].0));
                        }
                        let atual = avisos::qual_lugar(self.preferencias[LUGAR_DO_AVISO].as_str().unwrap_or(""));
                        c.y = escrever(ui.painter(), pos2(c.x, c.y + 4.0 * d), Align2::LEFT_TOP, "Lugar do aviso na tela", corpo(14.0 * px), TEXTO_SUAVE).bottom() + 8.0 * d;
                        let q = Rect::from_min_size(pos2(c.x, c.y), vec2(c.l.min(380.0 * d), 44.0 * px));
                        self.tv_lista(ui, tv, m, "lugar-do-aviso", q, None, &avisos::LUGARES.map(|l| l.1), atual, LINHAS);
                        c.y = q.bottom() + 12.0 * d;
                    }
                    let (q, t) = self.tv_botao(ui, tv, m, Id::unique("tv-testar-aviso"), pos2(c.x, c.y + 4.0 * d), 44.0 * px, "Testar o aviso", None, Jeito::Normal, true, LINHAS);
                    if t.tocou() {
                        self.mandar("showAchievementTestNotification", json!([]), "O aviso de teste não apareceu");
                    }
                    c.y = q.bottom() + 8.0 * d;
                }
            }
            3 => {
                self.secao_da_tv(ui, m, &mut c, "Preferências", "Trailers, avisos de conteúdo e detalhes das conquistas.");
                self.ligar_na_tv(ui, tv, m, &mut c, &[
                    ("autoplayGameTrailers", "Tocar os trailers sozinhos na página do jogo", true),
                    ("disableNsfwAlert", "Desligar o aviso de conteúdo adulto", false),
                    ("showHiddenAchievementsDescription", "Mostrar a descrição das conquistas ocultas", false),
                    ("enableSteamAchievements", "Ler também as conquistas da Steam", false),
                ]);
            }
            4 => self.integracoes_na_tv(ui, tv, m, &mut c),
            _ => self.compatibilidade_na_tv(ui, tv, m, &mut c),
        }
        let primeira = tv.foco.pecas.iter().find(|p| p.camada == PAGINA && p.grupo == LINHAS).map(|p| p.id);
        if let Some(id) = primeira {
            tv.foco.comecar_em(id);
            tv.foco.desviar(BARRA, Lado::Baixo, id);
        }
        tv.acabar_rolagem("ajustes", area, c.y - comeco + 32.0 * d, (96.0 * d, 40.0 * d));
        tv.dica(Botao::A, "Selecionar");
        tv.dica(Botao::B, "Voltar");
        tv.dica(Botao::Y, "Buscar");
    }

    fn secao_da_tv(&self, ui: &Ui, m: &Medidas, c: &mut Coluna, nome: &str, texto: &str) {
        let p = ui.painter();
        let y = escrever(p, pos2(c.x, c.y), Align2::LEFT_TOP, nome, titulo_forte(16.0 * m.px), com(TEXTO_SUAVE, 0.8)).bottom();
        let g = paragrafo(p, texto, titulo_fino(14.0 * m.px), com(TEXTO_SUAVE, 0.5), c.l, 4, 1.4);
        p.galley(pos2(c.x, y + 2.0 * m.d), g.clone(), com(TEXTO_SUAVE, 0.5));
        c.y = y + g.size().y + 18.0 * m.d;
    }

    /// Opções de ligar e desligar das preferências. Devolve a que mudou. Termina com o vão até a próxima parte.
    fn ligar_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna, quais: &[(&'static str, &str, bool)]) -> Option<&'static str> {
        let alta = 19.6 * m.px + 16.0 * m.d;
        let mut mudou = None;
        for (campo, nome, padrao) in quais {
            // "Abrir minimizada" só vale abrindo junto com o sistema; o aviso da Medusa, com os avisos ligados.
            let pode = match *campo {
                "startMinimized" => self.ligada("runAtStartup", false),
                "achievementCustomNotificationsEnabled" => self.ligada("achievementNotificationsEnabled", true),
                _ => true,
            };
            let ligada = self.ligada(campo, *padrao) && pode;
            if self.tv_caixinha(ui, tv, m, Id::unique(("tv-opcao-ligar", campo)), Rect::from_min_size(pos2(c.x, c.y), vec2(c.l, alta)), nome, ligada, pode, LINHAS) {
                self.preferir(campo, json!(!ligada));
                mudou = Some(*campo);
            }
            c.y += alta + 8.0 * m.d;
        }
        c.y += 24.0 * m.d;
        mudou
    }

    fn ajustes_gerais_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna) {
        let (d, px) = (m.d, m.px);
        let atual = self.preferencias["downloadsPath"].as_str().filter(|p| !p.is_empty()).unwrap_or(&self.ajustes.pasta_padrao).to_string();
        let mut pastas = pastas_de_download(&self.preferencias, &atual);
        let padrao = self.ajustes.pasta_padrao.clone();
        if !padrao.is_empty() && !pastas.contains(&padrao) {
            pastas.push(padrao);
        }
        for p in &pastas {
            if !tv.ajustes.pastas.iter().any(|x| x.0 == *p) {
                tv.ajustes.pastas.push((p.clone(), motor().pedir("getDiskFreeSpace", json!([p]))));
            }
        }
        self.secao_da_tv(ui, m, c, "Pastas de download", "Escolha a pasta padrão e adicione outras para os próximos downloads.");
        if let Some(("pasta-padrao", i)) = tv.escolha {
            tv.escolha = None;
            if let Some(p) = pastas.get(i) {
                self.usar_pasta(p, None);
            }
        }
        let alto = 40.0 * px;
        let l1 = largura_do_botao(ui.painter(), m, alto, "Adicionar pasta", true);
        let nome = |p: &str| p.trim_end_matches('/').rsplit('/').next().unwrap_or(p).to_string();
        let nomes: Vec<String> = pastas.iter().map(|p| nome(p)).collect();
        let textos: Vec<&str> = nomes.iter().map(String::as_str).collect();
        self.tv_lista(ui, tv, m, "pasta-padrao", Rect::from_min_size(pos2(c.x, c.y), vec2(c.l - l1 - 12.0 * d, alto)), None, &textos, 0, LINHAS);
        let esperando = self.ajustes.esperando("escolheu-pasta");
        let (_, t) = self.tv_botao(ui, tv, m, Id::unique("tv-adicionar-pasta"), pos2(c.x + c.l - l1, c.y), alto, "Adicionar pasta", Some(Icone::PMaisCirculo), Jeito::Normal, !esperando, LINHAS);
        if t.tocou() {
            self.ajustes.pedir("escolheu-pasta", motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"], "defaultPath": atual }])));
        }
        c.y += alto + 16.0 * d;
        let n = if pastas.len() > 1 { 2 } else { 1 };
        let w = (c.l - 12.0 * d * (n - 1) as f32) / n as f32;
        let h = altura_do_disco(m);
        for (i, pasta) in pastas.iter().enumerate() {
            let q = Rect::from_min_size(pos2(c.x + (i % n) as f32 * (w + 12.0 * d), c.y + (i / n) as f32 * (h + 12.0 * d)), vec2(w, h));
            let espaco = tv.ajustes.pastas.iter().find(|x| x.0 == *pasta).and_then(|x| ler_espaco(&x.1));
            if self.tv_disco(ui, tv, m, Id::unique(("tv-disco", pasta)), q, pasta, espaco, *pasta == atual, pastas.len() > 1, LINHAS).tocou() {
                self.usar_pasta(pasta, None);
            }
        }
        c.y += pastas.len().div_ceil(n) as f32 * (h + 12.0 * d) + 28.0 * d;

        self.secao_da_tv(ui, m, c, "Comportamento", "Pequenos ajustes para o dia a dia.");
        let mut quais = vec![("preferQuitInsteadOfHiding", "Fechar de vez em vez de esconder", true), ("hideToTrayOnGameStart", "Esconder ao abrir um jogo", false)];
        if !self.ajustes.portatil {
            quais.extend([("runAtStartup", "Abrir junto com o sistema", false), ("startMinimized", "Abrir minimizada", false)]);
        }
        quais.extend([("launchToLibraryPage", "Abrir a Medusa na Biblioteca", false), ("launchInBigPicture", "Abrir a Medusa no Big Picture", false), ("enableAutoInstall", "Instalar sozinha o que baixar", false)]);
        if self.ligar_na_tv(ui, tv, m, c, &quais).is_some_and(|q| q == "runAtStartup" || q == "startMinimized") {
            let pedido = json!([{ "enabled": self.ligada("runAtStartup", false), "minimized": self.ligada("startMinimized", false) }]);
            self.mandar("autoLaunch", pedido, "A opção não foi salva");
        }
    }

    fn ajustes_de_downloads_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna) {
        let (d, px) = (m.d, m.px);
        self.secao_da_tv(ui, m, c, "Comportamento", "O que a Medusa faz com cada download.");
        self.ligar_na_tv(ui, tv, m, c, &[
            ("seedAfterDownloadComplete", "Semear depois de baixar", false),
            ("extractFilesByDefault", "Extrair os arquivos sozinha", true),
            ("showDownloadSpeedInMegabytes", "Mostrar a velocidade em megabytes", false),
            ("deleteArchiveFilesAfterExtractionByDefault", "Apagar os compactados depois de extrair", false),
        ]);
        self.secao_da_tv(ui, m, c, "Fontes", "A Medusa procura os links de download nestas fontes. Para adicionar uma fonte nova, saia da tela cheia, abra os Ajustes e escolha um arquivo .json.");
        let fontes = self.ajustes.fontes.clone();
        let livre = !["sincronizou", "removeu", "removeu-todas"].iter().any(|q| self.ajustes.esperando(q));
        let pode = livre && !fontes.is_empty();
        let alto = 40.0 * px;
        let (_, t) = self.tv_botao(ui, tv, m, Id::unique("tv-sincronizar"), pos2(c.x, c.y), alto, if livre { "Sincronizar todas" } else { "Aguarde…" }, Some(Icone::Sincronizar), Jeito::Normal, pode, LINHAS);
        if t.tocou() {
            self.ajustes.pedir("sincronizou", motor().pedir("syncDownloadSources", json!([])));
        }
        // Tirar todas pede um segundo toque no mesmo botão.
        let texto = if tv.ajustes.apagar_fontes { "Confirmar: remover todas" } else { "Remover todas" };
        let l = largura_do_botao(ui.painter(), m, alto, texto, true);
        let id = Id::unique("tv-remover-fontes");
        let (_, t) = self.tv_botao(ui, tv, m, id, pos2(c.x + c.l - l, c.y), alto, texto, Some(Icone::PLixeira), Jeito::Perigo, pode, LINHAS);
        if t.tocou() {
            if std::mem::replace(&mut tv.ajustes.apagar_fontes, true) {
                tv.ajustes.apagar_fontes = false;
                self.ajustes.pedir("removeu-todas", motor().pedir("removeDownloadSource", json!([true])));
            }
        } else if !tv.foco.em(id) {
            tv.ajustes.apagar_fontes = false;
        }
        c.y += alto + 16.0 * d;
        let p = ui.painter().clone();
        if fontes.is_empty() {
            escrever(&p, pos2(c.x, c.y), Align2::LEFT_TOP, "Nenhuma fonte.", corpo(14.0 * px), TEXTO_FRACO);
            c.y += 40.0 * d;
        }
        for f in &fontes {
            let alto = 40.0 * px;
            let q = Rect::from_min_size(pos2(c.x, c.y), vec2(c.l, 34.0 * d + 21.6 * px + 6.0 * d + 19.6 * px + 20.0 * d + 19.6 * px + 8.0 * d + alto));
            p.rect(q, (12.0 * d) as u8, SUPERFICIE, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
            let r = q.shrink(17.0 * d);
            let (estado, cor) = match f.situacao.to_uppercase().as_str() {
                "FAILED" => ("Erro", PERIGO),
                "MATCHED" => ("Atualizada", TEXTO_FRACO),
                _ => ("Sincronizando…", TEXTO_FRACO),
            };
            let e = escrever(&p, r.right_top(), Align2::RIGHT_TOP, estado, corpo(14.0 * px), cor);
            let g = compor(&p, &f.nome, medio(18.0 * px), TEXTO_SUAVE, e.left() - 16.0 * d - r.left(), 1);
            p.galley(r.min, g, TEXTO_SUAVE);
            let texto = format!("{} {}", milhares(f.downloads), if f.downloads == 1 { "opção de download" } else { "opções de download" });
            escrever(&p, r.min + vec2(0.0, 25.0 * px + 4.0 * d), Align2::LEFT_TOP, &texto, corpo(14.0 * px), TEXTO_FRACO);
            escrever(&p, pos2(r.left(), r.bottom() - alto - 8.0 * d), Align2::LEFT_BOTTOM, "Endereço", corpo(14.0 * px), TEXTO_FRACO);
            let l = largura_do_botao(&p, m, alto, "Remover fonte", true).max(176.0 * d);
            let campo = Rect::from_min_max(pos2(r.left(), r.bottom() - alto), pos2(r.right() - l - 8.0 * d, r.bottom()));
            p.rect(campo, (8.0 * d) as u8, FUNDO, Stroke::new(1.0, branco(26)), StrokeKind::Inside);
            let g = compor(&p, &f.lugar, corpo(14.0 * px), TEXTO_SUAVE, campo.width() - 24.0 * d, 1);
            p.galley(pos2(campo.left() + 12.0 * d, campo.center().y - g.size().y / 2.0), g, TEXTO_SUAVE);
            let (_, t) = self.tv_botao_em(ui, tv, m, Id::unique(("tv-remover-fonte", &f.id)), Rect::from_min_max(pos2(r.right() - l, campo.top()), r.max), "Remover fonte", Some(Icone::PFecharCirculo), Jeito::Normal, livre, LINHAS);
            if t.tocou() {
                self.ajustes.pedir("removeu", motor().pedir("removeDownloadSource", json!([false, f.id])));
            }
            c.y = q.bottom() + 12.0 * d;
        }
    }

    fn integracoes_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna) {
        let (d, px) = (m.d, m.px);
        self.secao_da_tv(ui, m, c, "Real-Debrid", "O Real-Debrid baixa sem limites: a velocidade depende só da sua internet.");
        let guardado = self.preferencias["realDebridApiToken"].as_str().filter(|t| !t.is_empty()).map(String::from);
        let usar = self.ajustes.usar_debrid.unwrap_or(guardado.is_some());
        let alta = 19.6 * px + 16.0 * d;
        if self.tv_caixinha(ui, tv, m, Id::unique("tv-debrid"), Rect::from_min_size(pos2(c.x, c.y), vec2(c.l, alta)), "Usar o Real-Debrid", usar, true, LINHAS) {
            self.ajustes.usar_debrid = Some(!usar);
            if usar {
                self.ajustes.codigo = None;
                self.preferir("realDebridApiToken", serde_json::Value::Null);
            }
        }
        c.y += alta + 12.0 * d;
        let alto = 44.0 * px;
        let l = largura_do_botao(ui.painter(), m, alto, "Salvar", false).max(120.0 * d);
        if usar {
            let mut codigo = self.ajustes.codigo.clone().or(guardado.clone()).unwrap_or_default();
            let antes = codigo.clone();
            let q = Rect::from_min_size(pos2(c.x, c.y), vec2(c.l - l - 12.0 * d, alto));
            self.tv_campo_com(ui, tv, Id::unique("tv-codigo-debrid"), q, &mut codigo, "Token da API", 14.0 * px, 8.0 * d, LINHAS, true);
            if codigo != antes {
                self.ajustes.codigo = Some(codigo.clone());
            }
            let esperando = self.ajustes.esperando("debrid");
            let pode = !codigo.trim().is_empty() && !esperando;
            let (_, t) = self.tv_botao_em(ui, tv, m, Id::unique("tv-salvar-debrid"), Rect::from_min_size(pos2(q.right() + 12.0 * d, c.y), vec2(l, alto)), if esperando { "Aguarde…" } else { "Salvar" }, None, Jeito::Normal, pode, LINHAS);
            if t.tocou() {
                self.ajustes.codigo = Some(codigo.clone());
                self.ajustes.pedir("debrid", motor().pedir("authenticateRealDebrid", json!([codigo.trim()])));
            }
            c.y += alto + 12.0 * d;
        }
        let texto = if guardado.is_some() && usar { "Real-Debrid conectado." } else { "O seu token da API está em real-debrid.com/apitoken." };
        escrever(ui.painter(), pos2(c.x, c.y), Align2::LEFT_TOP, texto, corpo(14.0 * px), if guardado.is_some() && usar { VERDE_FORTE } else { TEXTO_FRACO });
        c.y += 40.0 * d;
    }

    fn compatibilidade_na_tv(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna) {
        let (d, px) = (m.d, m.px);
        self.secao_da_tv(ui, m, c, "Versão padrão do Proton", "Escolha a versão do Proton que a Medusa usa nos jogos de Windows.");
        let mut opcoes = vec![("Automático".to_string(), String::new(), "A Medusa escolhe a versão certa.")];
        opcoes.extend(self.ajustes.protons.iter().map(|(nome, caminho)| {
            let baixa = nome == "Latest GE-Proton";
            let texto = if baixa {
                "A Medusa baixa e mantém atualizado."
            } else if caminho.contains("compatibilitytools.d") {
                "Instalado em compatibilitytools.d da Steam."
            } else {
                "Instalado na Steam."
            };
            (if baixa { "GE-Proton mais recente".into() } else { nome.clone() }, caminho.clone(), texto)
        }));
        let atual = self.preferencias["defaultProtonPath"].as_str().unwrap_or("").to_string();
        let atual = if opcoes.iter().any(|o| o.1 == atual) { atual } else { String::new() };
        let p = ui.painter().clone();
        for (nome, caminho, texto) in &opcoes {
            let marcada = *caminho == atual;
            if self.linha_com_texto(ui, tv, m, c, Id::unique(("tv-proton", caminho)), nome, texto, marcada, true, true) {
                self.preferir("defaultProtonPath", if caminho.is_empty() { serde_json::Value::Null } else { json!(caminho) });
            }
        }
        c.y += 24.0 * d;
        self.secao_da_tv(ui, m, c, "Comportamento", "Escolha as ajudas que a Medusa usa ao abrir os jogos.");
        for (i, (nome, texto, falta, campo)) in [
            ("Usar o GameMode", "Melhora o desempenho em sistemas Linux compatíveis.", "O GameMode não foi encontrado no sistema.", "autoRunGamemode"),
            ("Usar o MangoHud", "Mostra o desempenho enquanto você joga.", "O MangoHud não foi encontrado no sistema.", "autoRunMangohud"),
        ]
        .into_iter()
        .enumerate()
        {
            let tem = self.ajustes.tem[i];
            let ligada = tem && self.ligada(campo, false);
            if self.linha_com_texto(ui, tv, m, c, Id::unique(("tv-ajuda", campo)), nome, texto, ligada, tem, false) {
                self.preferir(campo, json!(!ligada));
            }
            if !tem {
                escrever(&p, pos2(c.x, c.y - 4.0 * d), Align2::LEFT_TOP, falta, corpo(14.0 * px), com(TEXTO_SUAVE, 0.7));
                c.y += 28.0 * px;
            }
        }
    }

    /// Uma opção com uma explicação embaixo: de marcar, ou redonda quando só uma vale.
    #[allow(clippy::too_many_arguments)]
    fn linha_com_texto(&mut self, ui: &mut Ui, tv: &mut Tv, m: &Medidas, c: &mut Coluna, id: Id, nome: &str, texto: &str, marcada: bool, pode: bool, redonda: bool) -> bool {
        let (d, px) = (m.d, m.px);
        let q = Rect::from_min_size(pos2(c.x, c.y), vec2(c.l, 39.2 * px + 16.0 * d));
        c.y = q.bottom() + 8.0 * d;
        let p = ui.painter().clone();
        let t = tv.foco.peca(ui, id, q, LINHAS);
        let raio = (8.0 * d) as u8;
        if t.foco || t.mouse {
            p.rect_filled(q, raio, SUPERFICIE_2);
        }
        if t.foco {
            p.rect_stroke(q.expand(2.0), raio + 2, Stroke::new(3.0, VERDE), StrokeKind::Outside);
        }
        let some = if pode { 1.0 } else { 0.5 };
        let centro = pos2(q.left() + 8.0 * d + 8.0 * px, q.center().y);
        if redonda {
            p.circle_stroke(centro, 7.5 * px, Stroke::new(1.0, com(VERDE, some)));
            if marcada {
                p.circle_filled(centro, 4.5 * px, VERDE);
            }
        } else {
            let b = Rect::from_center_size(centro, Vec2::splat(16.0 * px));
            p.rect(b, 2, if marcada { com(VERDE, some) } else { NADA }, Stroke::new(1.0, com(VERDE, some)), StrokeKind::Inside);
            if marcada {
                self.kit.icone(&p, Icone::PVisto, centro, 12.0 * px, FUNDO);
            }
        }
        let x = centro.x + 8.0 * px + 8.0 * d;
        escrever(&p, pos2(x, q.top() + 8.0 * d), Align2::LEFT_TOP, nome, corpo(14.0 * px), com(TEXTO_SUAVE, some));
        escrever(&p, pos2(x, q.top() + 8.0 * d + 19.6 * px), Align2::LEFT_TOP, texto, corpo(14.0 * px), com(TEXTO_SUAVE, 0.5 * some));
        t.tocou() && pode
    }
}
