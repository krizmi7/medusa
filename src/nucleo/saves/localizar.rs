//! Onde cada jogo guarda os saves, quando ninguém diz: pela regra do motor do jogo, pelas pastas dos emuladores da Steam, pelo
//! nome, ou pelo que foi gravado durante a partida. Só lê. As mesmas regras de libre/save-locator.cjs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::{Regex, RegexBuilder};

use super::wine::{pastas_dos_emuladores, Pastas};
use crate::nucleo::util;

/// Um lugar e quais arquivos dele ("Save*.rvdata2"; "**" = tudo, menos registros e caches).
#[derive(Clone, Debug, PartialEq)]
pub struct Lugar {
    pub pasta: PathBuf,
    pub padrao: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Achado {
    pub arquivo: PathBuf,
    pub bytes: u64,
    pub quando: i64,
}

#[derive(Clone, Debug)]
pub struct Resultado {
    pub fonte: &'static str,
    pub motor: Option<String>,
    pub motivo: String,
    pub lugares: Vec<Lugar>,
    pub arquivos: Vec<Achado>,
}

pub struct Jogo {
    pub titulo: String,
    pub programa: Option<PathBuf>,
    pub appids: Vec<String>,
}

fn regra(t: &str) -> Regex {
    RegexBuilder::new(t).case_insensitive(true).build().unwrap()
}

macro_rules! regras {
    ($($nome:ident = $texto:expr;)*) => { $(static $nome: LazyLock<Regex> = LazyLock::new(|| regra($texto));)* };
}
regras! {
    PASTA_RUIDO = r"^(cache|caches|gpucache|gpu ?cache|code ?cache|shadercache|shader ?cache|shaders|dxcache|glcache|d3dscache|grshadercache|graphitedawncache|dawn.*cache|logs?|crash(es|dumps|reports|pad)?|crash ?reports?(client|er)?|crashreportclient|dumps?|temp|tmp|webcache|analytics|telemetry|unity|screenshots?|__pycache__|blob_storage|service worker|indexeddb|local storage|session storage|cookies|network|mods?|workshop|downloads?|movies?|videos?|node_modules|\.medusa-traducao|\.git|\.svn|\.vs|\.idea|dist|build|out|target)$";
    ARQUIVO_RUIDO = r"(\.log|\.log\.[0-9]+|\.tmp|\.temp|\.dmp|\.mdmp|\.lock|\.pid|\.etl|\.crash|\.lnk|\.url)$|^(player(-prev)?\.log|output_log\.txt|desktop\.ini|thumbs\.db|\.ds_store|crash.*\.txt|log\.txt|errorlog.*)$";
    DO_JOGO = r"\.(exe|dll|pak|pck|ucas|utoc|bundle|assets|ress|resource|bank|wem|bnk|ogg|wav|mp3|mp4|webm|bik|usm|png|jpe?g|dds|ttf|otf|rgss[23]?a|rgssad|asar|so|dylib|py[cd]?|rpyc|rpa|rpy|js|html|css|map)$";
    AJUSTES = r"^(?:.*[_.\- ])?(?:config|settings?|options?|preferences|prefs|graphics|video|audio|input|controls|keybinds?|bindings|launcher|engine|gameusersettings|scalability|[a-z0-9]+_emu|steam_api|cream_api|onlinefix|system)(?:[_.\- ].*)?\.(?:ini|cfg|conf|config|xml|json|txt|toml|ya?ml)$";
    CARA_DE_SAVE = r"(save|slot|profile|progress|persist|checkpoint|autosave|quicksave|savegame|savedata|player|user|global|settings|config|options|\.sav$|\.sl2$|\.es3$)";
    CONTINUACAO = r"^([0-9]+|i{1,3}|iv|vi{0,3}|ix|x)$";
    MESMO_JOGO = r"^(?:the|a|remaster(?:ed)?|remake|definitive|enhanced|complete|ultimate|deluxe|premium|gold|special|anniversary|directors?|cut|goty|gameoftheyear|collectors?|final|edition|version|hd|redux|reloaded|vr|demo|beta|game|games|saves?|savedata|savegames?|data|user|profiles?|pc|win(?:dows)?|win64|win32|x64|x86|steam|gog|epic|ptbr|en|(?:19|20)[0-9][0-9])+$";
    FIM_EXE = r"-(win64|win32|wingdk|wingdk-shipping)(-shipping)?$";
    FIM_EXE2 = r"[-_ ]?(shipping|x64|x86|64|32|launcher|game)$";
    ENTRE_COLCHETES = r"[\[(].*?[\])]";
    VERSAO = r"\b(v|ver|version)\s*[0-9][\w.]*";
    IDIOMAS = r"\b(pt-?br|en|eng|multi[0-9]*|repack|portable|goty|deluxe|edition)\b";
    PASTA_SAVE = r"^(saves?|savedata|save ?games?|savegame|userdata|profiles?)$";
    CAMINHO_SAVE = r"(^|[\\/])(saves?|savedata|save ?games?|remote|profiles?)([\\/]|$)";
    DO_MOTOR = r"^(data|graphics|audio|system|fonts|movies|bonus)$";
    PASTA_DO_RENPY = r#"config\.save_directory\s*=\s*["']([^"']+)["']"#;
    FIM_NUMERO = r"-[0-9]+$";
}

/// Pastas de programas comuns: nunca são de jogo.
const DE_PROGRAMAS: &[&str] = &[
    "microsoft", "google", "mozilla", "packages", "temp", "nvidia", "nvidiacorporation", "amd", "ati", "intel", "steam", "discord", "code", "npm", "npmcache", "pip", "claude", "anthropic", "medusa",
    "medusalauncher", "hydra", "hydralauncher", "hydralivrelocal", "rclone", "ludusavi", "comms", "connecteddevicesplatform", "crashdumps", "spotify", "opera", "operasoftware", "bravesoftware",
    "microsoftedge", "kaspersky", "kasperskylab", "adobe", "apple", "applecomputer", "zoom", "slack", "telegramdesktop", "whatsapp", "obsstudio", "epicgameslauncher", "unrealengine", "unity",
    "unitytechnologies", "gog", "gogcom", "galaxy", "ubisoft", "ea", "electronicarts", "origin", "battlenet", "blizzardentertainment", "riotgames", "programs", "githubdesktop", "github", "jetbrains",
    "python", "nodejs", "yarn", "electron", "squirreltemp", "virtualstore", "d3dscache", "fontcache", "history", "mygames", "savedgames", "documents", "desktop", "downloads", "onedrive", "dropbox",
    "googledrive", "icloud", "goldbergsteamemusaves", "gsesaves", "crashreportclient", "steamvr", "openvr", "obs", "vlc", "7zip", "winrar",
];

/// "Black Souls Remastered V 0.6.7h" vira "blacksoulsremasteredv067h".
pub fn norma(t: &str) -> String {
    let decomposto = DecomposingNormalizerBorrowed::new_nfd().normalize(t);
    let sem_acento: String = decomposto.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    sem_acento.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

fn de_programa(nome: &str) -> bool {
    DE_PROGRAMAS.contains(&norma(nome).as_str())
}

struct Entrada {
    nome: String,
    pasta: bool,
    arquivo: bool,
}

fn listar(pasta: &Path) -> Vec<Entrada> {
    let mut l: Vec<Entrada> = std::fs::read_dir(pasta)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let tipo = e.file_type().ok()?;
            Some(Entrada { nome: e.file_name().to_string_lossy().into_owned(), pasta: tipo.is_dir(), arquivo: tipo.is_file() })
        })
        .collect();
    l.sort_unstable_by(|a, b| a.nome.cmp(&b.nome));
    l
}

