//! De várias versões do mesmo arquivo traduzido, qual é a deste jogo? Cada versão do jogo tem frases e identificadores próprios:
//! vence a tradução que cobre mais dos que estão no jogo e, no empate, a que traz menos coisas que ele não tem. Sem um vencedor
//! claro, nenhuma serve.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::regras::{regra, tem};
use super::{frases, pacote};

fn e_zip(a: &Path) -> bool {
    let mut d = [0; 4];
    std::fs::File::open(a).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut d)).is_ok() && d == *b"PK\x03\x04"
}

/// Tudo o que identifica o conteúdo de um texto: nomes das frases e as próprias frases.
fn conteudo(d: &[u8]) -> Option<HashSet<String>> {
    let t = frases::decodificar(d)?;
    Some(frases::ler(&t.texto).lista.iter().flat_map(|f| [format!("#{}", f.chave), t.texto[f.de..f.ate].trim().to_string()]).collect())
}

type Abrir<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

/// Os textos do jogo que uma das opções também traz: nome → conteúdo.
fn textos_do_jogo(alvo: &Path, querem: &HashSet<String>, abrir: Abrir) -> HashMap<String, Vec<u8>> {
    let mut textos = HashMap::new();
    let Some(pasta) = alvo.parent() else { return textos };
    let final_ = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase());
    // O arquivo mais novo do jogo é o que vale: atualizações põem outro ao lado do original.
    let mut pacotes: Vec<(PathBuf, std::time::SystemTime, u64)> = pacote::percorrer(pasta)
        .into_iter()
        .map(|n| pasta.join(n))
        .filter(|a| a.to_string_lossy().to_lowercase() != alvo.to_string_lossy().to_lowercase() && final_(a) == final_(alvo) && e_zip(a))
        .filter_map(|a| {
            let m = std::fs::metadata(&a).ok()?;
            Some((a, m.modified().ok()?, m.len()))
        })
        .collect();
    pacotes.sort_by_key(|p| std::cmp::Reverse(p.1));
    for (a, _, tamanho) in pacotes.into_iter().take(60) {
        // Só os que são de textos: os de sons e cenários têm centenas de megas.
        let serve = tamanho <= 64 * 1024 * 1024 && pacote::listar(&a, "").unwrap_or_default().iter().any(|i| querem.contains(&i.caminho.to_lowercase()) && !textos.contains_key(&i.caminho.to_lowercase()));
        let Some(aberto) = serve.then(|| abrir(&a)).flatten() else { continue };
        for n in pacote::percorrer(&aberto) {
            let k = n.to_lowercase();
            if querem.contains(&k) && !textos.contains_key(&k) {
                textos.extend(std::fs::read(aberto.join(&n)).ok().map(|d| (k, d)));
            }
        }
    }
    textos
}

/// Nada: não dá para saber.
pub fn escolher(alvo: &Path, opcoes: &[PathBuf], abrir: Abrir) -> Option<PathBuf> {
    // Uma imagem diferente não faz mal ao jogo: fica a que o instalador escolheria.
    if tem(regra!(r"\.(?:bmp|jpe?g|png|tga|dds|ico|gif)$", "i"), &alvo.to_string_lossy()) {
        return opcoes.first().cloned();
    }
    let mut conteudos: Vec<HashMap<String, Vec<u8>>> = Vec::new();
    for o in opcoes {
        conteudos.push(if e_zip(o) {
            let p = abrir(o)?;
            pacote::percorrer(&p).into_iter().filter_map(|n| Some((n.to_lowercase(), std::fs::read(p.join(&n)).ok()?))).collect()
        } else {
            HashMap::from([(String::new(), std::fs::read(o).ok()?)])
        });
    }
    let nomes: HashSet<String> = conteudos.iter().flat_map(|c| c.keys().cloned()).collect();
    let jogo = if nomes.contains("") { std::fs::read(alvo).ok().map(|d| (String::new(), d)).into_iter().collect() } else { textos_do_jogo(alvo, &nomes, abrir) };
    let mut ordem: Vec<(usize, usize, &PathBuf)> = Vec::new();
    for (c, opcao) in conteudos.iter().zip(opcoes) {
        let (mut cobertos, mut sobram) = (0, 0);
        for (nome, d) in &jogo {
            if let (Some(quer), Some(da)) = (conteudo(d), c.get(nome).and_then(|d| conteudo(d))) {
                let juntos = da.intersection(&quer).count();
                cobertos += juntos;
                sobram += da.len() - juntos;
            }
        }
        ordem.push((cobertos, sobram, opcao));
    }
    ordem.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let melhor = ordem.first()?;
    (melhor.0 > 0 && ordem.get(1).is_none_or(|s| (s.0, s.1) != (melhor.0, melhor.1))).then(|| melhor.2.clone())
}
