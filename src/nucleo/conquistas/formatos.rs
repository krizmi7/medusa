//! O que está escrito em cada arquivo de conquistas de emulador. Um pedaço estranho não derruba o resto, e o que não está
//! escrito como desbloqueado não é marcado: progresso completo, sozinho, não prova a conquista.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tipo {
    Codex,
    Rune,
    OnlineFix,
    Goldberg,
    UserStats,
    Steam,
    Rld,
    Empress,
    Skidrow,
    CreamApi,
    SmartSteamEmu,
    TresDm,
    Rle,
    Razor1911,
    UniverseLan,
    NemirtingasGalaxy,
}

impl Tipo {
    /// De onde vem uma conquista lida deste arquivo.
    pub fn origem(self) -> &'static str {
        match self {
            Tipo::Goldberg => "goldberg",
            Tipo::Steam => "steam-importado",
            _ => "emulador",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lida {
    pub nome: String,
    /// Em ms; 0 = desbloqueada sem data; nada = ainda bloqueada.
    pub quando: Option<i64>,
    /// (feito, total)
    pub progresso: Option<(f64, f64)>,
}

fn lida(nome: &str, quando: Option<i64>) -> Lida {
    Lida { nome: nome.into(), quando, progresso: None }
}

/// O arquivo guarda só um código do nome; `com_nomes` troca pelo nome de verdade.
const CODIGO: &str = "crc:";

fn letras(dados: &[u8]) -> String {
    let largas = |junta: fn([u8; 2]) -> u16| String::from_utf16_lossy(&dados.chunks_exact(2).map(|p| junta([p[0], p[1]])).collect::<Vec<_>>());
    let texto = if dados.starts_with(&[0xfe, 0xff]) {
        largas(u16::from_be_bytes)
    } else if dados.starts_with(&[0xff, 0xfe]) || dados[..dados.len().min(512)].contains(&0) {
        largas(u16::from_le_bytes)
    } else {
        String::from_utf8_lossy(dados).into_owned()
    };
    texto.trim_start_matches('\u{feff}').to_string()
}

type Secao = Vec<(String, String)>;

/// Seções de um .ini, na ordem. Linhas soltas, antes de qualquer seção, são ignoradas.
fn secoes(texto: &str) -> Vec<(String, Secao)> {
    let mut lista: Vec<(String, Secao)> = Vec::new();
    let mut atual = None;
    for linha in texto.split(['\r', '\n']).map(str::trim) {
        if linha.is_empty() || linha.starts_with("###") || linha.starts_with(';') {
            continue;
        }
        if let Some(nome) = linha.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            atual = lista.iter().position(|(n, _)| n == nome).or_else(|| {
                lista.push((nome.into(), Vec::new()));
                Some(lista.len() - 1)
            });
            continue;
        }
        if let (Some(i), Some((campo, valor))) = (atual, linha.split_once('=').filter(|(c, _)| !c.is_empty())) {
            let (campo, valor) = (campo.trim(), valor.trim().to_string());
            match lista[i].1.iter_mut().find(|(c, _)| c == campo) {
                Some(item) => item.1 = valor,
                None => lista[i].1.push((campo.into(), valor)),
            }
        }
    }
    lista
}

/// O mesmo campo aparece com maiúsculas diferentes de um emulador para outro.
fn campo<'a>(secao: &'a Secao, nomes: &[&str]) -> Option<&'a str> {
    secao.iter().find(|(c, _)| nomes.iter().any(|n| n.eq_ignore_ascii_case(c))).map(|(_, v)| v.as_str())
}

fn sim(v: &str) -> bool {
    ["1", "true", "yes"].iter().any(|s| s.eq_ignore_ascii_case(v.trim()))
}

fn segundos(v: Option<f64>) -> i64 {
    v.filter(|n| n.is_finite() && *n > 0.0).map_or(0, |n| (n * 1000.0) as i64)
}

fn numero(v: &str) -> Option<f64> {
    v.trim().parse().ok()
}

/// Número de 32 bits em hexadecimal, com o byte menos importante primeiro ("01000000" = 1).
fn ao_contrario(v: Option<&str>) -> Option<u32> {
    let oito = v?.get(..8)?;
    u32::from_str_radix(oito, 16).ok().filter(|_| oito.bytes().all(|b| b.is_ascii_hexdigit())).map(u32::swap_bytes)
}

fn progresso(feito: Option<f64>, total: Option<f64>) -> Option<(f64, f64)> {
    let (feito, total) = (feito?, total?);
    (feito.is_finite() && total.is_finite() && total > 0.0 && feito >= 0.0).then(|| (feito.min(total), total))
}

