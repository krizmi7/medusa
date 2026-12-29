//! Conquistas comprovadas pelo save dos jogos do RPG Maker (XP, VX, VX Ace, MV e MZ). Cada conquista da Steam é ligada aos
//! dados do jogo instalado: "Defeat X" aos grupos de inimigos com esse nome, e a prova é um interruptor que o jogo liga SÓ no
//! ramo de vitória daquela batalha; "Obtain X" ao item com esse nome, e a prova é ele estar no inventário salvo. Sem ligação
//! segura, a conquista fica de fora. O BLACK SOULS tem os chefes anotados à mão, porque a lista da Steam não os descreve.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::nucleo::rubi::{self, Lido, No, V};
use crate::nucleo::tempo;

pub const BLACK_SOULS: &str = "3755860";

/// Conquista → grupos de inimigos que são aquele chefe. O nome é conferido: se não bater, a versão do jogo é outra.
const CHEFES: &[(&str, &[(i64, &str)])] = &[
    ("HIENA", &[(137, "Hyena of Hunger")]),
    ("HENZERU", &[(136, "ヘンゼル, グレーテル"), (310, "ヘンゼル, グレーテル犯す")]),
    ("HAMERUN", &[(140, "ハーメルンの笛吹き男, 疫病ネズミ*4")]),
    ("HADAKA", &[(139, "Rei de Ferro")]),
    ("YROIKISHI", &[(142, "鎧を履いた騎士, 弓兵*6")]),
    ("ADAMU", &[(150, "野獣アダム, 美女ラ・ベル")]),
    ("TAIYOUNOKISHI", &[(163, "太陽の騎士, 北風の騎士")]),
    ("SHINDERERA", &[(161, "Ash-clad Princess Cinderella"), (235, "Ash-clad Princess Cinderella"), (315, "灰かぶり姫シンデレラ2回目")]),
    ("KURAKEN", &[(220, "Trashlord Kraken")]),
    ("RIRITH", &[(289, "Divine Mistake Lilith")]),
    ("BEHIMOS", &[(138, "Monster Behemoth"), (162, "怪獣ベヒモス2回目")]),
    ("PATORASH", &[(152, "Devourer Patrasche")]),
    ("KANSHISHA", &[(180, "One Who Observes")]),
    ("BAFO", &[(257, "Black Judge Baphomet")]),
    ("KOKURYU", &[(255, "Black Drake Caramille")]),
    ("KAERU", &[(156, "Princess Frog")]),
    ("NINGYO", &[(159, "Little Mermaid")]),
    ("HANCE", &[(149, "Iron Hans")]),
    ("SHIRAYUKI", &[(158, "白雪姫, 小人*7")]),
    ("RAPUN", &[(157, "Rapunzel")]),
    ("MAKINOBASHA", &[(160, "Pumpkin Carriage")]),
    ("KUROKISHI", &[(190, "Black Vanguard Lindamea"), (229, "黒の尖兵リンダメア2回目")]),
    ("VIRUTO", &[(260, "Demonbeast Vilt")]),
    ("BUMEREN", &[(141, "ブレーメンの音楽隊")]),
    ("BANDA", &[(176, "Bandersnatch")]),
    ("UTAUHONE", &[(153, "Singing Bone")]),
    ("JABA", &[(307, "Jabberwock")]),
    ("AKAZUKIN", &[(231, "紅ずきん, ポロ"), (232, "紅ずきん死を悟る")]),
    ("SHIRASU", &[(304, "Beloved White Dragon Shirasu")]),
    ("VICTORIA", &[(228, "Demon of Desire Victoria")]),
    ("HELKAISER", &[(155, "Undead Drake Helkaiser")]),
    ("SHIKIJOU", &[(314, "Demônio da Luxúria Satry")]),
    ("AHIRU", &[(143, "Ugly Duckling")]),
    ("GOUMONJOOU", &[(164, "Torture Queen Elisabeth Bathory")]),
    ("MAMENOKI", &[(144, "The Beanstalk Jack")]),
    ("NOROWASHIANI", &[(317, "Irmão Amaldiçoado João")]),
    ("NOROWASHIIMO", &[(318, "Irmã Amaldiçoada Maria")]),
    ("MATCHIURI", &[(151, "Little Match Girl")]),
    ("GOOSE", &[(226, "Golden Goose")]),
    ("ARAJIN", &[(147, "Mage Aladdin")]),
    ("PETERNPAN", &[(145, "Petern Pan")]),
    ("SEIJOKATARINA", &[(197, "Saint Catherine")]),
    ("TOKEIWANI", &[(259, "Clock Crok")]),
    ("SHINDOBATO", &[(146, "King Sinbad")]),
    ("FURYU", &[(154, "Rotting Drake Helkaiser")]),
    ("SEIJUJANNU", &[(227, "Holy Beast Jeanne d'Arc")]),
    ("HIRYUHERU", &[(134, "Drake Helkaiser"), (135, "飛竜ヘルカイザー2回目")]),
    ("VAMPARE", &[(309, "Vampire")]),
    ("ROBANOOU", &[(148, "Donkey King")]),
    ("DEMON", &[(263, "Nameless Demon")]),
];
const FINAIS: &[&str] = &[
    "A_END", "B_END", "C_END", "D_END", "DOROSH_END", "LEAF_END", "ERUMA_END", "GESU_END", "JANU_END", "KATARINA_END", "REDHOOD_END", "MIRANDA_END", "ERIZABEDO_END", "VIKUTORIA_END",
];
const SEM_FINAL: &str = "O jogo não guarda no save qual final você viu.";
const TAMBEM_EM_CENAS: &str = "O jogo marca esse chefe como derrotado também em outras cenas, então o save não prova que foi você.";
const SEM_MARCA: &str = "O jogo não guarda no save a vitória contra esse chefe.";
const SEM_LIGACAO: &str = "A Medusa não achou nos dados do jogo o que essa conquista pede, então o save não pode comprovar.";

