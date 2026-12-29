//! Quem recebe as conquistas de um jogo e em que pé está isso, numa resposta só: de onde é esta cópia, quem registra e o que
//! falta. As frases são as da Medusa; a escolha foi calibrada com jogos reais (testes/dados/jogos.json).

use serde_json::{json, Value};

use super::formatos::Tipo;
#[cfg(any(windows, test))]
use super::galaxy::Estado;
use super::instalacao::{self, Instalacao, GOLDBERG};
use super::{arquivos, dll, esquema, local};
use crate::nucleo::{banco, leituras};

#[derive(Default)]
struct Resposta {
    situacao: &'static str,
    titulo: &'static str,
    detalhe: String,
    origem: Option<&'static str>,
    quem: Option<String>,
    /// Só a pessoa pode resolver: a explicação aparece sem abrir os detalhes.
    pede: bool,
}

/// O que foi visto.
#[derive(Default)]
struct Visto {
    /// Conquistas que a Steam lista.
    total: usize,
    /// A Steam respondeu, e o jogo não tem nenhuma.
    nao_tem: bool,
    codigo: Option<dll::Codigo>,
    /// (comprováveis pelo save, total)
    save: Option<(usize, usize)>,
    falta: Option<DllQueFalta>,
    /// Já registradas, sem contar as copiadas da Steam.
    registradas: usize,
    estragado: bool,
    copia_da_steam: bool,
    /// Só no Windows, onde a Medusa atende no lugar do GOG Galaxy.
    #[cfg(any(windows, test))]
    galaxy: Option<Estado>,
}

struct DllQueFalta {
    /// Visto na prática: o jogo só abre com ela.
    precisa_da_steam: bool,
    nome: String,
    bits_trocados: bool,
    guardada: bool,
    provado: bool,
    desligada: bool,
    problema: Option<String>,
}

const DUVIDA: &str = "Talvez não tenha conquistas";
const GOG_SEM_GALAXY: &str = "Esta versão da GOG veio sem o Galaxy, que é por onde a GOG entrega conquistas.";

fn gog_sem_galaxy(i: &Instalacao) -> bool {
    i.gog.is_some() && !i.tem_galaxy && !i.dlls.is_empty()
}

fn r(situacao: &'static str, titulo: &'static str, detalhe: impl Into<String>) -> Resposta {
    Resposta { situacao, titulo, detalhe: detalhe.into(), ..Default::default() }
}

fn com_a_dll(d: &DllQueFalta, i: &Instalacao) -> Resposta {
    let base = Resposta { origem: Some("goldberg"), quem: Some("Goldberg".into()), ..Default::default() };
    if d.precisa_da_steam {
        return Resposta { quem: Some("Steam".into()), ..r("elsewhere", "Conquistas ficam na sua conta Steam", "Este jogo só abre com a Steam, então é ela que registra.") };
    }
    if d.desligada {
        return Resposta { detalhe: format!("Você pediu a {} original de volta. Com ela, as conquistas não são registradas.", d.nome), situacao: "needs-dll", titulo: "DLL original no lugar", ..base };
    }
    if gog_sem_galaxy(i) {
        return Resposta { situacao: "unknown", titulo: DUVIDA, detalhe: GOG_SEM_GALAXY.into(), ..base };
    }
    if let Some(p) = &d.problema {
        return Resposta { situacao: "needs-dll", titulo: "Falta a DLL do Goldberg", detalhe: p.clone(), pede: true, ..base };
    }
    if !d.guardada {
        let detalhe = format!("Guarde a {} em Ajustes → Compatibilidade → Conquistas. A Medusa coloca no jogo sozinha.", d.nome);
        return Resposta { situacao: "needs-dll", titulo: "Falta a DLL do Goldberg", detalhe, pede: true, ..base };
    }
    let detalhe = if d.provado {
        format!("A Medusa coloca a {} do Goldberg quando você abrir o jogo por ela.", d.nome)
    } else {
        format!("Jogue uma vez pela Medusa, com a Steam fechada: se o jogo rodar sem ela, a Medusa coloca a {} do Goldberg.", d.nome)
    };
    Resposta { situacao: "needs-dll", titulo: "A DLL entra sozinha", detalhe, ..base }
}

