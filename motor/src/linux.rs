//! O quanto cada jogo funciona no Linux (libre/linux-support.json): o que a loja e o ProtonDB disseram.
//! Aqui ficam os dados e a decisão. Tradução de libre/linux-support.cjs.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use serde_json::{json, Value};

use crate::loja::numero;

/// Do pior para o melhor: a posição + 1 é a nota.
pub const NIVEIS: [&str; 6] = ["broken", "poor", "tweaks", "good", "great", "native"];
const POUCOS: u32 = 3;

fn nivel_da_medalha(medalha: &str) -> Option<&'static str> {
    Some(match medalha {
        "platinum" => "great",
        "gold" => "good",
        "silver" => "tweaks",
        "bronze" => "poor",
        "borked" => "broken",
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct DaLoja {
    t: f64,
    v: [u8; 3],
}

/// Medalha geral, recente e quantidade de relatos.
struct Relatos {
    t: f64,
    v: Option<(Option<Medalha>, Option<Medalha>, u32)>,
}

/// As medalhas são sempre as mesmas poucas palavras: cada uma fica guardada uma vez.
type Medalha = &'static str;

fn medalha(texto: &str) -> Medalha {
    static OUTRAS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    for m in ["platinum", "gold", "silver", "bronze", "borked", "pending", "native"] {
        if m == texto {
            return m;
        }
    }
    let mut outras = OUTRAS.lock().unwrap();
    if let Some(m) = outras.iter().find(|m| **m == texto) {
        return m;
    }
    // Cada palavra desconhecida ocupa espaço uma vez só; passar de algumas seria um arquivo estragado.
    if outras.len() >= 50 {
        return "";
    }
    outras.push(Box::leak(texto.to_string().into_boxed_str()));
    outras[outras.len() - 1]
}

/// O appid como número; os escritos de outro jeito ("007") ficam em texto.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Id {
    Numero(u32),
    Texto(Box<str>),
}

impl Id {
    fn de(id: &str) -> Id {
        numero(id).map_or_else(|| Id::Texto(id.into()), Id::Numero)
    }
    fn texto(&self) -> String {
        match self {
            Id::Numero(n) => n.to_string(),
            Id::Texto(t) => t.to_string(),
        }
    }
}

#[derive(Default)]
pub struct Linux {
    loja: HashMap<Id, DaLoja>,
    relatos: HashMap<Id, Relatos>,
    /// Os testes da Valve, como vieram.
    testes: HashMap<Id, (Box<str>, f64)>,
}

#[derive(Deserialize)]
struct Item<'a> {
    #[serde(borrow, default)]
    v: Option<&'a RawValue>,
    #[serde(default)]
    t: Option<f64>,
}

#[derive(Deserialize, Default)]
struct Guardado<'a> {
    #[serde(borrow, default)]
    store: Option<&'a RawValue>,
    #[serde(borrow, default)]
    reports: Option<&'a RawValue>,
    #[serde(borrow, default)]
    tests: Option<&'a RawValue>,
}

/// Passa por cada par de um objeto sem montar o objeto.
struct Cada<F>(F);

impl<'de, F: FnMut(&str, Item<'de>)> Visitor<'de> for Cada<F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("um objeto")
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut mapa: A) -> Result<(), A::Error> {
        while let Some((id, item)) = mapa.next_entry::<Cow<'de, str>, Item<'de>>()? {
            (self.0)(&id, item);
        }
        Ok(())
    }
}

fn cada<'a>(texto: Option<&'a RawValue>, f: impl FnMut(&str, Item<'a>)) {
    if let Some(texto) = texto {
        let _ = serde_json::Deserializer::from_str(texto.get()).deserialize_map(Cada(f));
    }
}

#[derive(Serialize)]
struct Saida<T> {
    v: T,
    t: i64,
}

impl Linux {
    pub fn abrir(caminho: &str) -> Linux {
        let mut linux = Linux::default();
        let Ok(texto) = std::fs::read_to_string(caminho) else { return linux };
        let Ok(dados) = serde_json::from_str::<Guardado>(&texto) else { return linux };
        cada(dados.store, |id, item| {
            let v: [f64; 3] = item.v.and_then(|v| serde_json::from_str(v.get()).ok()).unwrap_or_default();
            linux.por_loja(id, &v, item.t.unwrap_or(0.0));
        });
        cada(dados.reports, |id, item| {
            let v: Value = item.v.and_then(|v| serde_json::from_str(v.get()).ok()).unwrap_or(Value::Null);
            linux.por_relatos(id, &v, item.t.unwrap_or(0.0));
        });
        cada(dados.tests, |id, item| {
            linux.testes.insert(Id::de(id), (item.v.map_or("null", RawValue::get).into(), item.t.unwrap_or(0.0)));
        });
        linux.loja.shrink_to_fit();
        linux.relatos.shrink_to_fit();
        linux
    }

    pub fn por_loja(&mut self, id: &str, v: &[f64], t: f64) {
        let em = |i: usize| v.get(i).copied().unwrap_or(0.0) as u8;
        self.loja.insert(Id::de(id), DaLoja { v: [em(0), em(1), em(2)], t });
    }

    pub fn por_relatos(&mut self, id: &str, v: &Value, t: f64) {
        let texto = |i: usize| v[i].as_str().map(medalha);
        self.relatos.insert(Id::de(id), Relatos { v: v.is_array().then(|| (texto(0), texto(1), v[2].as_f64().unwrap_or(0.0) as u32)), t });
    }

