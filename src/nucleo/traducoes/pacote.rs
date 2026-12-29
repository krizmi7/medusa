//! O que vem dentro de um pacote de tradução, visto SEM executar nada.
//!
//! Quase todos trazem um instalador. Os da Nullsoft (NSIS) deixam ler a lista de arquivos do jogo que eles trocam: comparando com
//! a pasta, a Medusa sabe se a tradução é desta versão e, quando é só troca de arquivos, aplica sozinha. Os do Inno Setup são
//! abertos com o innoextract, se ele estiver no PC; os outros são abertos para a pessoa.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::fatos::{self, no_disco};
use super::regras::{regra, tem};
use super::Falha;
use crate::sistema;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Com "/" entre as pastas.
    pub caminho: String,
    pub tamanho: u64,
    pub pasta: bool,
    /// Só nos instaladores NSIS: a posição do arquivo dentro do pacote, que é como o roteiro o chama.
    pub posicao: Option<u64>,
}

pub fn sete_zip() -> PathBuf {
    if cfg!(test) { Path::new(&std::env::var("CARGO_TARGET_DIR").unwrap_or("target".into())).join("7zzs") } else { crate::motor::motor().pastas.ajudante("7zzs") }
}

/// Roda um programa de abrir pacotes e devolve o que ele escreveu.
fn rodar(mut c: Command, nome: &str, parou: &dyn Fn() -> bool) -> Result<Vec<u8>, Falha> {
    if !cfg!(test) {
        sistema::ambiente_original(&mut c);
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut filho = sistema::abrir_junto_com(c, sistema::FORA).map_err(|e| Falha::Pacote(format!("{nome}: {e}")))?;
    let ler = |s: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut d = Vec::new();
            let _ = s.map(|mut s| s.read_to_end(&mut d));
            d
        })
    };
    let saida = ler(filho.stdout.take().map(|s| Box::new(s) as _));
    let erros = ler(filho.stderr.take().map(|s| Box::new(s) as _));
    let fim = loop {
        match filho.try_wait() {
            Ok(Some(f)) => break f,
            Err(e) => return Err(Falha::Pacote(format!("{nome}: {e}"))),
            _ if parou() => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Err(Falha::Cancelada);
            }
            _ => std::thread::sleep(std::time::Duration::from_millis(15)),
        }
    };
    let (saida, erros) = (saida.join().unwrap_or_default(), erros.join().unwrap_or_default());
    if fim.success() {
        return Ok(saida);
    }
    Err(Falha::Pacote(format!("{nome}: código {:?}: {}", fim.code(), String::from_utf8_lossy(&erros).trim().chars().take(300).collect::<String>())))
}

pub fn listar(arquivo: &Path, senha: &str) -> Result<Vec<Item>, Falha> {
    let mut c = Command::new(sete_zip());
    c.args(["l", "-slt", "-ba", "-sccUTF-8"]).arg(format!("-p{senha}")).arg("--").arg(arquivo);
    let saida = String::from_utf8_lossy(&rodar(c, "7-Zip", &|| false)?).replace("\r\n", "\n");
    let mut lista = Vec::new();
    for bloco in saida.split("\n\n") {
        let v = |nome: &str| bloco.lines().find_map(|l| l.strip_prefix(nome)?.strip_prefix(" = ")).unwrap_or("").trim();
        if v("Path").is_empty() {
            continue;
        }
        lista.push(Item { caminho: v("Path").replace('\\', "/"), tamanho: v("Size").parse().unwrap_or(0), pasta: v("Folder") == "+" || v("Attributes").starts_with('D'), posicao: v("Offset").parse().ok() });
    }
    Ok(lista)
}

pub fn extrair(arquivo: &Path, destino: &Path, senha: &str, parou: &dyn Fn() -> bool) -> Result<(), Falha> {
    let mut c = Command::new(sete_zip());
    let mut para = std::ffi::OsString::from("-o");
    para.push(destino);
    // Nomes repetidos são opções do instalador: a primeira, a padrão, fica com o nome certo.
    c.args(["x", "-y", "-aou", "-bd"]).arg(format!("-p{senha}")).arg(para).arg("--").arg(arquivo);
    rodar(c, "7-Zip", parou).map(|_| ())
}

