//! Pistas do nome de um jogo adicionado pelo programa (sem lista de jogos: vale para qualquer um). Lê só arquivos da
//! instalação e devolve os nomes candidatos na ordem de confiança:
//!  1. dados da loja na pasta (GOG);
//!  2. o nome que o próprio jogo declara no motor (RPG Maker, Unity, Ren'Py, Unreal);
//!  3. o nome que a pessoa deu;
//!  4. os dados internos do .exe;
//!  5. as pastas da instalação e o nome do .exe.
//! Cada candidato é limpo de versões, idiomas e etiquetas de repack.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regress::Regex;
#[cfg(debug_assertions)]
use serde_json::json;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Pista {
    pub termo: String,
    /// De onde veio (aparece no aviso quando o jogo não é achado).
    pub de: String,
    /// Só aceita nome igual na loja.
    pub exata: bool,
    /// Pasta, .exe: o jogo achado é conferido com a data do .exe.
    pub fraca: bool,
    /// Só vale se a data do .exe puder conferir o jogo achado (nomes cortados).
    pub precisa_da_data: bool,
}

fn re(texto: &str) -> Regex {
    Regex::with_flags(texto, "i").unwrap()
}

/// Troca o primeiro achado, ou todos.
fn trocar(r: &Regex, texto: &str, por: &str, todos: bool) -> String {
    let mut saida = String::new();
    let mut ate = 0;
    for m in r.find_iter(texto) {
        saida.push_str(&texto[ate..m.start()]);
        saida.push_str(por);
        ate = m.end();
        if !todos {
            break;
        }
    }
    saida.push_str(&texto[ate..]);
    saida
}

fn aparar(t: &str) -> &str {
    medusa_motor::titulo::aparar(t)
}

// ---- arquivos ----

fn dentro(pasta: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    l
}

/// Texto em UTF-8; se não for, Shift-JIS (jogos japoneses do RPG Maker) e por fim latin1.
fn ler_texto(arquivo: &Path, maior: u64) -> Option<String> {
    let m = std::fs::metadata(arquivo).ok()?;
    if !m.is_file() || m.len() > maior {
        return None;
    }
    let dados = std::fs::read(arquivo).ok()?;
    if let Ok(t) = std::str::from_utf8(&dados) {
        if !t.contains('\u{fffd}') {
            return Some(t.trim_start_matches('\u{feff}').to_string());
        }
    }
    let japones = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(&dados).map(|t| t.into_owned());
    Some(japones.unwrap_or_else(|| dados.iter().map(|b| *b as char).collect()))
}

const QUATRO_MEGAS: u64 = 4 * 1024 * 1024;