/// CODEX, RUNE, OnlineFix, CreamAPI: uma seção por conquista, com o estado por extenso.
fn por_extenso(nome: &str, s: &Secao) -> Option<Lida> {
    let estado = campo(s, &["achieved", "unlocked"])?;
    let data = campo(s, &["unlocktime", "timeunlocked", "unlockedtime", "timestamp", "time"]);
    // Alguns gravam só os milhares de segundos (7 algarismos).
    let vezes = if data.is_some_and(|d| d.len() == 7) { 1000 } else { 1 };
    Some(Lida {
        nome: nome.into(),
        quando: sim(estado).then(|| segundos(data.and_then(numero)) * vezes),
        progresso: progresso(campo(s, &["curprogress"]).and_then(numero), campo(s, &["maxprogress"]).and_then(numero)),
    })
}

/// RLD!: uma seção por conquista, com os números em hexadecimal.
fn hexadecimal(nome: &str, s: &Secao) -> Option<Lida> {
    let estado = ao_contrario(campo(s, &["state"]))?;
    let n = |c: &str| ao_contrario(campo(s, &[c])).map(f64::from);
    Some(Lida { nome: nome.into(), quando: (estado == 1).then(|| segundos(n("time"))), progresso: progresso(n("curprogress"), n("maxprogress")) })
}

fn valor(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(numero))
}

fn goldberg(dados: &Value) -> Vec<Lida> {
    let itens: Vec<(&str, &Value)> = match dados {
        Value::Array(l) => l.iter().map(|i| (i["name"].as_str().unwrap_or(""), i)).collect(),
        Value::Object(m) => m.iter().map(|(n, i)| (n.as_str(), i)).collect(),
        _ => Vec::new(),
    };
    // Sem "earned" é a lista de definições do jogo, e não o que foi feito.
    let feitos = itens.into_iter().filter(|(n, i)| !n.is_empty() && i.get("earned").is_some());
    feitos
        .map(|(nome, i)| {
            let ganhou = i["earned"] == true || i["earned"].as_f64() == Some(1.0) || i["earned"].as_str().is_some_and(sim);
            Lida { nome: nome.into(), quando: ganhou.then(|| segundos(valor(&i["earned_time"]))), progresso: progresso(valor(&i["progress"]), valor(&i["max_progress"])) }
        })
        .collect()
}

/// GOG (Nemirtingas): { "NOME": { "unlock_time": 1700000000 } }, com -1 enquanto está bloqueada.
fn nemirtingas(dados: &Value) -> Vec<Lida> {
    let itens = dados.as_object().into_iter().flatten().filter(|(n, i)| !n.is_empty() && i.get("unlock_time").is_some());
    itens.map(|(n, i)| lida(n, Some(segundos(valor(&i["unlock_time"]))).filter(|q| *q != 0))).collect()
}

fn da_secao(texto: &str, nome: &str) -> Secao {
    secoes(texto).into_iter().find(|(n, _)| n == nome).map(|(_, s)| s).unwrap_or_default()
}

/// SKIDROW: [Achievements] NOME=1@...@data
fn skidrow(texto: &str) -> Vec<Lida> {
    let feita = |v: &str| (v.split('@').next() == Some("1")).then(|| segundos(v.rsplit('@').next().and_then(numero)));
    da_secao(texto, "Achievements").iter().map(|(n, v)| lida(n, feita(v))).collect()
}

/// 3DM: [State] NOME=0101 e [Time] NOME=data em hexadecimal
fn tres_dm(texto: &str) -> Vec<Lida> {
    let datas = da_secao(texto, "Time");
    let data = |nome: &str| ao_contrario(datas.iter().find(|(n, _)| n == nome).map(|(_, v)| v.as_str()));
    da_secao(texto, "State").iter().map(|(n, v)| lida(n, (v == "0101").then(|| data(n).unwrap_or(0) as i64 * 1000))).collect()
}

/// Tenoke: [ACHIEVEMENTS] "NOME" = {unlocked = true, time = 1700000000}
fn tenoke(texto: &str) -> Vec<Lida> {
    let itens = da_secao(texto, "ACHIEVEMENTS");
    itens
        .iter()
        .map(|(nome, v)| {
            let v = v.strip_prefix('{').unwrap_or(v);
            let dentro: Secao = v.strip_suffix('}').unwrap_or(v).split(',').filter_map(|p| p.split_once('=')).map(|(c, v)| (c.trim().into(), v.trim().into())).collect();
            let feita = campo(&dentro, &["unlocked"]).is_some_and(sim);
            lida(&nome.replace('"', ""), feita.then(|| segundos(campo(&dentro, &["time"]).and_then(numero))))
        })
        .collect()
}