/// O nome que cada arquivo recebe ao ser extraído: os repetidos ganham _1, _2… antes da extensão.
pub fn nomes_extraidos(itens: &[Item]) -> Vec<String> {
    let mut usados = HashSet::new();
    itens
        .iter()
        .map(|i| {
            let (pasta, nome) = i.caminho.rsplit_once('/').map_or(("", i.caminho.as_str()), |(p, n)| (p, n));
            let (sem, ext) = match nome.rfind('.') {
                Some(p) if p > 0 => nome.split_at(p),
                _ => (nome, ""),
            };
            let mut escolhido = i.caminho.clone();
            for n in 1.. {
                if usados.insert(escolhido.to_lowercase()) {
                    break;
                }
                escolhido = if pasta.is_empty() { format!("{sem}_{n}{ext}") } else { format!("{pasta}/{sem}_{n}{ext}") };
            }
            escolhido
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tipo {
    Nsis,
    Inno,
    Proprio,
    Desconhecido,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Instalador {
    pub arquivo: PathBuf,
    pub tipo: Tipo,
}

fn tipo_de(a: &Path) -> Tipo {
    if a.with_file_name("traducao.enc").exists() {
        return Tipo::Proprio;
    }
    let mut d = Vec::new();
    let _ = std::fs::File::open(a).map(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, 6 * 1024 * 1024), &mut d));
    let ha = |t: &[u8]| memchr::memmem::find(&d, t).is_some();
    if ha(b"NullsoftInst") {
        Tipo::Nsis
    } else if ha(b"Inno Setup") {
        Tipo::Inno
    } else {
        Tipo::Desconhecido
    }
}

/// Todos os arquivos da pasta, em ordem, a partir dela.
pub fn percorrer(pasta: &Path) -> Vec<String> {
    fn ir(pasta: &Path, prefixo: &str, l: &mut Vec<String>) {
        let mut dentro: Vec<_> = std::fs::read_dir(pasta).into_iter().flatten().flatten().collect();
        dentro.sort_by_key(|e| e.file_name());
        for e in dentro {
            let nome = format!("{prefixo}{}", e.file_name().to_string_lossy());
            match e.file_type() {
                Ok(t) if t.is_dir() => ir(&e.path(), &format!("{nome}/"), l),
                Ok(t) if t.is_file() => l.push(nome),
                _ => {}
            }
        }
    }
    let mut l = Vec::new();
    ir(pasta, "", &mut l);
    l
}

pub fn instaladores(pasta: &Path) -> Vec<Instalador> {
    // Ferramentas que vêm junto em alguns pacotes e não são o instalador.
    let ferramentas = regra!(r"(?:^|\/)(?:deltapatcher|xdelta\w*|flips|unins\w*)\.exe$", "i");
    percorrer(pasta).into_iter().filter(|n| n.to_lowercase().ends_with(".exe") && !tem(ferramentas, n)).map(|n| pasta.join(n)).map(|a| Instalador { tipo: tipo_de(&a), arquivo: a }).collect()
}

/// Pacote com um instalador por loja (Steam, GOG, Epic): escolhe o da loja deste jogo.
pub fn escolher<'a>(lista: &'a [Instalador], loja: Option<&str>) -> Option<&'a Instalador> {
    if lista.len() < 2 {
        return lista.first();
    }
    let palavra = super::regras::com(&format!(r"\b{}\b", loja?.split(' ').next()?), "i");
    let mut servem = lista.iter().filter(|i| {
        let ultimas: Vec<String> = i.arquivo.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        tem(&palavra, &ultimas[ultimas.len().saturating_sub(2)..].join(" "))
    });
    servem.next().filter(|_| servem.next().is_none())
}

/// Peças do próprio instalador (telas, créditos, desinstalador), que não são arquivos do jogo.
fn peca(nome: &str) -> bool {
    tem(
        regra!(r"^\$(?:PLUGINSDIR|PROGRAM_?FILES(?:32|64)?|DESKTOP|SMPROGRAMS|STARTMENU|FONTS)(?:\/|$)|(?:^|\/)(?:desinst|uninst|unins\d)[^/]*\.exe$|(?:^|\/)cr.{0,3}ditos\.exe$|(?:^|\/)(?:notas|creditos|leia-?me)\.(?:exe|html?|txt)$|(?:^|\/)atualizador\.exe$|(?:^|\/)favicon\.ico$|(?:^|\/)thumbs\.db$|\.url$", "i"),
        nome,
    )
}

