//! Fichas da loja Steam (libre/steam-assets.json): imagens, nome, análises, etiquetas de cada jogo, e os títulos já
//! procurados na loja. O arquivo é o mesmo da Medusa de sempre.
//!
//! Na memória fica só o que a busca e as sugestões olham em todos os jogos. O resto (endereços das imagens, descrição)
//! é lido do disco quando alguém abre o jogo.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, RwLock};

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

use crate::arquivo::{posicao, Arquivo};

/// O que se sabe de um jogo sem abrir o disco.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Ficha {
    /// Vazio: a loja não informou.
    pub nome: Box<str>,
    /// (etiqueta, peso), na ordem da loja.
    pub etiquetas: Box<[(u32, f32)]>,
    pub tipo: Option<i32>,
    pub analises: Option<Analises>,
    /// Segundos; 0: sem data.
    pub lancamento: i64,
    pub adulto: bool,
    pub conquistas: bool,
    /// Nenhum modo informado, ou "um jogador".
    pub sozinho: bool,
    pub com_descricao: bool,
    pub franquia: Option<Box<str>>,
    /// Alguma imagem larga, e a grande.
    pub com_arte: bool,
    pub com_heroi: bool,
    /// Ficha no formato atual: só elas valem como metadados.
    pub atual: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Analises {
    pub quantas: f64,
    pub positivas: f64,
}

#[derive(Clone, Copy)]
enum Onde {
    Disco(u32, u32),
    Memoria(u32),
}

struct Entrada {
    onde: Onde,
    /// Milissegundos.
    quando: f64,
    faltou: bool,
    /// Número do idioma em `idiomas` + 1; 0: sem idioma.
    idioma: u16,
    versao: i32,
    campos: i32,
    ficha: Option<Box<Ficha>>,
}

#[derive(Default)]
pub struct Loja {
    disco: Option<Arquivo>,
    /// Entradas que mudaram desde a última gravação.
    novas: Vec<Box<str>>,
    mudancas: u64,
    jogos: HashMap<u32, Entrada>,
    /// Títulos procurados ("n5:nome") e outras chaves que não são número, na ordem em que entraram.
    textos: Vec<(Box<str>, Onde, bool, f64)>,
    texto_em: HashMap<Box<str>, u32>,
    idiomas: Vec<Box<str>>,
    /// Título normalizado → appid.
    pub apelidos: HashMap<Box<str>, Box<str>>,
}

/// Um texto do qual só interessa se está preenchido.
#[derive(Default)]
struct Cheio(bool);

impl<'de> Deserialize<'de> for Cheio {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Cheio;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("texto ou nada")
            }
            fn visit_str<E>(self, t: &str) -> Result<Cheio, E> {
                Ok(Cheio(!t.is_empty()))
            }
            fn visit_unit<E>(self) -> Result<Cheio, E> {
                Ok(Cheio(false))
            }
        }
        d.deserialize_any(V)
    }
}

/// Uma lista de números da qual só interessa se está vazia e se tem um certo número.
#[derive(Default)]
struct Tem<const N: u32> {
    vazia: bool,
    tem: bool,
}

impl<'de, const N: u32> Deserialize<'de> for Tem<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<const N: u32>;
        impl<'de, const N: u32> Visitor<'de> for V<N> {
            type Value = Tem<N>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("lista de números")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Tem<N>, A::Error> {
                let mut r = Tem { vazia: true, tem: false };
                while let Some(x) = s.next_element::<f64>()? {
                    r.vazia = false;
                    r.tem |= x == N as f64;
                }
                Ok(r)
            }
            fn visit_unit<E>(self) -> Result<Tem<N>, E> {
                Ok(Tem { vazia: true, tem: false })
            }
        }
        d.deserialize_any(V::<N>)
    }
}

/// [[etiqueta, peso], …]
#[derive(Default)]
struct Etiquetas(Box<[(u32, f32)]>);

