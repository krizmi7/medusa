//! Escolher um download: as versões das fontes, por onde baixar e quais arquivos do torrent.

use std::collections::HashSet;

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::{App, Rota};
use crate::dados::{dia_por_extenso, tamanho, Opcao};
use crate::motor::{motor, Resposta};
use crate::telas::downloads::nome_do_meio;
use crate::titulo::{self, Titulo};

/// Uma versão na lista. O mesmo link publicado por várias fontes aparece uma vez só.
pub struct Versao {
    pub(super) opcao: Opcao,
    pub(super) titulo: Titulo,
    pub(super) tamanho: Option<(String, &'static str, f64)>,
    pub(super) tambem: Vec<String>,
}

#[derive(Default)]
struct No {
    nome: String,
    pasta: bool,
    pai: Option<usize>,
    filhos: Vec<usize>,
    /// Todos os arquivos daqui para dentro (o número deles no torrent).
    arquivos: Vec<u64>,
    tamanho: f64,
    aberta: bool,
}

/// Os arquivos de um torrent, para baixar só alguns.
#[derive(Default)]
pub struct Arquivos {
    pedido: Option<Resposta>,
    erro: String,
    nos: Vec<No>,
    marcados: HashSet<u64>,
    busca: String,
    por_tamanho: bool,
    /// O que aparece agora: (nó, recuo).
    linhas: Vec<(usize, usize)>,
    velho: bool,
}

#[derive(Default)]
pub struct Estado {
    pub aberta: bool,
    pub(super) loja: String,
    pub(super) objeto: String,
    pub(super) titulo: String,
    pub(super) arte: String,
    /// O download vira outra versão do jogo, ao lado da atual.
    pub(super) como_versao: bool,
    pub(super) com_saves: bool,
    pub(super) versoes: Vec<Versao>,
    /// Nome da fonte e quantas versões.
    pub(super) fontes: Vec<(String, usize)>,
    pub(super) pedido_fontes: Option<Resposta>,
    pub(super) tem_fontes: bool,
    pub(super) so_da_fonte: Option<String>,
    pub(super) busca: String,
    pub(super) recente: Option<String>,
    pub(super) leve: Option<String>,
    /// Até quando a pessoa já tinha visto as opções novas.
    pub(super) visto_ate: Option<Resposta>,
    pub(super) ja_vistas: HashSet<String>,
    pub(super) ultima: String,
    pub(super) traducao: Option<Resposta>,

