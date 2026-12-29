//! Nível e XP. Cada conquista vale pela raridade dela na Steam, e o valor fica gravado no livro quando é dado:
//! mudar a % depois, reinstalar ou sincronizar nunca dá XP duas vezes. As mesmas contas de libre/progression.cjs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use medusa_motor::catalogo::colador;
use medusa_motor::titulo::norma;
use serde_json::{json, Map, Value};

use super::banco;
use crate::motor::motor;

/// [% de jogadores, XP]
const PONTOS: [(f64, f64); 7] = [(100.0, 8.0), (50.0, 10.0), (25.0, 25.0), (10.0, 50.0), (3.0, 100.0), (1.0, 200.0), (0.1, 350.0)];
const FAIXAS: [(&str, &str, f64); 6] =
    [("comum", "Comum", 50.0), ("incomum", "Incomum", 25.0), ("rara", "Rara", 10.0), ("epica", "Épica", 3.0), ("lendaria", "Lendária", 1.0), ("mitica", "Mítica", 0.0)];
const SEM_DADOS: (&str, &str) = ("desconhecida", "Sem dados públicos");
const NEUTRO: f64 = 25.0;
const MAIOR_PLATINA: f64 = 4000.0;

/// `Number(x)` do JavaScript; o que falta não é número.
fn numero(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(t) if t.trim().is_empty() => Some(0.0),
        Value::String(t) => t.trim().parse().ok(),
        Value::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    }
    .filter(|n| n.is_finite())
}

fn arredondar(n: f64) -> f64 {
    (n + 0.5).floor()
}

fn inteiro(n: f64) -> Value {
    if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
}

pub fn xp_da_raridade(p: f64) -> f64 {
    let v = p.clamp(0.1, 100.0);
    for par in PONTOS.windows(2) {
        let ((p1, x1), (p2, x2)) = (par[0], par[1]);
        if v <= p1 && v >= p2 {
            let t = (p1.ln() - v.ln()) / (p1.ln() - p2.ln());
            return arredondar(x1 + t * (x2 - x1));
        }
    }
    PONTOS[6].1
}

pub fn faixa(p: Option<f64>) -> (&'static str, &'static str) {
    match p {
        None => SEM_DADOS,
        Some(p) => FAIXAS.iter().find(|f| p >= f.2).map_or(("mitica", "Mítica"), |f| (f.0, f.1)),
    }
}

fn para_o_proximo(nivel: i64) -> f64 {
    arredondar(100.0 + 75.0 * ((nivel - 1).max(0) as f64).powf(1.4))
}

fn nivel(total: f64) -> Map<String, Value> {
    let soma = total.max(0.0).floor();
    let (mut nivel, mut resto) = (1, soma);
    while nivel < 999 && resto >= para_o_proximo(nivel) {
        resto -= para_o_proximo(nivel);
        nivel += 1;
    }
    let (falta, comeco) = (para_o_proximo(nivel), soma - resto);
    let mut m = Map::new();
    m.insert("level".into(), json!(nivel));
    for (nome, n) in [("xpInLevel", resto), ("xpForNext", falta), ("total", soma), ("levelStart", comeco), ("nextLevelAt", comeco + falta)] {
        m.insert(nome.into(), inteiro(n));
    }
    m
}

fn do_meio(mut lista: Vec<f64>) -> Option<f64> {
    lista.sort_by(f64::total_cmp);
    let m = lista.len() / 2;
    match lista.len() {
        0 => None,
        n if n % 2 == 1 => Some(lista[m]),
        _ => Some((lista[m - 1] + lista[m]) / 2.0),
    }
}

/// Nomes de conquista não diferenciam maiúsculas.
pub fn nome_unico(nome: &str) -> String {
    nome.trim().to_uppercase()
}

// ---- o livro ----

/// O que já foi dado: `awards` (jogo|conquista), `plat` (jogo) e `games` (jogo e título).
#[derive(Clone)]
pub struct Livro(pub Value);