fn nome_de(a: &Path) -> String {
    a.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn extensao(nome: &str) -> String {
    Path::new(nome).extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy().to_lowercase()))
}

fn mesmo(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn ler(arquivo: &Path, maior: u64) -> Option<String> {
    std::fs::metadata(arquivo).ok().filter(|m| m.is_file() && m.len() <= maior)?;
    Some(String::from_utf8_lossy(&std::fs::read(arquivo).ok()?).into_owned())
}

pub fn so_ajustes(arquivo: &Path) -> bool {
    AJUSTES.is_match(&nome_de(arquivo))
}

// ---- os arquivos de um lugar ----

fn do_padrao(padrao: &str) -> Regex {
    let mut t = String::from("^");
    let mut l = padrao.replace('\\', "/").chars().collect::<Vec<_>>().into_iter().peekable();
    while let Some(c) = l.next() {
        match c {
            '*' if l.peek() == Some(&'*') => {
                l.next();
                l.next_if_eq(&'/');
                t.push_str(".*");
            }
            '*' => t.push_str("[^/]*"),
            '?' => t.push_str("[^/]"),
            c => t.push_str(&regex::escape(&c.to_string())),
        }
    }
    regra(&(t + "$"))
}

pub fn arquivos_de(lugar: &Lugar) -> Vec<Achado> {
    arquivos_ate(lugar, 2000)
}

fn arquivos_ate(lugar: &Lugar, limite: usize) -> Vec<Achado> {
    struct Busca {
        regra: Regex,
        fundo: bool,
        limite: usize,
        achados: Vec<Achado>,
    }
    fn andar(b: &mut Busca, pasta: &Path, relativo: &str, nivel: u8) {
        if nivel > 6 {
            return;
        }
        for e in listar(pasta) {
            if b.achados.len() >= b.limite {
                return;
            }
            let inteiro = pasta.join(&e.nome);
            let r = if relativo.is_empty() { e.nome.clone() } else { format!("{relativo}/{}", e.nome) };
            if e.pasta {
                if b.fundo && !PASTA_RUIDO.is_match(&e.nome) {
                    andar(b, &inteiro, &r, nivel + 1);
                }
            } else if e.arquivo && !ARQUIVO_RUIDO.is_match(&e.nome) && b.regra.is_match(&r) {
                if let Ok(m) = std::fs::metadata(&inteiro) {
                    b.achados.push(Achado { arquivo: inteiro, bytes: m.len(), quando: quando(&m) });
                }
            }
        }
    }
    let padrao = if lugar.padrao.is_empty() { "**" } else { &lugar.padrao };
    let mut b = Busca { regra: do_padrao(padrao), fundo: padrao.contains('/') || padrao.contains("**"), limite, achados: Vec::new() };
    if lugar.pasta.is_dir() {
        andar(&mut b, &lugar.pasta, "", 0);
    }
    b.achados
}

pub fn quando(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

fn sem_curinga(t: &str) -> String {
    t.replace('\\', "/").chars().fold(String::new(), |mut s, c| {
        match c {
            ']' => s.push_str("[]]"),
            '[' | '*' | '?' | '{' | '}' => s.extend(['[', c, ']']),
            c => s.push(c),
        }
        s
    })
}

/// Os lugares como o Ludusavi os entende. Um "**" vira a lista do que há hoje na pasta, sem registros nem caches.
pub fn para_o_ludusavi(lugares: &[Lugar]) -> Vec<String> {
    let mut saida: Vec<String> = Vec::new();
    let mut por = |t: String| {
        if !saida.contains(&t) {
            saida.push(t);
        }
    };
    for l in lugares {
        let base = sem_curinga(l.pasta.to_string_lossy().trim_end_matches(['/', '\\']));
        let padrao = l.padrao.replace('\\', "/");
        if !padrao.is_empty() && padrao != "**" {
            por(format!("{base}/{padrao}"));
            continue;
        }
        for e in listar(&l.pasta) {
            if e.pasta && !PASTA_RUIDO.is_match(&e.nome) {
                por(format!("{base}/{}/**", sem_curinga(&e.nome)));
            } else if e.arquivo && !ARQUIVO_RUIDO.is_match(&e.nome) && !DO_JOGO.is_match(&e.nome) {
                por(format!("{base}/{}", sem_curinga(&e.nome)));
            }
        }
    }
    saida
}

// ---- o nome do jogo ----

/// Os nomes pelos quais o jogo pode aparecer nas pastas.
pub fn nomes_do_jogo(j: &Jogo) -> Vec<String> {
    let mut saida: Vec<String> = Vec::new();
    let mut por = |t: &str| {
        let n = norma(t);
        if n.len() >= 3 && !saida.contains(&n) {
            saida.push(n);
        }
    };
    por(&j.titulo);
    if let Some(programa) = &j.programa {
        let base = programa.file_stem().unwrap_or_default().to_string_lossy();
        por(&FIM_EXE2.replace(&FIM_EXE.replace(&base, ""), ""));
        let pasta = programa.parent().map(nome_de).unwrap_or_default();
        let pasta = ENTRE_COLCHETES.replace_all(&pasta, " ");
        let pasta = VERSAO.replace_all(&pasta, " ");
        let pasta = IDIOMAS.replace_all(&pasta, " ").into_owned();
        por(&pasta);
        // E sem a última palavra ("Remastered", "Definitive"...). O número da continuação fica: é outro jogo.
        let palavras: Vec<&str> = pasta.split_whitespace().collect();
        if palavras.len() > 2 && !CONTINUACAO.is_match(palavras[palavras.len() - 1]) {
            por(&palavras[..palavras.len() - 1].join(" "));
        }
    }
    saida
}

/// Quanto o nome de uma pasta se parece com o jogo: 0 = nada, 3 = igual.
fn parecido(pasta: &str, nomes: &[String]) -> i32 {
    let nome = norma(pasta);
    if nome.len() < 3 {
        return 0;
    }
    let mut melhor = 0;
    for n in nomes {
        if nome == *n {
            return 3;
        }
        if nome.len().min(n.len()) < 5 || !(nome.contains(n.as_str()) || n.contains(nome.as_str())) {
            continue;
        }
        // "SilentHill2" não é a pasta de "Silent Hill": o que sobra não pode ser outro jogo da série.
        let (curto, longo) = if nome.len() <= n.len() { (&nome, n) } else { (n, &nome) };
        let resto = longo.replacen(curto.as_str(), "", 1);
        let outro = if *longo == nome { !MESMO_JOGO.is_match(&resto) } else { longo.starts_with(curto.as_str()) && resto.starts_with(|c: char| c.is_ascii_digit()) && !MESMO_JOGO.is_match(&resto) };
        if !CONTINUACAO.is_match(&resto) && !outro && curto.len() * 2 >= longo.len() {
            melhor = melhor.max(2);
        }
    }
    melhor
}

/// A pasta com o nome mais parecido.
fn mais_parecida(raiz: &Path, nomes: &[String], vale: impl Fn(&str) -> bool, nome: impl Fn(&str) -> String) -> Option<PathBuf> {
    let mut achadas: Vec<(i32, String)> =
        listar(raiz).into_iter().filter(|e| e.pasta && vale(&e.nome)).map(|e| (parecido(&nome(&e.nome), nomes), e.nome)).filter(|e| e.0 >= 2).collect();
    achadas.sort_by_key(|e| -e.0);
    achadas.into_iter().next().map(|e| raiz.join(e.1))
}

// ---- 1. motores ----

type DoMotor = (String, Vec<Lugar>, String);

fn tudo(pasta: PathBuf) -> Lugar {
    Lugar { pasta, padrao: "**".into() }
}

fn rpg_maker_antigo(dir: &Path) -> Option<DoMotor> {
    if !dir.join("Game.ini").is_file() {
        return None;
    }
    let tem = |n: &str| dir.join(n).exists();
    let (versao, ext) = if tem("Game.rgss3a") || tem("Data/Scripts.rvdata2") || tem("System/RGSS301.dll") || tem("System/RGSS300.dll") {
        ("VX Ace", "rvdata2")
    } else if tem("Game.rgss2a") || tem("Data/Scripts.rvdata") {
        ("VX", "rvdata")
    } else if tem("Game.rgssad") || tem("Data/Scripts.rxdata") {
        ("XP", "rxdata")
    } else {
        return None;
    };
    let final_certo = format!(".{ext}");
    let com_saves = |p: &Path| listar(p).iter().any(|e| e.arquivo && extensao(&e.nome) == final_certo);
    let mut lugares: Vec<Lugar> = listar(dir)
        .into_iter()
        .filter(|e| e.pasta && !DO_MOTOR.is_match(&e.nome))
        .map(|e| dir.join(e.nome))
        .filter(|p| com_saves(p))
        .map(|pasta| Lugar { pasta, padrao: format!("*.{ext}") })
        .collect();
    if com_saves(dir) || lugares.is_empty() {
        lugares.insert(0, Lugar { pasta: dir.into(), padrao: format!("Save*.{ext}") });
    }
    Some((format!("RPG Maker {versao}"), lugares, format!("RPG Maker {versao}: arquivos Save*.{ext}")))
}

fn rpg_maker_novo(dir: &Path) -> Option<DoMotor> {
    let www = dir.join("www");
    if www.is_dir() && (www.join("js/rpg_core.js").is_file() || www.join("save").is_dir()) {
        return Some(("RPG Maker MV".into(), vec![Lugar { pasta: www.join("save"), padrao: "*.rpgsave".into() }], "RPG Maker MV: pasta www\\save".into()));
    }
    let save = dir.join("save");
    if dir.join("js/rmmz_core.js").is_file() || listar(&save).iter().any(|e| extensao(&e.nome) == ".rmmzsave") {
        return Some(("RPG Maker MZ".into(), vec![Lugar { pasta: save, padrao: "*.rmmzsave".into() }], "RPG Maker MZ: pasta save".into()));
    }
    None
}

fn renpy(dir: &Path, p: &Pastas, nomes: &[String]) -> Option<DoMotor> {
    if !dir.join("renpy").is_dir() || !dir.join("game").is_dir() {
        return None;
    }
    let mut lugares = vec![tudo(dir.join("game/saves"))];
    let raiz = p.roaming.join("RenPy");
    let opcoes = ler(&dir.join("game/options.rpy"), 256 * 1024).unwrap_or_default();
    if let Some(c) = PASTA_DO_RENPY.captures(&opcoes) {
        lugares.push(tudo(raiz.join(&c[1])));
    } else if let Some(p) = mais_parecida(&raiz, nomes, |_| true, |n| FIM_NUMERO.replace(n, "").into_owned()) {
        lugares.push(tudo(p));
    }
    Some(("Ren'Py".into(), lugares, "Ren'Py: pasta game\\saves e AppData\\Roaming\\RenPy".into()))
}

fn unity(dir: &Path, p: &Pastas, base: &str) -> Option<DoMotor> {
    let dados: Vec<String> = listar(dir).into_iter().filter(|e| e.pasta && e.nome.to_lowercase().ends_with("_data")).map(|e| e.nome).collect();
    let certa = dados.iter().find(|n| norma(&n[..n.len() - 5]) == norma(base)).or(dados.first())?;
    let info = ler(&dir.join(certa).join("app.info"), 4096)?;
    let mut linhas = info.lines().map(str::trim);
    let (empresa, produto) = (linhas.next().filter(|t| !t.is_empty())?, linhas.next().filter(|t| !t.is_empty())?);
    Some(("Unity".into(), vec![tudo(p.low.join(empresa).join(produto))], format!("Unity: AppData\\LocalLow\\{empresa}\\{produto}")))
}

fn unreal(programa: &Path, p: &Pastas) -> Option<DoMotor> {
    // <Raiz>/<Projeto>/Binaries/Win64/<Projeto>-Win64-Shipping.exe, ou um .exe na raiz com essa estrutura ao lado.
    let texto = programa.to_string_lossy();
    let partes: Vec<&str> = texto.split('/').collect();
    let bin = (0..partes.len()).find(|&i| partes[i].eq_ignore_ascii_case("binaries") && partes.get(i + 1).is_some_and(|x| ["win64", "win32", "wingdk"].contains(&x.to_lowercase().as_str())));
    let (projeto, base) = match bin {
        Some(b) if b > 1 => (partes[b - 1].to_string(), PathBuf::from(partes[..b - 1].join("/"))),
        _ => {
            let dir = programa.parent()?;
            let e = listar(dir).into_iter().find(|e| e.pasta && !e.nome.eq_ignore_ascii_case("engine") && dir.join(&e.nome).join("Binaries").is_dir())?;
            (e.nome, dir.into())
        }
    };
    let candidatos = [p.local.join(&projeto), base.join(&projeto), p.documentos.join("My Games").join(&projeto)].map(|x| tudo(x.join("Saved/SaveGames")));
    let existem: Vec<Lugar> = candidatos.iter().filter(|l| l.pasta.is_dir()).cloned().collect();
    let lugares = if existem.is_empty() { candidatos[..1].to_vec() } else { existem };
    Some(("Unreal Engine".into(), lugares, format!("Unreal Engine: {projeto}\\Saved\\SaveGames")))
}

fn gamemaker(dir: &Path, p: &Pastas, nomes: &[String], base: &str) -> Option<DoMotor> {
    if !dir.join("data.win").is_file() && !dir.join("game.unx").is_file() {
        return None;
    }
    let direta = p.local.join(base);
    if direta.is_dir() {
        return Some(("GameMaker".into(), vec![tudo(direta)], format!("GameMaker: AppData\\Local\\{base}")));
    }
    let pasta = mais_parecida(&p.local, nomes, |n| !de_programa(n), str::to_string).unwrap_or(direta);
    Some(("GameMaker".into(), vec![tudo(pasta)], "GameMaker: AppData\\Local".into()))
}

fn godot(dir: &Path, p: &Pastas, nomes: &[String], base: &str) -> Option<DoMotor> {
    if !listar(dir).iter().any(|e| e.arquivo && extensao(&e.nome) == ".pck") {
        return None;
    }
    let usuario = p.roaming.join("Godot/app_userdata");
    for raiz in [&usuario, &p.roaming] {
        if let Some(pasta) = mais_parecida(raiz, nomes, |n| !de_programa(n), str::to_string) {
            return Some(("Godot".into(), vec![tudo(pasta)], "Godot: AppData\\Roaming".into()));
        }
    }
    Some(("Godot".into(), vec![tudo(usuario.join(base))], "Godot: AppData\\Roaming\\Godot".into()))
}

fn pelo_motor(j: &Jogo, p: &Pastas) -> Option<DoMotor> {
    let programa = j.programa.as_deref().filter(|p| p.is_absolute())?;
    let dir = programa.parent()?;
    let base = programa.file_stem()?.to_string_lossy();
    let nomes = nomes_do_jogo(j);
    rpg_maker_antigo(dir)
        .or_else(|| rpg_maker_novo(dir))
        .or_else(|| renpy(dir, p, &nomes))
        .or_else(|| unity(dir, p, &base))
        .or_else(|| unreal(programa, p))
        .or_else(|| gamemaker(dir, p, &nomes, &base))
        .or_else(|| godot(dir, p, &nomes, &base))
}

// ---- 2. emuladores da Steam ----

fn pelo_emulador(j: &Jogo, p: &Pastas) -> Option<DoMotor> {
    let mut pastas = if p.wine { pastas_dos_emuladores(&j.appids, p) } else { Vec::new() };
    for id in j.appids.iter().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) {
        pastas.push(p.roaming.join(format!("Goldberg SteamEmu Saves/{id}/remote")));
        pastas.push(p.roaming.join(format!("GSE Saves/{id}/remote")));
        // Goldberg em modo portátil: os saves ficam ao lado do jogo.
        if let Some(dir) = j.programa.as_deref().and_then(Path::parent) {
            if let Some(t) = ler(&dir.join("steam_settings/local_save.txt"), 1024) {
                let nome = if t.trim().is_empty() { "goldbergsave" } else { t.trim() };
                pastas.push(PathBuf::from(util::juntar(&dir.to_string_lossy(), &format!("{nome}/{id}/remote"))));
            }
        }
    }
    let mut achadas: Vec<Lugar> = Vec::new();
    for l in pastas.into_iter().map(tudo) {
        if !achadas.contains(&l) && !arquivos_ate(&l, 1).is_empty() {
            achadas.push(l);
        }
    }
    let motivo = if p.wine { "Pasta de saves do emulador da Steam" } else { "Pasta “remote” do Goldberg/GSE (o Steam Cloud do emulador)" };
    (!achadas.is_empty()).then(|| (if p.wine { String::new() } else { "Goldberg/GSE".into() }, achadas, motivo.into()))
}

// ---- 3. pelo nome ----

fn onde_procurar(p: &Pastas) -> Vec<(PathBuf, u8)> {
    let mut l = vec![(p.salvos.clone(), 1), (p.documentos.join("My Games"), 1), (p.documentos.clone(), 1), (p.roaming.clone(), 2), (p.local.clone(), 2), (p.low.clone(), 2)];
    l.extend([&p.publicos, &p.programas].into_iter().flatten().map(|p| (p.clone(), 2)));
    l.retain(|(p, _)| p.is_dir());
    l
}

fn pelo_nome(j: &Jogo, p: &Pastas) -> Option<DoMotor> {
    let nomes = nomes_do_jogo(j);
    if nomes.is_empty() {
        return None;
    }
    let mut achadas: Vec<(i32, PathBuf)> = Vec::new();
    fn visitar(pasta: &Path, fundo: u8, nomes: &[String], achadas: &mut Vec<(i32, PathBuf)>) {
        for e in listar(pasta) {
            if !e.pasta || de_programa(&e.nome) || PASTA_RUIDO.is_match(&e.nome) {
                continue;
            }
            let inteira = pasta.join(&e.nome);
            let pontos = parecido(&e.nome, nomes);
            if pontos >= 2 {
                let arquivos: Vec<Achado> = arquivos_ate(&tudo(inteira.clone()), 400).into_iter().filter(|a| !DO_JOGO.is_match(&a.arquivo.to_string_lossy())).collect();
                if !arquivos.is_empty() && arquivos.len() < 400 {
                    let de_save = arquivos.iter().filter(|a| CARA_DE_SAVE.is_match(&nome_de(&a.arquivo))).count() as i32;
                    achadas.push((pontos * 10 + de_save.min(5), inteira));
                }
            } else if fundo > 1 {
                // Pasta da empresa (LocalLow/Empresa/Jogo).
                visitar(&inteira, fundo - 1, nomes, achadas);
            }
        }
    }
    for (raiz, fundo) in onde_procurar(p) {
        visitar(&raiz, fundo, &nomes, &mut achadas);
    }
    if let Some(dir) = j.programa.as_deref().filter(|p| p.is_absolute()).and_then(Path::parent) {
        for e in listar(dir).into_iter().filter(|e| e.pasta && PASTA_SAVE.is_match(&e.nome)) {
            let inteira = dir.join(e.nome);
            if !arquivos_ate(&tudo(inteira.clone()), 400).is_empty() {
                achadas.push((25, inteira));
            }
        }
    }
    achadas.sort_by_key(|a| -a.0);
    let pasta = achadas.into_iter().next()?.1;
    let motivo = format!("Pasta com o nome do jogo: {}", pasta.display());
    Some((String::new(), vec![tudo(pasta)], motivo))
}

// ---- tudo junto ----

fn completo(fonte: &'static str, (motor, lugares, motivo): DoMotor) -> Resultado {
    let arquivos = lugares.iter().flat_map(arquivos_de).collect();
    Resultado { fonte, motor: Some(motor).filter(|m| !m.is_empty()), motivo, lugares, arquivos }
}

/// Onde este jogo guarda os saves. A regra de um motor vale mesmo sem arquivos: o jogo ainda não salvou, mas a pasta é conhecida.
pub fn detectar(j: &Jogo, p: &Pastas) -> Option<Resultado> {
    let mut motor = pelo_motor(j, p).map(|r| completo("engine", r));
    if let Some(m) = &mut motor {
        if p.wine && m.arquivos.iter().all(|a| so_ajustes(&a.arquivo)) {
            m.arquivos.clear();
        }
        if !m.arquivos.is_empty() {
            return motor;
        }
    }
    let com_arquivos = |r: &Resultado| !r.arquivos.is_empty();
    pelo_emulador(j, p)
        .map(|r| completo("emulator", r))
        .filter(com_arquivos)
        .or_else(|| pelo_nome(j, p).map(|r| completo("search", r)).filter(com_arquivos))
        .or(motor)
}

// ---- 4. pelo que foi gravado na partida ----

struct Mexido {
    arquivo: PathBuf,
    raiz: PathBuf,
    do_jogo: bool,
}

pub fn da_partida(j: &Jogo, desde: i64, ate: i64, fora: &[PathBuf], p: &Pastas) -> Option<Resultado> {
    let comeco = Instant::now();
    let nomes = nomes_do_jogo(j);
    let instalacao = j.programa.as_deref().filter(|p| p.is_absolute()).and_then(Path::parent).map(Path::to_path_buf);
    let mut mexidos: Vec<Mexido> = Vec::new();

    struct Busca<'a> {
        raiz: &'a Path,
        do_jogo: bool,
        fundo: i32,
        instalacao: Option<&'a Path>,
        fora: &'a [PathBuf],
        entre: (i64, i64),
        comeco: Instant,
    }
    fn andar(b: &Busca, pasta: &Path, fundo: i32, mexidos: &mut Vec<Mexido>) {
        if fundo < 0 || b.comeco.elapsed() > Duration::from_secs(8) {
            return;
        }
        for e in listar(pasta) {
            let inteiro = pasta.join(&e.nome);
            if e.pasta {
                let pular = PASTA_RUIDO.is_match(&e.nome)
                    || b.fora.iter().any(|f| inteiro.starts_with(f))
                    || !b.do_jogo && (fundo == b.fundo && de_programa(&e.nome) || b.instalacao.is_some_and(|i| mesmo(i, &inteiro)));
                if !pular {
                    andar(b, &inteiro, fundo - 1, mexidos);
                }
            } else if e.arquivo && !ARQUIVO_RUIDO.is_match(&e.nome) && !DO_JOGO.is_match(&e.nome) {
                let Ok(m) = std::fs::metadata(&inteiro) else { continue };
                let q = quando(&m);
                if q >= b.entre.0 && q <= b.entre.1 && m.len() < 200 * 1024 * 1024 {
                    mexidos.push(Mexido { arquivo: inteiro, raiz: b.raiz.into(), do_jogo: b.do_jogo });
                }
            }
        }
    }
    // Documentos guarda projetos da pessoa: só os primeiros níveis.
    let mut raizes: Vec<(PathBuf, i32, bool)> = onde_procurar(p).into_iter().map(|(r, _)| (r.clone(), if mesmo(&r, &p.documentos) { 2 } else { 5 }, false)).collect();
    raizes.extend(instalacao.iter().map(|i| (i.clone(), 4, true)));
    for (raiz, fundo, do_jogo) in &raizes {
        let b = Busca { raiz, do_jogo: *do_jogo, fundo: *fundo, instalacao: instalacao.as_deref(), fora, entre: (desde - 3000, ate + 3000), comeco };
        andar(&b, raiz, *fundo, &mut mexidos);
    }

    struct Grupo {
        pasta: PathBuf,
        arquivos: Vec<PathBuf>,
        raiz: PathBuf,
        do_jogo: bool,
        pontos: i32,
    }
    let mut grupos: Vec<Grupo> = Vec::new();
    let mut onde: HashMap<String, usize> = HashMap::new();
    let mut vistos = std::collections::HashSet::new();
    for m in mexidos {
        if !vistos.insert(m.arquivo.to_string_lossy().to_lowercase()) {
            continue;
        }
        let pasta = m.arquivo.parent()?.to_path_buf();
        let i = *onde.entry(pasta.to_string_lossy().to_lowercase()).or_insert_with(|| {
            grupos.push(Grupo { pasta, arquivos: Vec::new(), raiz: m.raiz.clone(), do_jogo: m.do_jogo, pontos: 0 });
            grupos.len() - 1
        });
        grupos[i].arquivos.push(m.arquivo);
    }
    let com_cara = |a: &Path| CARA_DE_SAVE.is_match(&nome_de(a));
    for g in &mut grupos {
        let caminho: Vec<String> = g.pasta.strip_prefix(&g.raiz).map(|r| r.iter().map(|x| x.to_string_lossy().into_owned()).collect()).unwrap_or_default();
        g.pontos += caminho.iter().map(|x| parecido(x, &nomes)).max().unwrap_or(0) * 10;
        g.pontos += (g.arquivos.iter().filter(|a| com_cara(a)).count() as i32).min(5) * 2;
        if CAMINHO_SAVE.is_match(&g.pasta.to_string_lossy()) {
            g.pontos += 6;
        }
        // O número do jogo na Steam no caminho: é a pasta que o emulador fez para ele.
        if p.wine && !g.do_jogo && caminho.iter().any(|x| j.appids.contains(x)) {
            g.pontos += 10;
        }
        if p.wine && g.arquivos.iter().all(|a| so_ajustes(a)) {
            g.pontos -= 40;
        }
        if g.do_jogo {
            g.pontos += 10;
            // Na raiz da instalação só contam arquivos com cara de save.
            if mesmo(&g.pasta, &g.raiz) && !g.arquivos.iter().any(|a| com_cara(a)) {
                g.pontos -= 30;
            }
        }
    }
    grupos.sort_by_key(|g| -g.pontos);
    let melhor = grupos.into_iter().next().filter(|g| g.pontos >= 10)?;
    let motivo = "Arquivos gravados pelo jogo na última partida";
    if melhor.do_jogo && mesmo(&melhor.pasta, &melhor.raiz) {
        let finais = finais_de(melhor.arquivos.iter().filter(|a| com_cara(a) && !(p.wine && so_ajustes(a))).map(|a| nome_de(a)));
        if finais.is_empty() {
            return None;
        }
        return Some(completo("session", (String::new(), finais.into_iter().map(|f| Lugar { pasta: melhor.pasta.clone(), padrao: format!("*{f}") }).collect(), motivo.into())));
    }
    // Sobe até a pasta mais alta com o nome do jogo (LocalLow/Empresa/Jogo), sem passar da raiz.
    let mut pasta = melhor.pasta.clone();
    if !melhor.do_jogo {
        for acima in melhor.pasta.ancestors().take_while(|a| a.starts_with(&melhor.raiz) && !mesmo(a, &melhor.raiz)) {
            if parecido(&nome_de(acima), &nomes) >= 2 {
                pasta = acima.into();
            }
        }
    }
    Some(completo("session", (String::new(), vec![tudo(pasta)], motivo.into())))
}