fn com_emulador(v: &Visto, i: &Instalacao) -> Resposta {
    let goldberg = i.emuladores.contains(GOLDBERG);
    let quem = if goldberg { "Goldberg".to_string() } else { i.emuladores.first().cloned().unwrap_or_default() };
    let base = Resposta { origem: Some(if goldberg { "goldberg" } else { "emulador" }), quem: Some(quem), ..Default::default() };
    let com = |situacao, titulo, detalhe: &str| Resposta { situacao, titulo, detalhe: detalhe.into(), ..base };
    if v.estragado {
        return com("unknown", "Arquivo de conquistas não lido", "A Medusa não entendeu o arquivo de conquistas deste jogo. Ela tenta de novo quando ele mudar.");
    }
    if v.registradas > 0 {
        return com("working", "Conquistas funcionando", "Quando você ganha uma, ela aparece aqui na hora.");
    }
    if gog_sem_galaxy(i) {
        return com("unknown", DUVIDA, GOG_SEM_GALAXY);
    }
    com("ready", "Pronto para receber conquistas", "Está tudo no lugar.")
}

/// A Medusa recebe as conquistas dos jogos da GOG.
#[cfg(any(windows, test))]
fn com_o_galaxy(v: &Visto, estado: Estado) -> Resposta {
    let medusa = |situacao, titulo, detalhe: &str| Resposta { origem: Some("medusa-local"), quem: Some("Medusa".into()), ..r(situacao, titulo, detalhe) };
    let fora = |situacao, titulo, detalhe: &str| Resposta { quem: Some("GOG Galaxy".into()), ..r(situacao, titulo, detalhe) };
    match estado {
        Estado::Protegido => r("elsewhere", "Seu progresso veio primeiro", "Com as conquistas ligadas, este jogo abria outra pasta de saves. A Medusa as desligou."),
        Estado::Ocupado => Resposta { pede: true, ..fora("elsewhere", "O GOG Galaxy está recebendo", "Feche o GOG Galaxy antes de jogar, e a Medusa recebe as conquistas.") },
        _ if v.registradas > 0 => medusa("working", "Conquistas funcionando", "O jogo avisa a Medusa direto, sem o GOG Galaxy."),
        Estado::Calado => fora("unknown", DUVIDA, "O jogo abriu e não se ligou à Medusa. Ela tenta de novo sozinha."),
        Estado::Ligado => medusa("ready", "Pronto para receber conquistas", "O jogo já se ligou à Medusa."),
        Estado::Esperando => medusa("ready", "Pronto para receber conquistas", "A Medusa recebe no lugar do GOG Galaxy quando você abre o jogo por ela."),
    }
}

fn escolher(v: &Visto, i: &Instalacao) -> Resposta {
    if i.programa.is_none() {
        return Resposta { pede: true, ..r("choose", "Escolha o executável do jogo", "Com ele, a Medusa vê sozinha como registrar as conquistas.") };
    }
    if let Some((comprovaveis, total)) = v.save {
        let detalhe = if total > 0 { format!("A Medusa libera as que o save comprova: {comprovaveis} de {total}.") } else { "A Medusa libera as que o save comprova.".into() };
        return Resposta { origem: Some("medusa-local"), quem: Some("Medusa".into()), ..r("working", "Conquistas pelo save", detalhe) };
    }
    if v.total == 0 {
        return if v.nao_tem {
            r("none", "Este jogo não tem conquistas", "A Steam não lista nenhuma conquista para ele.")
        } else if i.appids.is_empty() {
            r("none", "Jogo fora da Steam", "A lista de conquistas vem da Steam, e a Medusa não achou este jogo lá.")
        } else {
            r("unknown", "Falta a lista de conquistas", "A Steam não respondeu. A Medusa tenta de novo sozinha.")
        };
    }
    if let Some(d) = v.falta.as_ref().filter(|d| d.bits_trocados) {
        return com_a_dll(d, i);
    }
    // Visto na prática vale mais que qualquer arquivo na pasta.
    #[cfg(any(windows, test))]
    if v.galaxy == Some(Estado::Ligado) {
        return com_o_galaxy(v, Estado::Ligado);
    }
    if !i.emuladores.is_empty() {
        return com_emulador(v, i);
    }
    #[cfg(any(windows, test))]
    if let Some(e) = v.galaxy {
        return com_o_galaxy(v, e);
    }
    if super::pela_gog(i) && i.tem_galaxy {
        return Resposta { quem: Some("GOG Galaxy".into()), ..r("elsewhere", "Conquistas ficam no GOG Galaxy", "No Linux, a Medusa ainda não recebe as conquistas dos jogos da GOG.") };
    }
    if dll::da_steam(i) {
        let detalhe = if v.copia_da_steam { "A Steam registra, e a Medusa copia para cá." } else { "A Steam registra. Para vê-las aqui, ative “Conquistas da Steam” nos Ajustes." };
        return Resposta { origem: Some("steam-importado"), quem: Some("Steam".into()), ..r("elsewhere", "Conquistas ficam na sua conta Steam", detalhe) };
    }
    if let Some(d) = &v.falta {
        return com_a_dll(d, i);
    }
    const CALADA: &str = "Esta versão não avisa conquistas";
    if v.codigo.is_some_and(|c| c.inteiro && !c.chama_a_steam && !c.chama_a_gog) {
        return r("none", CALADA, "O programa deste jogo não entrega conquistas a nenhuma loja.");
    }
    if !i.tem_steam_api && !i.tem_galaxy {
        return r("none", CALADA, "Falta nesta cópia a parte da Steam ou da GOG que entrega as conquistas.");
    }
    r("unknown", DUVIDA, "Não foi possível ver como este jogo entrega as conquistas.")
}