fn ler_json(arquivo: &Path, maior: u64) -> Value {
    ler_texto(arquivo, maior).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

// ---- limpeza ----

/// Etiquetas de versão, idioma, tradução e repack que nunca fazem parte do nome na loja. (Todas as vezes?)
static ETIQUETAS: LazyLock<[(Regex, bool); 9]> = LazyLock::new(|| {
    [
        (re(r"\b(?:v|ver|version|vers[aã]o|build|update|patch|rev)\s*[.\s]?\s*\d+(?:[._]\d+)*[a-z]?\b.*$"), false),
        (re(r"\b\d+(?:\.\d+){1,3}[a-z]?\b.*$"), false),
        (re(r"\b(?:pt|pt[-_ ]?br|br|ptbr|eng?|en[-_ ]?us|jp|jpn|esp?|multi\d*|multilang(?:uage)?)\b(?=$|[\s\]\)])"), true),
        (re(r"\b(?:tradu[cç][aã]o|traduzido|traduzida|legendado|legendada|dublado|dublada|portugu[eê]s|english|translated|translation|uncensored|censored)\b.*$"), false),
        (re(r"\b(?:repack|fitgirl|dodi|elamigos|kaos|gog|steamrip|onlinefix|online[-_ ]fix|portable|port[aá]til|crack(?:ed)?|codex|skidrow|plaza|empress|tenoke|rune|flt|razor1911|goldberg|preinstalled|pre[-_ ]installed)\b"), true),
        (re(r"\b(?:incl(?:uding)?|with|com)\b.*\b(?:dlcs?|updates?)\b.*$"), false),
        (re(r"\b(?:all\s+)?dlcs?\b.*$"), false),
        (re(r"\(\s*(?:19|20)\d\d\s*\)"), true),
        (re(r"\b(?:windows|win64|win32|linux|macos|mac|osx|x64|x86|64[-_ ]?bit|32[-_ ]?bit)\s*$"), false),
    ]
});

static FINAIS: LazyLock<[Regex; 13]> = LazyLock::new(|| {
    [
        r"\.(exe|lnk)$",
        r"-(?:win64|wingdk|win32)-shipping$",
        r"\s",
        r"\.(?!\d)|(?<!\d)\.",
        r"\[[^\]]*\]|\{[^}]*\}",
        r"[_]+",
        r"\.(?=[A-Za-z])",
        r"\s+-\s+(?=\S)",
        r"\(\s*\)",
        r"\s+",
        r"[\s\-–—:,;.+]+$",
        r"^[\s\-–—:,;.+]+",
        r"\.",
    ]
    .map(re)
});

pub fn limpar(cru: &str) -> String {
    let f = &*FINAIS;
    let mut t = trocar(&f[1], &trocar(&f[0], cru, "", false), "", false);
    // Nome de pasta no estilo "Jogo.Nome.v1.2.Incl.DLC": os pontos separam palavras.
    if f[2].find(&t).is_none() && t.matches('.').count() >= 2 {
        t = trocar(&f[3], &t, " ", true);
    }
    // Conteúdo entre colchetes é sempre etiqueta; parênteses, só quando são etiqueta (ano, idioma, grupo).
    t = trocar(&f[4], &t, " ", true);
    t = trocar(&f[7], &trocar(&f[6], &trocar(&f[5], &t, " ", true), " ", true), " - ", true);
    for (r, todas) in &*ETIQUETAS {
        t = trocar(r, &t, " ", *todas);
    }
    t = trocar(&f[9], &trocar(&f[8], &t, " ", true), " ", true);
    t = trocar(&f[11], &trocar(&f[10], &t, "", true), "", true);
    aparar(&t).to_string()
}

/// Nomes que não dizem qual é o jogo (do motor, de lançadores, de pastas comuns).
const COMUNS: &[&str] = &[
    "game", "games", "jogo", "jogos", "launcher", "launch", "start", "play", "run", "main", "app", "application", "client", "setup", "install", "bin", "bin32", "bin64", "binary",
    "binaries", "win64", "win32", "x86_64", "amd64", "system", "exe", "build", "builds", "dist", "portable", "x64", "x86", "x86 64", "windows", "windowsnoeditor", "shipping", "release",
    "retail", "data", "content", "common", "steamapps", "steamlibrary", "program files", "program files x86", "torrent", "torrents", "downloads", "download", "desktop", "rpg maker",
    "rpg maker vx", "rpg maker vx ace", "rpg maker mv", "rpg maker mz", "rpg maker xp", "rgss", "rgss player", "game exe", "unity", "unity player", "unityplayer", "unrealgame",
    "unreal engine", "ue4game", "ue5game", "godot", "godot engine", "nw", "nw js", "nwjs", "electron", "java", "javaw", "python", "renpy", "ren py", "love", "gamemaker", "game maker",
    "runner", "yoyo runner", "mkxp", "mkxp z", "ruby game scripting system", "rgss1 player", "rgss2 player", "rgss3 player", "rpg maker player", "unity engine", "bootstrappackagedgame",
    "bootstrap packaged game", "unreal engine 4", "unreal engine 5", "game launcher", "launcher application", "dosbox", "scummvm", "emulator", "default", "new folder", "nova pasta",
    "jogos torrent", "torrent jogos", "games torrent", "steam", "gog games",
];

fn chave(t: &str) -> String {
    static FORA: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"[^\p{L}\p{N}]+").unwrap());
    aparar(&FORA.replace_all(&t.to_lowercase(), " ")).to_string()
}

