//! Tradução para português feita por fãs (Central de Traduções): o cartão e a janela.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::*;
use crate::app::App;
use crate::dados::{dia, milhares, segundos, Jogo};
use crate::motor::{motor, Resposta};

#[derive(Default)]
pub struct Estado {
    pub aberta: bool,
    dados: Value,
    trabalho: Value,
    /// Do que o último pedido dependia; muda quando o programa ou a última partida mudam.
    pedido_com: Option<(String, i64)>,
    pedido: Option<Resposta>,
    /// "job", "apply", "close", "verify" ou "remove".
    acao: Option<(&'static str, Resposta)>,
    olhou: f64,
    escolhida: usize,
    arquivo: usize,
    notas: Option<bool>,
    ultima: Value,
}

pub struct Resumo {
    pub valor: String,
    pub dica: String,
    pub ativo: bool,
    pub acao: &'static str,
    pub abre: bool,
}

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn trabalhando(j: &Value) -> bool {
    ["baixando", "conferindo", "guardando", "aplicando", "instalador"].contains(&t(&j["stage"]))
}

fn andando(j: &Value) -> String {
    let q = j["progress"].as_f64().unwrap_or(0.0);
    let porcento = if q > 0.0 { format!(" {}%", (q * 100.0).floor()) } else { String::new() };
    match t(&j["stage"]) {
        "baixando" => format!("Baixando a tradução{porcento}"),
        "conferindo" => "Conferindo os arquivos".into(),
        "guardando" => format!("Guardando uma cópia do jogo{porcento}"),
        "aplicando" => format!("Traduzindo o jogo{porcento}"),
        "instalador" => "Siga o instalador da tradução".into(),
        _ => String::new(),
    }
}

fn tipo(o: &Value) -> &'static str {
    match t(&o["kind"]) {
        "dublagem" => "Dublagem",
        "texto" => "Textos e legendas",
        _ => "Textos, legendas e dublagem",
    }
}

fn sinal(s: &Value) -> String {
    match (s["name"].as_str(), t(&s["kind"])) {
        (Some(nome), _) => nome.to_string(),
        (_, "instalador") => "Há uma tradução instalada nele".into(),
        (_, "nome") => "O nome do jogo ou da pasta diz que ele está em português".into(),
        _ => "Há frases em português nos arquivos do jogo".into(),
    }
}

fn versao(v: &Value) -> String {
    if t(v).chars().any(|c| c.is_ascii_digit()) { format!("Versão {}", t(v)) } else { String::new() }
}

fn tem(o: &Value, razao: &str) -> bool {
    o["reasons"].as_array().is_some_and(|l| l.iter().any(|r| r == razao))
}

/// O que a Medusa acha de uma tradução para este jogo.
fn veredito(o: &Value, instalado: bool) -> &'static str {
    match t(&o["verdict"]) {
        "improvavel" => "Deve ser de outro jogo com o mesmo nome",
        _ if tem(o, "jogo-mais-novo") => "Feita para uma versão anterior do jogo",
        _ if tem(o, "versao-diferente") => "Feita para outra versão do jogo",
        _ if tem(o, "loja-diferente") => "Feita para o jogo de outra loja",
        "talvez" => "Feita para outra edição do jogo",
        _ if !instalado => "Feita para este jogo",
        _ if tem(o, "versao-certa") => "Serve para a sua versão do jogo",
        _ if tem(o, "versao-desconhecida") => "Versão do jogo não confirmada",
        _ => "Feita para este jogo",
    }
}

fn explicacao_do_veredito(o: &Value, instalado: bool) -> String {
    let feita = t(&o["supported"]);
    if o["files"].as_array().is_none_or(Vec::is_empty) {
        return "Esta não tem download direto. A página no site explica como instalar.".into();
    }
    if tem(o, "mais-antiga") {
        return "Ela é mais antiga que este jogo, então foi feita para o original e não para este.".into();
    }
    if tem(o, "mesmo-nome") {
        return "O site tem outra tradução que diz ser deste jogo.".into();
    }
    if !instalado {
        return String::new();
    }
    if tem(o, "jogo-mais-novo") {
        return format!("O seu jogo é mais novo que ela, que foi feita para: {feita}. A Medusa tenta adaptar os textos; se não der, não mexe no jogo.");
    }
    if tem(o, "versao-diferente") || tem(o, "loja-diferente") {
        return format!("Ela foi feita para: {feita}. A Medusa tenta adaptar os textos; se não der, não mexe no jogo.");
    }
    if o["verdict"] == "talvez" {
        return format!("O site publicou para {}. A Medusa confere os arquivos antes de aplicar.", t(&o["game"]));
    }
    if tem(o, "versao-certa") {
        return "A Medusa conferiu a versão instalada com as que a tradução aceita.".into();
    }
    if tem(o, "versao-desconhecida") {
        return format!("Ela foi feita para: {feita}. A Medusa confere os arquivos antes de aplicar.");
    }
    "A Medusa compara os arquivos do jogo com os da tradução antes de mexer em qualquer coisa.".into()
}