pub struct Ganhos {
    /// (nome, xp, faixa, %, quando)
    pub conquistas: Vec<Value>,
    pub platina: Option<(f64, usize)>,
}

fn t(v: &Value) -> f64 {
    v["t"].as_f64().unwrap_or(0.0)
}

fn identidade(jogos: &Value, jogo: &str) -> String {
    // O mesmo jogo pode ter chaves diferentes (removido e adicionado de novo, da loja e pelo .exe).
    let titulo = jogos[jogo].as_str().unwrap_or("").replace(['™', '®', '©'], "");
    let titulo = norma(&titulo, false).replace(' ', "");
    if titulo.is_empty() { format!("k:{jogo}") } else { format!("t:{titulo}") }
}

/// Consulta rápida ao livro: identidade do jogo + conquista → registro.
pub struct Consulta<'a> {
    livro: &'a Value,
    identidades: HashMap<&'a str, String>,
    dados: HashMap<(String, String), &'a Value>,
}

impl<'a> Consulta<'a> {
    pub fn nova(livro: &'a Livro) -> Consulta<'a> {
        let livro = &livro.0;
        let mut c = Consulta { livro, identidades: HashMap::new(), dados: HashMap::new() };
        for (chave, premio) in livro["awards"].as_object().into_iter().flatten() {
            let jogo = premio["g"].as_str().unwrap_or("");
            let id = c.identidades.entry(jogo).or_insert_with(|| identidade(&livro["games"], jogo)).clone();
            let nome = chave.split_once('|').map_or(chave.as_str(), |(_, n)| n);
            c.dados.entry((id, nome_unico(nome))).or_insert(premio);
        }
        c
    }

    /// O XP já dado por esta conquista, por qualquer chave do mesmo jogo.
    pub fn dado(&self, jogo: &str, nome: &str) -> Option<f64> {
        let proprio = &self.livro["awards"][format!("{jogo}|{}", nome_unico(nome))];
        let premio = if proprio.is_object() { proprio } else { self.dados.get(&(identidade(&self.livro["games"], jogo), nome_unico(nome)))? };
        premio["x"].as_f64()
    }
}

/// As % conhecidas do jogo.
fn conhecidas(esquema: &[Value]) -> Vec<f64> {
    // Como no JavaScript: `null` conta como 0, o que falta não conta.
    esquema.iter().filter_map(|i| i.get("percent")).filter_map(porcento).collect()
}

fn porcento(v: &Value) -> Option<f64> {
    if v.is_null() { Some(0.0) } else { numero(v).filter(|p| *p >= 0.0) }
}

/// Quanto cada conquista vai render, e se é estimativa.
pub struct Previsao<'a> {
    por_nome: HashMap<String, &'a Value>,
    meio: Option<f64>,
}

impl<'a> Previsao<'a> {
    pub fn nova(esquema: &'a [Value]) -> Previsao<'a> {
        let mut por_nome = HashMap::new();
        for item in esquema {
            por_nome.entry(nome_unico(item["name"].as_str().unwrap_or(""))).or_insert(item);
        }
        Previsao { por_nome, meio: do_meio(conhecidas(esquema)) }
    }

    pub fn xp(&self, nome: &str) -> (f64, bool) {
        match self.por_nome.get(&nome_unico(nome)).and_then(|i| i.get("percent")).and_then(porcento) {
            Some(p) => (xp_da_raridade(p), false),
            None => (self.meio.map_or(NEUTRO, xp_da_raridade), true),
        }
    }
}

impl Livro {
    pub fn vazio() -> Livro {
        Livro(json!({ "v": 1, "awards": {}, "plat": {}, "games": {}, "updatedAt": 0 }))
    }