fn comum(t: &str) -> bool {
    static NUMERO: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^(?:[0-9]+|(?:game|jogo)\s*[0-9]*)$").unwrap());
    let k = chave(t);
    k.encode_utf16().count() < 2 || COMUNS.contains(&k.as_str()) || NUMERO.is_match(&k)
}

// ---- o .exe ----

fn achar_de_tras(d: &[u8], procurado: &[u8], ate: usize) -> Option<usize> {
    let ate = (ate + procurado.len()).min(d.len());
    d[..ate].windows(procurado.len()).rposition(|j| j == procurado)
}

/// Textos de versão do .exe: (ProductName, FileDescription).
fn nomes_internos(arquivo: &Path) -> (Option<String>, Option<String>) {
    let ler = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(arquivo)?;
        let m = f.metadata()?;
        if !m.is_file() {
            return Err(std::io::Error::other("não é um arquivo"));
        }
        // O recurso de versão fica no fim do arquivo na prática; arquivos grandes: só os últimos 8 MB.
        if m.len() > 64 * 1024 * 1024 {
            f.seek(SeekFrom::Start(m.len() - 8 * 1024 * 1024))?;
        }
        let mut d = Vec::new();
        f.read_to_end(&mut d)?;
        Ok(d)
    };
    let Ok(d) = ler() else { return (None, None) };
    let par = |i: usize| Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?));
    let valor = |nome: &str| {
        let procurado: Vec<u8> = nome.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let mut em = achar_de_tras(&d, &procurado, d.len());
        while let Some(onde) = em {
            let mut i = onde + procurado.len();
            while par(i) == Some(0) {
                i += 2;
            }
            let mut letras = Vec::new();
            while let Some(c) = par(i + letras.len() * 2).filter(|c| *c != 0 && letras.len() < 256) {
                letras.push(c);
            }
            let t = String::from_utf16_lossy(&letras);
            let t = aparar(&t);
            if t.chars().any(char::is_alphabetic) && !t.chars().any(|c| c < ' ') {
                return Some(t.to_string());
            }
            em = if onde > 0 { achar_de_tras(&d, &procurado, onde - 1) } else { None };
        }
        None
    };
    (valor("ProductName"), valor("FileDescription"))
}

/// Quando o .exe foi gerado, em milésimos. Nada quando não dá para confiar: motores que usam um .exe igual em todos os jogos, ou
/// uma data absurda (alguns compiladores gravam outra coisa no lugar).
pub fn data_do_exe(programa: &str) -> Option<i64> {
    let arquivo = Path::new(programa);
    if programa.is_empty() || !arquivo.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return None;
    }
    let pasta = arquivo.parent()?;
    let padrao = dentro(pasta).iter().map(|n| n.to_lowercase()).any(|n| {
        ["game.ini", "unityplayer.dll", "nw.dll", "package.json", "renpy", "data.win", "www"].contains(&n.as_str())
            || n.starts_with("rgss") && n.ends_with(".dll") && n[4..n.len() - 4].chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || n.ends_with("_data")
            || n.ends_with(".pck")
    });
    let da_unreal = programa.to_lowercase().replace('\\', "/").contains("/binaries/") || pasta.parent().is_some_and(|a| dentro(a).iter().any(|n| n.eq_ignore_ascii_case("engine")));
    if padrao || da_unreal {
        return None;
    }
    let mut d = vec![0u8; 4096];
    let _ = std::fs::File::open(arquivo).ok()?.read(&mut d).ok()?;
    let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
    let pe = (&d[..2] == b"MZ").then(|| n(0x3c)).flatten()? as usize;
    if pe + 12 > d.len() || &d[pe..pe + 4] != b"PE\0\0" {
        return None;
    }
    let quando = n(pe + 8)? as i64 * 1000;
    // 1º de janeiro de 1995 até amanhã.
    (788_918_400_000..=super::util::agora_ms() + 86_400_000).contains(&quando).then_some(quando)
}