// ---- os comandos dos eventos ----

struct Comando {
    codigo: i64,
    recuo: i64,
    p: Vec<Value>,
}
/// Só estes têm os parâmetros lidos.
const COM_PARAMETROS: [i64; 5] = [301, 121, 123, 355, 655];

struct Lista {
    /// 0 = evento comum; -1 = evento de batalha.
    mapa: i64,
    evento: i64,
    comandos: Vec<Comando>,
    /// Interruptores que a página exige ligados. Nada: pode ser chamado de qualquer lugar.
    travas: Option<Vec<i64>>,
}

fn simples(l: &Lido, v: &V) -> Value {
    match v {
        V::Sim(b) => json!(b),
        V::Int(n) => json!(n),
        V::No(_) => l.texto(v).map_or(Value::Null, |t| json!(t)),
        _ => Value::Null,
    }
}

fn inteiro(l: &Lido, v: &V) -> i64 {
    l.numero(v).unwrap_or(0.0) as i64
}

fn comandos_do_ruby(l: &Lido, v: &V) -> Vec<Comando> {
    l.lista(v)
        .iter()
        .map(|c| {
            let codigo = inteiro(l, l.campo(c, "code"));
            let p = if COM_PARAMETROS.contains(&codigo) { l.lista(l.campo(c, "parameters")).iter().map(|p| simples(l, p)).collect() } else { Vec::new() };
            Comando { codigo, recuo: inteiro(l, l.campo(c, "indent")), p }
        })
        .collect()
}

