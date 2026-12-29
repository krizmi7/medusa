//! Tempo de jogo sem perder nem repetir horas entre PCs. Cada PC tem a própria conta e só aumenta a dele; ao juntar, vale a
//! maior de cada um. As horas que o próprio jogo gravou no save são um piso, nunca uma soma.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde_json::{json, Map, Value};

use super::rubi::{self, V};
use super::{banco, partidas, util};
use crate::motor::{motor, registrar, Aviso};

#[derive(Clone, Debug, PartialEq)]
pub struct Conta {
    /// O tempo de antes desta conta existir.
    base: i64,
    pcs: Map<String, Value>,
    piso: i64,
    /// O total na última conferência: o que passar disso foi jogado neste PC.
    visto: i64,
}

fn n(v: &Value) -> i64 {
    v.as_f64().filter(|x| *x > 0.0).map_or(0, |x| x.round() as i64)
}

impl Conta {
    fn ler(v: &Value, padrao: i64) -> Conta {
        Conta {
            base: v["base"].as_f64().map_or(padrao, |x| x.round() as i64),
            pcs: v["devices"].as_object().into_iter().flatten().filter(|(_, ms)| n(ms) > 0).map(|(id, ms)| (id.clone(), json!(n(ms)))).collect(),
            piso: n(&v["floor"]),
            visto: if v["shown"].is_null() { padrao.max(0) } else { n(&v["shown"]) },
        }
    }
    pub fn total(&self) -> i64 {
        (self.base + self.pcs.values().map(n).sum::<i64>()).max(self.piso).max(0)
    }
    pub fn json(&self) -> Value {
        json!({ "base": self.base, "devices": self.pcs, "floor": self.piso, "shown": self.visto })
    }
    fn conferida(mut self) -> Conta {
        self.visto = self.total();
        self
    }
    /// A deste jogo, com o que foi jogado aqui desde a última conferência.
    pub fn do_jogo(jogo: &Value, eu: &str) -> Conta {
        let mostrado = n(&jogo["playTimeInMilliseconds"]);
        let mut c = Conta::ler(&jogo["libreTempo"], mostrado);
        let mais = mostrado - c.visto;
        if mais > 0 {
            let tinha = c.pcs.get(eu).map_or(0, n);
            c.pcs.insert(eu.into(), json!(tinha + mais));
        } else if mais < 0 {
            // A pessoa diminuiu o tempo à mão: vale o que ela pôs.
            c.base += mostrado - c.total();
            c.piso = c.piso.min(mostrado);
        }
        c.conferida()
    }
    /// A que veio do Drive. De uma versão antiga, sem conta, o tempo vira a base.
    pub fn de_la(tempo: &Value, total: &Value) -> Conta {
        Conta::ler(tempo, n(total)).conferida()
    }
    pub fn juntar(&self, outra: &Conta) -> Conta {
        let mut pcs = self.pcs.clone();
        for (id, ms) in &outra.pcs {
            let maior = pcs.get(id).map_or(0, n).max(n(ms));
            pcs.insert(id.clone(), json!(maior));
        }
        Conta { base: self.base.max(outra.base), pcs, piso: self.piso.max(outra.piso), visto: 0 }.conferida()
    }
    /// Duas entradas do mesmo jogo neste PC: as partidas de cada uma somam.
    pub fn somar(&self, outra: &Conta, eu: &str) -> Conta {
        let mut c = self.juntar(outra);
        let minhas = self.pcs.get(eu).map_or(0, n) + outra.pcs.get(eu).map_or(0, n);
        if minhas > 0 {
            c.pcs.insert(eu.into(), json!(minhas));
        }
        c.conferida()
    }
    fn com_piso(mut self, piso: i64) -> Conta {
        if piso > self.piso {
            self.piso = piso;
            return self.conferida();
        }
        self
    }
    /// Escreve no jogo. Devolve se algo mudou.
    pub fn por_em(&self, jogo: &mut Value) -> bool {
        let muda = jogo["libreTempo"].is_null() || Conta::ler(&jogo["libreTempo"], 0) != *self || jogo["playTimeInMilliseconds"].as_f64() != Some(self.total() as f64);
        if muda {
            jogo["libreTempo"] = self.json();
            jogo["playTimeInMilliseconds"] = json!(self.total());
        }
        muda
    }
}

/// O número deste PC (com esta pasta de dados).
pub fn este_pc() -> &'static str {
    static ID: LazyLock<String> = LazyLock::new(|| {
        if cfg!(test) {
            return "este".into();
        }
        let nome = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let pasta = motor().pastas.dados.to_string_lossy().to_lowercase();
        sha1_smol::Sha1::from(format!("{}|{pasta}", nome.trim())).digest().to_string()[..12].to_string()
    });
    &ID
}