impl<'de> Deserialize<'de> for Etiquetas {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Etiquetas;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("lista de etiquetas")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Etiquetas, A::Error> {
                // Quase sempre são 12: monta fora e guarda do tamanho certo.
                let (mut junto, mut n, mut resto) = ([(0u32, 0f32); 32], 0, Vec::new());
                while let Some((e, p)) = s.next_element::<(f64, Option<f64>)>()? {
                    let x = (e as u32, p.unwrap_or(0.0) as f32);
                    if n < junto.len() {
                        junto[n] = x;
                        n += 1;
                    } else {
                        resto.push(x);
                    }
                }
                Ok(Etiquetas(if resto.is_empty() { junto[..n].into() } else { [&junto[..], &resto].concat().into() }))
            }
            fn visit_unit<E>(self) -> Result<Etiquetas, E> {
                Ok(Etiquetas::default())
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Deserialize)]
struct Lida<'a> {
    #[serde(default)]
    miss: Option<bool>,
    #[serde(default)]
    t: Option<f64>,
    #[serde(default)]
    v: Option<f64>,
    #[serde(borrow, default)]
    lang: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    appid: Option<&'a RawValue>,
    #[serde(default)]
    hero: Cheio,
    #[serde(default)]
    capsule: Cheio,
    #[serde(default)]
    cover: Cheio,
    #[serde(default)]
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(default, rename = "type")]
    tipo: Option<f64>,
    #[serde(default)]
    name: Option<Box<str>>,
    #[serde(default)]
    tags: Etiquetas,
    #[serde(default)]
    features: Tem<CONQUISTAS>,
    #[serde(default = "ninguem")]
    players: Tem<UM_JOGADOR>,
    #[serde(default)]
    reviews: Option<Notas>,
    #[serde(default)]
    release: Option<f64>,
    #[serde(default)]
    adult: Option<bool>,
    #[serde(default)]
    desc: Cheio,
    #[serde(default)]
    franchise: Option<Box<str>>,
    #[serde(default)]
    fv: Option<f64>,
}

fn ninguem() -> Tem<UM_JOGADOR> {
    Tem { vazia: true, tem: false }
}

#[derive(Deserialize)]
struct Notas {
    #[serde(default)]
    count: Option<f64>,
    #[serde(default)]
    percent: Option<f64>,
}

/// Número de um appid escrito do jeito normal ("883710").
pub fn numero(id: &str) -> Option<u32> {
    if id.is_empty() || (id.len() > 1 && id.starts_with('0')) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse().ok()
}

pub fn so_digitos(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

const CONQUISTAS: u32 = 22;
const UM_JOGADOR: u32 = 2;

impl Meta {
    fn ficha(self, atual: bool, com_heroi: bool, com_arte: bool) -> Ficha {
        Ficha {
            nome: self.name.unwrap_or_default(),
            etiquetas: self.tags.0,
            tipo: self.tipo.map(|t| t as i32),
            analises: self.reviews.map(|r| Analises { quantas: r.count.unwrap_or(0.0), positivas: r.percent.unwrap_or(0.0) }),
            lancamento: self.release.unwrap_or(0.0) as i64,
            adulto: self.adult.unwrap_or(false),
            conquistas: self.features.tem,
            sozinho: self.players.vazia || self.players.tem,
            com_descricao: self.desc.0,
            franquia: self.franchise.filter(|f| !f.is_empty()),
            com_arte,
            com_heroi,
            atual,
        }
    }
}

/// Anda pelo objeto grande sem montar nada além do que interessa.
struct Leitor<'a> {
    loja: &'a mut Loja,
    todo: &'a [u8],
}

impl<'de> Visitor<'de> for Leitor<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("um objeto com as fichas da loja")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut mapa: A) -> Result<(), A::Error> {
        while let Some((chave, valor)) = mapa.next_entry::<String, &'de RawValue>()? {
            let onde = Onde::Disco(posicao(self.todo, valor.get()), valor.get().len() as u32);
            self.loja.por(&chave, valor.get(), onde);
        }
        Ok(())
    }
}