fn tom(o: &Value, instalado: bool) -> Color32 {
    match t(&o["verdict"]) {
        "boa" if instalado && tem(o, "versao-desconhecida") => TEXTO_FRACO,
        "boa" => VERDE,
        "talvez" => LARANJA,
        _ => PERIGO,
    }
}

impl Estado {
    pub fn andamento(&self) -> Option<f32> {
        trabalhando(&self.trabalho).then(|| self.trabalho["progress"].as_f64().unwrap_or(0.0) as f32)
    }

    pub fn abrir(&mut self) {
        self.aberta = true;
        self.escolhida = 0;
        self.arquivo = 0;
        self.notas = None;
    }

    /// O que o cartão da página mostra. None: não há nada a dizer.
    pub fn resumo(&self) -> Option<Resumo> {
        let (d, j) = (&self.dados, &self.trabalho);
        if !d.is_object() {
            return None;
        }
        let r = |valor: &str, dica: &str, ativo: bool, acao: &'static str, abre: bool| Some(Resumo { valor: valor.into(), dica: dica.into(), ativo, acao, abre });
        if trabalhando(j) {
            return r(&andando(j), "Central de Traduções", false, "", true);
        }
        if j.is_object() && !["pronto", "cancelado"].contains(&t(&j["stage"])) {
            return r("A tradução não terminou", "Clique para ver o que fazer", false, "", true);
        }
        let a = &d["applied"];
        if a.is_object() {
            if a["mismatch"] == true {
                return r("Tradução de outra versão", "O jogo pode dar erro ao abrir", false, if a["undo"] == true { "Voltar ao original" } else { "" }, true);
            }
            if a["intact"] == false {
                return r("A tradução saiu do jogo", "Uma atualização do jogo trouxe os arquivos originais de volta", false, "Traduzir de novo", true);
            }
            if let Some(nova) = a["update"].as_str() {
                return r("Jogo traduzido", &format!("Saiu a versão {nova} da tradução"), false, "Atualizar tradução", true);
            }
            let v = versao(&a["version"]);
            let dica = if a["adapted"].is_object() { "Adaptada para a sua versão" } else if v.is_empty() { "Central de Traduções" } else { &v };
            return r("Jogo traduzido", dica, true, "", true);
        }
        if d["already"].is_object() {
            return r("Jogo já em português", &sinal(&d["already"]), true, "", true);
        }
        let melhor = &d["options"][0];
        let instalado = d["installed"] == true;
        if melhor.is_object() && melhor["verdict"] != "improvavel" {
            let valor = if melhor["kind"] == "dublagem" { "Dublagem em português" } else { "Tradução em português" };
            let dica = if instalado { format!("{} · feita por fãs", tipo(melhor)) } else { "Feita por fãs. Instale o jogo para aplicar".into() };
            return r(valor, &dica, false, if instalado { "Traduzir para português" } else { "" }, true);
        }
        let valor = match t(&d["official"]) {
            "pt" => "Só em português de Portugal",
            "nao" => "Sem português do Brasil",
            _ => return None,
        };
        let dica = if melhor.is_object() { "Só há tradução para outro jogo com este nome" } else { "Ainda não há tradução no Central de Traduções" };
        r(valor, dica, false, "", melhor.is_object())
    }
}