// ---- as fontes ----

fn partes(p: &Path) -> Vec<String> {
    p.to_string_lossy().split(['/', '\\']).map(String::from).collect()
}

/// Nome que o jogo declara nos arquivos do motor, procurando na pasta do .exe e até 2 acima.
fn do_motor(pasta: &Path) -> Vec<(String, &'static str)> {
    static GOG: LazyLock<Regex> = LazyLock::new(|| re(r"^goggame-\d+\.info$"));
    static TITULO: LazyLock<Regex> = LazyLock::new(|| Regex::with_flags(r"^\s*Title\s*=\s*(.+?)\s*$", "im").unwrap());
    static RENPY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"config\.name\s*=\s*_?\(?\s*["'](.+?)["']"#).unwrap());
    let mut achados: Vec<(String, &'static str)> = Vec::new();
    let mut por = |v: Option<String>, de: &'static str| achados.extend(v.map(|t| aparar(&t).to_string()).filter(|t| !t.is_empty()).map(|t| (t, de)));
    let texto = |v: &Value| v.as_str().map(String::from);
    let capturado = |r: &Regex, t: &str| r.find(t).and_then(|m| m.group(1)).map(|g| t[g].to_string());
    let mut pastas: Vec<PathBuf> = Vec::new();
    for p in [pasta, pasta.parent().unwrap_or(pasta), pasta.parent().and_then(Path::parent).unwrap_or(Path::new("/"))] {
        if !pastas.iter().any(|x| x == p) {
            pastas.push(p.into());
        }
    }
    for p in &pastas {
        let nomes = dentro(p);
        if let Some(gog) = nomes.iter().find(|n| GOG.find(n).is_some()) {
            por(texto(&ler_json(&p.join(gog), QUATRO_MEGAS)["name"]), "dados da GOG na pasta");
        }
        if let Some(ini) = nomes.iter().find(|n| n.eq_ignore_ascii_case("Game.ini")) {
            por(ler_texto(&p.join(ini), QUATRO_MEGAS).and_then(|t| capturado(&TITULO, &t)), "Game.ini do RPG Maker");
        }
        for base in [p.join("www"), p.clone()] {
            por(texto(&ler_json(&base.join("data/System.json"), 4 * QUATRO_MEGAS)["gameTitle"]), "System.json do RPG Maker");
        }
        let pacote = ler_json(&p.join("package.json"), QUATRO_MEGAS);
        por(texto(&pacote["window"]["title"]), "package.json do jogo");
        por(texto(&pacote["productName"]), "package.json do jogo");
        por(ler_texto(&p.join("game/options.rpy"), QUATRO_MEGAS).and_then(|t| capturado(&RENPY, &t)), "options.rpy do Ren'Py");
    }
    // Unity (<exe>_Data/app.info: empresa e produto)
    for n in dentro(pasta).iter().filter(|n| n.to_lowercase().ends_with("_data")) {
        por(ler_texto(&pasta.join(n).join("app.info"), QUATRO_MEGAS).and_then(|t| t.lines().nth(1).map(String::from)), "app.info da Unity");
        por(Some(n[..n.len() - 5].to_string()), "pasta _Data da Unity");
    }
    // Unreal: <Projeto>/Binaries/Win64/<Projeto>-Win64-Shipping.exe → o projeto é a pasta acima de Binaries.
    let caminho = partes(pasta);
    if let Some(i) = caminho.iter().rposition(|p| p.eq_ignore_ascii_case("binaries")).filter(|i| *i > 0) {
        por(Some(caminho[i - 1].clone()), "projeto do Unreal");
    }
    achados
}