impl Loja {
    pub fn abrir(caminho: &str) -> Loja {
        let mut loja = Loja::default();
        if let Ok((arquivo, texto)) = Arquivo::abrir(caminho) {
            // Um arquivo cortado no meio não entra pela metade.
            if serde_json::from_slice::<serde::de::IgnoredAny>(&texto).is_ok() {
                let mut leitor = serde_json::Deserializer::from_slice(&texto);
                if leitor.deserialize_map(Leitor { loja: &mut loja, todo: &texto }).is_ok() {
                    loja.disco = Some(arquivo);
                } else {
                    loja = Loja::default();
                }
            }
        }
        loja.jogos.shrink_to_fit();
        loja.textos.shrink_to_fit();
        loja
    }

    fn idioma(&mut self, nome: Option<Cow<str>>) -> u16 {
        let Some(nome) = nome.filter(|n| !n.is_empty()) else { return 0 };
        if let Some(i) = self.idiomas.iter().position(|i| **i == *nome) {
            return i as u16 + 1;
        }
        self.idiomas.push(nome.into_owned().into());
        self.idiomas.len() as u16
    }

    fn por(&mut self, chave: &str, texto: &str, onde: Onde) {
        let Ok(lida) = serde_json::from_str::<Lida>(texto) else { return };
        let faltou = lida.miss.unwrap_or(false);
        let quando = lida.t.unwrap_or(0.0);
        if let Some(id) = numero(chave) {
            let idioma = self.idioma(lida.lang);
            let versao = lida.v.unwrap_or(0.0) as i32;
            let campos = lida.meta.as_ref().and_then(|m| m.fv).unwrap_or(0.0) as i32;
            let (heroi, arte) = (lida.hero.0, lida.hero.0 || lida.capsule.0 || lida.cover.0);
            let ficha = match lida.meta {
                Some(meta) => Some(Box::new(meta.ficha(versao == 2, heroi, arte))),
                None if arte => Some(Box::new(Ficha { com_arte: arte, com_heroi: heroi, ..Default::default() })),
                None => None,
            };
            self.jogos.insert(id, Entrada { onde, quando, faltou, idioma, versao, campos, ficha });
            return;
        }
        if let Some(nome) = ["n2:", "n3:", "n5:"].iter().find_map(|p| chave.strip_prefix(p)) {
            if let Some(id) = lida.appid.map(|a| a.get().trim_matches('"')).filter(|a| !matches!(*a, "" | "null" | "0" | "false")) {
                self.apelidos.insert(nome.into(), id.into());
            }
        }
        match self.texto_em.get(chave) {
            Some(i) => {
                let item = &mut self.textos[*i as usize];
                (item.1, item.2, item.3) = (onde, faltou, quando);
            }
            None => {
                self.texto_em.insert(chave.into(), self.textos.len() as u32);
                self.textos.push((chave.into(), onde, faltou, quando));
            }
        }
    }

    pub fn guardar(&mut self, chave: &str, texto: String) {
        self.mudancas += 1;
        self.novas.push(texto.clone().into());
        self.por(chave, &texto, Onde::Memoria(self.novas.len() as u32 - 1));
    }

    fn texto(&self, onde: Onde) -> Option<String> {
        match onde {
            Onde::Memoria(i) => Some(self.novas[i as usize].to_string()),
            Onde::Disco(inicio, tamanho) => self.disco.as_ref()?.ler(inicio, tamanho),
        }
    }

    /// A entrada inteira, em JSON.
    pub fn entrada(&self, chave: &str) -> Option<String> {
        let onde = match numero(chave) {
            Some(id) => self.jogos.get(&id)?.onde,
            None => self.textos[*self.texto_em.get(chave)? as usize].1,
        };
        self.texto(onde)
    }

    /// A ficha, só quando está no formato atual (as outras ainda vão ser buscadas de novo).
    pub fn ficha(&self, id: u32) -> Option<&Ficha> {
        self.jogos.get(&id).filter(|e| !e.faltou)?.ficha.as_deref().filter(|f| f.atual)
    }

    pub fn arte(&self, id: u32) -> Option<&Ficha> {
        self.jogos.get(&id).filter(|e| !e.faltou)?.ficha.as_deref()
    }

    pub fn faltou(&self, chave: &str) -> bool {
        match numero(chave) {
            Some(id) => self.jogos.get(&id).is_some_and(|e| e.faltou),
            None => self.texto_em.get(chave).is_some_and(|i| self.textos[*i as usize].2),
        }
    }