fn comandos_do_js(v: &Value) -> Vec<Comando> {
    let um = |c: &Value| {
        let codigo = c["code"].as_i64().unwrap_or(0);
        let p = if COM_PARAMETROS.contains(&codigo) { c["parameters"].as_array().cloned().unwrap_or_default() } else { Vec::new() };
        Comando { codigo, recuo: c["indent"].as_i64().unwrap_or(0), p }
    };
    v.as_array().into_iter().flatten().filter(|c| c.is_object()).map(um).collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Marca {
    /// Interruptor do jogo inteiro. -1: um script liga vários de uma vez, e não se sabe quais.
    Geral(i64),
    /// Interruptor de um evento só: (mapa, evento, letra).
    Local(i64, i64, String),
}

/// Quem liga um interruptor: a vitória contra um grupo, ou outra coisa.
struct Ligada {
    vitoria: Option<i64>,
    travas: Option<Vec<i64>>,
}

#[derive(Default)]
struct Ligadas {
    /// Na ordem em que apareceram.
    ordem: Vec<Marca>,
    por: HashMap<Marca, Vec<Ligada>>,
    desligam: HashMap<i64, BTreeSet<usize>>,
    zera_tudo: bool,
}

fn quem_liga(listas: &[Lista]) -> Ligadas {
    static EM_MASSA: LazyLock<Regex> = LazyLock::new(|| Regex::new("self_switches|adv_switches").unwrap());
    static DESLIGA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"false\s*\)\s*$").unwrap());
    #[derive(PartialEq)]
    enum Ramo {
        Vitoria,
        Indefinido,
        Outro,
    }
    let mut r = Ligadas::default();
    for (n, l) in listas.iter().enumerate() {
        let (mut batalha, mut recuo_da_batalha, mut ramo) = (None::<i64>, 0, Ramo::Outro);
        let anotar = |r: &mut Ligadas, marca: Marca, vitoria: Option<i64>, travas: Option<Vec<i64>>| {
            if !r.por.contains_key(&marca) {
                r.ordem.push(marca.clone());
            }
            r.por.entry(marca).or_default().push(Ligada { vitoria, travas });
        };
        for c in &l.comandos {
            let num = |i: usize| c.p.get(i).and_then(Value::as_i64).unwrap_or(0);
            let sim = |i: usize| c.p.get(i) == Some(&json!(true));
            if batalha.is_some() && c.recuo < recuo_da_batalha {
                batalha = None;
            }
            if c.codigo == 301 {
                // [tipo, grupo, pode fugir, pode perder]
                batalha = (c.p.first() == Some(&json!(0))).then(|| num(1));
                recuo_da_batalha = c.recuo;
                // Sem poder fugir nem perder, o que vem depois é a vitória: perder é o fim do jogo.
                ramo = if sim(2) || sim(3) { Ramo::Indefinido } else { Ramo::Vitoria };
                continue;
            }
            if batalha.is_some() && c.recuo == recuo_da_batalha {
                match c.codigo {
                    // "Se vencer" e o fim dos ramos, aonde só chega quem não perdeu.
                    601 | 604 => ramo = Ramo::Vitoria,
                    602 | 603 => ramo = Ramo::Outro,
                    _ => {}
                }
            }
            let vitoria = batalha.filter(|_| ramo == Ramo::Vitoria && c.recuo >= recuo_da_batalha);
            match c.codigo {
                121 if c.p.get(2) == Some(&json!(0)) => (num(0)..=num(1)).take(10_000).for_each(|id| anotar(&mut r, Marca::Geral(id), vitoria, l.travas.clone())),
                121 => (num(0)..=num(1)).take(10_000).for_each(|id| {
                    r.desligam.entry(id).or_default().insert(n);
                }),
                123 if c.p.get(1) == Some(&json!(0)) && l.mapa > 0 => {
                    let letra = c.p[0].as_str().unwrap_or("").to_string();
                    anotar(&mut r, Marca::Local(l.mapa, l.evento, letra), vitoria, l.travas.clone());
                }
                355 | 655 => {
                    let script = c.p.first().and_then(Value::as_str).unwrap_or("").trim();
                    if EM_MASSA.is_match(script) {
                        if !DESLIGA.is_match(script) {
                            anotar(&mut r, Marca::Geral(-1), None, None);
                        } else if script.contains("adv_switches") {
                            r.zera_tudo = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    r
}

/// O que se descobriu de um jogo.
#[derive(Default, Debug)]
pub struct Analise {
    /// Conquista → provas (basta uma): {"switch":n,"unless":[[…]]}, {"self":[mapa,evento,letra]} ou {"item":[tipo,n]}.
    pub provas: Map<String, Value>,
    /// Conquista → por que o save não a comprova.
    pub fora: Map<String, Value>,
    pub problemas: Vec<String>,
}

/// Para cada conquista, os interruptores que só a vitória contra aqueles grupos liga. Um que outra cena também liga ainda serve
/// se essa cena exige um interruptor que o jogo só desliga junto com ele: desligado no save, ela não rodou.
fn provas_de_vitoria(listas: &[Lista], alvos: &[(String, Vec<i64>)], a: &mut Analise) {
    let l = quem_liga(listas);
    let em_massa = l.por.contains_key(&Marca::Geral(-1));
    let nada = BTreeSet::new();
    let segura = |trava: i64, prova: i64| !l.zera_tudo && l.desligam.get(&trava).unwrap_or(&nada).is_subset(l.desligam.get(&prova).unwrap_or(&nada));
    for (api, grupos) in alvos {
        let e_dele = |v: &Option<i64>| v.is_some_and(|v| grupos.contains(&v));
        let (mut provas, mut conflito) = (Vec::new(), false);
        for marca in l.ordem.iter().filter(|m| **m != Marca::Geral(-1)) {
            let ligadas = &l.por[marca];
            if !ligadas.iter().any(|x| e_dele(&x.vitoria)) {
                continue;
            }
            let so_ele = ligadas.iter().all(|x| e_dele(&x.vitoria));
            match marca {
                Marca::Local(m, e, letra) if so_ele => provas.push(json!({ "self": [m, e, letra] })),
                Marca::Geral(id) if so_ele && !em_massa => provas.push(json!({ "switch": id })),
                Marca::Geral(id) if !em_massa => {
                    let mut travas: Vec<Vec<i64>> = Vec::new();
                    for x in ligadas.iter().filter(|x| !e_dele(&x.vitoria)) {
                        let boas: Vec<i64> = x.travas.iter().flatten().copied().filter(|t| segura(*t, *id)).collect();
                        if !travas.contains(&boas) {
                            travas.push(boas);
                        }
                    }
                    if travas.iter().all(|t| !t.is_empty()) {
                        provas.push(json!({ "switch": id, "unless": travas }));
                    } else {
                        conflito = true;
                    }
                }
                _ => conflito = true,
            }
        }
        if provas.is_empty() {
            a.fora.insert(api.clone(), json!(if conflito { TAMBEM_EM_CENAS } else { SEM_MARCA }));
        } else {
            a.provas.insert(api.clone(), json!(provas));
        }
    }
}

// ---- os dados do jogo ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motor {
    Xp,
    Vx,
    VxAce,
    Js,
}

impl Motor {
    fn fim(self) -> &'static str {
        match self {
            Motor::Xp => ".rxdata",
            Motor::Vx => ".rvdata",
            Motor::VxAce => ".rvdata2",
            Motor::Js => ".json",
        }
    }
}

pub enum Achado {
    Dados(Motor, PathBuf),
    /// Empacotados num arquivo criptografado.
    Criptografados,
    Nada,
}

fn nomes(pasta: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    l
}

pub fn olhar(jogo: &Path) -> Achado {
    let dados = jogo.join("Data");
    for m in [Motor::VxAce, Motor::Vx, Motor::Xp] {
        if dados.join(format!("Troops{}", m.fim())).is_file() {
            return Achado::Dados(m, dados);
        }
    }
    if nomes(jogo).iter().any(|n| [".rgss3a", ".rgss2a", ".rgssad"].iter().any(|f| n.to_lowercase().ends_with(f))) {
        return Achado::Criptografados;
    }
    let js = [jogo.join("www/data"), jogo.join("data")].into_iter().find(|p| p.join("Troops.json").is_file());
    js.map_or(Achado::Nada, |p| Achado::Dados(Motor::Js, p))
}

/// Tamanho e data dos arquivos de dados: mudam se o jogo for atualizado.
pub fn marca_dos_dados(jogo: &Path) -> String {
    let Achado::Dados(m, pasta) = olhar(jogo) else { return String::new() };
    let um = |n: &String| {
        let Ok(meta) = std::fs::metadata(pasta.join(n)) else { return n.clone() };
        let quando = meta.modified().ok().and_then(|q| q.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| (d.as_nanos() as f64 / 1e6).round() as i64);
        format!("{n}:{}:{quando}", meta.len())
    };
    nomes(&pasta).iter().filter(|n| n.to_lowercase().ends_with(m.fim())).map(um).collect::<Vec<_>>().join("|")
}

struct Dados {
    listas: Vec<Lista>,
    grupos: Vec<(i64, String)>,
    itens: Vec<(&'static str, i64, String)>,
}

const ITENS: [(&str, &str); 3] = [("item", "Items"), ("weapon", "Weapons"), ("armor", "Armors")];

fn mapas(pasta: &Path, fim: &str) -> Vec<(i64, PathBuf)> {
    let e_mapa = |n: &String| {
        let b = n.to_lowercase();
        let numero = b.strip_prefix("map")?.strip_suffix(fim)?.to_string();
        (numero.len() == 3 && numero.bytes().all(|c| c.is_ascii_digit())).then(|| (numero.parse().unwrap_or(0), pasta.join(n)))
    };
    nomes(pasta).iter().filter_map(e_mapa).collect()
}

fn carregar_ruby(pasta: &Path, fim: &str) -> Result<Dados, String> {
    let ler = |a: &Path| std::fs::read(a).map_err(|e| e.to_string()).and_then(|d| rubi::ler(&d));
    let mut d = Dados { listas: Vec::new(), grupos: Vec::new(), itens: Vec::new() };
    for (mapa, arquivo) in mapas(pasta, fim) {
        let l = ler(&arquivo)?;
        for (id, evento) in l.mapa(l.campo(&l.raiz, "events")) {
            for pagina in l.lista(l.campo(evento, "pages")) {
                let c = l.campo(pagina, "condition");
                let trava = |n: u8| (*l.campo(c, &format!("switch{n}_valid")) == V::Sim(true)).then(|| inteiro(&l, l.campo(c, &format!("switch{n}_id"))));
                let travas = [trava(1), trava(2)].into_iter().flatten().filter(|t| *t > 0).collect();
                d.listas.push(Lista { mapa, evento: inteiro(&l, id), comandos: comandos_do_ruby(&l, l.campo(pagina, "list")), travas: Some(travas) });
            }
        }
    }
    let l = ler(&pasta.join(format!("CommonEvents{fim}")))?;
    for e in l.lista(&l.raiz).iter().filter(|e| **e != V::Nada) {
        d.listas.push(Lista { mapa: 0, evento: inteiro(&l, l.campo(e, "id")), comandos: comandos_do_ruby(&l, l.campo(e, "list")), travas: None });
    }
    let l = ler(&pasta.join(format!("Troops{fim}")))?;
    for g in l.lista(&l.raiz).iter().filter(|g| **g != V::Nada) {
        let id = inteiro(&l, l.campo(g, "id"));
        d.grupos.push((id, l.texto(l.campo(g, "name")).unwrap_or_default()));
        for pagina in l.lista(l.campo(g, "pages")) {
            d.listas.push(Lista { mapa: -1, evento: id, comandos: comandos_do_ruby(&l, l.campo(pagina, "list")), travas: None });
        }
    }
    for (tipo, nome) in ITENS {
        let Ok(l) = ler(&pasta.join(format!("{nome}{fim}"))) else { continue };
        let lista = l.lista(&l.raiz).iter().filter_map(|i| Some((tipo, inteiro(&l, l.campo(i, "id")), l.texto(l.campo(i, "name")).filter(|n| !n.trim().is_empty())?)));
        d.itens.extend(lista);
    }
    Ok(d)
}

fn carregar_js(pasta: &Path) -> Result<Dados, String> {
    let ler = |a: &Path| -> Result<Value, String> {
        let t = std::fs::read_to_string(a).map_err(|e| e.to_string())?;
        serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
    };
    let cheios = |v: &Value| v.as_array().into_iter().flatten().filter(|e| e.is_object()).cloned().collect::<Vec<_>>();
    let numero = |v: &Value| v["id"].as_i64().unwrap_or(0);
    let mut d = Dados { listas: Vec::new(), grupos: Vec::new(), itens: Vec::new() };
    for (mapa, arquivo) in mapas(pasta, ".json") {
        let v = ler(&arquivo)?;
        for (id, evento) in v["events"].as_array().into_iter().flatten().enumerate() {
            for pagina in evento["pages"].as_array().into_iter().flatten() {
                let c = &pagina["conditions"];
                let trava = |n: u8| (c[format!("switch{n}Valid")] == true).then(|| c[format!("switch{n}Id")].as_i64().unwrap_or(0));
                let travas = [trava(1), trava(2)].into_iter().flatten().filter(|t| *t > 0).collect();
                d.listas.push(Lista { mapa, evento: id as i64, comandos: comandos_do_js(&pagina["list"]), travas: Some(travas) });
            }
        }
    }
    for e in cheios(&ler(&pasta.join("CommonEvents.json"))?) {
        d.listas.push(Lista { mapa: 0, evento: numero(&e), comandos: comandos_do_js(&e["list"]), travas: None });
    }
    for g in cheios(&ler(&pasta.join("Troops.json"))?) {
        d.grupos.push((numero(&g), g["name"].as_str().unwrap_or("").into()));
        for pagina in g["pages"].as_array().into_iter().flatten() {
            d.listas.push(Lista { mapa: -1, evento: numero(&g), comandos: comandos_do_js(&pagina["list"]), travas: None });
        }
    }
    for (tipo, nome) in ITENS {
        for i in ler(&pasta.join(format!("{nome}.json"))).map(|v| cheios(&v)).unwrap_or_default() {
            if let Some(n) = i["name"].as_str().filter(|n| !n.trim().is_empty()) {
                d.itens.push((tipo, numero(&i), n.into()));
            }
        }
    }
    Ok(d)
}

fn carregar(jogo: &Path) -> Result<Dados, String> {
    match olhar(jogo) {
        Achado::Criptografados => Err("Os dados deste jogo estão criptografados, então a Medusa não consegue ligar as conquistas aos eventos dele.".into()),
        Achado::Nada => Err("Não é um jogo do RPG Maker com dados legíveis.".into()),
        Achado::Dados(Motor::Js, pasta) => carregar_js(&pasta).map_err(|e| format!("Não foi possível ler os dados do jogo: {e}")),
        Achado::Dados(m, pasta) => carregar_ruby(&pasta, m.fim()).map_err(|e| format!("Não foi possível ler os dados do jogo: {e}")),
    }
}

// ---- a descrição da Steam e os nomes do jogo ----

fn norma(texto: &str) -> String {
    static VEZES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\s*\d+").unwrap());
    let sem_acento: String = DecomposingNormalizerBorrowed::new_nfkd().normalize(texto).chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).flat_map(char::to_lowercase).collect();
    let limpo: String = VEZES.replace_all(&sem_acento, " ").chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Hansel and Gretel" e "Gretel, Hansel" são o mesmo grupo.
fn membros(texto: &str) -> BTreeSet<String> {
    static ENTRE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i),|、|&|\band\b|\be\b").unwrap());
    ENTRE.split(texto).map(norma).filter(|m| !m.is_empty()).collect()
}

fn entre_colchetes(texto: &str) -> Option<String> {
    static DENTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[【「『(]\s*([^\]】」』)]+?)\s*[\]】」』)]").unwrap());
    DENTRO.captures(texto).map(|c| c[1].to_string())
}