fn nome_do(tipo: Tipo) -> &'static str {
    match tipo {
        Tipo::Goldberg => "Goldberg / GSE",
        Tipo::Codex => "CODEX",
        Tipo::Rune => "RUNE",
        Tipo::OnlineFix => "OnlineFix",
        Tipo::CreamApi => "CreamAPI",
        Tipo::SmartSteamEmu => "SmartSteamEmu",
        Tipo::Skidrow => "SKIDROW",
        Tipo::Rld => "RLD!",
        Tipo::Empress => "EMPRESS",
        Tipo::Rle => "RLE",
        Tipo::Razor1911 => "RAZOR1911",
        Tipo::UserStats => "user_stats.ini",
        Tipo::TresDm => "3DM",
        Tipo::UniverseLan => "UniverseLAN",
        Tipo::NemirtingasGalaxy => "Nemirtingas Galaxy",
        Tipo::Steam => "Steam (cache da biblioteca)",
    }
}

fn da_edicao(i: &Instalacao) -> Option<&'static str> {
    i.programa.as_ref()?;
    Some(if i.gog.is_some() { "GOG" } else if dll::da_steam(i) { "Steam" } else { "Fora de loja" })
}

fn ver(chave: &str, i: &Instalacao, leitor: Option<&local::Leitor>, achados: &[(Tipo, std::path::PathBuf)], total: usize) -> Visto {
    let troca = dll::troca_de(chave);
    let plano = if leitor.is_none() { dll::plano(chave, i) } else { None };
    // Ler o programa inteiro demora em jogos grandes: só quando a resposta depende disso.
    let precisa = leitor.is_none() && !dll::da_steam(i) && i.emuladores.is_empty() && !(super::pela_gog(i) && i.tem_galaxy);
    let nomes: Vec<String> = esquema::pegar(chave, false).iter().filter_map(|c| c["name"].as_str().map(str::to_uppercase)).collect();
    let feitas = banco::pegar(leituras::CONQUISTAS, chave);
    Visto {
        total,
        nao_tem: esquema::nao_tem(chave),
        codigo: i.programa.as_deref().filter(|_| precisa).map(dll::codigo_do),
        save: leitor.map(|l| {
            let l = l.comprovaveis();
            (if nomes.is_empty() { l.len() } else { l.iter().filter(|n| nomes.contains(&n.to_uppercase())).count() }, total)
        }),
        #[cfg(windows)]
        galaxy: super::galaxy::estado(chave, i),
        #[cfg(all(test, not(windows)))]
        galaxy: None,
        falta: plano.map(|p| DllQueFalta {
            precisa_da_steam: i.programa.as_deref().is_some_and(|p| dll::precisa_da_steam(chave, p)),
            nome: p.falta.arquivo.clone(),
            bits_trocados: p.falta.bits_trocados,
            guardada: dll::esta_guardada(p.falta.bits),
            provado: p.provado,
            desligada: troca["isOff"] == true,
            problema: troca["problem"].as_str().map(String::from),
        }),
        registradas: feitas["unlockedAchievements"].as_array().into_iter().flatten().filter(|c| c["origin"] != "steam-importado").count(),
        estragado: !achados.is_empty() && achados.iter().all(|(t, a)| super::formatos::ler_arquivo(*t, a).is_none()),
        copia_da_steam: leituras::preferencias()["enableSteamAchievements"] == true,
    }
}

