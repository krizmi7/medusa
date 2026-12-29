//! O que chega do motor, já no formato que as telas usam.

use serde_json::Value;

use crate::ingles::{ligado, numero, tr};

fn texto(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
/// O primeiro que não estiver vazio.
fn primeiro(v: &Value, campos: &[&str]) -> String {
    campos.iter().map(|c| v[*c].as_str().unwrap_or("")).find(|t| !t.is_empty()).unwrap_or("").to_string()
}

#[derive(Clone, Default, PartialEq)]
pub struct Baixado {
    pub situacao: String,
    pub progresso: f32,
    pub na_fila: bool,
    pub tamanho: f64,
    pub baixados: f64,
    pub extraindo: bool,
    pub extracao: f32,
    pub terminou: i64,
    pub dispensado: bool,
    pub pasta: String,
    pub endereco: String,
    /// Por onde baixou (torrent, Gofile…).
    pub meio: i64,
}

#[derive(Clone, Default, PartialEq)]
pub struct Jogo {
    /// "steam:883710"
    pub id: String,
    pub loja: String,
    pub objeto: String,
    pub titulo: String,
    pub icone: String,
    pub capa: String,
    /// A capa foi escolhida pela pessoa.
    pub capa_escolhida: bool,
    pub larga: String,
    pub heroi: String,
    pub logo: String,
    pub tempo: f64,
    /// O tempo foi escrito pela pessoa.
    pub tempo_manual: bool,
    /// Bytes no disco: o instalador baixado e o jogo.
    pub instalador: f64,
    pub instalado: f64,
    pub ultima: i64,
    pub adicionado: i64,
    pub programa: String,
    pub opcoes: String,
    pub favorito: bool,
    pub proton: String,
    /// Por que a loja não tem a ficha dele (jogo adicionado pela pessoa).
    pub motivo: String,
    pub conquistas: (u32, u32),
    /// Quantas opções de download novas.
    pub novidades: u32,
    pub colecoes: Vec<String>,
    pub baixado: Option<Baixado>,
}

impl Jogo {
    pub fn ler(v: &Value) -> Jogo {
        let d = &v["download"];
        Jogo {
            id: texto(&v["id"]),
            loja: texto(&v["shop"]),
            objeto: texto(&v["objectId"]),
            titulo: texto(&v["title"]),
            icone: primeiro(v, &["customIconUrl", "iconUrl"]),
            capa: primeiro(v, &["customCoverImageUrl", "coverImageUrl"]),
            capa_escolhida: v["customCoverImageUrl"].as_str().is_some_and(|c| !c.is_empty()),
            larga: primeiro(v, &["libraryImageUrl", "capsuleImageUrl"]),
            heroi: primeiro(v, &["customHeroImageUrl", "libraryHeroImageUrl"]),
            logo: primeiro(v, &["customLogoImageUrl", "logoImageUrl"]),
            tempo: v["playTimeInMilliseconds"].as_f64().unwrap_or(0.0),
            tempo_manual: v["hasManuallyUpdatedPlaytime"].as_bool().unwrap_or(false),
            instalador: v["installerSizeInBytes"].as_f64().unwrap_or(0.0),
            instalado: v["installedSizeInBytes"].as_f64().unwrap_or(0.0),
            ultima: v["lastTimePlayed"].as_str().map_or(0, segundos),
            adicionado: v["addedToLibraryAt"].as_str().map_or(0, segundos),
            programa: texto(&v["executablePath"]),
            opcoes: texto(&v["launchOptions"]),
            favorito: v["favorite"].as_bool().unwrap_or(false),
            proton: texto(&v["protonPath"]),
            motivo: if v["libreIdentify"]["status"] == "ok" { String::new() } else { texto(&v["libreIdentify"]["reason"]) },
            conquistas: (v["unlockedAchievementCount"].as_u64().unwrap_or(0) as u32, v["achievementCount"].as_u64().unwrap_or(0) as u32),
            novidades: v["newDownloadOptionsCount"].as_u64().unwrap_or(0) as u32,
            colecoes: match v["collectionIds"].as_array() {
                Some(l) => l.iter().filter_map(|c| c.as_str().map(String::from)).collect(),
                None => v["collectionId"].as_str().map(String::from).into_iter().collect(),
            },
            // Cancelado: não há mais download.
            baixado: (d.is_object() && d["status"] != "removed").then(|| Baixado {
                situacao: texto(&d["status"]),
                progresso: d["progress"].as_f64().unwrap_or(0.0) as f32,
                na_fila: d["queued"].as_bool().unwrap_or(false),
                tamanho: d["selectedFilesSize"].as_f64().or(d["fileSize"].as_f64()).unwrap_or(0.0),
                baixados: d["bytesDownloaded"].as_f64().unwrap_or(0.0),
                extraindo: d["extracting"].as_bool().unwrap_or(false),
                extracao: d["extractionProgress"].as_f64().unwrap_or(0.0) as f32,
                terminou: d["finishedAt"].as_f64().or(d["timestamp"].as_f64()).unwrap_or(0.0) as i64 / 1000,
                dispensado: d["dismissed"].as_bool().unwrap_or(false),
                pasta: texto(&d["downloadPath"]),
                endereco: texto(&d["uri"]),
                meio: d["downloader"].as_i64().unwrap_or(-1),
            }),
        }
    }
}

/// Uma conquista escolhida para a vitrine do perfil.
#[derive(Clone, Default, PartialEq)]
pub struct Destaque {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub icone: String,
    pub jogo: String,
    pub quando: i64,
}

impl Destaque {
    pub fn lista(v: &Value) -> Vec<Destaque> {
        let ler = |d: &Value| Destaque {
            id: texto(&d["id"]),
            nome: primeiro(d, &["displayName", "name"]),
            descricao: texto(&d["description"]),
            icone: texto(&d["icon"]),
            jogo: texto(&d["gameTitle"]),
            quando: (d["unlockTime"].as_f64().unwrap_or(0.0) / 1000.0) as i64,
        };
        v.as_array().map(|l| l.iter().map(ler).collect()).unwrap_or_default()
    }
}

/// O perfil da pessoa, guardado no PC e no Google Drive.
#[derive(Clone, Default, PartialEq)]
pub struct Perfil {
    pub nome: String,
    pub foto: String,
    pub faixa: String,
    pub fundo: String,
    pub faixa_escura: bool,
    pub bio: String,
    /// "steam:883710" e o nome do jogo.
    pub favorito: Option<(String, String)>,
    pub destaques: Vec<Destaque>,
    /// Milissegundos: quando mudou e quando foi para o Google Drive.
    pub mudado: i64,
    pub sincronizado: i64,
}

impl Perfil {
    pub fn ler(v: &Value) -> Perfil {
        Perfil {
            nome: texto(&v["nickname"]),
            foto: texto(&v["avatar"]),
            faixa: texto(&v["banner"]),
            fundo: texto(&v["background"]),
            faixa_escura: v["bannerStyle"] == "escuro",
            bio: texto(&v["bio"]),
            favorito: v["favoriteGame"]["key"].as_str().map(|c| (c.to_string(), texto(&v["favoriteGame"]["title"]))),
            destaques: Destaque::lista(&v["featured"]),
            mudado: v["updatedAt"].as_f64().unwrap_or(0.0) as i64,
            sincronizado: v["syncedAt"].as_f64().unwrap_or(0.0) as i64,
        }
    }
}

/// Um jogo do catálogo ou das listas do início.
#[derive(Clone, Default, PartialEq)]
pub struct Item {
    pub objeto: String,
    pub loja: String,
    pub titulo: String,
    pub generos: String,
    pub ano: String,
    pub data: i64,
    pub fontes: Vec<String>,
    pub larga: String,
    pub cartao: String,
    /// Capa em pé.
    pub capa: String,
    pub heroi: String,
    pub logo: String,
    pub descricao: String,
    /// Porcentagem de análises positivas e quantidade.
    pub analises: Option<(u32, u64, u32)>,
    pub linux: Option<Linux>,
    pub marcas: Vec<String>,
    /// Quantas conquistas e quantos por cento têm a mais rara.
    pub platina: Option<(u64, Option<f64>)>,
    /// A imagem do cartão é uma capa em pé: aparece inteira.
    pub em_pe: bool,
    /// Arte de um jogo parecido, quando este não tem nenhuma.
    pub arte: String,
}

impl Item {
    pub fn ler(v: &Value) -> Item {
        let analises = &v["reviews"];
        Item {
            objeto: texto(&v["objectId"]),
            loja: primeiro(v, &["shop"]),
            titulo: texto(&v["title"]),
            generos: v["genres"].as_array().map(|l| l.iter().filter_map(Value::as_str).map(str::trim).take(3).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
            ano: v["releaseYear"].as_i64().map(|a| a.to_string()).unwrap_or_default(),
            data: v["releaseDate"].as_i64().unwrap_or(0),
            fontes: v["downloadSources"].as_array().map(|l| l.iter().filter_map(|f| f.as_str().map(String::from)).collect()).unwrap_or_default(),
            larga: primeiro(v, &["libraryImageUrl", "capsuleImageUrl"]),
            cartao: primeiro(v, &["capsuleImageUrl", "libraryImageUrl"]),
            capa: texto(&v["coverImageUrl"]),
            heroi: texto(&v["libraryHeroImageUrl"]),
            logo: texto(&v["logoImageUrl"]),
            descricao: texto(&v["description"]),
            analises: match v["reviewPercent"].as_f64() {
                Some(p) => Some((p as u32, analises["count"].as_u64().unwrap_or(0), v["reviewScore"].as_u64().unwrap_or(0) as u32)),
                None => analises["percent"].as_u64().map(|p| (p as u32, analises["count"].as_u64().unwrap_or(0), analises["score"].as_u64().unwrap_or(0) as u32)),
            },
            linux: Linux::ler(&v["linuxSupport"]),
            marcas: v["tags"].as_array().map(|l| l.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default(),
            platina: v["platinumAchievementCount"].as_u64().map(|n| (n, v["platinumRarestPercent"].as_f64())),
            em_pe: v["artPoster"] == true,
            arte: primeiro(&v["fallbackArt"], &["image", "cover"]),
        }
    }
    pub fn lista(v: &Value) -> Vec<Item> {
        v.as_array().map(|l| l.iter().map(Item::ler).collect()).unwrap_or_default()
    }
}

/// Compatibilidade com Linux, com o texto e a cor da etiqueta.
#[derive(Clone, Default, PartialEq)]
pub struct Linux {
    /// steam, valve ou protondb.
    pub fonte: String,
    pub nivel: String,
    pub de: &'static str,
    pub resultado: &'static str,
    pub tom: Tom,
    pub relatos: u64,
    pub medalha: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tom {
    #[default]
    Cinza,
    Verde,
    Amarelo,
    Prata,
    Bronze,
    Vermelho,
}

impl Tom {
    pub fn cor(self) -> eframe::egui::Color32 {
        use eframe::egui::Color32 as C;
        match self {
            Tom::Cinza => C::from_rgb(0x8a, 0x93, 0x91),
            Tom::Verde => crate::tema::VERDE,
            Tom::Amarelo => crate::tema::AMARELO,
            Tom::Prata => C::from_rgb(0xb8, 0xc6, 0xc1),
            Tom::Bronze => C::from_rgb(0xcf, 0x8f, 0x5f),
            Tom::Vermelho => C::from_rgb(0xe0, 0x7a, 0x6a),
        }
    }
}

/// Medalhas do ProtonDB: (nome, o que quer dizer, cor).
pub fn medalha(nome: &str) -> Option<(&'static str, &'static str, Tom)> {
    Some(match nome {
        "platinum" => ("Platina", "Funciona sem ajustes.", Tom::Verde),
        "gold" => ("Ouro", "Funciona bem depois de alguns ajustes.", Tom::Amarelo),
        "silver" => ("Prata", "Dá para jogar, com pequenos problemas.", Tom::Prata),
        "bronze" => ("Bronze", "Abre, mas falha com frequência.", Tom::Bronze),
        "borked" => ("Não funciona", "Não abre ou não dá para jogar.", Tom::Vermelho),
        _ => return None,
    })
}

impl Linux {
    pub fn ler(v: &Value) -> Option<Linux> {
        let nivel = v["level"].as_str()?.to_string();
        let fonte = v["source"].as_str().unwrap_or("");
        let premio = v["tier"].as_str().unwrap_or("").to_string();
        let (resultado, tom) = match nivel.as_str() {
            "native" => ("Nativo", Tom::Verde),
            "great" => ("Verificado", Tom::Verde),
            "good" | "tweaks" => ("Jogável", Tom::Amarelo),
            _ => ("Não compatível", Tom::Vermelho),
        };
        let (de, resultado, tom) = match medalha(&premio) {
            Some((nome, _, tom)) if fonte == "protondb" => ("ProtonDB", nome, tom),
            _ => (if nivel == "native" { "Linux" } else { "Steam" }, resultado, tom),
        };
        Some(Linux { fonte: fonte.to_string(), nivel, de, resultado, tom, relatos: v["reports"].as_u64().unwrap_or(0), medalha: premio })
    }
}

/// Uma opção de download de um jogo.
#[derive(Clone, Default, PartialEq)]
pub struct Opcao {
    pub id: String,
    pub titulo: String,
    pub fonte: String,
    pub tamanho: String,
    pub data: i64,
    /// Quando a Medusa viu esta opção pela primeira vez.
    pub vista: String,
    pub enderecos: Vec<String>,
    /// Os endereços que não respondem mais.
    pub fora: Vec<String>,
}

impl Opcao {
    pub fn ler(v: &Value) -> Opcao {
        let lista = |v: &Value| v.as_array().into_iter().flatten().filter_map(|u| u.as_str().map(String::from)).collect();
        Opcao {
            id: texto(&v["id"]),
            titulo: texto(&v["title"]),
            fonte: texto(&v["downloadSourceName"]),
            tamanho: texto(&v["fileSize"]),
            data: v["uploadDate"].as_str().map_or(0, segundos),
            vista: texto(&v["createdAt"]),
            enderecos: lista(&v["uris"]),
            fora: lista(&v["unavailableUris"]),
        }
    }
}

/// O andamento do download atual.
#[derive(Clone, Default)]
pub struct Andamento {
    pub jogo: String,
    pub progresso: f32,
    pub velocidade: f64,
    pub falta: f64,
    pub semeadores: u32,
    pub pares: u32,
    pub buscando: bool,
    pub conferindo: bool,
    pub baixados: f64,
    pub total: f64,
}

impl Andamento {
    pub fn ler(v: &Value) -> Option<Andamento> {
        let d = &v["download"];
        Some(Andamento {
            jogo: v["gameId"].as_str()?.to_string(),
            progresso: v["progress"].as_f64().unwrap_or(0.0) as f32,
            velocidade: v["downloadSpeed"].as_f64().unwrap_or(0.0),
            falta: v["timeRemaining"].as_f64().unwrap_or(0.0),
            semeadores: v["numSeeds"].as_u64().unwrap_or(0) as u32,
            pares: v["numPeers"].as_u64().unwrap_or(0) as u32,
            buscando: v["isDownloadingMetadata"].as_bool().unwrap_or(false),
            conferindo: v["isCheckingFiles"].as_bool().unwrap_or(false),
            baixados: d["bytesDownloaded"].as_f64().unwrap_or(0.0),
            total: d["selectedFilesSize"].as_f64().or(d["fileSize"].as_f64()).unwrap_or(0.0),
        })
    }
}

// ---- datas e números -----------------------------------------------------------------------------

/// "2026-12-26T20:20:59.900Z" em segundos desde 1970.
pub fn segundos(iso: &str) -> i64 {
    let n = |a: usize, b: usize| iso.get(a..b).and_then(|t| t.parse::<i64>().ok());
    let (Some(ano), Some(mes), Some(dia)) = (n(0, 4), n(5, 7), n(8, 10)) else { return 0 };
    let (hora, minuto, segundo) = (n(11, 13).unwrap_or(0), n(14, 16).unwrap_or(0), n(17, 19).unwrap_or(0));
    // Dias desde 1970 (algoritmo de Howard Hinnant).
    let a = if mes <= 2 { ano - 1 } else { ano };
    let era = a.div_euclid(400);
    let aa = a - era * 400;
    let d = (153 * (mes + if mes > 2 { -3 } else { 9 }) + 2) / 5 + dia - 1;
    let dias = era * 146_097 + aa * 365 + aa / 4 - aa / 100 + d - 719_468;
    dias * 86_400 + hora * 3600 + minuto * 60 + segundo
}

pub fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "2026-12-27T15:56:00.000Z"
pub fn agora_iso() -> String {
    let mut p: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::gmtime_r(&agora(), &mut p) };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", p.tm_year + 1900, p.tm_mon + 1, p.tm_mday, p.tm_hour, p.tm_min, p.tm_sec)
}

/// "21:35"
pub fn hora_agora() -> String {
    let agora = agora();
    let mut partes: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&agora, &mut partes) };
    format!("{:02}:{:02}", partes.tm_hour, partes.tm_min)
}

fn partes_do_dia(quando: i64) -> libc::tm {
    let mut partes: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&quando, &mut partes) };
    partes
}

