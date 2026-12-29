//! Leva os textos de uma tradução para outra versão do jogo.
//!
//! A base é sempre o arquivo do jogo instalado: cada frase dele recebe a tradução da frase de mesmo nome, e o que a tradução não
//! tem continua como está. Nada além de texto muda. Na dúvida (códigos diferentes dentro da frase, frases fora de ordem, formato
//! desconhecido), fica o original; se sobrar pouco traduzido, não se adapta nada.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::frases::{self, codificar, decodificar, e_frase, Codificacao, Frase, Texto};
use super::regras::{regra, tem};
use super::versao::Par;
use super::{gamemaker, Falha};

// ---- as frases são mesmo as mesmas? ----

#[derive(Clone)]
struct Dupla<'a> {
    chave: &'a str,
    de: usize,
    ate: usize,
    original: &'a str,
    traduzida: &'a str,
    /// A frase não tem nome próprio, só a ordem dela no arquivo.
    pela_ordem: bool,
}

/// Frase curta vira frase curta, longa vira longa: com as frases trocadas de lugar, isso some. De -1 a 1; nada = todas têm quase
/// o mesmo tamanho e não dá para saber.
fn tamanhos_combinam(l: &[&Dupla]) -> Option<f64> {
    let n = l.len() as f64;
    let centrar = |v: Vec<f64>| {
        let meio = v.iter().sum::<f64>() / n;
        v.into_iter().map(|x| x - meio).collect::<Vec<f64>>()
    };
    let tamanho = |t: &str| (t.encode_utf16().count() as f64 + 2.0).ln();
    let (a, b) = (centrar(l.iter().map(|d| tamanho(d.original)).collect()), centrar(l.iter().map(|d| tamanho(d.traduzida)).collect()));
    let abertura = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / n).sqrt();
    let (x, y) = (abertura(&a), abertura(&b));
    // Com NaN (nenhuma frase), também não dá para saber.
    if !(x >= 0.2 && y >= 0.2) {
        return None;
    }
    Some(a.iter().zip(&b).map(|(p, q)| p * q).sum::<f64>() / n / (x * y))
}

const MINIMO: f64 = 0.7;
const TRECHO: usize = 24;

/// Fica só o que dá para confiar.
fn confiaveis<'a>(duplas: &[Dupla<'a>]) -> Vec<Dupla<'a>> {
    // Nomes que acabam em número (line12): uma frase nova no meio pode ter empurrado as outras.
    let com_numero = regra!(r"\d[^\d/#]{0,2}(?:\/\D*)?$");
    // Só o número, ou quase (12, s12): com poucas frases, não há como conferir.
    let so_numero = regra!(r"(?:^|[/#:])[^\d/#:]{0,3}\d+[^\d/#]{0,2}(?:\/\D*)?$");
    let poucas = duplas.iter().filter(|d| tem(com_numero, d.chave)).count() < TRECHO / 2;
    let fraca = |d: &Dupla| d.pela_ordem || tem(if poucas { so_numero } else { com_numero }, d.chave);
    let (fracas, fortes): (Vec<usize>, Vec<usize>) = (0..duplas.len()).partition(|i| fraca(&duplas[*i]));
    let combinam = |l: &[usize]| tamanhos_combinam(&l.iter().map(|i| &duplas[*i]).collect::<Vec<_>>());
    let estranhas = fortes.len() >= TRECHO / 2 && combinam(&fortes).unwrap_or(1.0) < MINIMO;
    let mut ficam = vec![false; duplas.len()];
    if !estranhas {
        fortes.iter().for_each(|i| ficam[*i] = true);
    }
    // Uma frase nova no meio desloca só as seguintes: a conferência é por trechos.
    if fracas.len() >= TRECHO / 2 {
        let partes = (fracas.len() / TRECHO).max(1);
        for p in 0..partes {
            let l = &fracas[p * TRECHO..if p == partes - 1 { fracas.len() } else { (p + 1) * TRECHO }];
            if combinam(l).unwrap_or(0.0) >= MINIMO {
                l.iter().for_each(|i| ficam[*i] = true);
            }
        }
    }
    duplas.iter().zip(ficam).filter(|(_, f)| *f).map(|(d, _)| d.clone()).collect()
}