/// Caixa colorida com um recado e, se precisar, botões. Devolve o botão clicado.
#[allow(clippy::too_many_arguments)]
fn caixa(kit: &mut Kit, ui: &mut Ui, l: f32, cor: Color32, nome: &str, textos: &[String], acoes: &[(&str, Estilo, bool)]) -> Option<usize> {
    let p = ui.painter().clone();
    let largura = l - 34.0 - 30.0;
    let cima = compor(&p, nome, negrito(13.5), TEXTO, largura, 3);
    let linhas: Vec<_> = textos.iter().filter(|t| !t.is_empty()).map(|t| compor(&p, t, corpo(13.5), TEXTO_SUAVE, largura, 8)).collect();
    let altura = cima.size().y + linhas.iter().map(|g| g.size().y + 2.0).sum::<f32>() + if acoes.is_empty() { 0.0 } else { 50.0 };
    let q = faixa(ui, l, altura + 26.0);
    p.rect(q, 12, com(cor, 0.09), Stroke::new(1.0, com(cor, 0.35)), StrokeKind::Inside);
    kit.icone(&p, if cor == VERDE { Icone::VistoCirculo } else { Icone::Info }, q.min + vec2(26.0, 23.0), 18.0, cor);
    let x = q.left() + 47.0;
    let mut y = q.top() + 13.0;
    let a = cima.size().y;
    p.galley(pos2(x, y), cima, TEXTO);
    y += a + 2.0;
    for g in linhas {
        let a = g.size().y;
        p.galley(pos2(x, y), g, TEXTO_SUAVE);
        y += a + 2.0;
    }
    let mut clicado = None;
    let mut xx = x;
    for (i, (texto, estilo, ligado)) in acoes.iter().enumerate() {
        let w = kit.largura_do_botao(&p, texto, false, 13.0);
        if kit.botao(ui, Rect::from_min_size(pos2(xx, y + 10.0), vec2(w, 38.0)), ("caixa", nome, i), texto, None, *estilo, *ligado).clicked() {
            clicado = Some(i);
        }
        xx += w + 8.0;
    }
    ui.add_space(16.0);
    clicado
}