/// Diferença do horário daqui para o universal, em segundos.
pub fn fuso(quando: i64) -> i64 {
    partes_do_dia(quando).tm_gmtoff
}

/// "09 de dez. de 2026 07:06", de segundos.
pub fn dia_e_hora(quando: i64) -> String {
    let p = partes_do_dia(quando);
    if ligado() {
        return format!("{} {}, {} {:02}:{:02}", MONTHS[p.tm_mon.clamp(0, 11) as usize], p.tm_mday, p.tm_year + 1900, p.tm_hour, p.tm_min);
    }
    format!("{:02} de {} de {} {:02}:{:02}", p.tm_mday, MESES_CURTOS[p.tm_mon.clamp(0, 11) as usize], p.tm_year + 1900, p.tm_hour, p.tm_min)
}

/// "27/12/2026 14:44", de milissegundos.
pub fn data_curta(ms: i64) -> String {
    let p = partes_do_dia(ms / 1000);
    if ligado() {
        return format!("{:02}/{:02}/{} {:02}:{:02}", p.tm_mon + 1, p.tm_mday, p.tm_year + 1900, p.tm_hour, p.tm_min);
    }
    format!("{:02}/{:02}/{} {:02}:{:02}", p.tm_mday, p.tm_mon + 1, p.tm_year + 1900, p.tm_hour, p.tm_min)
}