// ---- um arquivo ----

#[derive(Debug)]
pub struct Adaptado {
    pub d: Vec<u8>,
    /// Frases do arquivo do jogo que ficaram traduzidas, e quantas ele tem.
    pub feitas: usize,
    pub total: usize,
    /// Frases do jogo que a tradução não conhece: sinal de que ela é de outra versão.
    pub faltam: usize,
}

/// Aspas curvas, reticências e travessões do Windows: 128 a 159, que em latin1 são outra coisa.
fn com_sinais_do_windows(t: &str) -> String {
    const SINAIS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    t.chars().map(|c| if ('\u{80}'..='\u{9f}').contains(&c) { SINAIS.chars().nth(c as usize - 128).unwrap_or(c) } else { c }).collect()
}

/// Um ou outro sinal num texto em inglês. Com muitos, é outro alfabeto, e as letras sairiam trocadas.
fn poucos_sinais(t: &str) -> bool {
    t.chars().filter(|c| !c.is_ascii()).count() as f64 <= t.chars().count() as f64 * 0.005
}

/// Em que codificação gravar para o jogo entender os acentos. Nada: as duas não combinam.
fn codificacao(jogo: &Texto, traduzido: &Texto) -> Option<Texto> {
    let como = |t: &Texto| Some(Texto { texto: String::new(), ..t.clone() });
    if jogo.largo() {
        return como(jogo);
    }
    // Quem traduziu trocou para UTF-16, e a marca no começo avisa o jogo.
    if traduzido.largo() {
        return como(traduzido).filter(|_| traduzido.marca && (jogo.codificacao == Codificacao::Utf8 || poucos_sinais(&jogo.texto)));
    }
    if jogo.simples {
        return como(traduzido);
    }
    como(jogo).filter(|_| traduzido.codificacao == jogo.codificacao || traduzido.simples)
}

fn por_chave(l: &[Frase]) -> (Vec<&str>, HashMap<&str, Vec<&Frase>>) {
    let (mut ordem, mut grupos): (Vec<&str>, HashMap<&str, Vec<&Frase>>) = Default::default();
    for f in l {
        let g = grupos.entry(&f.chave).or_default();
        if g.is_empty() {
            ordem.push(&f.chave);
        }
        g.push(f);
    }
    (ordem, grupos)
}