fn alvo(texto: &str, verbos: &str) -> Option<String> {
    let regra = Regex::new(&format!(r"(?i)^\s*(?:{verbos})\s+(?:the\s+|a\s+|an\s+)?(.+?)[.!]?\s*$")).unwrap();
    regra.captures(texto).map(|c| c[1].to_string())
}

fn t<'a>(v: &'a Value, c: &str) -> &'a str {
    v[c].as_str().unwrap_or("")
}

fn chefes(lista: &[Value], grupos: &[(i64, String)]) -> Vec<(String, Vec<i64>)> {
    let grupos: Vec<_> = grupos.iter().map(|(id, n)| (*id, norma(n), membros(n))).filter(|(_, n, _)| !n.is_empty()).collect();
    let mut saida = Vec::new();
    for c in lista {
        let pela_descricao = alvo(t(c, "description"), "defeat|kill|beat|slay|destroy|vanquish|overcome");
        // Pelo nome da conquista, só se a Steam não a descreve (conquista escondida).
        let texto = pela_descricao.or_else(|| Some(t(c, "displayName").to_string()).filter(|_| norma(t(c, "description")).is_empty()));
        let Some(texto) = texto.filter(|x| !norma(x).is_empty()) else { continue };
        let (inteiro, partes) = (norma(&texto), membros(&texto));
        let ids: Vec<i64> = grupos.iter().filter(|(_, n, m)| *m == partes || *n == inteiro).map(|g| g.0).collect();
        if !ids.is_empty() {
            saida.push((t(c, "name").to_string(), ids));
        }
    }
    saida
}