    /// Só o que tem o formato certo.
    pub fn de(valor: &Value) -> Livro {
        let mut livro = Livro::vazio();
        let itens = |c: &str| valor[c].as_object().cloned().unwrap_or_default();
        livro.0["awards"] = Value::Object(itens("awards").into_iter().filter(|(_, p)| p["x"].is_number() && p["g"].is_string()).collect());
        livro.0["plat"] = Value::Object(itens("plat").into_iter().filter(|(_, p)| p["x"].is_number()).collect());
        livro.0["games"] = Value::Object(itens("games").into_iter().filter_map(|(c, v)| Some((c, json!(v.as_str()?.chars().take(200).collect::<String>())))).collect());
        livro.0["updatedAt"] = inteiro(numero(&valor["updatedAt"]).unwrap_or(0.0));
        livro
    }

    fn unicos(&self, qual: &str) -> Vec<(&String, &Value)> {
        let mut lista: Vec<_> = self.0[qual].as_object().into_iter().flatten().collect();
        lista.sort_by(|a, b| t(a.1).total_cmp(&t(b.1)).then_with(|| if qual == "awards" { colador().compare(a.0, b.0) } else { std::cmp::Ordering::Equal }));
        let mut identidades: HashMap<&str, String> = HashMap::new();
        let mut vistos = HashSet::new();
        lista.retain(|(chave, item)| {
            let (jogo, nome) = match qual {
                "awards" => (item["g"].as_str().unwrap_or(""), nome_unico(chave.split_once('|').map_or(chave.as_str(), |(_, n)| n))),
                _ => (chave.as_str(), String::new()),
            };
            let id = identidades.entry(jogo).or_insert_with(|| identidade(&self.0["games"], jogo)).clone();
            vistos.insert((id, nome))
        });
        lista
    }

    pub fn resumo(&self) -> Value {
        let premios = self.unicos("awards");
        let mut platinas = self.unicos("plat");
        let soma = |lista: &[(&String, &Value)]| lista.iter().map(|(_, p)| p["x"].as_f64().unwrap_or(0.0)).sum::<f64>();
        let (xp, xp_platina) = (soma(&premios), soma(&platinas));
        let mut faixas: Map<String, Value> = FAIXAS.iter().map(|f| f.0).chain([SEM_DADOS.0]).map(|f| (f.to_string(), json!(0))).collect();
        for (_, p) in &premios {
            let f = p["r"].as_str().unwrap_or("undefined").to_string();
            let n = faixas.get(&f).and_then(Value::as_i64).unwrap_or(0);
            faixas.insert(f, json!(n + 1));
        }
        platinas.sort_by(|a, b| t(b.1).total_cmp(&t(a.1)));
        let mut m = nivel(xp + xp_platina);
        let todos = self.0["awards"].as_object().map_or(0, Map::len);
        m.insert("achievementXp".into(), inteiro(xp));
        m.insert("platinumXp".into(), inteiro(xp_platina));
        m.insert("duplicatesIgnored".into(), json!(todos - premios.len()));
        m.insert("achievements".into(), json!(premios.len()));
        m.insert("platinums".into(), json!(platinas.len()));
        let jogos = platinas.iter().map(|(c, p)| json!({ "key": c, "title": self.0["games"][c.as_str()].as_str().unwrap_or(c), "xp": p["x"], "count": p["n"], "at": p["t"] }));
        m.insert("platinumGames".into(), jogos.collect());
        m.insert("tiers".into(), Value::Object(faixas));
        Value::Object(m)
    }