/// "Dezembro de 2026"
pub fn mes_e_ano(quando: i64) -> String {
    const MESES: [&str; 12] = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];
    let p = partes_do_dia(quando);
    if ligado() {
        return format!("{} {}", tr(MESES[p.tm_mon.clamp(0, 11) as usize]), p.tm_year + 1900);
    }
    format!("{} de {}", MESES[p.tm_mon.clamp(0, 11) as usize], p.tm_year + 1900)
}

/// "27 de dez."
pub fn dia_e_mes(quando: i64) -> String {
    let texto = dia(quando);
    texto.rsplit_once(if ligado() { ", " } else { " de " }).map(|(a, _)| a.to_string()).unwrap_or(texto)
}

/// "23 min", "2,5 h", "1446 h".
pub fn tempo_registrado(ms: f64) -> String {
    // A soma de nada dá "-0".
    let ms = ms + 0.0;
    let horas = ms / 3_600_000.0;
    if horas < 1.0 {
        return format!("{:.0} min", ms / 60_000.0);
    }
    if horas < 10.0 {
        return format!("{} h", numero(virgula((horas * 10.0).round() / 10.0, 1).trim_end_matches(",0").into()));
    }
    format!("{horas:.0} h")
}

/// "26 de dez. de 2026", no horário da pessoa.
/// Datas de lançamento não têm hora: valem em qualquer fuso.
fn sem_fuso(quando: i64) -> libc::tm {
    let mut partes: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::gmtime_r(&quando, &mut partes) };
    partes
}