/// Arquivos temporários dos dois modelos de instalador mais usados, sempre com o mesmo tamanho: a animação da barra de progresso
/// (com dois ícones, na Tribo Gamer) e o auxiliar que o GameVicio põe ao lado do jogo.
const ANIMACAO: u64 = 44_544;
const AUXILIAR: u64 = 35_328;

fn do_modelo(itens: &[&Item]) -> Vec<bool> {
    let icone = |i: &Item| tem(regra!(r"(?:^|\/)\$R\d$"), &i.caminho);
    let icones: Vec<&&Item> = itens.iter().filter(|i| icone(i)).collect();
    let modelo = icones.len() == 3 && icones.iter().any(|i| i.tamanho == ANIMACAO);
    itens.iter().map(|i| modelo && icone(i) || i.caminho == "$TEMP/$_0_" && i.tamanho == ANIMACAO || tem(regra!(r"(?:^|\/)\$_\d+_$"), &i.caminho) && i.tamanho == AUXILIAR).collect()
}

/// Um arquivo novo que é do instalador (créditos, notas, desinstalador), e não do jogo.
pub fn e_do_instalador(nome: &str, tamanho: u64) -> bool {
    peca(nome) || nome.to_lowercase().ends_with(".exe") && tamanho == AUXILIAR || tem(regra!(r"(?:^|\/)(?:instru[^/]*instala[^/]*|cr.{0,3}ditos[^/]*|notas[^/]*|leia-?me[^/]*)\.(?:txt|html?|rtf)$", "i"), nome)
}

/// (arquivos do jogo que a tradução troca ou cria, a troca de arquivos é tudo o que o instalador faz)
pub fn planejar(itens: &[Item]) -> (Vec<Item>, bool) {
    let remendo = regra!(r"\.(?:pat|xdelta|vcdiff|bsdiff|bps|ips|ppf|diff|patch|delta)$", "i");
    let itens: Vec<&Item> = itens.iter().filter(|i| !i.pasta).collect();
    let modelo = do_modelo(&itens);
    let resto: Vec<&Item> = itens.iter().zip(&modelo).filter(|(i, m)| !**m && !peca(&i.caminho)).map(|(i, _)| *i).collect();
    let mut nomes = HashSet::new();
    let mut so_troca = !resto.is_empty();
    for i in &resto {
        let n = &i.caminho;
        // Variáveis, nomes repetidos (opções do instalador), programas e remendos: só o instalador sabe o que faz.
        let sozinho = n.rsplit('/').next().unwrap_or("");
        if n.contains('$') || n.contains('\u{fffd}') || !nomes.insert(n.to_lowercase()) || tem(regra!(r"\.(?:exe|bat|cmd|msi|vbs|ps1)$", "i"), n) || tem(regra!(r"^noname\b", "i"), sozinho) || tem(remendo, n) {
            so_troca = false;
        }
    }
    if itens.iter().any(|i| peca(&i.caminho) && tem(remendo, &i.caminho)) {
        so_troca = false;
    }
    (resto.into_iter().filter(|i| !i.caminho.contains('$')).cloned().collect(), so_troca)
}

#[derive(Clone, Debug)]
pub struct Encaixe {
    /// Pasta do jogo de onde os caminhos da tradução partem.
    pub pasta: PathBuf,
    pub existem: usize,
    pub total: usize,
}

fn subpastas(p: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path()).collect();
    l.sort();
    l.truncate(80);
    l
}

pub fn quantos_existem(pasta: &Path, itens: &[Item]) -> usize {
    // Sem nenhuma primeira parte em comum, nem precisa procurar um por um.
    let aqui: HashSet<String> = fatos::nomes_em(pasta).into_iter().map(|n| n.to_lowercase()).collect();
    itens.iter().filter(|i| aqui.contains(&i.caminho.split('/').next().unwrap_or("").to_lowercase()) && no_disco(pasta, &i.caminho).exists()).count()
}