fn itens(lista: &[Value], itens: &[(&'static str, i64, String)]) -> Vec<(String, Value)> {
    let mut saida = Vec::new();
    for c in lista {
        let Some(alvo) = alvo(t(c, "description"), "obtain|get|acquire|find|collect|receive|earn") else { continue };
        let (inteiro, dentro) = (norma(&alvo), entre_colchetes(&alvo).map(|d| norma(&d)).filter(|d| !d.is_empty()));
        let achados: Vec<Value> = itens
            .iter()
            .filter(|(_, _, n)| norma(n) == inteiro || dentro.is_some() && entre_colchetes(n).map(|d| norma(&d)) == dentro)
            .map(|(tipo, id, _)| json!({ "item": [tipo, id] }))
            .collect();
        // Muitos com o mesmo nome: genérico demais para provar algo.
        if (1..=3).contains(&achados.len()) {
            saida.push((t(c, "name").to_string(), json!(achados)));
        }
    }
    saida
}

/// Liga as conquistas da Steam (com a descrição em inglês) aos dados do jogo.
pub fn analisar(jogo: &Path, lista: &[Value]) -> Analise {
    let mut a = Analise::default();
    let d = match carregar(jogo) {
        Ok(d) => d,
        Err(e) => {
            a.problemas.push(e);
            return a;
        }
    };
    provas_de_vitoria(&d.listas, &chefes(lista, &d.grupos), &mut a);
    for (api, provas) in itens(lista, &d.itens) {
        if !a.provas.contains_key(&api) {
            a.fora.remove(&api);
            a.provas.insert(api, provas);
        }
    }
    for c in lista {
        let api = t(c, "name");
        if !a.provas.contains_key(api) && !a.fora.contains_key(api) {
            a.fora.insert(api.into(), json!(SEM_LIGACAO));
        }
    }
    a
}

/// O jogo é um BLACK SOULS com os arquivos abertos?
pub fn e_do_vx_ace(jogo: &Path) -> bool {
    let ini = std::fs::read(jogo.join("Game.ini")).map(|d| String::from_utf8_lossy(&d).to_lowercase()).unwrap_or_default();
    ini.contains("rgss30") && ini.contains("scripts.rvdata2") && jogo.join("Data/Troops.rvdata2").is_file() && jogo.join("Data/CommonEvents.rvdata2").is_file()
}

pub fn analisar_black_souls(jogo: &Path) -> Analise {
    let mut a = Analise::default();
    if !e_do_vx_ace(jogo) {
        a.problemas.push("Não encontrei os arquivos do jogo na pasta dele.".into());
        return a;
    }
    let d = match carregar(jogo) {
        Ok(d) => d,
        Err(e) => {
            a.problemas.push(e);
            return a;
        }
    };
    let nome = |id: i64| d.grupos.iter().find(|(i, _)| *i == id).map(|(_, n)| n.as_str());
    if CHEFES.iter().flat_map(|(_, g)| g.iter()).any(|(id, n)| nome(*id) != Some(n)) {
        a.problemas.push("Esta versão do jogo é diferente da que a Medusa conhece, então nada foi ativado.".into());
        return a;
    }
    let alvos: Vec<(String, Vec<i64>)> = CHEFES.iter().map(|(api, g)| (api.to_string(), g.iter().map(|(id, _)| *id).collect())).collect();
    provas_de_vitoria(&d.listas, &alvos, &mut a);
    FINAIS.iter().for_each(|f| drop(a.fora.insert(f.to_string(), json!(SEM_FINAL))));
    a.fora.insert("ITENDEDTHESTORY".into(), json!("Não dá para identificar esse chefe com segurança nos arquivos do jogo."));
    a
}

// ---- o save ----

#[derive(Default, Debug)]
pub struct Save {
    ligados: HashSet<i64>,
    locais: HashSet<(i64, i64, String)>,
    tem: HashSet<(String, i64)>,
}

/// O primeiro objeto de cada classe, em qualquer lugar do save.
fn da_classe<'a>(l: &'a Lido, v: &'a V, fundo: u32, vistos: &mut HashSet<usize>, achados: &mut BTreeMap<&'a str, &'a V>) {
    let (V::No(i), Some(no)) = (v, l.no(v)) else { return };
    if fundo > 12 || !vistos.insert(*i) {
        return;
    }
    match no {
        No::Objeto(classe, campos) => {
            if ["Game_Switches", "Game_SelfSwitches", "Game_Party"].contains(&&**classe) {
                achados.entry(classe).or_insert(v);
            }
            campos.iter().for_each(|(_, v)| da_classe(l, v, fundo + 1, vistos, achados));
        }
        No::Lista(itens) => itens.iter().for_each(|v| da_classe(l, v, fundo + 1, vistos, achados)),
        No::Mapa(itens) => itens.iter().for_each(|(_, v)| da_classe(l, v, fundo + 1, vistos, achados)),
        _ => {}
    }
}

fn do_ruby(dados: &[u8]) -> Option<Save> {
    let partes = rubi::ler_seguidos(dados, 16).ok()?;
    let mut s = Save::default();
    let mut tem_interruptores = false;
    for l in &partes {
        let mut achados = BTreeMap::new();
        da_classe(l, &l.raiz, 0, &mut HashSet::new(), &mut achados);
        if let Some(v) = achados.get("Game_Switches").map(|v| l.campo(v, "data")).filter(|v| matches!(l.no(v), Some(No::Lista(_)))) {
            tem_interruptores = true;
            s.ligados.extend(l.lista(v).iter().enumerate().filter(|(_, v)| **v == V::Sim(true)).map(|(i, _)| i as i64));
        }
        if let Some(v) = achados.get("Game_SelfSwitches") {
            for (chave, valor) in l.mapa(l.campo(v, "data")) {
                if let ([mapa, evento, letra], V::Sim(true)) = (l.lista(chave), valor) {
                    s.locais.insert((inteiro(l, mapa), inteiro(l, evento), l.texto(letra).unwrap_or_default()));
                }
            }
        }
        if let Some(v) = achados.get("Game_Party") {
            for (tipo, _) in ITENS {
                let tem = l.mapa(l.campo(v, &format!("{tipo}s"))).iter().filter(|(_, n)| inteiro(l, n) > 0);
                s.tem.extend(tem.map(|(id, _)| (tipo.to_string(), inteiro(l, id))));
            }
        }
    }
    tem_interruptores.then_some(s)
}

fn da_classe_js<'a>(v: &'a Value, fundo: u32, achados: &mut BTreeMap<&'a str, &'a Value>) {
    if fundo > 12 {
        return;
    }
    match v {
        Value::Object(campos) => {
            if let Some(classe) = v["@"].as_str().filter(|c| ["Game_Switches", "Game_SelfSwitches", "Game_Party"].contains(c)) {
                achados.entry(classe).or_insert(v);
            }
            campos.values().for_each(|v| da_classe_js(v, fundo + 1, achados));
        }
        Value::Array(l) => l.iter().for_each(|v| da_classe_js(v, fundo + 1, achados)),
        _ => {}
    }
}