    pub fn por_testes(&mut self, id: &str, v: String, t: f64) {
        self.testes.insert(Id::de(id), (v.into(), t));
    }

    /// (quando, valor em JSON) dos testes guardados.
    pub fn testes(&self, id: &str) -> Option<(f64, String)> {
        self.testes.get(&Id::de(id)).map(|(v, t)| (*t, v.to_string()))
    }

    pub fn faltam_na_loja(&self, ids: &[String], agora: f64, prazo: f64) -> Vec<String> {
        ids.iter().filter(|id| self.loja.get(&Id::de(id)).is_none_or(|e| agora - e.t > prazo)).cloned().collect()
    }

    /// Nos nativos o relato não muda o nível.
    pub fn faltam_relatos(&self, ids: &[String], agora: f64, prazo: f64) -> Vec<String> {
        ids.iter()
            .filter(|id| self.relatos.get(&Id::de(id)).is_none_or(|e| agora - e.t > prazo) && self.loja.get(&Id::de(id)).is_none_or(|e| e.v[0] == 0))
            .cloned()
            .collect()
    }

    fn decidir(&self, id: &str) -> Option<(&'static str, &'static str)> {
        let loja = self.loja.get(&Id::de(id)).map(|e| e.v).unwrap_or_default();
        if loja[0] != 0 {
            return Some(("native", "steam"));
        }
        let relatos = self.relatos.get(&Id::de(id)).and_then(|r| r.v.as_ref());
        let medalha = |m: &Option<Medalha>| m.and_then(nivel_da_medalha);
        let relatado = relatos.and_then(|(geral, recente, _)| medalha(recente).or_else(|| medalha(geral)));
        if let Some(nivel) = relatado.filter(|_| relatos.is_some_and(|r| r.2 >= POUCOS)) {
            return Some((nivel, "protondb"));
        }
        let [_, sistema, deck] = loja;
        if deck == 3 {
            return Some(("great", "valve"));
        }
        if sistema == 2 || deck == 2 {
            return Some(("good", "valve"));
        }
        if let Some(nivel) = relatado {
            return Some((nivel, "protondb"));
        }
        (sistema == 1).then_some(("broken", "valve"))
    }

    pub fn nota(&self, id: &str) -> u8 {
        self.decidir(id).map_or(0, |(nivel, _)| nota(nivel))
    }

    /// { level, source, reports, tier } ou nada.
    pub fn nivel(&self, id: &str) -> Option<Value> {
        let (nivel, fonte) = self.decidir(id)?;
        let relatos = self.relatos.get(&Id::de(id)).and_then(|r| r.v.as_ref());
        let quantos = relatos.map_or(0, |r| r.2);
        let medalha = relatos.and_then(|r| r.0).filter(|m| quantos >= POUCOS && nivel_da_medalha(m).is_some());
        Some(json!({ "level": nivel, "source": fonte, "reports": quantos, "tier": medalha }))
    }

    pub fn gravar(&self, caminho: &str) -> std::io::Result<()> {
        if let Some(pasta) = std::path::Path::new(caminho).parent() {
            std::fs::create_dir_all(pasta)?;
        }
        let mut ids: Vec<&Id> = self.loja.keys().collect();
        // A mesma ordem do JavaScript: números primeiro, do menor para o maior.
        let ordem = |a: &&Id, b: &&Id| match (a, b) {
            (Id::Numero(a), Id::Numero(b)) => a.cmp(b),
            (Id::Texto(a), Id::Texto(b)) => a.cmp(b),
            (Id::Numero(_), _) => std::cmp::Ordering::Less,
            _ => std::cmp::Ordering::Greater,
        };
        ids.sort_unstable_by(ordem);
        let mut texto = String::with_capacity(self.loja.len() * 44 + 1024);
        let mut lista = |nome: &str, itens: &mut dyn Iterator<Item = (String, String)>| {
            texto.push_str(nome);
            for (i, (id, valor)) in itens.enumerate() {
                if i > 0 {
                    texto.push(',');
                }
                texto.push_str(&serde_json::to_string(&id).unwrap());
                texto.push(':');
                texto.push_str(&valor);
            }
        };
        let em_json = |v: &dyn Fn() -> String| v();
        lista("{\"store\":{", &mut ids.iter().map(|id| (id.texto(), em_json(&|| serde_json::to_string(&Saida { v: self.loja[*id].v, t: self.loja[*id].t as i64 }).unwrap()))));
        let mut ids: Vec<&Id> = self.relatos.keys().collect();
        ids.sort_unstable_by(ordem);
        lista("},\"reports\":{", &mut ids.iter().map(|id| {
            let r = &self.relatos[*id];
            let v = r.v.as_ref().map(|(a, b, n)| json!([a, b, n]));
            (id.texto(), serde_json::to_string(&Saida { v, t: r.t as i64 }).unwrap())
        }));
        let mut ids: Vec<&Id> = self.testes.keys().collect();
        ids.sort_unstable_by(ordem);
        lista("},\"tests\":{", &mut ids.iter().map(|id| {
            let (v, t) = &self.testes[*id];
            (id.texto(), format!("{{\"v\":{v},\"t\":{}}}", *t as i64))
        }));
        texto.push_str("}}");
        std::fs::write(format!("{caminho}.tmp"), texto)?;
        crate::arquivo::renomear(std::path::Path::new(&format!("{caminho}.tmp")), std::path::Path::new(caminho))
    }
}

pub fn nota(nivel: &str) -> u8 {
    NIVEIS.iter().position(|n| *n == nivel).map_or(0, |i| i as u8 + 1)
}