    /// Dá o XP que falta para um jogo.
    pub fn avaliar(&mut self, jogo: &str, titulo: &str, esquema: &[Value], feitas: &[Value], agora: i64) -> Ganhos {
        let mut definicoes: Vec<(String, &Value)> = Vec::new();
        let mut posicao: HashMap<String, usize> = HashMap::new();
        for item in esquema {
            let nome = nome_unico(item["name"].as_str().unwrap_or(""));
            // Repetida, vale a última, no lugar da primeira.
            match posicao.get(&nome) {
                Some(i) => definicoes[*i].1 = item,
                None => {
                    posicao.insert(nome.clone(), definicoes.len());
                    definicoes.push((nome, item));
                }
            }
        }
        let meio = do_meio(conhecidas(esquema));
        if !titulo.is_empty() {
            self.0["games"][jogo] = json!(titulo.chars().take(200).collect::<String>());
        }
        let mut novos: Vec<(String, Value)> = Vec::new();
        let mut conquistas = Vec::new();
        let mut agora_dadas = HashSet::new();
        let consulta = Consulta::nova(self);
        for item in feitas {
            let nome = item["name"].as_str().unwrap_or("").trim();
            if nome.is_empty() || consulta.dado(jogo, nome).is_some() || !agora_dadas.insert(nome_unico(nome)) {
                continue;
            }
            let propria = posicao.get(&nome_unico(nome)).and_then(|i| definicoes[*i].1.get("percent")).and_then(porcento);
            let xp = propria.or(meio).map_or(NEUTRO, xp_da_raridade);
            let (faixa, rotulo) = faixa(propria);
            let quando = numero(&item["unlockTime"]).filter(|q| *q != 0.0).map_or(json!(agora), inteiro);
            let p = propria.map_or(Value::Null, |p| inteiro(arredondar(p * 10.0) / 10.0));
            novos.push((format!("{jogo}|{}", nome_unico(nome)), json!({ "x": inteiro(xp), "r": faixa, "p": p, "t": quando, "g": jogo })));
            conquistas.push(json!({ "name": nome, "xp": inteiro(xp), "tier": { "id": faixa, "label": rotulo }, "percent": propria, "unlockTime": quando }));
        }
        drop(consulta);
        for (chave, premio) in novos {
            self.0["awards"][chave] = premio;
        }

        let minha = identidade(&self.0["games"], jogo);
        let ja_platinou = self.0["plat"].as_object().is_some_and(|p| p.keys().any(|c| c == jogo || identidade(&self.0["games"], c) == minha));
        let feitas: HashSet<String> = feitas.iter().map(|i| nome_unico(i["name"].as_str().unwrap_or(""))).collect();
        let mut platina = None;
        if !definicoes.is_empty() && !ja_platinou && definicoes.iter().all(|(n, _)| feitas.contains(n)) {
            let consulta = Consulta::nova(self);
            let soma: f64 = definicoes.iter().map(|(n, _)| consulta.dado(jogo, n).unwrap_or(0.0)).sum();
            let quantas = definicoes.len();
            let xp = arredondar(100.0 + 0.4 * soma + 3.0 * quantas as f64).min(MAIOR_PLATINA);
            self.0["plat"][jogo] = json!({ "x": inteiro(xp), "n": quantas, "t": agora });
            platina = Some((xp, quantas));
        }
        if !conquistas.is_empty() || platina.is_some() {
            self.0["updatedAt"] = json!(agora);
        }
        Ganhos { conquistas, platina }
    }