fn finais_de(nomes: impl Iterator<Item = String>) -> Vec<String> {
    let mut l: Vec<String> = Vec::new();
    for f in nomes.map(|n| extensao(&n)).filter(|f| !f.is_empty()) {
        if !l.contains(&f) {
            l.push(f);
        }
    }
    l
}

/// A pasta escolhida é a da instalação: levar tudo copiaria o jogo inteiro. Entram só os arquivos de save dela.
pub fn refinar(pasta: &Path, j: &Jogo, p: &Pastas) -> Option<Resultado> {
    let dentro = j.programa.as_deref().filter(|x| x.is_absolute() && x.starts_with(pasta));
    let entradas = listar(pasta);
    if dentro.is_none() && !entradas.iter().any(|e| e.arquivo && [".exe", ".dll"].contains(&extensao(&e.nome).as_str())) {
        return None;
    }
    if let Some(r) = dentro.and_then(|_| pelo_motor(j, p)) {
        return Some(completo("engine", r));
    }
    let nomes = entradas.into_iter().filter(|e| e.arquivo && CARA_DE_SAVE.is_match(&e.nome) && !DO_JOGO.is_match(&e.nome) && !ARQUIVO_RUIDO.is_match(&e.nome)).map(|e| e.nome);
    let finais = finais_de(nomes);
    let motivo = if finais.is_empty() { "Pasta do jogo sem arquivos de save" } else { "Só os arquivos de save da pasta do jogo" };
    Some(completo("user", (String::new(), finais.into_iter().map(|f| Lugar { pasta: pasta.into(), padrao: format!("*{f}") }).collect(), motivo.into())))
}