fn do_js(nome: &str, dados: &[u8]) -> Option<Save> {
    let v = tempo::ler_save_js(nome, dados)?;
    let mut achados = BTreeMap::new();
    da_classe_js(&v, 0, &mut achados);
    let mut s = Save::default();
    let guardados = &achados.get("Game_Switches")?["_data"];
    // O MV guarda uma lista dentro de {"@c": número, "@a": lista}.
    let lista = guardados.as_array().or_else(|| guardados["@a"].as_array())?;
    s.ligados.extend(lista.iter().enumerate().filter(|(_, v)| **v == true).map(|(i, _)| i as i64));
    for (chave, _) in achados.get("Game_SelfSwitches").and_then(|v| v["_data"].as_object()).into_iter().flatten().filter(|(_, v)| **v == true) {
        let p: Vec<&str> = chave.split(',').collect();
        if let [mapa, evento, letra] = p[..] {
            s.locais.insert((mapa.parse().unwrap_or(0), evento.parse().unwrap_or(0), letra.into()));
        }
    }
    if let Some(grupo) = achados.get("Game_Party") {
        for (tipo, _) in ITENS {
            let tem = grupo[format!("_{tipo}s")].as_object().into_iter().flatten().filter(|(id, n)| !id.starts_with('@') && n.as_f64().unwrap_or(0.0) > 0.0);
            s.tem.extend(tem.filter_map(|(id, _)| Some((tipo.to_string(), id.parse().ok()?))));
        }
    }
    Some(s)
}