/// Em qual pasta da instalação os arquivos da tradução se encaixam, e quantos deles existem lá.
pub fn encaixar(raiz: &Path, programa: &Path, itens: &[Item]) -> Encaixe {
    let mut candidatas = vec![raiz.to_path_buf()];
    let por = |l: &mut Vec<PathBuf>, p: PathBuf| if !l.contains(&p) { l.push(p) };
    programa.ancestors().skip(1).take_while(|p| p.starts_with(raiz)).for_each(|p| por(&mut candidatas, p.into()));
    for filha in subpastas(raiz) {
        por(&mut candidatas, filha.clone());
        if candidatas.len() > 400 {
            break;
        }
        subpastas(&filha).into_iter().for_each(|neta| por(&mut candidatas, neta));
    }
    let mut melhor = Encaixe { pasta: raiz.into(), existem: 0, total: itens.len() };
    for p in candidatas {
        let existem = quantos_existem(&p, itens);
        if existem > melhor.existem {
            melhor = Encaixe { pasta: p, existem, total: itens.len() };
        }
    }
    melhor
}

/// O mesmo e, se os caminhos começarem antes, uma pasta acima dela.
pub fn melhor_pasta(raiz: &Path, programa: &Path, itens: &[Item]) -> Encaixe {
    let mut melhor = encaixar(raiz, programa, itens);
    // Só a própria pasta de cima, nunca as outras que ela tem dentro (outros jogos).
    for p in raiz.ancestors().skip(1).take(2).take_while(|p| !fatos::compartilhada(p)) {
        let existem = quantos_existem(p, itens);
        if existem > melhor.existem {
            melhor = Encaixe { pasta: p.into(), existem, total: itens.len() };
        }
    }
    melhor
}

// ---- Inno Setup ----

pub fn extrair_inno(arquivo: &Path, destino: &Path, parou: &dyn Fn() -> bool) -> Result<(), Falha> {
    std::fs::create_dir_all(destino)?;
    // Com -t, um arquivo que não saiu inteiro é erro; com -n, também uma versão que o programa não conhece.
    // No Windows ele vem com a Medusa; no Linux, é o do sistema.
    let mut c = Command::new(if cfg!(windows) { crate::motor::motor().pastas.ajudante("innoextract") } else { "innoextract".into() });
    c.args(["-e", "-t", "-s", "-n", "--collisions", "rename", "-d"]).arg(destino).arg("--").arg(arquivo);
    rodar(c, "innoextract", parou).map(|_| ())
}

/// Separa, do que foi extraído, o que vai para o jogo: (pasta, arquivos, é só troca). O mesmo arquivo em opções diferentes sai
/// com um nome terminado em "#opção": igual ao outro, tanto faz; diferente, só o instalador sabe qual usar.
pub fn ler_inno(extraido: &Path) -> Result<(PathBuf, Vec<Item>, bool), Falha> {
    // Telas, ícones e bibliotecas do próprio instalador, que ele põe na pasta temporária.
    let enfeite = regra!(r"^tmp\/[^/]+\.(?:bmp|ico|vsf|cjstyles|rtf)$|^tmp\/[^/]*(?:splash|imagem|logo|wizard|banner|fundo)[^/]*\.(?:png|jpe?g)$|^tmp\/(?:innocallback|isgsg|isutilshb|vclstylesinno|isskin|crc32c|isproc|wintb|botva2|bass|b2p|unarc|isdone|callbackctrl)\.dll$", "i");
    let origem = extraido.join("app");
    let mut so_troca = percorrer(extraido).iter().all(|n| n.starts_with("app/") || tem(enfeite, n));
    let mut itens = Vec::new();
    for nome in percorrer(&origem) {
        // O que este modelo de instalador deixa na pasta do jogo e não é do jogo.
        if tem(regra!(r"^(?:icone\d?\.ico|logo-ct\.ico|\d-(?:notes|credits)\.rtf)$", "i"), &nome) {
            continue;
        }
        let base = super::regras::trocar_um(regra!(r"(?:#[^/\\]*|@[^/\\]*|\$\d+)$"), &nome, "");
        if base != nome && origem.join(&base).exists() {
            so_troca &= super::troca::mesmo_conteudo(&origem.join(&base), &origem.join(&nome))?;
            continue;
        }
        itens.push(Item { tamanho: std::fs::metadata(origem.join(&nome))?.len(), caminho: nome, ..Default::default() });
    }
    Ok((origem, itens, so_troca))
}