    /// Junta com o livro que veio do Google Drive: (o daqui ganhou algo, falta algo no Drive).
    pub fn juntar(&mut self, de_la: &Value, agora: i64) -> (bool, bool) {
        let la = Livro::de(de_la);
        let mut ganhou = false;
        let mut falta = false;
        for qual in ["awards", "plat", "games"] {
            for (chave, item) in la.0[qual].as_object().into_iter().flatten() {
                if self.0[qual].get(chave).is_none() {
                    self.0[qual][chave.as_str()] = item.clone();
                    ganhou |= qual != "games";
                }
            }
            falta |= qual != "games" && self.0[qual].as_object().is_some_and(|m| m.keys().any(|c| la.0[qual].get(c).is_none()));
        }
        if ganhou {
            let maior = [self.0["updatedAt"].as_i64(), la.0["updatedAt"].as_i64(), Some(agora)].into_iter().flatten().max();
            self.0["updatedAt"] = json!(maior);
        }
        (ganhou, falta)
    }
}

// ---- o arquivo ----

/// Uma atualização por vez.
static VEZ: Mutex<()> = Mutex::new(());

fn arquivo() -> PathBuf {
    motor().pastas.dados.join("libre/progressao.json")
}

pub fn ler() -> Livro {
    let lido = std::fs::read_to_string(arquivo()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    lido.map_or_else(Livro::vazio, |v| Livro::de(&v))
}

/// Lê, muda e, se `mudar` disser que sim, grava.
pub fn com_o_livro<T>(mudar: impl FnOnce(&mut Livro) -> (bool, T)) -> T {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut livro = ler();
    let (gravar, saida) = mudar(&mut livro);
    if gravar {
        if let Err(e) = super::util::gravar_arquivo(&arquivo(), livro.0.to_string().as_bytes()) {
            crate::motor::registrar(&format!("livro de XP não gravado: {e}"));
        }
    }
    saida
}

pub fn resumo() -> Value {
    ler().resumo()
}

/// Dá o XP de tudo que já foi desbloqueado, sem avisar ninguém. Devolve quantos registros novos.
pub fn sincronizar_tudo() -> usize {
    let agora = super::util::agora_ms();
    com_o_livro(|livro| {
        let mut novos = 0;
        for (chave, dele) in banco::todos("gameAchievements") {
            let vazio = Vec::new();
            let feitas = dele["unlockedAchievements"].as_array().unwrap_or(&vazio);
            if feitas.is_empty() {
                continue;
            }
            let titulo = banco::pegar(banco::JOGOS, &chave)["title"].as_str().unwrap_or("").to_string();
            let g = livro.avaliar(&chave, &titulo, dele["achievements"].as_array().unwrap_or(&vazio), feitas, agora);
            novos += g.conquistas.len() + g.platina.is_some() as usize;
        }
        (novos > 0, novos)
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contas_do_xp() {
        assert_eq!([100.0, 50.0, 25.0, 10.0, 3.0, 1.0, 0.1, 0.0].map(xp_da_raridade), [8.0, 10.0, 25.0, 50.0, 100.0, 200.0, 350.0, 350.0]);
        assert_eq!(faixa(Some(49.9)).0, "incomum");
        assert_eq!(faixa(None).0, "desconhecida");
        let n = nivel(277.0);
        assert_eq!((n["level"].clone(), n["xpInLevel"].clone()), (json!(3), json!(2)));
    }

    #[test]
    fn nunca_da_duas_vezes() {
        let mut livro = Livro::vazio();
        let esquema = [json!({ "name": "A", "percent": 25 }), json!({ "name": "B" })];
        let g = livro.avaliar("steam:1", "Jogo™ Dois", &esquema, &[json!({ "name": "a", "unlockTime": 5 })], 9);
        assert_eq!((g.conquistas.len(), g.platina), (1, None));
        assert_eq!(livro.0["awards"]["steam:1|A"], json!({ "x": 25, "r": "incomum", "p": 25, "t": 5, "g": "steam:1" }));
        // O mesmo jogo por outra chave: só a que faltava, com a mediana, e a platina.
        let g = livro.avaliar("custom:x", "jogo dois", &esquema, &[json!({ "name": "A" }), json!({ "name": "B" })], 10);
        assert_eq!(g.conquistas.len(), 1);
        assert_eq!(g.platina, Some((126.0, 2)));
        let r = livro.resumo();
        assert_eq!((r["achievements"].clone(), r["total"].clone(), r["platinums"].clone()), (json!(2), json!(176), json!(1)));
        assert_eq!(livro.avaliar("steam:1", "Jogo Dois", &esquema, &[json!({ "name": "A" }), json!({ "name": "B" })], 11).conquistas.len(), 0);
    }

    #[test]
    fn junta_com_o_drive() {
        let mut livro = Livro::vazio();
        livro.avaliar("steam:1", "Um", &[], &[json!({ "name": "A" })], 1);
        let mut outro = Livro::vazio();
        outro.avaliar("steam:2", "Dois", &[], &[json!({ "name": "B" })], 2);
        assert_eq!(livro.juntar(&outro.0, 3), (true, true));
        assert_eq!(livro.juntar(&outro.0, 4), (false, true));
        assert_eq!(livro.resumo()["achievements"], 2);
    }
}