fn palavras(t: &str) -> HashSet<String> {
    chave(&limpar(t)).split(' ').filter(|p| p.encode_utf16().count() > 1).map(String::from).collect()
}

fn parentes(a: &str, b: &str) -> bool {
    let outras = palavras(b);
    palavras(a).iter().any(|p| p.encode_utf16().count() >= 3 && outras.iter().any(|o| o.starts_with(p.as_str()) || p.starts_with(o.as_str())))
}

/// Pastas da instalação: a do .exe e as de cima que têm a ver com ela (uma pasta acima sem relação costuma ser o estúdio ou a
/// biblioteca, não o jogo).
fn das_pastas(pasta: &Path, exe: &str) -> Vec<String> {
    static BIBLIOTECA: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:jogos|games|torrents?|downloads?|steamlibrary|programas|programs|tmp|temp)\b"));
    let serve = |n: &str| !n.is_empty() && BIBLIOTECA.find(n).is_none() && !comum(&limpar(n));
    let caminho = partes(pasta);
    if let Some(i) = caminho.iter().rposition(|p| p.eq_ignore_ascii_case("binaries")).filter(|i| *i > 1) {
        let raiz = &caminho[i - 2];
        return if serve(raiz) { vec![raiz.clone()] } else { Vec::new() };
    }
    let mut nomes: Vec<String> = Vec::new();
    for p in pasta.ancestors().take(4).filter(|p| p.parent().is_some()) {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !serve(&n) {
            continue;
        }
        if !nomes.is_empty() && !parentes(&n, &nomes[0]) && !parentes(&n, exe) {
            break;
        }
        nomes.push(n);
        if nomes.len() == 3 {
            break;
        }
    }
    nomes
}

/// Inícios do nome que terminam num número de sequência ("Resident Evil 2 Biohazard RE2" → "Resident Evil 2").
fn ate_o_numero(t: &str) -> Vec<String> {
    static NUMERO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\d{1,2}|[ivx]{1,4})$"));
    let p: Vec<&str> = t.split_whitespace().collect();
    (1..p.len().saturating_sub(1)).filter(|i| NUMERO.find(p[*i]).is_some()).map(|i| p[..=i].join(" ")).collect()
}

/// O nome sem os finais de edição, palavra por palavra (nunca tira um número nem deixa menos de 2 palavras).
fn sem_a_edicao(t: &str) -> Vec<String> {
    static EDICAO: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:edition|edição|edicao|remastered|remasterizado|remaster|definitive|definitivo|goty|deluxe|complete|completo|hd|anniversary|enhanced|ultimate|director'?s|cut)$")
    });
    static NUMERO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\d{1,4}|[ivx]{1,4})$"));
    let p: Vec<&str> = t.split_whitespace().collect();
    if p.last().is_none_or(|u| EDICAO.find(u).is_none()) {
        return Vec::new();
    }
    (2..p.len()).rev().take_while(|n| NUMERO.find(p[*n]).is_none()).map(|n| p[..n].join(" ")).collect()
}