pub fn ano(quando: i64) -> i32 {
    sem_fuso(quando).tm_year + 1900
}

/// "13 de mai. de 2022", para datas de lançamento.
pub fn dia_mes_ano(quando: i64) -> String {
    let p = sem_fuso(quando);
    por_escrito(&p)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "26 de dez. de 2026" ou "Dec 26, 2026".
fn por_escrito(p: &libc::tm) -> String {
    let (mes, ano) = (p.tm_mon.clamp(0, 11) as usize, p.tm_year + 1900);
    if ligado() { format!("{} {}, {ano}", MONTHS[mes], p.tm_mday) } else { format!("{} de {} de {ano}", p.tm_mday, MESES_CURTOS[mes]) }
}

const MESES_CURTOS: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];

pub fn dia(quando: i64) -> String {
    if quando == 0 {
        return String::new();
    }
    let mut partes: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&quando, &mut partes) };
    por_escrito(&partes)
}

pub fn tempo_atras(quando: i64) -> String {
    let minutos = (agora() - quando).max(0) / 60;
    match minutos {
        0..=1 => "agora há pouco".into(),
        2..=59 => format!("há {minutos} min"),
        60..=1439 => format!("há {} h", minutos / 60),
        1440..=2879 => "ontem".into(),
        2880..=43_199 => format!("há {} dias", minutos / 1440),
        43_200..=525_599 => {
            let meses = minutos / 43_200;
            if meses == 1 { "há 1 mês".into() } else { format!("há {meses} meses") }
        }
        _ => "há mais de um ano".into(),
    }
}