fn razor(texto: &str) -> Vec<Lida> {
    let linhas = texto.split(['\r', '\n']).filter(|l| !l.is_empty());
    linhas
        .map(|l| {
            let mut p = l.split(' ');
            let nome = p.next().unwrap_or("");
            lida(nome, (p.next() == Some("1")).then(|| segundos(p.next().and_then(numero))))
        })
        .collect()
}

/// SmartSteamEmu (stats.bin): quantidade e, para cada item, 24 bytes: código do nome, data e estado.
fn stats_bin(d: &[u8]) -> Option<Vec<Lida>> {
    let n = |i: usize| Some(i32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let quantos = usize::try_from(n(0)?).ok()?;
    if d.len() != quantos.checked_mul(24)?.checked_add(4)? {
        return None;
    }
    let itens = (0..quantos).filter_map(|i| {
        let em = 4 + i * 24;
        let estado = n(em + 20)?;
        // Outro número: é um contador do jogo, e não uma conquista.
        (estado == 0 || estado == 1).then(|| lida(&format!("{CODIGO}{:08x}", n(em).unwrap_or(0) as u32), (estado == 1).then(|| segundos(n(em + 8).map(f64::from)))))
    });
    Some(itens.collect())
}

/// A cópia que a Steam guarda da página de conquistas de cada jogo.
fn da_steam(dados: &Value) -> Vec<Lida> {
    let achados = dados.as_array().into_iter().flatten().find(|p| p[0] == "achievements").map_or(&Value::Null, |p| &p[1]["data"]);
    let mut lista: Vec<Lida> = Vec::new();
    // As secretas já desbloqueadas ficam numa lista à parte; a mesma conquista pode estar nas duas.
    for item in ["vecAchievedHidden", "vecHighlight"].iter().flat_map(|l| achados[*l].as_array().into_iter().flatten()) {
        let Some(nome) = item["strID"].as_str().filter(|n| !n.is_empty()) else { continue };
        let nova = lida(nome, (item["bAchieved"] == true).then(|| segundos(valor(&item["rtUnlocked"]))));
        match lista.iter_mut().find(|l| l.nome == nome) {
            Some(velha) => *velha = nova,
            None => lista.push(nova),
        }
    }
    lista
}

/// Nada: o conteúdo não faz sentido (o emulador pode estar gravando agora).
pub fn ler(tipo: Tipo, dados: &[u8], arquivo: &str) -> Option<Vec<Lida>> {
    if dados.is_empty() {
        return Some(Vec::new());
    }
    if tipo == Tipo::SmartSteamEmu && arquivo.to_lowercase().ends_with(".bin") {
        return stats_bin(dados);
    }
    let texto = letras(dados);
    let json = || serde_json::from_str::<Value>(&texto).ok();
    let por_secao = |regra: &dyn Fn(&str, &Secao) -> Option<Lida>| secoes(&texto).iter().filter_map(|(n, s)| regra(n, s)).collect();
    Some(match tipo {
        Tipo::Goldberg | Tipo::Empress => goldberg(&json()?),
        Tipo::NemirtingasGalaxy => nemirtingas(&json()?),
        Tipo::Steam => da_steam(&json()?),
        Tipo::Codex | Tipo::Rune | Tipo::OnlineFix | Tipo::CreamApi | Tipo::UniverseLan => por_secao(&por_extenso),
        Tipo::Rld => por_secao(&hexadecimal),
        Tipo::SmartSteamEmu | Tipo::Rle => por_secao(&|n, s| por_extenso(n, s).or_else(|| hexadecimal(n, s))),
        Tipo::Skidrow => skidrow(&texto),
        Tipo::TresDm => tres_dm(&texto),
        Tipo::UserStats => tenoke(&texto),
        Tipo::Razor1911 => razor(&texto),
    })
}

pub fn ler_arquivo(tipo: Tipo, arquivo: &Path) -> Option<Vec<Lida>> {
    ler(tipo, &std::fs::read(arquivo).ok()?, &arquivo.file_name()?.to_string_lossy())
}

fn crc32(texto: &str) -> u32 {
    !texto.bytes().fold(!0u32, |mut crc, b| {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
        crc
    })
}

/// Troca os códigos pelos nomes da lista do jogo. Código que não bate com nenhum nome não vira conquista.
pub fn com_nomes<'a>(lista: Vec<Lida>, nomes: impl Iterator<Item = &'a str>) -> Vec<Lida> {
    if !lista.iter().any(|l| l.nome.starts_with(CODIGO)) {
        return lista;
    }
    let por_codigo: HashMap<String, &str> = nomes.map(|n| (format!("{CODIGO}{:08x}", crc32(n)), n)).collect();
    let trocar = |l: Lida| match l.nome.starts_with(CODIGO) {
        false => Some(l),
        true => Some(Lida { nome: por_codigo.get(&l.nome)?.to_string(), ..l }),
    };
    lista.into_iter().filter_map(trocar).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ini(tipo: Tipo, t: &str) -> Vec<Lida> {
        ler(tipo, t.as_bytes(), "a.ini").unwrap()
    }

    #[test]
    fn arquivos_ini() {
        let l = ini(Tipo::Codex, "x=1\n[A]\nAchieved=1\nUnlockTime=1700000000\n[B]\nAchieved=0\nCurProgress=3\nMaxProgress=2\n[SteamAchievements]\nCount=2");
        assert_eq!(l, [lida("A", Some(1_700_000_000_000)), Lida { nome: "B".into(), quando: None, progresso: Some((2.0, 2.0)) }]);
        assert_eq!(ini(Tipo::OnlineFix, "[A]\nachieved=true\ntimestamp=1700000"), [lida("A", Some(1_700_000_000_000))]);
        assert_eq!(ini(Tipo::Rld, "[A]\nState=01000000\nTime=00000001"), [lida("A", Some(16_777_216_000))]);
        assert_eq!(ini(Tipo::Skidrow, "[Achievements]\nA=1@0@1700000000\nB=0@0@0"), [lida("A", Some(1_700_000_000_000)), lida("B", None)]);
        assert_eq!(ini(Tipo::TresDm, "[State]\nA=0101\nB=0000\n[Time]\nA=01000000"), [lida("A", Some(1000)), lida("B", None)]);
        assert_eq!(ini(Tipo::UserStats, "[ACHIEVEMENTS]\n\"A\" = {unlocked = true, time = 5}\n\"B\" = {unlocked = false, time = 0}"), [lida("A", Some(5000)), lida("B", None)]);
        assert_eq!(ini(Tipo::Razor1911, "A 1 5\r\nB 0 0\r\n"), [lida("A", Some(5000)), lida("B", None)]);
    }

    #[test]
    fn arquivos_json() {
        let l = ini(Tipo::Goldberg, r#"{"A":{"earned":true,"earned_time":5},"B":{"earned":false,"progress":1,"max_progress":4},"C":{"name":"x"}}"#);
        assert_eq!(l, [lida("A", Some(5000)), Lida { nome: "B".into(), quando: None, progresso: Some((1.0, 4.0)) }]);
        assert_eq!(ler(Tipo::Goldberg, b"{\"A\":{", "a.json"), None);
        assert_eq!(ini(Tipo::NemirtingasGalaxy, r#"{"A":{"unlock_time":5},"B":{"unlock_time":-1}}"#), [lida("A", Some(5000)), lida("B", None)]);
        let steam = r#"[["x",{}],["achievements",{"data":{"vecHighlight":[{"strID":"A","bAchieved":true,"rtUnlocked":5}],"vecAchievedHidden":[{"strID":"A"},{"strID":"H","bAchieved":true}]}}]]"#;
        assert_eq!(ini(Tipo::Steam, steam), [lida("A", Some(5000)), lida("H", Some(0))]);
    }

    #[test]
    fn textos_largos_e_codigos() {
        let largo: Vec<u8> = [0xff, 0xfe].into_iter().chain("[A]\r\nunlocked=yes".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(ler(Tipo::Codex, &largo, "a.ini").unwrap(), [lida("A", Some(0))]);
        assert_eq!(crc32("123456789"), 0xcbf4_3926);
        let mut bin = 2i32.to_le_bytes().to_vec();
        for (codigo, estado) in [(0xcbf4_3926u32, 1i32), (7, 0)] {
            bin.extend(codigo.to_le_bytes());
            bin.extend([0; 4]);
            bin.extend(5i32.to_le_bytes());
            bin.extend([0; 8]);
            bin.extend(estado.to_le_bytes());
        }
        let l = ler(Tipo::SmartSteamEmu, &bin, "stats.bin").unwrap();
        assert_eq!(com_nomes(l, ["123456789", "outra"].into_iter()), [lida("123456789", Some(5000))]);
        assert_eq!(ler(Tipo::SmartSteamEmu, &bin[..30], "stats.bin"), None);
    }
}