/// O quadro "conquistas" da página do jogo.
pub fn contar(p: &Value) -> Result<Value, String> {
    if !p["shop"].is_string() || !p["objectId"].is_string() {
        return Err("Jogo inválido.".into());
    }
    let chave = &format!("{}:{}", p["shop"].as_str().unwrap_or(""), p["objectId"].as_str().unwrap_or(""));
    let jogo = banco::pegar(banco::JOGOS, chave);
    if !jogo.is_object() || jogo["isDeleted"] == true {
        return Ok(Value::Null);
    }
    if p["sync"] == true {
        local::conferir(chave, &jogo, false);
    }
    // Um Goldberg que já está no jogo recebe o que falta para as conquistas funcionarem.
    let (mudancas, problemas) = super::emulador::completar(chave, &jogo);
    let i = instalacao::ver(&jogo);
    let leitor = local::leitor(chave, &jogo, &i);
    let achados = arquivos::achar(&jogo, false);
    let total = esquema::pegar(chave, false).len();
    let v = ver(chave, &i, leitor.as_ref(), &achados, total);
    let mut r = escolher(&v, &i);

    let fonte = |nome: &str, a: &std::path::Path, tem: bool| json!({ "label": nome, "path": a, "found": tem });
    let mut fontes: Vec<Value> = achados.iter().map(|(t, a)| fonte(nome_do(*t), a, true)).collect();
    if let Some(l) = &leitor {
        fontes.extend(l.arquivos(&jogo).iter().map(|a| fonte(l.nome(), a, a.is_file())));
    }
    if r.origem == Some("steam-importado") && v.copia_da_steam {
        fontes.extend(arquivos::achar(&jogo, true).iter().filter(|(t, _)| *t == Tipo::Steam).map(|(t, a)| fonte(nome_do(*t), a, true)));
    }

    // Um jogo que a Medusa lê pelo save, numa versão que ela não reconhece.
    let guardada = local::guardada(chave);
    if guardada["stale"] == true {
        r.detalhe = "O jogo mudou e a Medusa não reconheceu esta versão. As conquistas pelo save estão pausadas.".into();
    } else if leitor.is_none() && r.situacao != "working" && local::e_black_souls(&jogo, &i).is_some() {
        r.titulo = "Versão do jogo não reconhecida";
        r.detalhe = "A Medusa não reconheceu esta versão do jogo, então não libera conquistas pelo save.".into();
    }
    let cor = match r.situacao {
        "choose" => "no-executable",
        "working" | "ready" => "tracking",
        "needs-dll" | "unknown" => "waiting",
        _ => "elsewhere",
    };
    let mut saida = json!({
        "situation": r.situacao, "status": cor, "title": r.titulo, "detail": r.detalhe, "origin": r.origem, "receiver": r.quem, "asksUser": r.pede, "edition": da_edicao(&i), "sources": fontes,
        "appIds": i.appids.iter().map(|(id, de)| json!({ "id": id, "source": de })).collect::<Vec<_>>(),
    });
    let troca = dll::troca_de(chave);
    if troca["backup"].is_string() {
        saida["modDll"] = json!("applied");
    } else if troca["isOff"] == true {
        saida["modDll"] = json!("off");
    }
    if !i.com_goldberg.is_empty() {
        // Só informa: uma original em outra pasta pode ser a que o jogo carrega.
        let notas: Vec<String> = i.dlls.iter().filter(|d| d.da_valve).filter_map(|d| d.arquivo.parent()).map(|p| format!("Há também uma steam_api que parece a original em {}; se o jogo carregar essa, as conquistas não passam pelo emulador.", p.display())).collect();
        saida["emulatorSetup"] = json!({ "changes": mudancas, "problems": problemas, "notes": notas });
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use sha2::Digest;

    /// Um programa do Windows de mentira, com o que se olha nele: bits, textos e assinatura.
    fn programa(tipo: &str) -> Vec<u8> {
        const API: &str = "SteamInternal_CreateInterface";
        let bits = if tipo.ends_with("32") { 32 } else { 64 };
        let (texto, assinado) = match tipo.trim_end_matches("-32").trim_end_matches("-64") {
            "valve" => (API, Some(true)),
            "codex" => (API, Some(false)),
            "goldberg" => ("steam_settings", None),
            "galaxy" => ("GOG Galaxy Library GalaxyPeer", None),
            "chama-steam" => ("SteamUserStats", None),
            "chama-galaxy" => ("Galaxy.Api GalaxyPeer", None),
            "chama-as-duas" => ("SteamUserStats Galaxy.Api", None),
            "programa" => ("", None),
            outro => panic!("{outro}"),
        };
        let mut d = vec![0u8; 512];
        d[..2].copy_from_slice(b"MZ");
        d[0x3c] = 0x80;
        d[0x80..0x84].copy_from_slice(b"PE\0\0");
        d[0x84..0x86].copy_from_slice(&(if bits == 64 { 0x8664u16 } else { 0x14c }).to_le_bytes());
        let mut corpo = texto.as_bytes().to_vec();
        corpo.push(0);
        let Some(certa) = assinado else { return [d, corpo].concat() };
        let (soma, entrada) = (0x80 + 24 + 64, 0x80 + 24 + if bits == 64 { 112 } else { 96 } + 32);
        let nome = b"Valve Corp.";
        d[entrada..entrada + 4].copy_from_slice(&((512 + corpo.len()) as u32).to_le_bytes());
        d[entrada + 4..entrada + 8].copy_from_slice(&((nome.len() + 32) as u32).to_le_bytes());
        let mut h = sha2::Sha256::new();
        [&d[..soma], &d[soma + 4..entrada], &d[entrada + 8..], &corpo[..]].iter().for_each(|p| h.update(p));
        let fim = if certa { h.finalize().to_vec() } else { vec![1; 32] };
        [&d[..], &corpo, nome, &fim].concat()
    }

    /// Os traços de jogos reais e a resposta certa para cada um.
    #[test]
    fn jogos_reais() {
        let casos: Value = serde_json::from_str(include_str!("../../../testes/dados/jogos.json")).unwrap();
        let raiz = std::env::temp_dir().join(format!("medusa-situacao-{}", std::process::id()));
        let mut quantos = 0;
        for (n, c) in casos["jogos"].as_array().unwrap().iter().enumerate() {
            let texto = |k: &str| c[k].as_str().unwrap_or("");
            let pasta = raiz.join(format!("{n}")).join(texto("pasta"));
            for (nome, tipo) in c["arquivos"].as_object().unwrap() {
                let a = pasta.join(nome);
                std::fs::create_dir_all(a.parent().unwrap()).unwrap();
                let tipo = tipo.as_str().unwrap();
                std::fs::write(a, tipo.strip_prefix('=').map_or_else(|| programa(tipo), |t| t.as_bytes().to_vec())).unwrap();
            }
            let i = instalacao::olhar(&json!({ "shop": c["loja"].as_str().unwrap_or("steam"), "objectId": n.to_string(), "executablePath": c["exe"].as_str().map(|e| pasta.join(e)) }));
            let total = c["conquistas"].as_u64().unwrap_or(0) as usize;
            let codigo = i.programa.as_deref().map(dll::codigo_do);
            let falta = dll::plano_com(&i, |p| total > 0 && dll::codigo_do(p).chama_a_steam, |_| false);
            let galaxy = (super::super::pela_gog(&i) && i.tem_galaxy).then_some(Estado::Esperando);
            let v = Visto { total, galaxy, nao_tem: c["conquistas"] == 0, codigo, falta: falta.map(|p| DllQueFalta { precisa_da_steam: false, nome: p.falta.arquivo, bits_trocados: p.falta.bits_trocados, guardada: false, provado: p.provado, desligada: false, problema: None }), registradas: c["registradas"].as_u64().unwrap_or(0) as usize, ..Default::default() };
            let r = escolher(&v, &i);
            assert_eq!((r.situacao, da_edicao(&i).unwrap_or(""), r.quem.as_deref().unwrap_or("")), (texto("situacao"), texto("versao"), texto("registra")), "{}", texto("nome"));
            assert_eq!(r.pede, c["pede"] == true, "{}", texto("nome"));
            assert!(texto("titulo").is_empty() || texto("titulo") == r.titulo, "{}", texto("nome"));
            quantos += 1;
        }
        assert!(quantos > 10, "{quantos}");
        let _ = std::fs::remove_dir_all(raiz);
    }
}