/// Junta o arquivo do jogo com o da tradução. Nada: não é texto. Num `roteiro`, só o que está entre aspas pode ser frase.
pub fn texto(do_jogo: &[u8], da_traducao: &[u8], roteiro: bool) -> Option<Adaptado> {
    let mut jogo = decodificar(do_jogo)?;
    let traduzido = decodificar(da_traducao)?;
    let alvo = codificacao(&jogo, &traduzido);
    if jogo.codificacao == Codificacao::Latin1 && alvo.as_ref().is_some_and(Texto::largo) {
        jogo.texto = com_sinais_do_windows(&jogo.texto);
    }
    let (proprias, outras) = if roteiro { frases::ler_roteiros(&jogo.texto, &traduzido.texto) } else { frases::ler_os_dois(&jogo.texto, &traduzido.texto) };
    let valor = |f: &Frase| &jogo.texto[f.de..f.ate];
    let total = proprias.lista.iter().filter(|f| e_frase(valor(f))).count();
    // Não poder juntar não prova nada sobre a versão.
    let intocado = || Some(Adaptado { d: do_jogo.to_vec(), feitas: 0, total, faltam: 0 });
    let Some(alvo) = alvo else { return intocado() };

    let ((ordem, grupos), (_, os_outros)) = (por_chave(&proprias.lista), por_chave(&outras.lista));
    let (mut duplas, mut ajustes, mut faltam): (Vec<Dupla>, Vec<Dupla>, usize) = Default::default();
    // Trocado de propósito por alguns tradutores para o jogo abrir no idioma certo.
    let idioma = regra!(r"[/_.@](?:language|locale|idioma|lang)$", "i");
    for chave in ordem {
        let grupo = &grupos[chave];
        // Nome repetido: sem a mesma quantidade nos dois, não há como saber qual é qual.
        let par = os_outros.get(chave).filter(|o| o.len() == grupo.len());
        for (i, f) in grupo.iter().enumerate() {
            let original = valor(f);
            let Some(o) = par.map(|p| p[i]) else {
                faltam += (e_frase(original) && !proprias.inteiro) as usize;
                continue;
            };
            let d = Dupla { chave, de: f.de, ate: f.ate, original, traduzida: &traduzido.texto[o.de..o.ate], pela_ordem: grupo.len() > 1 };
            if tem(idioma, chave) {
                ajustes.push(d);
            } else if e_frase(original) {
                duplas.push(d);
            }
        }
    }
    duplas.sort_by_key(|d| d.de);
    let boas: Vec<Dupla> = confiaveis(&duplas).into_iter().filter(|d| frases::serve(d.original, d.traduzida)).collect();
    let feitas = boas.len();
    let mut trocas: Vec<Dupla> = boas.into_iter().chain(ajustes).collect();
    trocas.sort_by_key(|d| d.de);
    let (mut novo, mut em) = (String::with_capacity(jogo.texto.len()), 0);
    for d in &trocas {
        novo.push_str(&jogo.texto[em..d.de]);
        novo.push_str(d.traduzida);
        em = d.ate;
    }
    novo.push_str(&jogo.texto[em..]);
    let d = codificar(&novo, &alvo);
    // Letras que não cabem na codificação do jogo virariam outras.
    if decodificar(&d).is_none_or(|t| t.texto != novo) {
        return intocado();
    }
    Some(Adaptado { d, feitas, total, faltam })
}

// ---- o pacote inteiro ----

/// Altura, largura e cores de um JPG, no primeiro bloco SOF. Vazio = não é um JPG que dê para ler.
fn quadro_do_jpeg(d: &[u8]) -> &[u8] {
    let mut em = 2;
    while em + 10 <= d.len() && d[em] == 0xff {
        let m = d[em + 1];
        if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
            return &d[em + 5..em + 10];
        }
        em += 2 + u16::from_be_bytes([d[em + 2], d[em + 3]]) as usize;
    }
    &[]
}

/// Tamanho e formato da imagem, que o jogo espera encontrar iguais. Nada: não é uma imagem.
fn cabeca_da_imagem<'a>(nome: &str, d: &'a [u8]) -> Option<&'a [u8]> {
    let parte = |de: usize, ate: usize| Some(&d[de.min(d.len())..ate.min(d.len())]);
    match nome.rsplit_once('.')?.1.to_lowercase().as_str() {
        "png" => parte(16, 26),
        "dds" => parte(0, 128),
        "tga" => parte(0, 18),
        "bmp" => parte(14, 34),
        "jpg" | "jpeg" => Some(quadro_do_jpeg(d)),
        _ => None,
    }
}

#[derive(Default, Debug)]
pub struct Pacote {
    /// Arquivos prontos para ir para o jogo: (de onde, nome).
    pub arquivos: Vec<(PathBuf, String)>,
    pub feitas: usize,
    pub total: usize,
    pub faltam: usize,
}

const MAIOR_TEXTO: u64 = 24 * 1024 * 1024;

fn ler(a: &Path, maior: u64) -> Result<Option<Vec<u8>>, Falha> {
    if std::fs::metadata(a)?.len() > maior { Ok(None) } else { Ok(Some(std::fs::read(a)?)) }
}