/// "23 minutos" até duas horas; depois, "3 horas" e "1.446 horas".
pub fn tempo_por_extenso(ms: f64) -> String {
    let minutos = ms / 60_000.0;
    if minutos < 120.0 {
        return format!("{minutos:.0} minutos");
    }
    format!("{} horas", milhares((minutos / 60.0).round() as u64))
}

/// "21 nov 2026"
pub fn dia_por_extenso(quando: i64) -> String {
    const MESES: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    let p = partes_do_dia(quando);
    if ligado() {
        return por_escrito(&p);
    }
    format!("{} {} {}", p.tm_mday, MESES[p.tm_mon.clamp(0, 11) as usize], p.tm_year + 1900)
}

/// "14.899"
pub fn milhares(n: u64) -> String {
    let texto = n.to_string();
    let mut saida = String::new();
    for (i, c) in texto.chars().enumerate() {
        if i > 0 && (texto.len() - i) % 3 == 0 {
            saida.push('.');
        }
        saida.push(c);
    }
    numero(saida)
}

pub fn tempo_de_jogo(ms: f64) -> String {
    let minutos = (ms / 60_000.0).round() as i64;
    match (minutos / 60, minutos % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

fn virgula(valor: f64, casas: usize) -> String {
    format!("{valor:.casas$}").replace('.', ",")
}

pub fn tamanho(bytes: f64) -> String {
    const NOMES: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut valor = bytes.max(0.0) + 0.0;
    let mut i = 0;
    while valor >= 1024.0 && i < 4 {
        valor /= 1024.0;
        i += 1;
    }
    format!("{} {}", numero(virgula(valor, if i < 2 || valor >= 100.0 { 0 } else { 1 }).trim_end_matches(",0").into()), NOMES[i])
}

pub fn falta(ms: f64) -> String {
    let s = (ms / 1000.0) as i64;
    match s {
        s if s <= 0 => String::new(),
        s if s < 60 => format!("faltam {s} s"),
        s if s < 3600 => format!("faltam {} min", s / 60),
        s if s < 86_400 * 3 => format!("faltam {} h {} min", s / 3600, s % 3600 / 60),
        _ => "falta muito tempo".into(),
    }
}

/// Os códigos do HTML: "&amp;" vira "&".
pub fn trocar_codigos(texto: &str) -> String {
    if !texto.contains('&') {
        return texto.to_string();
    }
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find('&') {
        saida.push_str(&resto[..i]);
        resto = &resto[i..];
        let fim = resto.char_indices().take(12).find(|(_, c)| *c == ';').map(|(n, _)| n);
        let letra = fim.and_then(|f| match &resto[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "bull" => Some('•'),
            "trade" => Some('™'),
            "reg" => Some('®'),
            "copy" => Some('©'),
            "eacute" => Some('é'),
            c => c.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => n.parse().ok(),
            }).and_then(char::from_u32),
        });
        match (letra, fim) {
            (Some(l), Some(f)) => {
                saida.push(l);
                resto = &resto[f + 1..];
            }
            _ => {
                saida.push('&');
                resto = &resto[1..];
            }
        }
    }
    saida + resto
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas() {
        assert_eq!(segundos("1970-01-01T00:00:00Z"), 0);
        assert_eq!(segundos("2026-12-26T20:20:59.900Z"), 1_798_316_459);
        assert_eq!(segundos("2024-02-29T00:00:00Z"), 1_709_164_800);
        assert_eq!(segundos("nada"), 0);
    }

    #[test]
    fn codigos() {
        assert_eq!(trocar_codigos("A &amp; B &#39;x&#x27; &nada; & fim"), "A & B 'x' &nada; & fim");
    }

    #[test]
    fn numeros() {
        assert_eq!(tamanho(1536.0 * 1024.0 * 1024.0), "1,5 GB");
        assert_eq!(tempo_de_jogo(5_400_000.0), "1 h 30 min");
        assert_eq!(tempo_por_extenso(23.0 * 60_000.0), "23 minutos");
        assert_eq!(tempo_por_extenso(86_733.0 * 60_000.0), "1.446 horas");
        assert_eq!(tempo_registrado(2.5 * 3_600_000.0), "2,5 h");
        assert_eq!(tempo_registrado(3.0 * 3_600_000.0), "3 h");
        assert_eq!(tempo_registrado([].iter().sum()), "0 min");
        assert_eq!(tamanho([].iter().sum()), "0 B");
        assert_eq!(milhares(1_234_567), "1.234.567");
    }

    #[test]
    fn etiqueta_do_linux() {
        let ler = |t: &str| Linux::ler(&serde_json::from_str(t).unwrap()).map(|l| (l.de, l.resultado));
        assert_eq!(ler(r#"{"level":"good","source":"protondb","tier":"gold","reports":10}"#), Some(("ProtonDB", "Ouro")));
        assert_eq!(ler(r#"{"level":"native","source":"steam","tier":"gold"}"#), Some(("Linux", "Nativo")));
        assert_eq!(ler("null"), None);
    }
}