    /// Dos pedidos: os que faltam buscar e os que envelheceram.
    pub fn conferir(&self, ids: &[String], idioma: &str, agora: f64, formato: i32, campos: i32, prazo: f64, prazo_falta: f64) -> (Vec<String>, Vec<String>) {
        let certo = self.idiomas.iter().position(|i| **i == *idioma).map(|i| i as u16 + 1);
        let (mut faltam, mut velhos) = (Vec::new(), Vec::new());
        for id in ids {
            match numero(id).and_then(|n| self.jogos.get(&n)) {
                None => faltam.push(id.clone()),
                Some(e) if e.faltou => {
                    if agora - e.quando > prazo_falta {
                        faltam.push(id.clone());
                    }
                }
                Some(e) => {
                    let outro = !idioma.is_empty() && e.idioma != 0 && Some(e.idioma) != certo;
                    if outro || e.versao != formato || e.campos != campos || agora - e.quando > prazo {
                        velhos.push(id.clone());
                    }
                }
            }
        }
        (faltam, velhos)
    }

    /// Escreve tudo num arquivo novo. Devolve onde cada entrada ficou, na ordem de `ordem()`.
    fn escrever(&self, provisorio: &str) -> std::io::Result<Vec<Onde>> {
        use std::io::Write;
        let mut saida = std::io::BufWriter::with_capacity(1 << 18, std::fs::File::create(provisorio)?);
        let ids = self.ordem();
        let mut lugares: Vec<Onde> = Vec::with_capacity(ids.len() + self.textos.len());
        saida.write_all(b"{")?;
        let mut em = 1u32;
        let entradas = ids.iter().map(|id| (id.to_string(), self.jogos[id].onde)).chain(self.textos.iter().map(|t| (t.0.to_string(), t.1)));
        for (i, (chave, onde)) in entradas.enumerate() {
            let texto = self.texto(onde).ok_or_else(|| std::io::Error::other("entrada ilegível"))?;
            let chave = format!("{}{}:", if i > 0 { "," } else { "" }, serde_json::to_string(&chave)?);
            saida.write_all(chave.as_bytes())?;
            saida.write_all(texto.as_bytes())?;
            em += chave.len() as u32;
            lugares.push(Onde::Disco(em, texto.len() as u32));
            em += texto.len() as u32;
        }
        saida.write_all(b"}")?;
        saida.into_inner().map_err(|e| e.into_error())?;
        Ok(lugares)
    }

    /// A mesma ordem do JavaScript: números primeiro, do menor para o maior.
    fn ordem(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.jogos.keys().copied().collect();
        ids.sort_unstable();
        ids
    }
}

/// Grava tudo no lugar do arquivo antigo e passa a ler do novo. Durante a escrita, as consultas continuam.
pub fn gravar(loja: &LojaViva, caminho: &str) -> std::io::Result<()> {
    static UMA_POR_VEZ: Mutex<()> = Mutex::new(());
    let _vez = UMA_POR_VEZ.lock().unwrap();
    if let Some(pasta) = std::path::Path::new(caminho).parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let provisorio = format!("{caminho}.tmp");
    let (lugares, mudancas) = {
        let loja = loja.read().unwrap();
        (loja.escrever(&provisorio)?, loja.mudancas)
    };
    let (arquivo, _) = Arquivo::reabrir(&provisorio)?;
    crate::arquivo::renomear(std::path::Path::new(&provisorio), std::path::Path::new(caminho))?;
    let mut loja = loja.write().unwrap();
    // Se algo chegou enquanto gravava, continua com o que está aberto: a próxima gravação leva tudo.
    if loja.mudancas == mudancas {
        loja.disco = Some(arquivo);
        loja.novas = Vec::new();
        let ids = loja.ordem();
        let mut lugares = lugares.into_iter();
        for id in &ids {
            loja.jogos.get_mut(id).unwrap().onde = lugares.next().unwrap();
        }
        for texto in &mut loja.textos {
            texto.1 = lugares.next().unwrap();
        }
    }
    Ok(())
}

pub type LojaViva = RwLock<Loja>;