/// Todos os nomes candidatos, limpos, sem repetição e na ordem de confiança.
pub fn nomes(titulo: &str, programa: &str) -> Vec<Pista> {
    let exe = Some(Path::new(programa)).filter(|p| p.is_absolute());
    let pasta = exe.and_then(Path::parent);
    let nome_do_exe = exe.and_then(Path::file_name).map(|n| trocar(&FINAIS[0], &n.to_string_lossy(), "", false)).unwrap_or_default();
    // (nome, de onde, exata, fraca)
    let mut crus: Vec<(String, String, bool, bool)> = Vec::new();
    if let Some(p) = pasta {
        crus.extend(do_motor(p).into_iter().map(|(t, de)| (t, de.to_string(), de.starts_with("pasta _Data"), false)));
    }
    // Nome dado = nome do .exe: a pessoa não escolheu um nome; vale como pista fraca.
    if nome_do_exe.is_empty() || chave(&limpar(titulo)) != chave(&limpar(&nome_do_exe)) {
        crus.push((titulo.into(), "nome do jogo na biblioteca".into(), false, false));
    }
    if let Some(exe) = exe.filter(|e| e.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))) {
        let (produto, descricao) = nomes_internos(exe);
        crus.extend([produto, descricao].into_iter().flatten().map(|t| (t, "dados internos do .exe".to_string(), true, true)));
    }
    if let Some(p) = pasta {
        crus.extend(das_pastas(p, &nome_do_exe).into_iter().map(|t| (t, "pasta do jogo".to_string(), true, true)));
    }
    if !nome_do_exe.is_empty() {
        crus.push((nome_do_exe, "nome do .exe".into(), true, true));
    }

    let mut lista: Vec<Pista> = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    let mut por = |lista: &mut Vec<Pista>, t: &str, de: String, exata: bool, fraca: bool, precisa_da_data: bool| {
        let limpo = limpar(t);
        let k = chave(&limpo);
        if comum(&limpo) || vistos.contains(&k) {
            return;
        }
        // Pista fraca que é o fim de uma anterior ("downpour" × pasta "Silent Hill Downpour"): a anterior tem o nome da série
        // antes; o fim sozinho acharia outro jogo de nome curto. (O início continua valendo.)
        if fraca && !precisa_da_data && lista.iter().any(|p| chave(&p.termo).ends_with(&format!(" {k}"))) {
            return;
        }
        vistos.insert(k);
        lista.push(Pista { termo: limpo, de, exata, fraca, precisa_da_data });
    };
    for (t, de, exata, fraca) in crus {
        por(&mut lista, &t, de, exata, fraca, false);
    }
    for p in lista.clone() {
        for curto in sem_a_edicao(&p.termo) {
            por(&mut lista, &curto, format!("{} (sem a edição)", p.de), true, true, false);
        }
    }
    for p in lista.clone() {
        for curto in ate_o_numero(&p.termo) {
            por(&mut lista, &curto, format!("{} (início)", p.de), true, true, true);
        }
    }
    lista
}

/// Para comparar com a Medusa original.
#[cfg(debug_assertions)]
pub fn em_json(titulo: &str, programa: &str) -> Value {
    let lista: Vec<Value> = nomes(titulo, programa)
        .iter()
        .map(|p| {
            let mut v = json!({ "term": p.termo, "source": p.de, "strict": p.exata, "weak": p.fraca });
            if p.precisa_da_data {
                v["needsDate"] = json!(true);
            }
            v
        })
        .collect();
    json!({ "clues": lista, "date": data_do_exe(programa) })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn limpa_os_nomes() {
        for (cru, limpo) in [
            ("Black Souls V 0.5.9 PT-BR", "Black Souls"),
            ("Hollow.Knight.Silksong.v1.0.28.Incl.DLC", "Hollow Knight Silksong"),
            ("[FitGirl Repack] Celeste (2018)", "Celeste"),
            ("Jogo_Bom-Win64-Shipping.exe", "Jogo Bom"),
            ("Katana ZERO - Tradução", "Katana ZERO"),
        ] {
            assert_eq!(limpar(cru), limpo, "{cru}");
        }
        assert!(comum("Game") && comum("jogo 2") && comum("12") && !comum("Celeste"));
        assert_eq!(ate_o_numero("Resident Evil 2 Biohazard RE2"), ["Resident Evil 2"]);
        assert_eq!(sem_a_edicao("Skyrim Special Enhanced Edition"), ["Skyrim Special Enhanced", "Skyrim Special"]);
    }
}