/// Passa para a conta deste PC o que foi jogado desde a última vez (só nos jogos fechados).
pub fn acertar_todos() {
    for (chave, jogo) in banco::todos(banco::JOGOS) {
        if jogo["isDeleted"] != true && !partidas::aberto(&chave) && Conta::do_jogo(&jogo, este_pc()).por_em(&mut jogo.clone()) {
            partidas::mudar_jogo(&chave, |j| {
                Conta::do_jogo(j, este_pc()).por_em(j);
            });
        }
    }
}

fn biblioteca_mudou() {
    motor().avisar(Aviso::Canal { pagina: String::new(), canal: "on-library-batch-complete".into(), args: json!([]) });
}

// ---- as horas dentro do save ----

/// O texto que o RPG Maker MV comprime (LZString em base64).
pub fn descomprimir_lz(texto: &str) -> Option<String> {
    let dados: Vec<u8> = texto
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|b| match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        })
        .collect();
    if dados.is_empty() {
        return Some(String::new());
    }
    let mut em = 0usize;
    // Os bits de cada letra vêm do maior para o menor; os de cada número, do menor para o maior.
    let mut bits = |quantos: u32| -> Option<u32> {
        let mut saida = 0;
        for i in 0..quantos {
            let letra = *dados.get(em / 6)?;
            saida |= ((letra >> (5 - em % 6)) as u32 & 1) << i;
            em += 1;
        }
        Some(saida)
    };
    let mut conhecidos: Vec<Vec<u16>> = vec![Vec::new(); 3];
    let primeira = match bits(2)? {
        0 => bits(8)?,
        1 => bits(16)?,
        2 => return Some(String::new()),
        _ => return None,
    } as u16;
    conhecidos.push(vec![primeira]);
    let (mut w, mut saida) = (vec![primeira], vec![primeira]);
    let (mut falta, mut largura) = (4u32, 3u32);
    let crescer = |falta: &mut u32, largura: &mut u32| {
        if *falta == 0 {
            *falta = 1 << *largura;
            *largura += 1;
        }
    };
    loop {
        let mut c = bits(largura)? as usize;
        if c == 2 {
            return Some(String::from_utf16_lossy(&saida));
        }
        if c < 2 {
            let letra = bits(if c == 0 { 8 } else { 16 })? as u16;
            conhecidos.push(vec![letra]);
            c = conhecidos.len() - 1;
            falta -= 1;
        }
        crescer(&mut falta, &mut largura);
        let entrada = match conhecidos.get(c) {
            Some(e) if !e.is_empty() => e.clone(),
            None if c == conhecidos.len() => [&w[..], &w[..1]].concat(),
            _ => return None,
        };
        saida.extend(&entrada);
        w.push(entrada[0]);
        conhecidos.push(std::mem::replace(&mut w, entrada));
        falta -= 1;
        crescer(&mut falta, &mut largura);
        if saida.len() > 64 * 1024 * 1024 {
            return None;
        }
    }
}

/// O conteúdo de um save do RPG Maker MV ou MZ.
pub fn ler_save_js(nome: &str, dados: &[u8]) -> Option<Value> {
    let texto = if nome.to_lowercase().ends_with(".rmmzsave") {
        use std::io::Read;
        let mut t = String::new();
        flate2::read::ZlibDecoder::new(dados).take(256 * 1024 * 1024).read_to_string(&mut t).ok()?;
        t
    } else {
        descomprimir_lz(&String::from_utf8_lossy(dados))?
    };
    serde_json::from_str(&texto).ok()
}

pub fn e_save_do_rpg_maker(nome: &str) -> bool {
    let nome = nome.to_lowercase();
    [".rvdata2", ".rvdata", ".rxdata", ".rpgsave", ".rmmzsave"].iter().any(|f| nome.ends_with(f))
}