/// Botões em fila, à esquerda. Devolve o clicado.
fn fila(kit: &mut Kit, ui: &mut Ui, l: f32, acoes: &[(&'static str, String, Option<Icone>, Estilo, bool)]) -> Option<(usize, &'static str)> {
    if acoes.is_empty() {
        return None;
    }
    let p = ui.painter().clone();
    let mut linha = faixa(ui, l, 38.0);
    let mut x = linha.left();
    let mut clicado = None;
    for (i, (id, texto, icone, estilo, ligado)) in acoes.iter().enumerate() {
        let w = kit.largura_do_botao(&p, texto, icone.is_some(), 13.0);
        if x + w > linha.right() && x > linha.left() {
            ui.add_space(8.0);
            linha = faixa(ui, l, 38.0);
            x = linha.left();
        }
        if kit.botao(ui, Rect::from_min_size(pos2(x, linha.top()), vec2(w, 38.0)), ("fila", id, texto), texto, *icone, *estilo, *ligado).clicked() {
            clicado = Some((i, *id));
        }
        x += w + 8.0;
    }
    ui.add_space(16.0);
    clicado
}

/// Uma escolha numa lista de opções.
fn opcao(ui: &mut Ui, l: f32, id: impl std::hash::Hash + std::fmt::Debug, nome: &str, detalhe: &str, fim: &str, cor: Color32, marcada: bool) -> bool {
    let q = faixa(ui, l, if detalhe.is_empty() { 42.0 } else { 58.0 });
    let r = ui.interact(q, ui.scope_id().with(id), Sense::click());
    let p = ui.painter().clone();
    p.rect(q, 8, if marcada { com(VERDE, 0.12) } else { branco(if r.hovered() { 8 } else { 0 }) }, Stroke::new(1.0, if marcada { com(VERDE, 0.38) } else { LINHA_FORTE }), StrokeKind::Inside);
    bolinha(&p, q.left_center() + vec2(20.0, 0.0), marcada);
    let texto_fim = compor(&p, fim, corpo(12.0), cor, 190.0, 2);
    let fim_x = q.right() - 13.0 - texto_fim.size().x;
    let y = q.center().y - texto_fim.size().y / 2.0;
    p.galley(pos2(fim_x, y), texto_fim, cor);
    let y = q.center().y - if detalhe.is_empty() { 9.5 } else { 19.0 };
    caber(&p, pos2(q.left() + 40.0, y), nome, negrito(13.5), TEXTO, fim_x - q.left() - 52.0, 1);
    if !detalhe.is_empty() {
        caber(&p, pos2(q.left() + 40.0, y + 20.0), detalhe, corpo(11.5), TEXTO_FRACO, fim_x - q.left() - 52.0, 1);
    }
    mao(&r, true);
    ui.add_space(8.0);
    r.clicked()
}

impl App {
    pub fn acompanhar_traducao(&mut self, loja: &str, objeto: &str, meu: Option<&Jogo>, nome: &str) {
        // As traduções são para português: em inglês, a parte delas não aparece.
        if crate::ingles::ligado() {
            self.jogo.traducao = Default::default();
            return;
        }
        if !self.jogo.ficha_pronta() || nome.is_empty() {
            return;
        }
        let base = json!({ "shop": loja, "objectId": objeto });
        let idiomas = self.jogo.ficha.idiomas_cru.clone();
        let e = &mut self.jogo.traducao;
        let agora = meu.map(|j| (j.programa.clone(), j.ultima)).unwrap_or_default();
        if e.pedido_com.as_ref() != Some(&agora) {
            e.pedido_com = Some(agora);
            let mut corpo = base.clone();
            corpo["title"] = json!(nome);
            corpo["languages"] = idiomas;
            e.pedido = Some(motor().api("post", "/local/translations", corpo));
        }
        if let Some(resultado) = e.pedido.as_ref().and_then(Resposta::chegou).cloned() {
            e.pedido = None;
            e.dados = resultado.unwrap_or(Value::Null);
            e.trabalho = e.dados["job"].clone();
        }
        let tempo = self.kit.tela.input(|i| i.time);
        if trabalhando(&e.trabalho) && e.acao.is_none() {
            if tempo - e.olhou > 0.5 {
                e.olhou = tempo;
                e.acao = Some(("job", motor().api("post", "/local/translations/job", base)));
            }
            self.kit.tela.request_repaint_after(std::time::Duration::from_millis(120));
        }
        if let Some((qual, resultado)) = e.acao.as_ref().and_then(|(q, r)| r.chegou().cloned().map(|r| (*q, r))) {
            e.acao = None;
            let mut recado = None;
            match resultado {
                Ok(v) if qual == "remove" => {
                    let ficaram = v["kept"].as_u64().unwrap_or(0);
                    recado = Some((if ficaram > 0 { format!("O jogo voltou ao original. {ficaram} arquivos já tinham sido trocados por uma atualização e ficaram como estão.") } else { "O jogo voltou ao original".to_string() }, false));
                    e.pedido_com = None;
                }
                Ok(v) => {
                    let terminou = qual == "job" && !trabalhando(&v);
                    e.trabalho = v;
                    if terminou || qual == "close" || qual == "verify" {
                        e.pedido_com = None;
                    }
                }
                Err(erro) if qual != "job" => recado = Some((erro.rsplit("Error: ").next().unwrap_or("").to_string(), true)),
                Err(_) => {}
            }
            if let Some((texto, ruim)) = recado {
                self.recado(texto, ruim);
            }
        }
    }

    fn pedir_traducao(&mut self, qual: &'static str, extra: Value) {
        let Some((loja, objeto)) = self.jogo.partes().map(|(a, b)| (a.to_string(), b.to_string())) else { return };
        let mut corpo = json!({ "shop": loja, "objectId": objeto });
        if let Some(m) = extra.as_object() {
            for (k, v) in m {
                corpo[k] = v.clone();
            }
        }
        if qual == "apply" {
            self.jogo.traducao.ultima = extra;
        }
        self.jogo.traducao.acao = Some((qual, motor().api("post", &format!("/local/translations/{qual}"), corpo)));
    }

    pub fn janela_da_traducao(&mut self, tela: &egui::Context) {
        if !self.jogo.traducao.aberta || !self.jogo.traducao.dados.is_object() {
            return;
        }
        let d = self.jogo.traducao.dados.clone();
        let j = self.jogo.traducao.trabalho.clone();
        let livre = self.jogo.traducao.acao.as_ref().is_none_or(|a| a.0 == "job");
        let pendente = j.is_object() && !["pronto", "cancelado"].contains(&t(&j["stage"]));
        let mut fazer: Option<(&'static str, Value)> = None;
        let mut abrir: Option<String> = None;
        let mut ver_downloads = false;
        let e = &mut self.jogo.traducao;
        let (mut escolhida, mut arquivo, mut notas) = (e.escolhida, e.arquivo, e.notas);
        let ultima = e.ultima.clone();
        let fora = janela_com_titulo(&mut self.kit, tela, "traducao", "Tradução para português", "", 572.0, |kit, ui, l| {
            let p = ui.painter().clone();
            if pendente {
                let o = d["options"].as_array().and_then(|l| l.iter().find(|o| o["id"] == j["id"])).cloned().unwrap_or(Value::Null);
                let de_novo = |extra: Value| {
                    let mut c = if ultima.is_object() { ultima.clone() } else { json!({}) };
                    c["id"] = j["id"].clone();
                    for (k, v) in extra.as_object().into_iter().flatten() {
                        c[k] = v.clone();
                    }
                    c
                };
                if trabalhando(&j) {
                    let linha = faixa(ui, l, 24.0);
                    escrever(&p, linha.min, Align2::LEFT_TOP, &andando(&j), negrito(13.5), TEXTO);
                    ui.add_space(8.0);
                    let trilho = faixa(ui, l, 6.0);
                    let q = j["progress"].as_f64().unwrap_or(0.0) as f32;
                    p.rect_filled(trilho, 3, branco(20));
                    if q > 0.0 {
                        p.rect_filled(trilho.with_max_x(trilho.left() + l * q.min(1.0)), 3, VERDE);
                    } else {
                        // Sem saber quanto falta: um pedaço que vai e volta.
                        let onde = ((ui.input(|i| i.time) as f32 / 1.4).fract() * 1.35 - 0.35) * l;
                        let pedaco = Rect::from_min_size(trilho.min + vec2(onde, 0.0), vec2(l * 0.35, 6.0));
                        p.with_clip_rect(trilho).rect_filled(pedaco, 3, VERDE);
                        ui.ctx().request_repaint();
                    }
                    ui.add_space(12.0);
                    if j["stage"] == "guardando" {
                        paragrafo(ui, l, "Esta tradução usa um instalador próprio. A cópia permite voltar ao original depois; só o que mudar fica guardado.");
                    }
                    if j["stage"] == "instalador" {
                        passos(ui, l, t(&j["folder"]));
                    }
                    if !["aplicando", "instalador"].contains(&t(&j["stage"])) && fila(kit, ui, l, &[("close", "Cancelar".into(), None, Estilo::Contorno, livre)]).is_some() {
                        fazer = Some(("close", json!({})));
                    }
                } else {
                    let mensagem = t(&j["message"]);
                    let feita = t(&o["supported"]);
                    let (nome, detalhe) = match t(&j["stage"]) {
                        "incompativel" => (
                            "Esta tradução é de outra versão do jogo",
                            [if feita.is_empty() { String::new() } else { format!("Ela foi feita para: {feita}.") }, mensagem.into(), "O jogo está como antes.".into()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" "),
                        ),
                        "so-instalador" => ("A Medusa não consegue aplicar esta sozinha", "Ela muda o jogo de um jeito que só o instalador original sabe fazer. O jogo está como antes. Se quiser, a Medusa guarda uma cópia do jogo e abre o instalador.".into()),
                        "escolher" => ("De qual loja é o seu jogo?", "Esta tradução tem um instalador para cada loja.".into()),
                        "sem-espaco" => ("Falta espaço para a cópia de segurança", "Sem a cópia, para voltar ao original será preciso reparar o jogo pela loja ou instalar de novo. Também dá para liberar espaço e tentar depois.".into()),
                        "pasta" => ("Esta tradução precisa ser copiada à mão", "Os arquivos já foram baixados. Siga as instruções da página no site.".into()),
                        "nada-mudou" => ("Nada mudou na pasta do jogo", if mensagem.is_empty() { "O instalador foi fechado antes do fim ou a tradução foi para outra pasta.".into() } else { mensagem.to_string() }),
                        _ => ("Não foi possível traduzir", mensagem.to_string()),
                    };
                    caixa(kit, ui, l, LARANJA, nome, &[detalhe], &[]);
                    let fase = t(&j["stage"]);
                    if fase == "nada-mudou" {
                        passos(ui, l, t(&j["folder"]));
                    }
                    if fase == "incompativel" {
                        observacoes(kit, ui, l, &o["notes"], &mut notas, true);
                    }
                    let mut acoes: Vec<(&'static str, String, Option<Icone>, Estilo, bool)> = Vec::new();
                    let instaladores: Vec<String> = j["installers"].as_array().map(|l| l.iter().map(|i| t(i).to_string()).collect()).unwrap_or_default();
                    match fase {
                        "escolher" => {
                            for i in &instaladores {
                                let limpo = i.trim_end_matches(".exe").trim_end_matches(".EXE");
                                let mut partes: Vec<&str> = limpo.rsplit(['/', '\\']).take(2).collect();
                                partes.reverse();
                                acoes.push(("instalador", partes.join(" · "), None, Estilo::Principal, livre));
                            }
                        }
                        "so-instalador" => acoes.push(("usar", "Abrir o instalador".into(), None, Estilo::Contorno, livre)),
                        "sem-espaco" => acoes.push(("sem-copia", "Continuar sem a cópia".into(), None, Estilo::Principal, livre)),
                        "pasta" => acoes.push(("pasta", "Abrir a pasta".into(), None, Estilo::Principal, true)),
                        "nada-mudou" => {
                            acoes.push(("verify", "Conferir de novo".into(), None, Estilo::Principal, livre));
                            acoes.push(("de-novo", "Abrir o instalador".into(), None, Estilo::Contorno, livre));
                        }
                        "erro" => acoes.push(("de-novo", "Tentar de novo".into(), None, Estilo::Contorno, livre)),
                        "incompativel" => {
                            if !t(&o["link"]).is_empty() {
                                acoes.push(("site", "Ver no site".into(), Some(Icone::Link), Estilo::Principal, true));
                            }
                            acoes.push(("forcar", "Aplicar mesmo assim".into(), None, Estilo::Contorno, livre));
                            acoes.push(("downloads", "Ver opções de download".into(), None, Estilo::Contorno, true));
                        }
                        _ => {}
                    }
                    acoes.push(("close", "Fechar".into(), None, Estilo::Contorno, livre));
                    let clicado = fila(kit, ui, l, &acoes);
                    match clicado.map(|c| c.1) {
                        Some("instalador") => fazer = Some(("apply", de_novo(json!({ "installer": instaladores[clicado.unwrap().0] })))),
                        Some("usar") => fazer = Some(("apply", de_novo(json!({ "useInstaller": true })))),
                        Some("sem-copia") => fazer = Some(("apply", de_novo(json!({ "withoutBackup": true })))),
                        Some("forcar") => fazer = Some(("apply", de_novo(json!({ "force": true })))),
                        Some("de-novo") => fazer = Some(("apply", de_novo(json!({})))),
                        Some("verify") => fazer = Some(("verify", json!({}))),
                        Some("close") => fazer = Some(("close", json!({}))),
                        Some("site") => abrir = Some(t(&o["link"]).to_string()),
                        Some("pasta") => abrir = Some(t(&j["folder"]).to_string()),
                        Some("downloads") => ver_downloads = true,
                        _ => {}
                    }
                }
            } else {
                let instalado = d["installed"] == true;
                let a = &d["applied"];
                if a.is_object() {
                    let (intacta, outra) = (a["intact"] == true, a["mismatch"] == true);
                    let nome = if !intacta { "A tradução saiu do jogo" } else if outra { "Esta tradução é de outra versão do jogo" } else { "Este jogo está traduzido" };
                    let quando = format!("aplicada em {}", dia(segundos(t(&a["appliedAt"]))));
                    let mut textos = vec![if intacta { [versao(&a["version"]), quando].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ") } else { "Uma atualização do jogo trouxe os arquivos originais de volta.".into() }];
                    if a["adapted"].is_object() && intacta {
                        let n = |c: &str| milhares(a["adapted"][c].as_u64().unwrap_or(0));
                        textos.push(format!("Adaptada para a sua versão do jogo: {} de {} frases em português. As outras ficaram como estavam.", n("done"), n("total")));
                    }
                    if outra {
                        textos.push("Os arquivos dela são de outra versão do jogo, que pode dar erro ao abrir. O melhor é voltar ao original.".into());
                    }
                    if a["undo"] != true {
                        textos.push("Ela foi aplicada sem cópia de segurança. Para voltar ao original, repare o jogo pela loja ou instale de novo.".into());
                    }
                    let mut acoes: Vec<(&str, Estilo, bool)> = Vec::new();
                    let atualiza = a["update"].is_string();
                    if atualiza || !intacta {
                        acoes.push((if atualiza { "Atualizar tradução" } else { "Traduzir de novo" }, Estilo::Principal, livre));
                    }
                    if a["undo"] == true {
                        acoes.push(("Voltar ao original", if outra { Estilo::Principal } else { Estilo::Contorno }, livre));
                    }
                    if let Some(i) = caixa(kit, ui, l, if outra { PERIGO } else { VERDE }, nome, &textos, &acoes) {
                        fazer = Some(if acoes[i].0 == "Voltar ao original" { ("remove", json!({})) } else { ("apply", json!({ "id": a["id"] })) });
                    }
                }
                let ja = d["already"].is_object();
                let opcoes: Vec<Value> = d["options"].as_array().map(|l| l.iter().filter(|o| o["id"] != a["id"]).cloned().collect()).unwrap_or_default();
                if ja {
                    let mut textos = vec![sinal(&d["already"])];
                    if !opcoes.is_empty() {
                        textos.push("Não é preciso fazer nada. Se quiser trocar pela tradução abaixo, a Medusa guarda uma cópia para voltar.".into());
                    }
                    caixa(kit, ui, l, VERDE, "Este jogo já está em português", &textos, &[]);
                }
                if let Some(o) = opcoes.get(escolhida.min(opcoes.len().saturating_sub(1))) {
                    if opcoes.len() > 1 {
                        for (i, x) in opcoes.iter().enumerate() {
                            let detalhe = [tipo(x), if x["language"] == "pt-PT" { "português de Portugal" } else { "" }].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
                            let cor = match t(&x["verdict"]) {
                                "talvez" => LARANJA,
                                "improvavel" => PERIGO,
                                _ => VERDE,
                            };
                            if opcao(ui, l, ("traducao", i), t(&x["game"]), &detalhe, veredito(x, instalado), cor, i == escolhida) {
                                escolhida = i;
                                arquivo = 0;
                                notas = None;
                            }
                        }
                        ui.add_space(8.0);
                    }
                    if !ja {
                        caixa(kit, ui, l, tom(o, instalado), veredito(o, instalado), &[explicacao_do_veredito(o, instalado)], &[]);
                    }
                    for (nome, valor) in [("Traduz", tipo(o)), ("Versão da tradução", t(&o["version"])), ("Feita para", t(&o["supported"])), ("Tamanho", t(&o["size"])), ("Créditos", t(&o["credits"]))] {
                        if valor.is_empty() {
                            continue;
                        }
                        let g = compor(&p, valor, corpo(13.5), TEXTO, l - 152.0, 6);
                        let linha = faixa(ui, l, g.size().y + 6.0);
                        escrever(&p, linha.min, Align2::LEFT_TOP, nome, corpo(13.5), TEXTO_FRACO);
                        p.galley(linha.min + vec2(152.0, 0.0), g, TEXTO);
                    }
                    ui.add_space(10.0);
                    let arquivos = o["files"].as_array().cloned().unwrap_or_default();
                    if arquivos.len() > 1 {
                        for (i, x) in arquivos.iter().enumerate() {
                            if opcao(ui, l, ("arquivo", i), t(&x["name"]), t(&x["team"]), "", VERDE, i == arquivo) {
                                arquivo = i;
                            }
                        }
                        ui.add_space(8.0);
                    }
                    observacoes(kit, ui, l, &o["notes"], &mut notas, !ja && tom(o, instalado) != VERDE);
                    let mut acoes: Vec<(&'static str, String, Option<Icone>, Estilo, bool)> = Vec::new();
                    let endereco = arquivos.get(arquivo.min(arquivos.len().saturating_sub(1))).map(|x| x["url"].clone());
                    if endereco.is_some() {
                        let texto = if !instalado { "Instale o jogo para traduzir" } else if ja { "Trocar por esta tradução" } else { "Traduzir para português" };
                        let estilo = if ja || o["verdict"] == "improvavel" { Estilo::Contorno } else { Estilo::Principal };
                        acoes.push(("aplicar", texto.into(), None, estilo, livre && instalado));
                    }
                    acoes.push(("site", "Ver no site".into(), Some(Icone::Link), Estilo::Contorno, true));
                    match fila(kit, ui, l, &acoes).map(|c| c.1) {
                        Some("aplicar") => fazer = Some(("apply", json!({ "id": o["id"], "file": endereco }))),
                        Some(_) => abrir = Some(t(&o["link"]).to_string()),
                        None => {}
                    }
                }
            }
            let linha = faixa(ui, l, 1.0);
            p.hline(linha.x_range(), linha.top(), Stroke::new(1.0, LINHA));
            ui.add_space(12.0);
            let g = compor(&p, "Traduções gratuitas, feitas por fãs e publicadas no Central de Traduções. A Medusa baixa do endereço do próprio site.", corpo(12.0), TEXTO_FRACO, l, 3);
            let linha = faixa(ui, l, g.size().y + 22.0);
            let y = linha.top() + g.size().y + 11.0;
            p.galley(linha.min, g, TEXTO_FRACO);
            let elo = Rect::from_min_size(pos2(linha.left(), y - 9.0), vec2(90.0, 18.0));
            let r = ui.interact(elo, ui.scope_id().with("apoiar"), Sense::click());
            escrever(&p, elo.left_center(), Align2::LEFT_CENTER, "Apoiar o site", corpo(12.0), if r.hovered() { VERDE_FORTE } else { VERDE });
            mao(&r, true);
            if r.clicked() {
                abrir = Some(t(&d["donationUrl"]).to_string());
            }
            false
        });
        let e = &mut self.jogo.traducao;
        (e.escolhida, e.arquivo, e.notas) = (escolhida, arquivo, notas);
        if let Some((qual, extra)) = fazer {
            self.pedir_traducao(qual, extra);
        }
        if let Some(onde) = abrir.filter(|o| !o.is_empty()) {
            let _ = crate::sistema::abrir(&onde);
        }
        if ver_downloads {
            self.jogo.traducao.aberta = false;
            self.jogo.ao_chegar = "baixar";
        }
        // Enquanto trabalha, um clique fora não fecha.
        if fora && !trabalhando(&j) {
            self.jogo.traducao.aberta = false;
        }
    }
}

fn paragrafo(ui: &mut Ui, l: f32, texto: &str) {
    let g = compor(ui.painter(), texto, corpo(13.5), TEXTO_SUAVE, l, 8);
    let q = faixa(ui, l, g.size().y + 16.0);
    ui.painter().galley(q.min, g, TEXTO_SUAVE);
}

/// O que fazer no instalador da tradução.
fn passos(ui: &mut Ui, l: f32, pasta: &str) {
    paragrafo(ui, l, "1. Quando o instalador perguntar onde está o jogo, escolha esta pasta:");
    let p = ui.painter().clone();
    let g = compor(&p, pasta, corpo(12.5), TEXTO, l - 20.0, 3);
    let q = faixa(ui, l, g.size().y + 16.0);
    p.rect_filled(q, 8, Color32::from_black_alpha(90));
    p.galley(q.min + vec2(10.0, 8.0), g, TEXTO);
    ui.add_space(10.0);
    paragrafo(ui, l, "2. Siga até o fim. A Medusa confere sozinha quando ele fechar.");
}

fn observacoes(kit: &mut Kit, ui: &mut Ui, l: f32, notas: &Value, aberto: &mut Option<bool>, de_inicio: bool) {
    let lista: Vec<&str> = notas.as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if lista.is_empty() {
        return;
    }
    let esta = aberto.unwrap_or(de_inicio);
    let p = ui.painter().clone();
    let linha = faixa(ui, l, 24.0);
    let r = ui.interact(linha, ui.scope_id().with("observacoes"), Sense::click());
    kit.icone(&p, if esta { Icone::Baixo } else { Icone::Direita }, linha.left_center() + vec2(7.0, 0.0), 13.0, TEXTO);
    escrever(&p, linha.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "Observações dos tradutores", corpo(13.5), TEXTO);
    mao(&r, true);
    if r.clicked() {
        *aberto = Some(!esta);
    }
    if esta {
        ui.add_space(6.0);
        for nota in lista {
            let g = compor(&p, nota, corpo(13.5), TEXTO_SUAVE, l - 18.0, 12);
            let q = faixa(ui, l, g.size().y + 4.0);
            p.circle_filled(q.min + vec2(7.0, 10.0), 2.5, TEXTO_SUAVE);
            p.galley(q.min + vec2(18.0, 0.0), g, TEXTO_SUAVE);
        }
    }
    ui.add_space(16.0);
}