/// Nada: não é um save, ou o jogo está gravando agora.
pub fn ler_save(nome: &str, dados: &[u8]) -> Option<Save> {
    let baixo = nome.to_lowercase();
    if [".rvdata2", ".rvdata", ".rxdata"].iter().any(|f| baixo.ends_with(f)) {
        do_ruby(dados)
    } else if tempo::e_save_do_rpg_maker(&baixo) {
        do_js(&baixo, dados)
    } else {
        None
    }
}

impl Save {
    fn prova(&self, p: &Value) -> bool {
        let n = |v: &Value| v.as_i64().unwrap_or(-1);
        if let Some(item) = p["item"].as_array() {
            return self.tem.contains(&(item[0].as_str().unwrap_or("").into(), n(&p["item"][1])));
        }
        if p["self"].is_array() {
            return self.locais.contains(&(n(&p["self"][0]), n(&p["self"][1]), p["self"][2].as_str().unwrap_or("").into()));
        }
        // Cada cena que também o liga exige um interruptor que está desligado: nenhuma rodou.
        let outras_nao = p["unless"].as_array().into_iter().flatten().all(|g| g.as_array().is_some_and(|g| g.iter().any(|i| !self.ligados.contains(&n(i)))));
        self.ligados.contains(&n(&p["switch"])) && outras_nao
    }
    /// As conquistas que este save comprova.
    pub fn comprovadas<'a>(&self, provas: &'a Map<String, Value>) -> Vec<&'a str> {
        provas.iter().filter(|(_, p)| p.as_array().is_some_and(|p| p.iter().any(|p| self.prova(p)))).map(|(api, _)| api.as_str()).collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mini() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/black-souls-mini")
    }
    fn save(n: &str) -> Save {
        ler_save(n, &std::fs::read(mini().join(n)).unwrap()).unwrap()
    }

    #[test]
    fn black_souls() {
        let a = analisar_black_souls(&mini());
        assert_eq!(a.problemas, Vec::<String>::new());
        assert_eq!(a.provas["HIENA"], json!([{ "switch": 47 }]));
        assert_eq!(a.provas["HADAKA"], json!([{ "self": [1, 2, "D"] }]));
        assert_eq!(a.provas["SHIRAYUKI"], json!([{ "switch": 176, "unless": [[502]] }]));
        assert!(["HAMERUN", "BUMEREN", "RAPUN"].iter().all(|n| !a.provas.contains_key(*n)));
        assert_eq!((&a.fora["HAMERUN"], &a.fora["A_END"]), (&json!(TAMBEM_EM_CENAS), &json!(SEM_FINAL)));
        let feitas = |n: &str| save(n).comprovadas(&a.provas).into_iter().map(String::from).collect::<BTreeSet<_>>();
        assert_eq!(feitas("Save01.rvdata2"), ["HADAKA", "HIENA", "SHIRAYUKI"].map(String::from).into());
        assert_eq!(feitas("Save02.rvdata2"), ["HADAKA", "HIENA"].map(String::from).into());
    }

    #[test]
    fn pela_descricao() {
        let a = analisar(&mini(), &[json!({ "name": "HIENA", "description": "Defeat Hyena of Hunger" }), json!({ "name": "A_END", "description": "Ending A" })]);
        assert_eq!((&a.provas["HIENA"], &a.fora["A_END"]), (&json!([{ "switch": 47 }]), &json!(SEM_LIGACAO)));
        assert_eq!(save("Save01.rvdata2").comprovadas(&a.provas), ["HIENA"]);

        let g = [(1, "Corpse Thief Hare, Corpse Carrier Burke"), (2, "Hyena of Hunger"), (3, "Hollow*3"), (4, "Hansel and Gretel"), (5, "Hyena of Hunger")].map(|(i, n)| (i, n.to_string()));
        let c = |n: &str, d: &str| json!({ "name": n, "description": d });
        let lista = [
            c("hea", "Defeat Corpse Carrier Burke, Corpse Thief Hare."), c("HIENA", "Defeat Hyena of Hunger"), c("HENZERU", "Defeat Gretel and Hansel"), c("Mystery", "Defeat Mabel and choose the mystery reward."),
            json!({ "name": "BYNAME", "displayName": "Hollow" }), json!({ "name": "COINS", "displayName": "Hollow", "description": "Earn 100 coins." }),
        ];
        let esperado = [("hea", vec![1]), ("HIENA", vec![2, 5]), ("HENZERU", vec![4]), ("BYNAME", vec![3])].map(|(n, i)| (n.to_string(), i));
        assert_eq!(chefes(&lista, &g), esperado);
        let i = [("item", 7, "Conto de fadas 【Rapunzel】"), ("weapon", 2, "Moonlight Greatsword"), ("item", 10, "Conto de fadas [    ]")].map(|(t, i, n)| (t, i, n.to_string()));
        let r = itens(&[c("rapun", "Obtain Fairy Tale [Rapunzel]."), c("sword", "Get the Moonlight Greatsword"), c("blue", "Obtain Fairy Tale [Bluebeard]."), c("blank", "Obtain Fairy Tale [      ].")], &i);
        assert_eq!(r, [("rapun".to_string(), json!([{ "item": ["item", 7] }])), ("sword".to_string(), json!([{ "item": ["weapon", 2] }]))]);
    }

    #[test]
    fn jogo_em_javascript() {
        let raiz = std::env::temp_dir().join(format!("medusa-mv-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("www/data")).unwrap();
        let por = |n: &str, v: Value| std::fs::write(raiz.join("www/data").join(n), v.to_string()).unwrap();
        let c = |codigo: i64, recuo: i64, p: Value| json!({ "code": codigo, "indent": recuo, "parameters": p });
        por("Troops.json", json!([null, { "id": 1, "name": "Slime", "pages": [] }, { "id": 2, "name": "Dragon King", "pages": [] }]));
        por("CommonEvents.json", json!([null, { "id": 1, "list": [c(121, 0, json!([9, 9, 0]))] }]));
        por("Items.json", json!([null, { "id": 1, "name": "Golden Key" }]));
        por("Map001.json", json!({ "events": [null, { "id": 1, "pages": [{ "conditions": { "switch1Valid": false }, "list": [
            c(301, 0, json!([0, 2, true, true])), c(601, 0, json!([])), c(121, 1, json!([5, 5, 0])), c(123, 1, json!(["A", 0])), c(602, 0, json!([])), c(121, 1, json!([6, 6, 0])), c(604, 0, json!([])),
            c(301, 0, json!([0, 1, false, false])), c(121, 0, json!([9, 9, 0])), c(0, 0, json!([])),
        ] }] }] }));
        let a = analisar(&raiz, &[json!({ "name": "DRAGON", "description": "Defeat Dragon King." }), json!({ "name": "SLIME", "description": "Defeat Slime" }), json!({ "name": "KEY", "description": "Find the Golden Key" })]);
        assert_eq!((&a.provas["DRAGON"], &a.provas["KEY"]), (&json!([{ "switch": 5 }, { "self": [1, 1, "A"] }]), &json!([{ "item": ["item", 1] }])));
        assert!(!a.provas.contains_key("SLIME"));
        let _ = std::fs::remove_dir_all(raiz);

        // Um save do MZ (zlib), com a lista de interruptores como o MV de hoje a guarda.
        let s = json!({ "switches": { "@": "Game_Switches", "_data": { "@c": 3, "@a": [null, false, false, false, false, true] } }, "selfSwitches": { "@": "Game_SelfSwitches", "_data": { "1,1,A": true } },
            "party": { "@": "Game_Party", "_items": { "@c": 9, "1": 1 } } });
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(s.to_string().as_bytes()).unwrap();
        let s = ler_save("file1.rmmzsave", &z.finish().unwrap()).unwrap();
        assert_eq!(s.comprovadas(&a.provas), ["DRAGON", "KEY"]);
        assert!(ler_save("save.dat", b"x").is_none());
    }
}