/// Quanto tempo de jogo este save diz ter. Nada: formato desconhecido.
pub fn no_save(nome: &str, dados: &[u8]) -> Option<i64> {
    let baixo = nome.to_lowercase();
    let quadros = |v: Option<f64>, por_segundo: f64| v.filter(|q| *q > 0.0).map_or(0, |q| (q / por_segundo * 1000.0).round() as i64);
    if baixo.ends_with(".rvdata2") {
        let partes = rubi::ler_seguidos(dados, 2).ok()?;
        let Some(conteudo) = partes.get(1) else { return Some(0) };
        return Some(quadros(conteudo.numero(conteudo.campo(conteudo.chave(&conteudo.raiz, "system"), "frames_on_save")), 60.0));
    }
    if baixo.ends_with(".rvdata") || baixo.ends_with(".rxdata") {
        let partes = rubi::ler_seguidos(dados, 2).ok()?;
        let conta = partes.get(1).filter(|p| !matches!(p.raiz, V::Nada)).and_then(|p| p.numero(&p.raiz));
        return Some(quadros(conta, if baixo.ends_with(".rxdata") { 40.0 } else { 60.0 }));
    }
    if !e_save_do_rpg_maker(&baixo) {
        return None;
    }
    let v = ler_save_js(&baixo, dados)?;
    let Some(partidas) = v.as_array() else { return Some(quadros(v["system"]["_framesOnSave"].as_f64(), 60.0)) };
    // O arquivo geral: uma linha por save, com "hh:mm:ss".
    let hms = |t: &str| -> Option<i64> {
        let p: Vec<i64> = t.trim().split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
        (p.len() == 3).then(|| ((p[0] * 60 + p[1]) * 60 + p[2]) * 1000)
    };
    Some(partidas.iter().filter_map(|p| hms(p["playtime"].as_str()?)).max().unwrap_or(0))
}

/// Os saves do RPG Maker na pasta do jogo.
pub fn saves_na_instalacao(programa: &str) -> Vec<PathBuf> {
    let Some(pasta) = Path::new(programa).parent().filter(|_| Path::new(programa).is_absolute()) else { return Vec::new() };
    let mut achados = BTreeSet::new();
    for p in [pasta.to_path_buf(), pasta.join("save"), pasta.join("Save"), pasta.join("www/save")] {
        for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
            if e_save_do_rpg_maker(&e.file_name().to_string_lossy()) {
                achados.insert(e.path());
            }
        }
    }
    achados.into_iter().collect()
}

/// O maior tempo entre os saves: cada um é uma partida.
fn maior(arquivos: impl IntoIterator<Item = PathBuf>) -> i64 {
    arquivos
        .into_iter()
        .filter(|a| std::fs::metadata(a).is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024 * 1024))
        .filter_map(|a| no_save(&a.to_string_lossy(), &std::fs::read(&a).ok()?))
        .max()
        .unwrap_or(0)
}

/// As horas gravadas no save viram o piso do tempo deste jogo.
pub fn do_save(chave: &str, mais: Vec<PathBuf>) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    let piso = maior(saves_na_instalacao(jogo["executablePath"].as_str().unwrap_or("")).into_iter().chain(mais));
    if piso == 0 || partidas::aberto(chave) || !jogo.is_object() || jogo["isDeleted"] == true {
        return;
    }
    let antes = n(&jogo["playTimeInMilliseconds"]);
    let mut depois = antes;
    if !Conta::do_jogo(&jogo, este_pc()).com_piso(piso).por_em(&mut jogo.clone()) {
        return;
    }
    partidas::mudar_jogo(chave, |j| {
        Conta::do_jogo(j, este_pc()).com_piso(piso).por_em(j);
        depois = n(&j["playTimeInMilliseconds"]);
    });
    if depois > antes {
        registrar(&format!("tempo de {}: o save diz {} min", jogo["title"].as_str().unwrap_or(chave), piso / 60_000));
        biblioteca_mudou();
    }
}

/// Ao abrir a Medusa: as horas de todos os jogos.
pub fn de_todos() {
    for (chave, jogo) in banco::todos(banco::JOGOS) {
        if jogo["isDeleted"] != true && jogo["executablePath"].is_string() {
            do_save(&chave, Vec::new());
        }
    }
}

// ---- o tempo dentro de um backup de saves ----

const NO_BACKUP: &str = "medusa-tempo.json";

pub fn por_no_backup(chave: &str, pasta: &Path) {
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() {
        return;
    }
    let c = Conta::do_jogo(&jogo, este_pc());
    let v = json!({
        "formato": "medusa-tempo", "versao": 1, "titulo": jogo["title"], "playTimeInMilliseconds": c.total(), "tempo": c.json(),
        "lastTimePlayed": jogo["lastTimePlayed"], "salvo_em": util::agora_iso(),
    });
    let _ = std::fs::write(pasta.join(NO_BACKUP), serde_json::to_string_pretty(&v).unwrap_or_default());
}

pub fn do_backup(chave: &str, pasta: &Path) {
    let v: Value = std::fs::read(pasta.join(NO_BACKUP)).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or(Value::Null);
    if v["formato"] == "medusa-tempo" && !partidas::aberto(chave) {
        partidas::mudar_jogo(chave, |j| {
            Conta::do_jogo(j, este_pc()).juntar(&Conta::de_la(&v["tempo"], &v["playTimeInMilliseconds"])).por_em(j);
            if util::instante_de(&v["lastTimePlayed"]) > util::instante_de(&j["lastTimePlayed"]) {
                j["lastTimePlayed"] = v["lastTimePlayed"].clone();
            }
        });
    }
    do_save(chave, Vec::new());
    biblioteca_mudou();
}