/// Prepara em `destino` os arquivos da tradução adaptados ao jogo instalado. `pares` são os que existem no jogo e `novos` os que
/// a tradução cria. Nada: há algo que não dá para adaptar com segurança.
pub fn pacote(pares: &[Par], novos: &[(String, PathBuf)], destino: &Path, parou: &dyn Fn() -> bool) -> Result<Option<Pacote>, Falha> {
    // Vídeos e sons (a adaptação é dos textos, e o jogo já tem os dele) e ferramentas de quem traduziu, que o jogo não usa.
    let fora = regra!(r"\.(?:bik|bk2|usm|wmv|avi|mp4|webm|ogv|mpg|wav|ogg|mp3|wma|ico|cur|sh|bat|cmd|ps1|vbs)$", "i");
    // Programas: os de outra versão quebram o jogo, e sem eles a tradução pode não funcionar.
    let programa = regra!(r"\.(?:exe|dll|asi)$", "i");
    // Roteiros e código que o jogo lê: vale sempre o dele, só com as frases trocadas.
    let roteiro = regra!(r"\.(?:lua|js|py|rb|gsc|script|ltx|psc|as|nut|sc|c|h|hs|cs|uc|fx|hlsl|glsl|shader)$", "i");
    let fonte = regra!(r"\.(?:ttf|otf|ttc)$", "i");
    // Dados de um jogo inteiro, com imagens e sons.
    let dados_do_jogo = regra!(r"(?:^|\/)(?:data|game)\.(?:win|unx|ios)$", "i");
    let mut r = Pacote::default();
    for p in pares {
        if parou() {
            return Err(Falha::Cancelada);
        }
        if tem(fora, &p.nome) {
            continue;
        }
        let e_do_jogo = tem(dados_do_jogo, &p.nome);
        let maior = if e_do_jogo { 512 * 1024 * 1024 } else { MAIOR_TEXTO };
        let (Some(dele), Some(outro)) = (ler(&p.original, maior)?, ler(&p.traduzido, maior)?) else { return Ok(None) };
        if dele == outro {
            continue;
        }
        if tem(programa, &p.nome) {
            return Ok(None);
        }
        if tem(fonte, &p.nome) {
            r.arquivos.push((p.traduzido.clone(), p.nome.clone()));
            continue;
        }
        if let Some(cabeca) = cabeca_da_imagem(&p.nome, &dele) {
            if !cabeca.is_empty() && cabeca_da_imagem(&p.nome, &outro) == Some(cabeca) {
                r.arquivos.push((p.traduzido.clone(), p.nome.clone()));
            } else if tem(regra!("font|fnt|glyph", "i"), &p.nome) {
                // Sem a fonte da tradução, os acentos podem sumir.
                return Ok(None);
            }
            continue;
        }
        let adaptado = if e_do_jogo { gamemaker::adaptar(&dele, &outro, parou)? } else { texto(&dele, &outro, tem(roteiro, &p.nome)) };
        let Some(a) = adaptado else { return Ok(None) };
        // Quem fez o jogo: não conta para saber quanto dele ficou traduzido.
        if !tem(regra!("credits|creditos|créditos", "i"), p.nome.rsplit('/').next().unwrap_or("")) {
            r.feitas += a.feitas;
            r.total += a.total;
        }
        r.faltam += a.faltam;
        if a.d == dele {
            continue;
        }
        let de = destino.join(&p.nome);
        std::fs::create_dir_all(de.parent().unwrap_or(destino))?;
        std::fs::write(&de, &a.d)?;
        r.arquivos.push((de, p.nome.clone()));
    }
    // Com menos que isto em português, o jogo ficaria misturado demais.
    if r.total < 20 || (r.feitas as f64) < r.total as f64 * 0.7 {
        return Ok(None);
    }
    for (nome, a) in novos.iter().filter(|n| !tem(fora, &n.0)) {
        let Some(d) = ler(a, MAIOR_TEXTO)?.filter(|_| !tem(programa, nome) && !tem(roteiro, nome)) else { return Ok(None) };
        if !tem(fonte, nome) && cabeca_da_imagem(nome, &d).is_none() && decodificar(&d).is_none() {
            return Ok(None);
        }
        r.arquivos.push((a.clone(), nome.clone()));
    }
    Ok(Some(r))
}