    pub(super) escolhida: Option<usize>,
    pub(super) meio: Option<i64>,
    pub(super) pasta: String,
    pub(super) pedido_pasta: Option<Resposta>,
    pub(super) escolha_pasta: Option<Resposta>,
    pub(super) espaco: Option<(String, Resposta)>,
    pub(super) extrair: bool,
    pub(super) apagar: bool,
    pub(super) explicar_debrid: bool,
    pub(super) arquivos: Option<Arquivos>,
    pub(super) enviado: Option<Resposta>,
}

const COMECOS: [(&str, i64); 11] = [
    ("https://gofile.io", 2),
    ("https://pixeldrain.com", 3),
    ("https://datanodes.to", 4),
    ("https://www.mediafire.com", 5),
    ("https://fuckingfast.co", 9),
    ("https://vikingfile.com", 10),
    ("https://vik1ngfile.site", 10),
    ("https://www.rootz.so", 11),
    ("https://1fichier.com", 0),
    ("https://mediafire.com", 0),
    ("magnet:", 1),
];
/// Quem precisa de conta, e onde a chave dela fica nas preferências.
const COM_CONTA: [(i64, &str); 4] = [(0, "realDebridApiToken"), (6, "torBoxApiToken"), (12, "premiumizeApiToken"), (13, "allDebridApiToken")];

/// Quem sabe baixar deste endereço.
fn meios(endereco: &str) -> Vec<i64> {
    match COMECOS.iter().find(|(inicio, _)| endereco.starts_with(inicio)) {
        Some((_, 1)) => vec![1, 6, 0, 12, 13],
        Some((_, meio)) => vec![*meio],
        None => Vec::new(),
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Situacao {
    Pronto,
    ForaDoAr,
    SemConta,
    NaoTem,
}

/// Todos os meios que a Medusa conhece e como cada um está para esta opção.
pub fn situacoes(opcao: &Opcao, preferencias: &Value) -> Vec<(i64, Situacao)> {
    let conta = |meio: i64| COM_CONTA.iter().find(|c| c.0 == meio).map(|c| preferencias[c.1].as_str().is_some_and(|t| !t.is_empty()));
    let mut lista: Vec<(i64, Situacao)> = [0, 1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13]
        .into_iter()
        // Dos pagos, sem conta só o Real-Debrid aparece: é o único que dá para ligar nos Ajustes.
        .filter(|m| *m == 0 || conta(*m) != Some(false))
        .map(|meio| {
            let mut serve = opcao.enderecos.iter().filter(|e| meios(e).contains(&meio)).peekable();
            let tem = serve.peek().is_some();
            let no_ar = serve.any(|e| !opcao.fora.contains(e));
            let situacao = match (tem, no_ar, conta(meio)) {
                (false, ..) => Situacao::NaoTem,
                (_, false, _) => Situacao::ForaDoAr,
                (_, _, Some(false)) => Situacao::SemConta,
                _ => Situacao::Pronto,
            };
            (meio, situacao)
        })
        .collect();
    lista.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    lista
}

/// O que já vem escolhido: um serviço pago com conta, senão o primeiro que funciona.
fn meio_padrao(lista: &[(i64, Situacao)]) -> Option<i64> {
    let prontos: Vec<i64> = lista.iter().filter(|m| m.1 == Situacao::Pronto).map(|m| m.0).collect();
    [0, 12, 13, 6].into_iter().find(|m| prontos.contains(m)).or(prontos.first().copied())
}

fn endereco_para(opcao: &Opcao, meio: i64) -> Option<&String> {
    let serve = |e: &&String| meios(e).contains(&meio);
    opcao.enderecos.iter().filter(serve).find(|e| !opcao.fora.contains(e)).or_else(|| opcao.enderecos.iter().find(serve))
}

/// O que identifica um endereço: o código do torrent, ou ele mesmo.
fn marca_do_link(e: &str) -> String {
    let e = e.to_lowercase();
    e.split_once("xt=urn:btih:").map(|(_, r)| r.chars().take_while(|c| c.is_ascii_alphanumeric()).collect()).unwrap_or_else(|| e.trim().to_string())
}

fn montar(mut opcoes: Vec<Opcao>, jogo: &str) -> Vec<Versao> {
    opcoes.sort_by_key(|o| std::cmp::Reverse(o.data));
    let mut por_link: std::collections::HashMap<String, usize> = Default::default();
    let mut titulos = HashSet::new();
    let mut lista: Vec<Versao> = Vec::new();
    for o in opcoes {
        if !titulos.insert(format!("{}|{}|{}", o.fonte, o.titulo.trim().to_lowercase(), o.tamanho)) {
            continue;
        }
        let links: Vec<String> = o.enderecos.iter().map(|e| marca_do_link(e)).collect();
        if let Some(i) = links.iter().find_map(|l| por_link.get(l)) {
            let v = &mut lista[*i];
            if v.opcao.fonte != o.fonte && !v.tambem.contains(&o.fonte) {
                v.tambem.push(o.fonte);
            }
            continue;
        }
        for l in links {
            por_link.insert(l, lista.len());
        }
        lista.push(Versao { titulo: titulo::ler(&o.titulo, jogo), tamanho: titulo::tamanho(&o.tamanho), tambem: Vec::new(), opcao: o });
    }
    lista
}

fn destaques(v: &[Versao]) -> (Option<String>, Option<String>) {
    let datas: Vec<&Versao> = v.iter().filter(|v| v.opcao.data > 0).collect();
    let nova = datas.iter().max_by_key(|v| v.opcao.data);
    let recente = nova.filter(|n| datas.iter().any(|v| v.opcao.data < n.opcao.data)).map(|v| v.opcao.id.clone());
    let pesos: Vec<(&Versao, f64)> = v.iter().filter_map(|v| Some((v, v.tamanho.as_ref()?.2))).collect();
    let leve = pesos.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let leve = leve.filter(|l| pesos.iter().any(|p| p.1 > l.1)).map(|l| l.0.opcao.id.clone());
    (recente, leve)
}

impl Arquivos {
    fn montar(&mut self, arquivos: &[Value]) {
        self.nos = vec![No { pasta: true, aberta: true, ..Default::default() }];
        let mut pastas: std::collections::HashMap<String, usize> = Default::default();
        for a in arquivos {
            let (Some(numero), Some(caminho)) = (a["index"].as_u64(), a["path"].as_str()) else { continue };
            let bytes = a["length"].as_f64().unwrap_or(0.0);
            let caminho = caminho.replace('\\', "/");
            let partes: Vec<&str> = caminho.split('/').filter(|p| !p.is_empty()).collect();
            let (mut pai, mut ate) = (0, String::new());
            for (i, parte) in partes.iter().enumerate() {
                self.nos[pai].arquivos.push(numero);
                self.nos[pai].tamanho += bytes;
                let pasta = i + 1 < partes.len();
                ate = format!("{ate}/{parte}");
                pai = match pastas.get(&ate).filter(|_| pasta) {
                    Some(no) => *no,
                    None => {
                        let no = self.nos.len();
                        // As pastas da raiz já vêm abertas.
                        self.nos.push(No { nome: parte.to_string(), pasta, pai: Some(pai), aberta: i == 0, ..Default::default() });
                        self.nos[pai].filhos.push(no);
                        if pasta {
                            pastas.insert(ate.clone(), no);
                        }
                        no
                    }
                };
            }
            self.nos[pai].arquivos.push(numero);
            self.nos[pai].tamanho += bytes;
        }
        self.marcados = self.nos[0].arquivos.iter().copied().collect();
        self.velho = true;
    }

    fn arrumar(&mut self) {
        if !std::mem::take(&mut self.velho) || self.nos.is_empty() {
            return;
        }
        let busca = self.busca.trim().to_lowercase();
        let mut serve = vec![busca.is_empty(); self.nos.len()];
        if !busca.is_empty() {
            for i in 1..self.nos.len() {
                if self.nos[i].nome.to_lowercase().contains(&busca) {
                    let mut no = Some(i);
                    while let Some(n) = no {
                        serve[n] = true;
                        no = self.nos[n].pai;
                    }
                }
            }
        }
        let mut linhas = Vec::new();
        let mut fila = vec![(0usize, 0usize)];
        while let Some((no, recuo)) = fila.pop() {
            if no != 0 {
                linhas.push((no, recuo - 1));
            }
            let n = &self.nos[no];
            if no != 0 && !(n.aberta || !busca.is_empty()) {
                continue;
            }
            let mut filhos: Vec<usize> = n.filhos.iter().copied().filter(|f| serve[*f]).collect();
            filhos.sort_by(|a, b| {
                let (a, b) = (&self.nos[*a], &self.nos[*b]);
                let ordem = if self.por_tamanho { a.tamanho.total_cmp(&b.tamanho) } else { a.nome.to_lowercase().cmp(&b.nome.to_lowercase()) };
                b.pasta.cmp(&a.pasta).then(ordem)
            });
            fila.extend(filhos.into_iter().rev().map(|f| (f, recuo + 1)));
        }
        self.linhas = linhas;
    }

    fn quantos(&self, no: usize) -> usize {
        self.nos[no].arquivos.iter().filter(|a| self.marcados.contains(a)).count()
    }

    fn marcar(&mut self, no: usize) {
        let todos = self.quantos(no) == self.nos[no].arquivos.len();
        for a in self.nos[no].arquivos.clone() {
            if todos { self.marcados.remove(&a) } else { self.marcados.insert(a) };
        }
    }

    /// Bytes do que está marcado.
    fn total(&self) -> f64 {
        self.nos.iter().filter(|n| !n.pasta && n.arquivos.first().is_some_and(|a| self.marcados.contains(a))).map(|n| n.tamanho).sum()
    }
}

impl App {
    pub fn abrir_downloads_de(&mut self, loja: &str, objeto: &str, titulo: &str, opcoes: Vec<Opcao>) {
        self.abrir_versoes_para_baixar(loja, objeto, titulo, opcoes, false);
    }

    pub fn abrir_versoes_para_baixar(&mut self, loja: &str, objeto: &str, titulo: &str, opcoes: Vec<Opcao>, como_versao: bool) {
        let meu = self.achar(loja, objeto);
        let pasta = self.preferencias["downloadsPath"].as_str().unwrap_or("").to_string();
        let traducao = (!opcoes.is_empty() && !crate::ingles::ligado()).then(|| {
            let lista: Vec<Value> = opcoes.iter().map(|o| json!({ "id": o.id, "title": o.titulo, "source": o.fonte })).collect();
            motor().api("post", "/local/translations/downloads", json!({ "shop": loja, "objectId": objeto, "title": titulo, "languages": self.jogo.ficha.idiomas_cru, "downloads": lista }))
        });
        let versoes = montar(opcoes, titulo);
        let mut fontes: Vec<(String, usize)> = Vec::new();
        for v in &versoes {
            match fontes.iter_mut().find(|f| f.0 == v.opcao.fonte) {
                Some(f) => f.1 += 1,
                None => fontes.push((v.opcao.fonte.clone(), 1)),
            }
        }
        let (recente, leve) = destaques(&versoes);
        self.jogo.baixar = Estado {
            aberta: true,
            loja: loja.into(),
            objeto: objeto.into(),
            titulo: titulo.into(),
            arte: Some(self.jogo.arte.heroi.clone()).filter(|a| !a.is_empty()).or_else(|| meu.as_ref().map(|j| j.heroi.clone())).unwrap_or_default(),
            como_versao,
            com_saves: true,
            versoes,
            fontes,
            pedido_fontes: Some(motor().pedir("getDownloadSources", json!([]))),
            recente,
            leve,
            visto_ate: Some(motor().pedir("leveldbGet", json!(["downloadSourcesSinceValue", null, "utf8"]))),
            ultima: meu.as_ref().and_then(|j| j.baixado.as_ref()).map(|d| d.endereco.clone()).unwrap_or_default(),
            traducao,
            pedido_pasta: pasta.is_empty().then(|| motor().pedir("getDefaultDownloadsPath", json!([]))),
            pasta,
            ..Default::default()
        };
        // As opções novas deste jogo já foram vistas.
        if meu.is_some_and(|j| j.novidades > 0) {
            let chave = format!("{loja}:{objeto}");
            let lido = motor().pedir("leveldbGet", json!([chave, "games", "json"]));
            self.jogo.novidades_vistas = Some((chave, lido));
        }
    }

    /// Depois de ler o jogo, guarda ele sem o número de opções novas.
    pub fn limpar_novidades(&mut self) {
        let Some((chave, lido)) = self.jogo.novidades_vistas.as_ref().filter(|(_, r)| r.chegou().is_some()) else { return };
        if let Some(mut jogo) = lido.valor().filter(|v| v.is_object()).cloned() {
            jogo.as_object_mut().unwrap().remove("newDownloadOptionsCount");
            motor().pedir("leveldbPut", json!([chave, jogo, "games", "json"]));
            self.atualizar_jogos();
        }
        self.jogo.novidades_vistas = None;
    }

    pub fn janela_de_baixar(&mut self, tela: &egui::Context) {
        self.limpar_novidades();
        if !self.jogo.baixar.aberta {
            return;
        }
        let mut e = std::mem::take(&mut self.jogo.baixar);
        self.receber_do_baixar(&mut e);
        let fechar = !e.aberta || self.janela_das_versoes(tela, &mut e);
        if e.escolhida.is_some() && !fechar {
            self.janela_do_download(tela, &mut e);
        }
        if e.arquivos.is_some() && !fechar {
            self.janela_dos_arquivos(tela, &mut e);
        }
        if e.explicar_debrid && !fechar {
            self.janela_do_debrid(tela, &mut e);
        }
        if fechar || !e.aberta {
            // Fechou no meio do pedido: desiste dele também.
            if e.enviado.is_some() {
                motor().pedir("cancelGameDownload", json!([e.loja, e.objeto]));
            }
            e = Estado::default();
        }
        self.jogo.baixar = e;
    }

    pub(super) fn receber_do_baixar(&mut self, e: &mut Estado) {
        if let Some(lista) = e.pedido_fontes.as_ref().and_then(Resposta::chegou) {
            let nomes: Vec<&str> = lista.as_ref().ok().and_then(Value::as_array).into_iter().flatten().filter_map(|f| f["name"].as_str()).collect();
            e.tem_fontes = !nomes.is_empty();
            e.fontes.sort_by_key(|f| nomes.iter().position(|n| *n == f.0).unwrap_or(usize::MAX));
            e.pedido_fontes = None;
        }
        if let Some(pasta) = e.pedido_pasta.as_ref().and_then(Resposta::valor) {
            e.pasta = pasta.as_str().unwrap_or("").to_string();
            e.pedido_pasta = None;
        }
        if let Some(escolha) = e.escolha_pasta.as_ref().and_then(Resposta::chegou) {
            if let Some(pasta) = escolha.as_ref().ok().and_then(|v| v["filePaths"][0].as_str()) {
                e.pasta = pasta.to_string();
            }
            e.escolha_pasta = None;
        }
        if e.escolhida.is_some() && !e.pasta.is_empty() && e.espaco.as_ref().is_none_or(|(de, _)| *de != e.pasta) {
            e.espaco = Some((e.pasta.clone(), motor().pedir("getDiskFreeSpace", json!([e.pasta]))));
        }
        if let Some(a) = e.arquivos.as_mut() {
            if let Some(r) = a.pedido.as_ref().and_then(Resposta::chegou).cloned() {
                a.pedido = None;
                match r {
                    Ok(v) if v["ok"] == true => a.montar(v["data"]["files"].as_array().map_or(&[], Vec::as_slice)),
                    Ok(v) => a.erro = explicar(v["error"].as_str().unwrap_or("download_error_torrent_files_unavailable")),
                    Err(_) => a.erro = explicar("download_error_torrent_files_unavailable"),
                }
            }
            a.arrumar();
        }
        if let Some(resultado) = e.enviado.as_ref().and_then(Resposta::chegou).cloned() {
            e.enviado = None;
            match resultado {
                Ok(v) if v["ok"] == true => {
                    if let (true, Some(v)) = (e.como_versao, e.escolhida.and_then(|i| e.versoes.get(i))) {
                        let nome: String = format!("{} · {}", v.titulo.nome, v.opcao.fonte).chars().take(60).collect();
                        let pedido = json!({
                            "shop": e.loja, "objectId": e.objeto, "name": nome, "uri": e.meio.and_then(|m| endereco_para(&v.opcao, m)),
                            "sourceName": v.opcao.fonte, "fileSize": v.opcao.tamanho, "copySaves": e.com_saves,
                        });
                        let resposta = motor().api("post", "/local/versions/download", pedido);
                        self.vigiar(&resposta, "O download começou, mas a versão não foi registrada");
                        self.recado("Baixando nova versão. Quando terminar, ela aparece ao lado do Jogar.", false);
                    }
                    e.aberta = false;
                    self.atualizar_jogos();
                }
                Ok(v) => self.recado(explicar(v["error"].as_str().unwrap_or("")), true),
                Err(erro) => self.recado(explicar(&erro), true),
            }
        }
    }

    // ---- a lista de versões ----

    fn janela_das_versoes(&mut self, tela: &egui::Context, e: &mut Estado) -> bool {
        let espaco = tela.content_rect();
        let l = 960f32.min(espaco.width() - 48.0);
        let busca = e.busca.trim().to_lowercase();
        let visiveis: Vec<usize> = (0..e.versoes.len())
            .filter(|i| {
                let o = &e.versoes[*i].opcao;
                e.so_da_fonte.as_ref().is_none_or(|f| *f == o.fonte) && (busca.is_empty() || o.titulo.to_lowercase().contains(&busca) || o.fonte.to_lowercase().contains(&busca))
            })
            .collect();
        let baixando = e.como_versao && self.achar(&e.loja, &e.objeto).and_then(|j| j.baixado).is_some_and(|d| ["active", "paused", "waiting"].contains(&d.situacao.as_str()) && !d.extraindo);
        let nota = if e.como_versao && !e.versoes.is_empty() { 72.0 + if baixando { 26.0 } else { 0.0 } } else { 0.0 };
        let cartoes: f32 = visiveis.iter().map(|i| altura_do_cartao(e, &e.versoes[*i]) + 8.0).sum();
        let trilho = 16.0 + 23.0 + 44.0 * (e.fontes.len() + 1) as f32 + 60.0;
        let maximo = 680f32.min(espaco.height() - 80.0);
        let altura = (136.0 + nota + (cartoes + 30.0).max(trilho)).clamp(420f32.min(maximo), maximo);

        let moldura = egui::Frame::new().fill(Color32::from_rgb(0x0c, 0x10, 0x0f)).stroke(Stroke::new(1.0, LINHA_FORTE)).corner_radius(16).shadow(egui::epaint::Shadow { offset: [0, 24], blur: 60, spread: 0, color: Color32::from_black_alpha(190) });
        let mut fechar = false;
        let r = egui::Modal::new(egui::Id::unique("versoes-para-baixar")).frame(moldura).backdrop_color(Color32::from_rgba_unmultiplied(3, 6, 5, 168)).show(tela, |ui| {
            let (tudo, _) = ui.allocate_exact_size(vec2(l, altura), Sense::hover());
            fechar = self.topo_das_versoes(ui, tudo.with_max_y(tudo.top() + 136.0), e);
            let mut resto = tudo.with_min_y(tudo.top() + 136.0);
            if e.versoes.is_empty() {
                self.sem_versoes(ui, resto, e);
                return;
            }
            if nota > 0.0 {
                self.nota_da_versao(ui, Rect::from_min_size(resto.min + vec2(20.0, 14.0), vec2(l - 40.0, nota - 14.0)), e, baixando);
                resto.min.y += nota;
            }
            let coluna = resto.with_max_x(resto.left() + 210.0);
            ui.painter().vline(coluna.right(), coluna.y_range(), Stroke::new(1.0, LINHA));
            self.fontes_das_versoes(ui, coluna, e);
            let lugar = resto.with_min_x(coluna.right());
            if visiveis.is_empty() {
                let p = ui.painter().clone();
                let c = pos2(lugar.center().x, lugar.top() + 58.0);
                self.kit.icone(&p, Icone::Busca, c, 20.0, TEXTO_FRACO);
                escrever(&p, c + vec2(0.0, 28.0), Align2::CENTER_CENTER, &format!("Nada encontrado para “{}”.", e.busca.trim()), corpo(13.0), TEXTO_FRACO);
                let b = Rect::from_center_size(c + vec2(0.0, 56.0), vec2(120.0, 32.0));
                if self.kit.botao(ui, b, "limpar-busca", "Limpar busca", None, Estilo::Limpo, true).clicked() {
                    e.busca.clear();
                }
                return;
            }
            let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(lugar));
            egui::ScrollArea::vertical().id_salt("versoes").auto_shrink(false).show(&mut dentro, |ui| {
                let w = lugar.width() - 40.0;
                ui.add_space(16.0);
                for (n, i) in visiveis.iter().enumerate() {
                    let q = faixa(ui, lugar.width() - 10.0, altura_do_cartao(e, &e.versoes[*i]));
                    let q = Rect::from_min_size(q.min + vec2(20.0, 0.0), vec2(w, q.height()));
                    if self.cartao_da_versao(ui, q, e, *i, n == 0) {
                        self.escolher_versao(e, *i);
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(14.0);
            });
        });
        r.should_close() || fechar
    }

    pub(super) fn escolher_versao(&mut self, e: &mut Estado, i: usize) {
        let opcao = &e.versoes[i].opcao;
        e.ja_vistas.insert(opcao.id.clone());
        e.meio = meio_padrao(&situacoes(opcao, &self.preferencias));
        e.escolhida = Some(i);
        e.extrair = self.preferencias["extractFilesByDefault"].as_bool().unwrap_or(true);
        e.apagar = self.preferencias["deleteArchiveFilesAfterExtractionByDefault"].as_bool().unwrap_or(false);
        e.espaco = None;
    }

    fn topo_das_versoes(&mut self, ui: &mut Ui, q: Rect, e: &mut Estado) -> bool {
        const FUNDO_DELA: Color32 = Color32::from_rgb(0x0c, 0x10, 0x0f);
        let p = ui.painter().clone();
        // A arte aparece da esquerda para a direita e some para baixo.
        let arte = q.with_min_x(q.left() + q.width() * 0.4);
        if self.kit.foto_com_corte(&p, arte, CornerRadius { ne: 15, ..Default::default() }, &e.arte, 0.75, 30) {
            let meio = arte.left() + arte.width() * 0.6;
            self.kit.degrade_reto(&p, arte.with_max_x(meio), 0, FUNDO_DELA, com(FUNDO_DELA, 0.0), Sentido::Direita);
            self.kit.degrade_reto(&p, q.with_min_y(q.top() + q.height() * 0.4), 0, com(FUNDO_DELA, 0.0), FUNDO_DELA, Sentido::Baixo);
        }
        p.hline(q.x_range(), q.bottom() - 0.5, Stroke::new(1.0, LINHA));
        let (x, nome) = (q.left() + 24.0, if e.como_versao { "Baixar nova versão" } else { "Opções de download" });
        let n = |n: usize, um: &str, varios: &str| if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") };
        let mut resumo = if e.versoes.is_empty() { "Nenhuma versão nas suas fontes".into() } else { format!("{} em {}", n(e.versoes.len(), "versão", "versões"), n(e.fontes.len(), "fonte", "fontes")) };
        if let Some(t) = e.traducao.as_ref().and_then(|t| t.valor()).filter(|t| t["supported"].is_string()) {
            if !e.versoes.iter().any(|v| compativel(t, &v.opcao.id)) {
                resumo = format!("{resumo} · A tradução para português é para outra versão: {}", t["supported"].as_str().unwrap_or(""));
            }
        }
        let w = q.width() - 24.0 - if e.versoes.len() > 1 { 300.0 } else { 80.0 };
        espacado(&p, pos2(x, q.top() + 54.0), nome, negrito(10.5), TEXTO_FRACO, 1.7);
        caber(&p, pos2(x, q.top() + 70.0), &e.titulo, titulo_forte(23.0), TEXTO, w, 1);
        caber(&p, pos2(x, q.top() + 101.0), &resumo, corpo(12.5), TEXTO_FRACO, w, 1);
        if e.versoes.len() > 1 {
            let campo = Rect::from_min_size(pos2(q.right() - 274.0, q.bottom() - 54.0), vec2(250.0, 36.0));
            campo_redondo(&mut self.kit, ui, campo, "buscar-versao", &mut e.busca, "Buscar versão ou fonte");
        }
        let c = Rect::from_center_size(pos2(q.right() - 32.0, q.top() + 28.0), vec2(32.0, 32.0));
        let r = ui.interact(c, ui.scope_id().with("fechar-versoes"), Sense::click());
        p.circle_filled(c.center(), 16.0, if r.hovered() { SUPERFICIE_3 } else { Color32::from_rgba_unmultiplied(9, 12, 11, 140) });
        self.kit.icone(&p, Icone::Fechar, c.center(), 18.0, if r.hovered() { TEXTO } else { TEXTO_SUAVE });
        mao(&r, true);
        r.clicked()
    }

    fn nota_da_versao(&mut self, ui: &mut Ui, q: Rect, e: &mut Estado, baixando: bool) {
        let p = ui.painter().clone();
        p.rect_filled(q, 12, com(VERDE, 0.03));
        self.kit.degrade(&p, q, 12, com(VERDE, 0.07), NADA, Sentido::Direita);
        p.rect_stroke(q, 12, Stroke::new(1.0, com(VERDE, 0.38)), StrokeKind::Inside);
        let meio = q.top() + 29.0;
        let marca = Rect::from_center_size(pos2(q.left() + 31.0, meio), vec2(32.0, 32.0));
        p.rect_filled(marca, 10, com(VERDE, 0.12));
        self.kit.icone(&p, Icone::Pilha, marca.center(), 16.0, VERDE);
        let nome = "Começar com meus saves atuais";
        let w = medir(&p, nome, forte(12.5)).x;
        let direita = q.right() - 15.0;
        escrever(&p, pos2(direita, meio), Align2::RIGHT_CENTER, nome, forte(12.5), TEXTO);
        if self.kit.chave(ui, pos2(direita - w - 9.0, meio), "com-saves", e.com_saves).clicked() {
            e.com_saves = !e.com_saves;
        }
        let l = direita - w - 70.0 - marca.right() - 12.0;
        let t = compor(&p, "A versão baixada entra no seletor ao lado do Jogar, sem duplicar o jogo na biblioteca, e guarda os próprios saves.", corpo(12.5), TEXTO_SUAVE, l, 2);
        p.galley(pos2(marca.right() + 12.0, meio - t.size().y / 2.0), t, TEXTO_SUAVE);
        if baixando {
            let y = q.bottom() - 17.0;
            self.kit.icone(&p, Icone::Alerta, pos2(q.left() + 22.0, y), 14.0, LARANJA);
            escrever(&p, pos2(q.left() + 35.0, y), Align2::LEFT_CENTER, "Este jogo já tem um download em andamento; baixar outra versão vai substituí-lo.", corpo(12.5), LARANJA);
        }
    }

    fn fontes_das_versoes(&mut self, ui: &mut Ui, q: Rect, e: &mut Estado) {
        let p = ui.painter().clone();
        espacado(&p, q.min + vec2(20.0, 16.0), "Fontes", negrito(10.5), TEXTO_FRACO, 1.5);
        let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(q.min + vec2(10.0, 39.0), q.max - vec2(10.0, 50.0))));
        let mut nova = None;
        egui::ScrollArea::vertical().id_salt("fontes-das-versoes").show(&mut dentro, |ui| {
            let todas = e.versoes.len();
            for (i, (nome, quantas)) in std::iter::once(("Todas", todas)).chain(e.fontes.iter().map(|f| (f.0.as_str(), f.1))).enumerate() {
                let (b, r) = ui.allocate_exact_size(vec2(189.0, 42.0), Sense::click());
                ui.add_space(2.0);
                let ativa = if i == 0 { e.so_da_fonte.is_none() } else { e.so_da_fonte.as_deref() == Some(nome) };
                let p = ui.painter().clone();
                if ativa || r.hovered() {
                    p.rect_filled(b, 10, if ativa { branco(20) } else { SUPERFICIE_2 });
                }
                let cor = if ativa || r.hovered() { TEXTO } else { TEXTO_SUAVE };
                let marca = Rect::from_center_size(b.left_center() + vec2(22.0, 0.0), vec2(28.0, 28.0));
                p.rect_filled(marca, 8, branco(18));
                if i == 0 {
                    self.kit.icone(&p, Icone::Pilha, marca.center(), 14.0, TEXTO_SUAVE);
                } else {
                    escrever(&p, marca.center(), Align2::CENTER_CENTER, &sigla(nome), titulo_forte(10.5), TEXTO_SUAVE);
                }
                let n = quantas.to_string();
                let w = (medir(&p, &n, negrito(11.0)).x + 14.0).max(22.0);
                let conta = Rect::from_center_size(pos2(b.right() - 10.0 - w / 2.0, b.center().y), vec2(w, 18.0));
                p.rect_filled(conta, 9, branco(13));
                escrever(&p, conta.center(), Align2::CENTER_CENTER, &n, negrito(11.0), TEXTO_FRACO);
                caber(&p, pos2(marca.right() + 10.0, b.center().y - 9.0), nome, forte(13.0), cor, conta.left() - marca.right() - 18.0, 1);
                mao(&r, true);
                if r.clicked() {
                    nova = Some((i > 0).then(|| nome.to_string()));
                }
            }
        });
        if let Some(nova) = nova {
            e.so_da_fonte = nova;
        }
        let b = Rect::from_min_size(pos2(q.left() + 10.0, q.bottom() - 50.0), vec2(190.0, 38.0));
        let r = ui.interact(b, ui.scope_id().with("gerenciar-fontes"), Sense::click());
        if r.hovered() {
            p.rect_filled(b, 10, SUPERFICIE_2);
        }
        let cor = if r.hovered() { TEXTO } else { TEXTO_FRACO };
        self.kit.icone(&p, Icone::Engrenagem, b.left_center() + vec2(16.5, 0.0), 13.0, cor);
        escrever(&p, b.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, "Gerenciar fontes", corpo(12.0), cor);
        mao(&r, true);
        if r.clicked() {
            self.ir_para_as_fontes(e);
        }
    }

    fn ir_para_as_fontes(&mut self, e: &mut Estado) {
        e.aberta = false;
        self.ajustes.parte = super::ajustes::Parte::Downloads;
        self.ir(Rota::Ajustes);
    }

    fn sem_versoes(&mut self, ui: &mut Ui, q: Rect, e: &mut Estado) {
        let p = ui.painter().clone();
        let c = pos2(q.center().x, q.center().y - 70.0);
        let marca = Rect::from_center_size(c, vec2(64.0, 64.0));
        brilho(&p, marca, 20, com(VERDE, 0.25), 40);
        p.rect(marca, 20, misturar(FUNDO, VERDE, 0.14), Stroke::new(1.0, com(VERDE, 0.38)), StrokeKind::Inside);
        self.kit.icone(&p, Icone::Pilha, c, 26.0, VERDE);
        escrever(&p, c + vec2(0.0, 60.0), Align2::CENTER_CENTER, if e.como_versao { "Nenhuma fonte oferece este jogo" } else { "Nenhuma fonte encontrada para este jogo" }, titulo_forte(18.0), TEXTO);
        let texto = if e.tem_fontes { "As fontes de download que você adicionou não têm versões deste jogo agora. Adicione outra fonte ou volte mais tarde." } else { "Você ainda não adicionou fontes de download. Adicione uma para ver as versões disponíveis." };
        let mut texto = egui::text::LayoutJob::simple(tr(texto).into_owned(), corpo(13.0), TEXTO_FRACO, 440.0);
        texto.halign = egui::Align::Center;
        p.galley(c + vec2(0.0, 80.0), p.layout_job(texto), TEXTO_FRACO);
        let nome = if e.tem_fontes { "Gerenciar fontes" } else { "Adicionar fonte" };
        let b = Rect::from_center_size(c + vec2(0.0, 146.0), vec2(self.kit.largura_do_botao(&p, nome, true, 13.0), 38.0));
        if self.kit.botao(ui, b, "ir-as-fontes", nome, Some(Icone::MaisCirculo), Estilo::Principal, true).clicked() {
            self.ir_para_as_fontes(e);
        }
    }

    fn etiquetas_da_versao(&self, e: &Estado, v: &Versao) -> Vec<(String, Color32, Color32, String)> {
        let o = &v.opcao;
        let forte = (FUNDO, TEXTO);
        let fraca = (TEXTO_SUAVE, branco(15));
        let mut t: Vec<(String, (Color32, Color32), String)> = Vec::new();
        if e.recente.as_ref() == Some(&o.id) {
            t.push(("Mais recente".into(), forte, String::new()));
        }
        if let Some(traducao) = e.traducao.as_ref().and_then(|t| t.valor()).filter(|t| compativel(t, &o.id)) {
            t.push(("Compatível com tradução".into(), (VERDE, com(VERDE, 0.12)), format!("Há tradução para português feita por fãs para esta versão ({})", traducao["supported"].as_str().unwrap_or(""))));
        }
        if e.leve.as_ref() == Some(&o.id) {
            t.push(("Mais leve".into(), fraca, String::new()));
        }
        let visto = e.visto_ate.as_ref().and_then(|r| r.valor()).and_then(Value::as_str).unwrap_or("");
        if self.preferencias["enableNewDownloadOptionsBadges"] != false && !visto.is_empty() && o.vista.as_str() > visto && !e.ja_vistas.contains(&o.id) {
            t.push(("Novo".into(), forte, String::new()));
        }
        if !e.ultima.is_empty() && o.enderecos.iter().any(|u| u.contains(&e.ultima)) {
            t.push(("Já baixada".into(), fraca, String::new()));
        }
        let fora = o.enderecos.iter().filter(|u| o.fora.contains(u)).count();
        if fora > 0 && fora == o.enderecos.len() {
            t.push(("Links offline".into(), (PERIGO, com(PERIGO, 0.12)), "Fonte está offline".into()));
        } else if fora > 0 {
            t.push(("Alguns links offline".into(), (LARANJA, com(LARANJA, 0.12)), String::new()));
        }
        if !v.tambem.is_empty() {
            let n = v.tambem.len();
            t.push((if n == 1 { "+1 fonte".into() } else { format!("+{n} fontes") }, fraca, format!("Também em: {}", v.tambem.join(", "))));
        }
        t.into_iter().map(|(nome, (letra, fundo), dica)| (nome, letra, fundo, dica)).collect()
    }

    fn cartao_da_versao(&mut self, ui: &mut Ui, q: Rect, e: &Estado, i: usize, primeira: bool) -> bool {
        let v = &e.versoes[i];
        let r = ui.interact(q, ui.scope_id().with(("versao", i)), Sense::click());
        let p = ui.painter().clone();
        let perto = r.hovered() || r.has_focus();
        p.rect(q, 14, branco(if perto { 17 } else { 8 }), Stroke::new(1.0, if perto { branco(46) } else { LINHA }), StrokeKind::Inside);
        let fora = !v.opcao.enderecos.is_empty() && v.opcao.enderecos.iter().all(|u| v.opcao.fora.contains(u));
        let some = if fora { 0.55 } else { 1.0 };

        let caixa = Rect::from_center_size(pos2(q.left() + 49.0, q.center().y), vec2(74.0, 62.0));
        p.rect_filled(caixa, 11, com(branco(13), some));
        match &v.tamanho {
            Some((n, unidade, _)) => {
                escrever(&p, caixa.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, n, titulo_forte(20.0), com(TEXTO, some));
                let w = medir(&p, unidade, negrito(10.0)).x + 1.4;
                espacado(&p, pos2(caixa.center().x - w / 2.0, caixa.center().y + 6.0), unidade, negrito(10.0), com(TEXTO_FRACO, some), 1.4);
            }
            None => {
                escrever(&p, caixa.center(), Align2::CENTER_CENTER, "—", corpo(18.0), TEXTO_FRACO);
            }
        }

        let etiquetas = self.etiquetas_da_versao(e, v);
        let com_linha = e.so_da_fonte.is_none() || !etiquetas.is_empty();
        let linhas = 21.0 + if v.titulo.detalhe.is_empty() { 0.0 } else { 21.0 } + if com_linha { 26.0 } else { 0.0 };
        let x = q.left() + 101.0;
        let direita = q.right() - 130.0;
        let mut y = q.center().y - linhas / 2.0 + 10.0;
        let edicao = if v.titulo.edicao.is_empty() { 0.0 } else { medir(&p, &v.titulo.edicao, forte(11.0)).x + 18.0 };
        let t = caber(&p, pos2(x, y - 10.0), &v.titulo.nome, titulo_forte(15.5), com(TEXTO, some), direita - x - edicao - 8.0, 1);
        if edicao > 0.0 {
            let c = Rect::from_min_size(pos2(t.right() + 8.0, y - 10.0), vec2(edicao, 20.0));
            p.rect_stroke(c, 10, Stroke::new(1.0, LINHA_FORTE), StrokeKind::Inside);
            escrever(&p, c.center(), Align2::CENTER_CENTER, &v.titulo.edicao, forte(11.0), com(TEXTO_SUAVE, some));
        }
        y += 22.0;
        if !v.titulo.detalhe.is_empty() {
            caber(&p, pos2(x, y - 8.5), &v.titulo.detalhe, corpo(12.5), TEXTO_FRACO, direita - x, 1);
            y += 22.0;
        }
        let mut dica = String::new();
        if com_linha {
            y += 4.0;
            let mut x = x;
            if e.so_da_fonte.is_none() {
                x = escrever(&p, pos2(x, y), Align2::LEFT_CENTER, &v.opcao.fonte, forte(12.0), TEXTO_SUAVE).right() + 10.0;
            }
            for (nome, letra, fundo, explica) in etiquetas {
                let w = medir(&p, &nome, negrito(10.5)).x + 16.0;
                if x + w > direita {
                    break;
                }
                let c = Rect::from_min_size(pos2(x, y - 9.0), vec2(w, 18.0));
                p.rect_filled(c, 9, fundo);
                escrever(&p, c.center(), Align2::CENTER_CENTER, &nome, negrito(10.5), letra);
                if !explica.is_empty() && ui.rect_contains_pointer(c) {
                    dica = explica;
                }
                x += w + 6.0;
            }
        }

        let w = 37.0 + medir(&p, "Baixar", negrito(12.5)).x + 15.0;
        let b = Rect::from_min_size(pos2(q.right() - 15.0 - w, q.center().y - 4.0), vec2(w, 32.0));
        let b = if v.opcao.data > 0 { b } else { b.translate(vec2(0.0, -12.0)) };
        if v.opcao.data > 0 {
            escrever(&p, pos2(q.right() - 15.0, q.center().y - 20.0), Align2::RIGHT_CENTER, &dia_por_extenso(v.opcao.data), corpo(11.5), TEXTO_FRACO);
        }
        let (fundo, tinta) = if primeira || perto { (VERDE, VERDE_TINTA) } else { (branco(20), TEXTO) };
        p.rect_filled(b, 16, fundo);
        self.kit.icone(&p, Icone::Baixar, b.left_center() + vec2(22.0, 0.0), 15.0, tinta);
        escrever(&p, b.left_center() + vec2(37.0, 0.0), Align2::LEFT_CENTER, "Baixar", negrito(12.5), tinta);
        mao(&r, true);
        let r = r.dica(if dica.is_empty() { v.opcao.titulo.clone() } else { dica });
        r.clicked()
    }

    // ---- por onde e para onde ----

    fn janela_do_download(&mut self, tela: &egui::Context, e: &mut Estado) {
        let Some(opcao) = e.escolhida.and_then(|i| e.versoes.get(i)).map(|v| v.opcao.clone()) else { return };
        let livre = e.espaco.as_ref().and_then(|(_, r)| r.valor()).and_then(|v| v["free"].as_f64());
        let descricao = livre.map_or("Conferindo o espaço em disco…".into(), |b| format!("{} livre em disco", tamanho(b)));
        let precisa = titulo::tamanho(&opcao.tamanho).map_or(0.0, |t| t.2);
        let comecando = e.enviado.is_some();
        let (mut comecar, mut arquivos, mut escolher) = (false, false, false);
        let lista = situacoes(&opcao, &self.preferencias);
        let fora = janela_com_titulo(&mut self.kit, tela, "ajustes-do-download", "Ajustes do download", &descricao, 402.0, |kit, ui, l| {
            rotulo(ui, l, "Downloader");
            let q = faixa(ui, l, 202.0f32.min(lista.len() as f32 * 48.0 + 2.0));
            ui.painter().rect(q, 0, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
            let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(q.shrink(1.0)));
            egui::ScrollArea::vertical().id_salt("meios").auto_shrink(false).show(&mut dentro, |ui| {
                for (meio, situacao) in &lista {
                    let pode = matches!(situacao, Situacao::Pronto | Situacao::SemConta);
                    let (b, r) = ui.allocate_exact_size(vec2(l - 12.0, 48.0), if pode { Sense::click() } else { Sense::hover() });
                    let p = ui.painter().clone();
                    let escolhido = e.meio == Some(*meio);
                    if escolhido || (pode && r.hovered()) {
                        p.rect_filled(b, 0, branco(if escolhido { 20 } else { 13 }));
                    }
                    p.hline(b.x_range(), b.bottom() - 0.5, Stroke::new(1.0, LINHA));
                    let some = if pode { 1.0 } else { 0.5 };
                    let t = escrever(&p, b.left_center() + vec2(17.0, 0.0), Align2::LEFT_CENTER, nome_do_meio(*meio), corpo(14.0), com(TEXTO_SUAVE, some));
                    let (cor, dica) = match situacao {
                        Situacao::Pronto => (Color32::from_rgb(0x22, 0xc5, 0x5e), "Online"),
                        Situacao::SemConta => (Color32::from_rgb(0xea, 0xb3, 0x08), "Disponível, mas não configurado"),
                        Situacao::ForaDoAr => (Color32::from_rgb(0xef, 0x44, 0x44), "Link está offline"),
                        Situacao::NaoTem => (Color32::from_rgb(0x6b, 0x72, 0x80), "Não disponível"),
                    };
                    let c = pos2(t.right() + 12.0, b.center().y);
                    p.circle_filled(c, 6.5, com(cor, 0.18 * some));
                    p.circle_filled(c, 4.0, com(cor, some));
                    if escolhido {
                        kit.icone(&p, Icone::VistoCheio, b.right_center() - vec2(26.0, 0.0), 16.0, Color32::WHITE);
                    } else if *meio == 0 && *situacao != Situacao::NaoTem {
                        let w = medir(&p, "Recomendado", corpo(10.0)).x + 12.0;
                        let c = Rect::from_min_size(pos2(b.right() - 17.0 - w, b.center().y - 8.0), vec2(w, 16.0));
                        p.rect(c, 5, branco(26), Stroke::new(1.0, branco(51)), StrokeKind::Inside);
                        escrever(&p, c.center(), Align2::CENTER_CENTER, "Recomendado", corpo(10.0), TEXTO);
                    }
                    mao(&r, pode);
                    let r = r.dica(dica);
                    if r.clicked() {
                        if *situacao == Situacao::SemConta { e.explicar_debrid = true } else { e.meio = Some(*meio) }
                    }
                }
            });
            if e.meio == Some(1) {
                ui.add_space(14.0);
                let q = faixa(ui, l, 17.0);
                let p = ui.painter().clone();
                let r = ui.interact(q.with_max_x(q.left() + 215.0), ui.scope_id().with("escolher-arquivos"), Sense::click());
                let cor = if r.hovered() { Color32::WHITE } else { branco(199) };
                kit.icone(&p, Icone::Arquivinho, q.left_center() + vec2(6.0, 0.0), 12.0, cor);
                let t = escrever(&p, q.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "Selecione os arquivos para baixar", corpo(12.0), cor);
                p.hline(t.x_range(), t.bottom() - 1.0, Stroke::new(1.0, cor));
                mao(&r, true);
                arquivos = r.clicked() && !comecando;
            }
            ui.add_space(24.0);
            escolher = campo_de_pasta(kit, ui, l, &e.pasta, !comecando && e.escolha_pasta.is_none());
            ui.add_space(8.0);
            let q = faixa(ui, l, 17.0);
            let falta = livre.is_some_and(|livre| precisa > livre);
            let (texto, cor) = if falta { (format!("O download tem {} e não cabe neste disco.", opcao.tamanho), LARANJA) } else { ("Para trocar o diretório padrão, acesse os Ajustes".into(), TEXTO_SUAVE) };
            caber(ui.painter(), q.min, &texto, corpo(12.0), cor, l, 1);
            ui.add_space(24.0);
            if caixinha(kit, ui, l, 20.0, "Extrair automaticamente os arquivos baixados", e.extrair) {
                e.extrair = !e.extrair;
            }
            ui.add_space(24.0);
            if caixinha(kit, ui, l, 20.0, "Sempre deletar os compactados após a extração", e.apagar) {
                e.apagar = !e.apagar;
            }
            ui.add_space(24.0);
            let b = faixa(ui, l, 38.0);
            let (texto, icone) = texto_de_comecar(comecando, self.andamento.is_some());
            comecar = kit.botao(ui, b, "comecar", texto, Some(icone), Estilo::Principal, !comecando && e.meio.is_some() && !e.pasta.is_empty()).clicked();
            false
        });
        if escolher {
            e.escolha_pasta = Some(motor().pedir("showOpenDialog", json!([{ "properties": ["openDirectory"], "defaultPath": e.pasta }])));
        }
        if arquivos {
            if let Some(magnet) = endereco_para(&opcao, 1) {
                e.arquivos = Some(Arquivos { pedido: Some(motor().pedir("getTorrentFiles", json!([magnet]))), ..Default::default() });
            }
        }
        if comecar {
            self.comecar_download(e, &opcao, None);
        }
        if fora {
            if e.enviado.take().is_some() {
                motor().pedir("cancelGameDownload", json!([e.loja, e.objeto]));
            }
            e.escolhida = None;
        }
    }

    /// `alguns`: os números dos arquivos escolhidos e o tamanho deles.
    pub(super) fn comecar_download(&mut self, e: &mut Estado, opcao: &Opcao, alguns: Option<(Vec<u64>, f64)>) {
        let Some((meio, endereco)) = e.meio.and_then(|m| Some((m, endereco_para(opcao, m)?))) else { return };
        let mut pedido = json!({
            "objectId": e.objeto, "title": e.titulo, "shop": e.loja, "downloader": meio, "uri": endereco, "downloadPath": e.pasta,
            "automaticallyExtract": e.extrair, "automaticallyDeleteArchiveFiles": e.apagar, "fileSize": opcao.tamanho,
        });
        if let Some((quais, bytes)) = alguns {
            pedido["fileIndices"] = json!(quais);
            pedido["selectedFilesSize"] = json!(bytes as u64);
        }
        e.enviado = Some(motor().pedir(if self.andamento.is_some() { "addGameToQueue" } else { "startGameDownload" }, json!([pedido])));
    }

    fn janela_dos_arquivos(&mut self, tela: &egui::Context, e: &mut Estado) {
        let Some(mut a) = e.arquivos.take() else { return };
        let comecando = e.enviado.is_some();
        let na_fila = self.andamento.is_some();
        let (mut comecar, mut de_novo) = (false, false);
        let fora = janela_com_titulo(&mut self.kit, tela, "arquivos-do-torrent", "Arquivos do torrent", "", 800.0, |kit, ui, l| {
            // Aqui o espaço em volta é menor.
            ui.add_space(-8.0);
            let q = faixa(ui, l, 40.0);
            if kit.campo(ui, q.with_max_x(q.right() - 220.0), "busca-de-arquivos", &mut a.busca, "Pesquisar arquivos", None).changed() {
                a.velho = true;
            }
            escrever(ui.painter(), pos2(q.right() - 113.0, q.center().y), Align2::RIGHT_CENTER, "Ordenar por", corpo(13.0), branco(184));
            if let Some(i) = lista(kit, ui, q.with_min_x(q.right() - 107.0), "ordem-dos-arquivos", &["Nome", "Tamanho"], a.por_tamanho as usize) {
                a.por_tamanho = i == 1;
                a.velho = true;
            }
            ui.add_space(12.0);
            let q = faixa(ui, l, 34.0);
            let p = ui.painter().clone();
            escrever(&p, q.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "NOME", corpo(11.0), branco(140));
            escrever(&p, q.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "TAMANHO", corpo(11.0), branco(140));
            let tem = a.nos.len() > 1;
            let total = a.total();
            let todos = if tem { a.nos[0].arquivos.len() } else { 0 };
            let (q, r) = ui.allocate_exact_size(vec2(l, 36.0), if tem { Sense::click() } else { Sense::hover() });
            quadradinho(kit, &p, pos2(q.left() + 19.0, q.center().y), a.marcados.len(), todos);
            escrever(&p, q.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, "Selecionar todos", forte(13.0), branco(217));
            escrever(&p, q.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, &tamanho(total), forte(12.0), branco(217));
            p.hline(q.x_range(), q.bottom() - 0.5, Stroke::new(1.0, branco(26)));
            mao(&r, tem);
            if r.clicked() {
                a.marcar(0);
            }
            ui.add_space(20.0);
            if a.pedido.is_some() || !a.erro.is_empty() {
                let q = faixa(ui, l, 46.0);
                p.rect(q, 0, Color32::from_rgb(11, 11, 12), Stroke::new(1.0, branco(31)), StrokeKind::Inside);
                let texto = if a.pedido.is_some() { "Carregando arquivos do torrent…" } else { &a.erro };
                caber(&p, q.left_center() + vec2(13.0, -9.0), texto, corpo(13.0), TEXTO_SUAVE, l - 180.0, 1);
                if a.pedido.is_none() {
                    let w = kit.largura_do_botao(&p, "Tentar novamente", false, 13.0);
                    de_novo = kit.botao(ui, Rect::from_min_size(pos2(q.right() - w - 6.0, q.top() + 5.0), vec2(w, 36.0)), "de-novo", "Tentar novamente", None, Estilo::Contorno, true).clicked();
                }
            } else {
                let altura = (a.linhas.len().max(1) as f32 * 36.0).min(460.0);
                let q = faixa(ui, l, altura);
                p.rect_filled(q, 0, Color32::from_rgb(11, 11, 12));
                let mut dentro = ui.new_child(egui::UiBuilder::new().max_rect(q));
                let mut acao = None;
                egui::ScrollArea::vertical().id_salt("arquivos").auto_shrink(false).show_rows(&mut dentro, 36.0, a.linhas.len(), |ui, quais| {
                    for (no, recuo) in &a.linhas[quais] {
                        let n = &a.nos[*no];
                        let (q, r) = ui.allocate_exact_size(vec2(l, 36.0), Sense::click());
                        let p = ui.painter().clone();
                        let marcados = a.quantos(*no);
                        if marcados == n.arquivos.len() || r.hovered() {
                            p.rect_filled(q, 0, branco(if marcados == n.arquivos.len() { 18 } else { 10 }));
                        }
                        p.hline(q.x_range(), q.bottom() - 0.5, Stroke::new(1.0, branco(20)));
                        let x = q.left() + 12.0 + *recuo as f32 * 16.0;
                        let y = q.center().y;
                        if n.pasta {
                            kit.icone(&p, if n.aberta || !a.busca.trim().is_empty() { Icone::Baixo } else { Icone::Direita }, pos2(x + 7.0, y), 14.0, branco(166));
                        }
                        quadradinho(kit, &p, pos2(x + 27.0, y), marcados, n.arquivos.len());
                        kit.icone(&p, if n.pasta { Icone::Pasta } else { Icone::Arquivinho }, pos2(x + 47.0, y), 14.0, branco(179));
                        caber(&p, pos2(x + 60.0, y - 8.5), &n.nome, if n.pasta { forte(12.0) } else { corpo(12.0) }, branco(217), q.right() - x - 170.0, 1);
                        escrever(&p, pos2(q.right() - 12.0, y), Align2::RIGHT_CENTER, &tamanho(n.tamanho), corpo(12.0), branco(184));
                        mao(&r, true);
                        if let Some(m) = r.interact_pointer_pos().filter(|_| r.clicked()) {
                            // Na pasta, só o quadradinho marca; o resto abre e fecha.
                            acao = Some((*no, !n.pasta || (x + 17.0..x + 38.0).contains(&m.x)));
                        }
                    }
                });
                match acao {
                    Some((no, true)) => a.marcar(no),
                    Some((no, false)) => {
                        a.nos[no].aberta = !a.nos[no].aberta;
                        a.velho = true;
                    }
                    None => {}
                }
            }
            ui.add_space(12.0);
            let q = faixa(ui, l, 38.0);
            escrever(&p, q.left_center(), Align2::LEFT_CENTER, &format!("Arquivos selecionados: {}/{todos}", a.marcados.len()), corpo(12.0), branco(194));
            let (texto, icone) = texto_de_comecar(comecando, na_fila);
            let w = kit.largura_do_botao(&p, texto, true, 13.0).max(180.0);
            comecar = kit.botao(ui, q.with_min_x(q.right() - w), "comecar-alguns", texto, Some(icone), Estilo::Principal, !comecando && !a.marcados.is_empty()).clicked();
            false
        });
        let opcao = e.escolhida.and_then(|i| e.versoes.get(i)).map(|v| v.opcao.clone());
        if let Some(opcao) = opcao.filter(|_| comecar || de_novo) {
            if de_novo {
                a = Arquivos { pedido: endereco_para(&opcao, 1).map(|m| motor().pedir("getTorrentFiles", json!([m]))), ..Default::default() };
            } else {
                let mut quais: Vec<u64> = a.marcados.iter().copied().collect();
                quais.sort_unstable();
                self.comecar_download(e, &opcao, Some((quais, a.total())));
            }
        }
        if !fora {
            e.arquivos = Some(a);
        }
    }

    fn janela_do_debrid(&mut self, tela: &egui::Context, e: &mut Estado) {
        let mut ir = false;
        let fora = janela_com_titulo(&mut self.kit, tela, "explicar-debrid", "Habilitar Real-Debrid", "", 440.0, |kit, ui, l| {
            let t = compor(ui.painter(), "O Real-Debrid é um serviço pago que baixa arquivos sem limite de velocidade. Para usar, coloque o token da sua conta nos Ajustes, em Integrações.", corpo(14.0), TEXTO_SUAVE, l, 6);
            let q = faixa(ui, l, t.size().y);
            ui.painter().galley(q.min, t, TEXTO_SUAVE);
            match botoes(kit, ui, l, &[("Agora não", Estilo::Contorno, true), ("Ir para os Ajustes", Estilo::Principal, true)]) {
                Some(1) => ir = true,
                Some(_) => return true,
                None => {}
            }
            false
        });
        e.explicar_debrid = !fora;
        if ir {
            e.aberta = false;
            self.ajustes.parte = super::ajustes::Parte::Integracoes;
            self.ir(Rota::Ajustes);
        }
    }
}

fn texto_de_comecar(comecando: bool, na_fila: bool) -> (&'static str, Icone) {
    match (comecando, na_fila) {
        (true, _) => ("Carregando…", Icone::Sincronizar),
        (_, true) => ("Adicionar à fila", Icone::Mais),
        _ => ("Iniciar download", Icone::Baixar),
    }
}

fn compativel(traducao: &Value, id: &str) -> bool {
    traducao["compatible"].as_array().is_some_and(|l| l.iter().any(|i| i == id))
}

fn altura_do_cartao(e: &Estado, v: &Versao) -> f32 {
    if v.titulo.detalhe.is_empty() || e.so_da_fonte.is_some() { 86.0 } else { 92.0 }
}

/// "DODI Repacks" vira "DR"; "FitGirl", "FG".
fn sigla(nome: &str) -> String {
    let palavras: Vec<&str> = nome.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let s: String = match palavras.as_slice() {
        [] => "?".into(),
        [uma] => {
            let grandes: String = uma.chars().filter(|c| c.is_uppercase()).take(2).collect();
            if grandes.chars().count() == 2 { grandes } else { uma.chars().take(2).collect() }
        }
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    s.to_uppercase()
}

fn quadradinho(kit: &mut Kit, p: &egui::Painter, centro: egui::Pos2, marcados: usize, todos: usize) {
    let q = Rect::from_center_size(centro, vec2(14.0, 14.0));
    if marcados == 0 || todos == 0 {
        p.rect(q, 2, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA_FORTE), StrokeKind::Inside);
        return;
    }
    p.rect_filled(q, 2, VERDE);
    if marcados == todos {
        kit.icone(p, Icone::Visto, centro, 10.0, VERDE_TINTA);
    } else {
        p.rect_filled(Rect::from_center_size(centro, vec2(8.0, 2.0)), 1, VERDE_TINTA);
    }
}

fn campo_de_pasta(kit: &mut Kit, ui: &mut Ui, l: f32, pasta: &str, ligado: bool) -> bool {
    rotulo(ui, l, "Diretório de download");
    let q = faixa(ui, l, 40.0);
    let p = ui.painter().clone();
    let w = kit.largura_do_botao(&p, "Explorar", false, 13.0);
    let campo = q.with_max_x(q.right() - w - 8.0);
    p.rect(campo, 8, Color32::from_rgb(0x0c, 0x10, 0x0f), Stroke::new(1.0, LINHA), StrokeKind::Inside);
    caber(&p, campo.left_center() + vec2(10.0, -9.5), pasta, corpo(14.0), TEXTO, campo.width() - 20.0, 1);
    kit.botao(ui, Rect::from_min_size(pos2(campo.right() + 8.0, q.top() + 1.0), vec2(w, 38.0)), "pasta-do-download", "Explorar", None, Estilo::Contorno, ligado).clicked()
}

fn explicar(erro: &str) -> String {
    let erro = erro.trim_start_matches("Error: ");
    match erro.strip_prefix("download_error_").unwrap_or(erro) {
        "" => "Essa opção de download falhou. Tente outra.",
        "gofile_quota_exceeded" => "Você excedeu sua cota mensal do Gofile. Espere a cota renovar.",
        "real_debrid_account_not_authorized" => "Sua conta do Real-Debrid não está autorizada a fazer novos downloads. Confira a assinatura.",
        "not_cached_on_real_debrid" => "Este download não está disponível no Real-Debrid.",
        "not_cached_on_torbox" => "Este download não está disponível no TorBox.",
        "not_cached_on_premiumize" => "Este download não está disponível no Premiumize.",
        "not_cached_on_alldebrid" => "Este download não está disponível no AllDebrid.",
        "premiumize_account_not_authorized" => "Sua conta Premiumize não está autorizada para novos downloads.",
        "alldebrid_account_not_authorized" => "Sua conta AllDebrid não está autorizada para novos downloads.",
        "premiumize_transfer_started" => "Transferência iniciada no Premiumize, tente novamente em instantes.",
        "premiumize_rate_limit_exceeded" | "alldebrid_rate_limit_exceeded" => "O serviço pediu para esperar. Tente novamente mais tarde.",
        "premiumize_unavailable" | "alldebrid_unavailable" => "O serviço está fora do ar. Tente novamente mais tarde.",
        "invalid_magnet" => "Link magnet inválido.",
        "torrent_metadata_timeout" => "Os dados do torrent demoraram demais. Tente novamente.",
        "torrent_metadata_incomplete" => "Os dados do torrent estão incompletos e não podem ser usados agora.",
        "torrent_no_files_selected" => "Escolha pelo menos um arquivo do torrent.",
        "torrent_invalid_file_selection" => "Os arquivos escolhidos do torrent são inválidos. Recarregue e tente novamente.",
        "torrent_too_many_files" => "Este torrent tem arquivos demais para mostrar com segurança.",
        "torrent_files_unavailable" => "Não foi possível obter os arquivos do torrent. Tente novamente.",
        // Códigos internos não dizem nada para a pessoa.
        e if !e.contains(' ') => return format!("Essa opção de download falhou ({e}). Tente outra."),
        // O que os sites respondem vem em inglês.
        e => {
            let m = e.to_lowercase();
            let tem = |partes: &[&str]| partes.iter().any(|p| m.contains(p));
            if tem(&["rate limit", "too many requests"]) {
                "O site pediu para esperar alguns minutos. Tente mais tarde ou escolha outra opção."
            } else if tem(&["not found or", "file not found", "content not found", "has expired", "file expired", "deleted"]) {
                "O arquivo não existe mais neste site. Escolha outra opção."
            } else if tem(&["could not extract", "access denied", "denied access", "failed to get", "failed to load gofile", "gofile wt", "gofile token", "account creation", "is private", "is not accessible"]) {
                "O site não entregou o link do download. Escolha outra opção."
            } else if tem(&["password"]) {
                "O arquivo tem senha neste site. Escolha outra opção."
            } else if tem(&["network error", "timeout", "certificate", "getaddrinfo", "econn", "socket hang up", "status code"]) {
                "Não foi possível falar com o site. Tente de novo ou escolha outra opção."
            } else {
                e
            }
        }
    }
    .to_string()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn opcao(id: &str, fonte: &str, data: i64, tamanho: &str, enderecos: &[&str]) -> Opcao {
        Opcao { id: id.into(), titulo: format!("Jogo v1.{id}"), fonte: fonte.into(), data, tamanho: tamanho.into(), enderecos: enderecos.iter().map(|e| e.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn erros_dos_sites_em_portugues() {
        assert!(explicar("Error: Could not extract download link from page").starts_with("O site não entregou"));
        assert!(explicar("FuckingFast: Rate limit exceeded").starts_with("O site pediu"));
        assert!(explicar("Error: File not found").starts_with("O arquivo não existe"));
        assert!(explicar("Error: Content not found: abc").starts_with("O arquivo não existe"));
        assert!(explicar("Error: Failed to load Gofile WT script: 404").starts_with("O site não entregou"));
        assert!(explicar("Content abc requires a password.").starts_with("O arquivo tem senha"));
        assert!(explicar("Network error: Unknown").starts_with("Não foi possível"));
        assert_eq!(explicar("O site não entregou o link do download."), "O site não entregou o link do download.");
    }

    #[test]
    fn quem_baixa_o_que() {
        let magnet = opcao("1", "a", 0, "", &["magnet:?xt=urn:btih:abc"]);
        let sem = json!({});
        let conta = json!({ "realDebridApiToken": "x" });
        let l = situacoes(&magnet, &sem);
        assert_eq!(l[0], (1, Situacao::Pronto));
        assert_eq!(l[1], (0, Situacao::SemConta));
        assert_eq!(meio_padrao(&l), Some(1));
        assert_eq!(meio_padrao(&situacoes(&magnet, &conta)), Some(0));
        let mut gofile = opcao("2", "a", 0, "", &["https://gofile.io/d/abc"]);
        assert_eq!(meio_padrao(&situacoes(&gofile, &sem)), Some(2));
        gofile.fora = gofile.enderecos.clone();
        assert_eq!(meio_padrao(&situacoes(&gofile, &sem)), None);
        assert_eq!(meio_padrao(&situacoes(&opcao("3", "a", 0, "", &["https://exemplo.com/x"]), &conta)), None);
    }

    #[test]
    fn versoes_sem_repeticao() {
        let v = montar(
            vec![
                opcao("1", "A", 10, "10 GB", &["magnet:?xt=urn:btih:AAA&dn=x"]),
                opcao("2", "B", 30, "10 GB", &["magnet:?xt=urn:btih:aaa&dn=y"]),
                opcao("3", "A", 20, "5 GB", &["https://gofile.io/d/1"]),
                opcao("3", "A", 20, "5 GB", &["https://gofile.io/d/2"]),
            ],
            "Jogo",
        );
        assert_eq!(v.iter().map(|v| v.opcao.id.as_str()).collect::<Vec<_>>(), ["2", "3"]);
        assert_eq!(v[0].tambem, ["A"]);
        assert_eq!(destaques(&v), (Some("2".into()), Some("3".into())));
        assert_eq!(destaques(&v[..1]), (None, None));
    }

    #[test]
    fn arquivos_do_torrent() {
        let mut a = Arquivos::default();
        a.montar(&[json!({ "index": 0, "path": "Jogo/setup.exe", "length": 5 }), json!({ "index": 1, "path": "Jogo/dados/a.bin", "length": 100 }), json!({ "index": 2, "path": "Jogo/dados/b.bin", "length": 50 })]);
        a.arrumar();
        let nomes = |a: &Arquivos| a.linhas.iter().map(|(n, r)| format!("{r}{}", a.nos[*n].nome)).collect::<Vec<_>>();
        assert_eq!(nomes(&a), ["0Jogo", "1dados", "1setup.exe"]);
        assert_eq!((a.total(), a.marcados.len()), (155.0, 3));
        a.marcar(a.linhas[1].0);
        assert_eq!((a.total(), a.quantos(1)), (5.0, 1));
        // Pasta marcada pela metade: marca tudo.
        a.marcar(1);
        assert_eq!(a.total(), 155.0);
        a.busca = "b.bin".into();
        a.velho = true;
        a.arrumar();
        assert_eq!(nomes(&a), ["0Jogo", "1dados", "2b.bin"]);
    }

    #[test]
    fn siglas() {
        assert_eq!([sigla("DODI Repacks"), sigla("FitGirl"), sigla("gog"), sigla("")], ["DR", "FG", "GO", "?"]);
    }
}