#[cfg(test)]
mod testes {
    use super::*;

    const H: i64 = 3_600_000;

    /// Um PC que joga e sincroniza com o "Drive".
    struct Pc(&'static str, Value);
    impl Pc {
        fn novo(id: &'static str, horas: i64) -> Pc {
            Pc(id, json!({ "playTimeInMilliseconds": horas * H }))
        }
        fn jogar(&mut self, horas: i64) {
            self.1["playTimeInMilliseconds"] = json!(self.1["playTimeInMilliseconds"].as_i64().unwrap() + horas * H);
        }
        fn sincronizar(&mut self, drive: &mut Value) {
            let mut c = Conta::do_jogo(&self.1, self.0);
            if !drive.is_null() {
                c = c.juntar(&Conta::de_la(&drive["tempo"], &drive["total"]));
            }
            c.por_em(&mut self.1);
            *drive = json!({ "tempo": c.json(), "total": c.total() });
        }
        fn horas(&self) -> i64 {
            self.1["playTimeInMilliseconds"].as_i64().unwrap() / H
        }
    }

    #[test]
    fn dois_pcs() {
        let (mut a, mut b, mut drive) = (Pc::novo("A", 10), Pc::novo("B", 0), Value::Null);
        a.sincronizar(&mut drive);
        b.sincronizar(&mut drive);
        assert_eq!(b.horas(), 10);
        a.jogar(1);
        b.jogar(2);
        for _ in 0..5 {
            a.sincronizar(&mut drive);
            b.sincronizar(&mut drive);
        }
        a.sincronizar(&mut drive);
        assert_eq!((a.horas(), b.horas()), (13, 13));
        assert_eq!(Conta::do_jogo(&json!({ "playTimeInMilliseconds": 2 * H }), "A").juntar(&Conta::de_la(&Value::Null, &json!(7 * H))).total(), 7 * H);
    }

    #[test]
    fn piso_soma_e_diminuir() {
        let conta = |base: i64, a: i64| json!({ "playTimeInMilliseconds": (base + a) * H, "libreTempo": { "base": base * H, "devices": { "A": a * H }, "floor": 0, "shown": (base + a) * H } });
        let (mut um, dois) = (conta(0, 1), conta(0, 3));
        um["playTimeInMilliseconds"] = json!(2 * H);
        assert_eq!(Conta::do_jogo(&um, "A").somar(&Conta::do_jogo(&dois, "A"), "A").total(), 5 * H);
        let mut menos = conta(4, 1);
        menos["playTimeInMilliseconds"] = json!(H);
        assert_eq!(Conta::do_jogo(&menos, "A").total(), H);
        let c = Conta::do_jogo(&json!({ "playTimeInMilliseconds": 0 }), "B").com_piso(10 * H);
        assert_eq!(c.total(), 10 * H);
        assert_eq!(c.com_piso(5 * H).total(), 10 * H);
    }

    #[test]
    fn horas_nos_saves() {
        let num = |n: i64| {
            let b: Vec<u8> = (0..4).map(|i| (n >> (8 * i)) as u8).collect();
            [&[4u8], &b[..]].concat()
        };
        let mut ace = b"\x04\x08{\0\x04\x08{\x06:\x0bsystemo:\x10Game_System\x06:\x14@frames_on_savei".to_vec();
        ace.extend(num(2 * 3600 * 60));
        assert_eq!(no_save("Save01.rvdata2", &ace), Some(2 * H));
        let mut xp = b"\x04\x08[\0\x04\x08i".to_vec();
        xp.extend(num(3 * 3600 * 40));
        assert_eq!(no_save("Save1.rxdata", &xp), Some(3 * H));
        assert_eq!(no_save("Save1.rxdata", b"lixo"), None);
        assert_eq!(no_save("save.dat", b""), None);
        // Um save do MV e o arquivo geral, comprimidos como o jogo faz.
        let mv = b"N4IgzgnmAuCmC2IBcoD6AzATgQ3rMA8gHYDK2AbrMgBwBsALAAzMA0IRA9nsiAIIDnAY44ACbENGBT00A05mOzyFipfJABfVUA==";
        assert_eq!(ler_save_js("file1.rpgsave", mv).unwrap()["system"]["nome"], "Ação ação 日本 aaaaaaaaaaaaaaaaaa");
        assert_eq!(no_save("file1.rpgsave", mv), Some(4 * H));
        assert_eq!(no_save("global.rpgsave", b"NoOwrgNhA0DeBEAHCBDAngFwJYFsCm8AXPAAwCMhAzCYSSfAL5xKqa4HEkBMhZArFXoMAukA"), Some(8_130_000));
        assert_eq!(descomprimir_lz("####"), None);
    }
}
