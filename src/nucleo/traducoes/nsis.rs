//! Segue o roteiro de um instalador NSIS sem executá-lo e devolve o que ele mudaria no jogo.
//!
//! Nada é escrito na pasta do jogo: cada mudança fica anotada, com o conteúdo novo numa pasta de trabalho. Só entram operações
//! que a Medusa sabe refazer por inteiro. Qualquer outra que possa mexer em arquivos para tudo.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::fatos::nomes_em;
use super::pacote::{self, Item};
use super::regras::{com, regra, tem};
use super::roteiro::{self, ansi, para_ansi, Pedaco, Roteiro};
use super::{variantes, Falha};

#[derive(Debug)]
pub enum Parada {
    /// O próprio instalador desistiria neste jogo.
    Recusado(String),
    /// O roteiro faz algo que a Medusa não sabe refazer.
    NaoDa(String),
    Cancelada,
}
type R<T> = Result<T, Parada>;

fn nao_da<T>(t: impl Into<String>) -> R<T> {
    Err(Parada::NaoDa(t.into()))
}
impl From<std::io::Error> for Parada {
    fn from(e: std::io::Error) -> Parada {
        Parada::NaoDa(e.to_string())
    }
}

/// Pastas de mentira para onde os caminhos do Windows apontam.
const JOGO: &str = "g:\\jogo";
const TEMP: &str = "t:\\temp";
const EXTENSOES: &str = "t:\\temp\\plugins";

pub struct Opcoes<'a> {
    pub roteiro: &'a Roteiro,
    /// Pasta do jogo que faz o papel de $INSTDIR.
    pub jogo: &'a Path,
    /// Onde guardar os arquivos novos.
    pub trabalho: &'a Path,
    /// Abre um .zip ou .7z que o instalador traz dentro dele. Devolve a pasta com o conteúdo.
    pub abrir: &'a dyn Fn(&Path, &str) -> Option<PathBuf>,
    /// Arquivo já extraído que está nesta posição do pacote.
    pub arquivo_em: &'a dyn Fn(i32) -> Option<PathBuf>,
    pub parou: &'a dyn Fn() -> bool,
}

pub fn normal(nome: &str) -> String {
    let mut partes: Vec<&str> = Vec::new();
    for p in nome.split(['/', '\\']) {
        match p {
            ".." => {
                partes.pop();
            }
            "" | "." => {}
            _ => partes.push(p),
        }
    }
    partes.join("\\")
}

fn base(nome: &str) -> &str {
    nome.rsplit(['\\', '/']).find(|p| !p.is_empty()).unwrap_or("")
}

/// Como o parseInt() do JavaScript.
fn inteiro(texto: &str, radical: u32) -> Option<i64> {
    let t = texto.trim_start();
    let (sinal, t) = match t.as_bytes().first() {
        Some(b'-') => (-1, &t[1..]),
        Some(b'+') => (1, &t[1..]),
        _ => (1, t),
    };
    let t = if radical == 16 { t.strip_prefix("0x").or(t.strip_prefix("0X")).unwrap_or(t) } else { t };
    let fim = t.find(|c: char| !c.is_digit(radical)).unwrap_or(t.len());
    (fim > 0).then(|| sinal * i64::from_str_radix(&t[..fim], radical).unwrap_or(i64::MAX))
}

fn fatia(t: &str, de: usize, ate: Option<i64>) -> String {
    let u: Vec<u16> = t.encode_utf16().skip(de).collect();
    let fim = match ate {
        None => u.len(),
        Some(n) if n < 0 => u.len().saturating_sub(n.unsigned_abs() as usize),
        Some(n) => u.len().min(n as usize),
    };
    String::from_utf16_lossy(&u[..fim])
}

/// "%08x", "%d", "%u"
fn formatar(modelo: &str, valor: i32) -> String {
    super::regras::trocar_com(regra!(r"%(0?)(\d*)[l]?([duxX])"), modelo, |m| {
        let g = |n| super::regras::do_achado(m, modelo, n).unwrap_or("");
        let d = match g(3) {
            "d" => valor.to_string(),
            "u" => (valor as u32).to_string(),
            "x" => format!("{:x}", valor as u32),
            _ => format!("{:X}", valor as u32),
        };
        let largura = g(2).parse().unwrap_or(0);
        if g(1).is_empty() { format!("{d:>largura$}") } else { format!("{}{d}", "0".repeat(largura.saturating_sub(d.len()))) }
    })
}

struct Aberto {
    nome: String,
    d: Vec<u8>,
    em: usize,
    escreve: bool,
    mudou: bool,
}

const V_PASTA: usize = 21;
const V_SAIDA: usize = 22;
const V_COPIA_DA_SAIDA: usize = 31;

pub struct Mudanca {
    /// A partir da pasta do jogo, com "/".
    pub nome: String,
    /// Nada: o arquivo sai do jogo.
    pub de: Option<PathBuf>,
}

pub struct Execucao<'a> {
    pub o: Opcoes<'a>,
    variaveis: HashMap<usize, String>,
    pub pilha: Vec<String>,
    /// Mensagens que o instalador mostraria.
    pub mensagens: Vec<String>,
    marcas: [i32; 16],
    /// Nome em minúsculas → (ordem, nome como foi escrito, conteúdo).
    arquivos: HashMap<String, (usize, String, Option<PathBuf>)>,
    pastas: HashSet<String>,
    abertos: HashMap<String, Aberto>,
    buscas: HashMap<String, std::collections::VecDeque<String>>,
    nomes_reais: HashMap<PathBuf, HashMap<String, String>>,
    /// Variáveis que vieram do registro do Windows: dizem do PC, e não deste jogo.
    de_fora: HashSet<usize>,
    /// Algum caminho do roteiro foi decidido sem prova: pelo registro ou por uma escolha de tela que não houve.
    palpite: bool,
    visitados: HashSet<usize>,
    /// Já na parte que instala: um aviso de erro encerra.
    a_serio: bool,
    passos: usize,
    contador: usize,
}

impl<'a> Execucao<'a> {
    fn nova(o: Opcoes<'a>) -> Execucao<'a> {
        let inicio = [(20, ""), (V_PASTA, JOGO), (V_SAIDA, JOGO), (V_COPIA_DA_SAIDA, JOGO), (23, TEMP), (24, "1046"), (25, TEMP), (26, EXTENSOES), (27, "t:\\temp\\instalador.exe"), (28, "instalador.exe"), (29, "1")];
        Execucao {
            o,
            variaveis: inicio.iter().map(|(n, v)| (*n, v.to_string())).collect(),
            pilha: Vec::new(),
            mensagens: Vec::new(),
            marcas: [0; 16],
            arquivos: HashMap::new(),
            pastas: HashSet::new(),
            abertos: HashMap::new(),
            buscas: HashMap::new(),
            nomes_reais: HashMap::new(),
            de_fora: HashSet::new(),
            palpite: false,
            visitados: HashSet::new(),
            a_serio: false,
            passos: 0,
            contador: 0,
        }
    }

    // ---- arquivos ----

    fn no_jogo(nome: &str) -> bool {
        let n = normal(nome).to_lowercase();
        n == JOGO || n.starts_with("g:\\jogo\\")
    }

    /// O caminho de verdade no disco do jogo, sem ligar para maiúsculas.
    fn no_disco(&mut self, nome: &str) -> Option<PathBuf> {
        let mut pasta = self.o.jogo.to_path_buf();
        for parte in normal(nome).split('\\').skip(2) {
            let nomes = self.nomes_reais.entry(pasta.clone()).or_insert_with(|| nomes_em(&pasta).into_iter().map(|n| (n.to_lowercase(), n)).collect());
            pasta = pasta.join(nomes.get(&parte.to_lowercase())?);
        }
        Some(pasta)
    }

    /// O arquivo com o conteúdo atual deste caminho.
    pub fn conteudo(&mut self, nome: &str) -> Option<PathBuf> {
        if let Some(a) = self.arquivos.get(&normal(nome).to_lowercase()) {
            return a.2.clone();
        }
        if !Self::no_jogo(nome) {
            return None;
        }
        self.no_disco(nome).filter(|a| a.is_file())
    }

    fn e_pasta(&mut self, nome: &str) -> bool {
        let k = normal(nome).to_lowercase();
        let dentro = format!("{k}\\");
        self.pastas.contains(&k) || self.arquivos.iter().any(|(a, x)| x.2.is_some() && a.starts_with(&dentro)) || Self::no_jogo(nome) && self.no_disco(nome).is_some_and(|p| p.is_dir())
    }

    pub fn ler(&mut self, nome: &str) -> R<Vec<u8>> {
        match self.conteudo(nome) {
            Some(a) => Ok(std::fs::read(a)?),
            None => Err(Parada::Recusado(format!("falta {nome}"))),
        }
    }

    pub fn por(&mut self, nome: &str, conteudo: Option<PathBuf>) {
        let limpo = normal(nome);
        let ordem = self.arquivos.len();
        let a = self.arquivos.entry(limpo.to_lowercase()).or_insert((ordem, String::new(), None));
        (a.1, a.2) = (limpo, conteudo);
    }

    pub fn escrever(&mut self, nome: &str, d: &[u8]) -> R<()> {
        let a = self.o.trabalho.join(format!("f{}", self.contador));
        self.contador += 1;
        std::fs::write(&a, d)?;
        self.por(nome, Some(a));
        Ok(())
    }

    /// Arquivos e pastas dentro de uma pasta, com o nome como aparece no disco.
    fn dentro_de(&mut self, pasta: &str) -> Vec<String> {
        let b = normal(pasta);
        let k = format!("{}\\", b.to_lowercase());
        let mut nomes: Vec<(String, String)> = Vec::new();
        if Self::no_jogo(&b) {
            if let Some(real) = self.no_disco(&b).filter(|p| p.is_dir()) {
                nomes = nomes_em(&real).into_iter().map(|n| (n.to_lowercase(), n)).collect();
                nomes.sort();
            }
        }
        let mut anotados: Vec<_> = self.arquivos.iter().filter(|(a, _)| a.starts_with(&k)).map(|(_, x)| x.clone()).collect();
        anotados.sort_by_key(|x| x.0);
        for (_, nome, conteudo) in anotados {
            let resto: String = nome.chars().skip(k.chars().count()).collect();
            let (primeiro, mais) = resto.split_once('\\').map_or((resto.as_str(), false), |(p, _)| (p, true));
            let minusculo = primeiro.to_lowercase();
            if conteudo.is_some() {
                match nomes.iter_mut().find(|n| n.0 == minusculo) {
                    Some(n) => n.1 = primeiro.into(),
                    None => nomes.push((minusculo, primeiro.into())),
                }
            } else if !mais {
                nomes.retain(|n| n.0 != minusculo);
            }
        }
        nomes.into_iter().map(|n| n.1).collect()
    }

    /// Caminhos que combinam com um nome com * e ?.
    fn combinam(&mut self, modelo: &str) -> Vec<String> {
        let limpo = normal(modelo);
        let (pasta, ultimo) = limpo.rsplit_once('\\').unwrap_or(("", &limpo));
        if !ultimo.contains(['*', '?']) {
            return if self.conteudo(&limpo).is_some() || self.e_pasta(&limpo) { vec![limpo] } else { Vec::new() };
        }
        let ultimo = ultimo.strip_suffix("*.*").map_or(ultimo.to_string(), |u| format!("{u}*"));
        let expressao: String = ultimo
            .chars()
            .map(|c| match c {
                '*' => ".*".to_string(),
                '?' => ".".to_string(),
                c if ".+^${}()|[]\\/".contains(c) => format!("\\{c}"),
                c => c.to_string(),
            })
            .collect();
        let r = com(&format!("^{expressao}$"), "i");
        self.dentro_de(pasta).into_iter().filter(|n| tem(&r, n)).map(|n| format!("{pasta}\\{n}")).collect()
    }

    fn tirar(&mut self, modelo: &str) {
        for n in self.combinam(modelo) {
            if self.conteudo(&n).is_some() {
                self.por(&n, None);
            }
        }
    }

    fn tirar_pasta(&mut self, pasta: &str, tudo: bool) -> R<()> {
        self.pastas.remove(&normal(pasta).to_lowercase());
        if !tudo {
            return Ok(());
        }
        if normal(pasta).to_lowercase() == JOGO {
            return nao_da("apaga a pasta do jogo");
        }
        for n in self.dentro_de(pasta) {
            let inteiro = format!("{pasta}\\{n}");
            if self.conteudo(&inteiro).is_some() {
                self.por(&inteiro, None);
            } else {
                self.tirar_pasta(&inteiro, true)?;
            }
        }
        Ok(())
    }

    fn copiar(&mut self, de: &str, para: &str, mudando: bool, fundo: usize) -> bool {
        if let Some(c) = self.conteudo(de) {
            self.por(para, Some(c));
            if mudando {
                self.por(de, None);
            }
            return true;
        }
        if !self.e_pasta(de) || fundo > 100 {
            return false;
        }
        self.pastas.insert(normal(para).to_lowercase());
        for n in self.dentro_de(de) {
            self.copiar(&format!("{de}\\{n}"), &format!("{para}\\{n}"), mudando, fundo + 1);
        }
        if mudando {
            self.pastas.remove(&normal(de).to_lowercase());
        }
        true
    }

    // ---- textos e variáveis ----

    fn texto(&self, onde: i32) -> String {
        if onde < 0 {
            return format!("<texto {}>", -(onde as i64) - 1);
        }
        self.o
            .roteiro
            .texto(onde)
            .into_iter()
            .map(|p| match p {
                Pedaco::Texto(t) => t,
                Pedaco::Variavel(v) => self.variaveis.get(&v).cloned().unwrap_or_default(),
                Pedaco::Pasta(a, b) => format!("x:\\{a}-{b}"),
                Pedaco::Idioma(i) => format!("<texto {i}>"),
            })
            .collect()
    }

    fn variaveis_em(&self, onde: i32) -> Vec<usize> {
        if onde < 0 {
            return Vec::new();
        }
        self.o.roteiro.texto(onde).into_iter().filter_map(|p| if let Pedaco::Variavel(v) = p { Some(v) } else { None }).collect()
    }

    /// Uma comparação que depende de fora do jogo é um palpite.
    fn anotar_palpite(&mut self, a: i32, b: i32) {
        if self.a_serio && !self.palpite {
            self.palpite = [a, b].iter().flat_map(|o| self.variaveis_em(*o)).any(|v| !self.variaveis.contains_key(&v) || self.de_fora.contains(&v));
        }
    }

    /// Um caminho não pode depender de uma escolha feita na tela do instalador.
    fn caminho(&self, onde: i32) -> R<String> {
        if let Some(v) = self.variaveis_em(onde).into_iter().find(|v| self.a_serio && !self.variaveis.contains_key(v)) {
            return nao_da(format!("depende de uma escolha (${v})"));
        }
        Ok(self.absoluto(&self.texto(onde)))
    }

    fn saida(&self) -> String {
        self.variaveis.get(&V_SAIDA).cloned().unwrap_or_default()
    }

    fn absoluto(&self, nome: &str) -> String {
        let b = nome.as_bytes();
        if b.len() > 1 && b[0].is_ascii_alphabetic() && b[1] == b':' { nome.into() } else { format!("{}\\{nome}", self.saida()) }
    }

    fn numero(&self, onde: i32) -> i32 {
        let t = self.texto(onde);
        let t = t.trim();
        inteiro(t, if t.to_lowercase().starts_with("0x") { 16 } else { 10 }).unwrap_or(0) as i32
    }

    fn guardar(&mut self, variavel: i32, valor: impl ToString) {
        if variavel >= 0 {
            self.variaveis.insert(variavel as usize, valor.to_string());
            self.de_fora.remove(&(variavel as usize));
        }
    }

    fn falhou(&mut self) {
        self.marcas[2] = 1;
    }

    fn marca(&mut self, qual: i32) -> &mut i32 {
        &mut self.marcas[(qual as usize) & 15]
    }

    fn da_variavel(&self, v: i32) -> String {
        self.variaveis.get(&(v.max(0) as usize)).cloned().unwrap_or_default()
    }

    // ---- passos ----

    /// Endereços vêm contados a partir de 1; negativos estão numa variável.
    fn endereco(&self, v: i32) -> i64 {
        if v < 0 { inteiro(&self.da_variavel(-v - 1), 10).unwrap_or(0) } else { v as i64 }
    }

    /// Percorre os passos a partir de `comeco` até o fim da função.
    fn rodar(&mut self, comeco: i64, fundo: usize) -> R<()> {
        if fundo > 200 {
            return nao_da("voltas demais");
        }
        let mut em = comeco;
        while let Some(p) = usize::try_from(em).ok().and_then(|i| self.o.roteiro.passos.get(i)).copied().filter(|p| p.codigo != 1) {
            if self.a_serio {
                self.visitados.insert(em as usize);
            }
            self.passos += 1;
            if self.passos > 5_000_000 {
                return nao_da("passos demais");
            }
            if self.passos % 4096 == 0 && (self.o.parou)() {
                return Err(Parada::Cancelada);
            }
            let proximo = self.passo(em as usize, p, fundo)?;
            let proximo = self.endereco(proximo);
            em = if proximo != 0 { proximo - 1 } else { em + 1 };
        }
        Ok(())
    }

    fn passo(&mut self, em: usize, p: roteiro::Passo, fundo: usize) -> R<i32> {
        let [a, b, c, d, e, f] = p.a;
        match p.codigo {
            2 => return Ok(a),
            3 => return Err(Parada::Recusado(self.mensagens.last().cloned().unwrap_or_else(|| self.texto(a)))),
            4 => return Err(Parada::Recusado(self.mensagens.last().cloned().unwrap_or("o instalador para aqui".into()))),
            5 => self.rodar(self.endereco(a) - 1, fundo + 1)?,
            11 => {
                let pasta = self.caminho(a)?;
                self.pastas.insert(normal(&pasta).to_lowercase());
                if b != 0 {
                    self.guardar(V_SAIDA as i32, pasta);
                }
            }
            12 => {
                let modelo = self.caminho(a)?;
                return Ok(if self.combinam(&modelo).is_empty() { c } else { b });
            }
            13 => {
                let n = self.numero(b);
                *self.marca(a) = n;
            }
            14 => {
                let m = *self.marca(c);
                *self.marca(c) &= d;
                return Ok(if m != 0 { a } else { b });
            }
            15 => {
                let m = *self.marca(b);
                self.guardar(a, m);
            }
            16 => {
                let (de, para) = (self.caminho(a)?, self.caminho(b)?);
                if self.conteudo(&para).is_some() || !self.copiar(&de, &para, true, 0) {
                    self.falhou();
                }
            }
            17 => {
                let t = self.texto(a);
                self.guardar(b, t);
            }
            18 | 27 | 53 => {
                self.falhou();
                self.guardar(a, "");
            }
            19 => {
                let nome = format!("{TEMP}\\ns{}.tmp", self.contador);
                self.contador += 1;
                self.escrever(&nome, &[])?;
                self.guardar(a, nome);
            }
            20 => {
                let nome = self.caminho(b)?;
                self.extrair(a, &nome, c)?;
            }
            21 => {
                let n = self.caminho(a)?;
                self.tirar(&n);
            }
            22 => {
                let t = self.texto(b);
                self.mensagens.push(t.clone());
                // Com o ícone de erro ou de atenção, é o instalador dizendo que não dá.
                if self.a_serio && matches!(a & 0xf0, 0x10 | 0x30) {
                    return Err(Parada::Recusado(t));
                }
                let resposta = if matches!(a & 0xf, 3 | 4) { 6 } else { 1 };
                return Ok(if c == resposta { d } else if e == resposta { f } else { 0 });
            }
            23 => {
                let n = self.caminho(a)?;
                self.tirar_pasta(&n, b & 1 != 0)?;
            }
            24 => {
                let n = self.texto(b).encode_utf16().count();
                self.guardar(a, n);
            }
            25 => {
                let t = self.texto(b);
                let limite = if c != 0 { self.texto(c) } else { String::new() };
                let n = self.numero(d);
                let tamanho = t.encode_utf16().count();
                let de = if d == 0 { 0 } else if n < 0 { tamanho.saturating_sub(n.unsigned_abs() as usize) } else { n as usize };
                let quanto = (!limite.is_empty()).then(|| inteiro(&limite, 10).unwrap_or(0));
                let fora = self.variaveis_em(b).iter().any(|v| self.de_fora.contains(v));
                self.guardar(a, fatia(&t, de, quanto));
                if fora && a >= 0 {
                    self.de_fora.insert(a as usize);
                }
            }
            26 => {
                self.anotar_palpite(a, b);
                let (x, y) = (self.texto(a), self.texto(b));
                return Ok(if if e != 0 { x == y } else { x.to_lowercase() == y.to_lowercase() } { c } else { d });
            }
            28 => {
                self.anotar_palpite(a, b);
                return Ok(match self.numero(a).cmp(&self.numero(b)) {
                    std::cmp::Ordering::Equal => c,
                    std::cmp::Ordering::Less => d,
                    _ => e,
                });
            }
            29 => {
                let v = self.calcular(self.numero(b), self.numero(c), d);
                self.guardar(a, v);
            }
            30 => {
                let t = formatar(&self.texto(b), self.numero(c));
                self.guardar(a, t);
            }
            31 => self.na_pilha(a, b, c)?,
            32 | 33 | 35 | 38 => self.guardar(a, 0),
            34 => return Ok(c),
            41 => {
                let t = self.texto(a);
                self.programa(&t)?;
            }
            42 | 43 => {
                self.guardar(a, 0);
                self.guardar(b, 0);
            }
            44 => {
                let (dll, acao) = (base(&self.texto(a)).to_lowercase(), self.texto(b).to_lowercase());
                let (dados, tirados) = (self.postos_antes(em), self.tirados_depois(em));
                self.extensao(&dll, &acao, dados, tirados)?;
            }
            46 => {
                let (de, para) = (self.caminho(a)?, self.caminho(b)?);
                let nomes = self.combinam(&de);
                if nomes.is_empty() {
                    self.falhou();
                }
                let dentro = de.contains(['*', '?']) || self.e_pasta(&para) || para.ends_with('\\');
                for n in nomes {
                    let alvo = if dentro { format!("{para}\\{}", base(&n)) } else { para.clone() };
                    self.copiar(&n, &alvo, false, 0);
                }
            }
            48 => {
                let arquivo = self.caminho(d)?;
                self.por_no_ini(&arquivo, [a, b, c])?;
            }
            49 => {
                let arquivo = self.caminho(d)?;
                let v = self.do_ini(&arquivo, b, c)?;
                self.guardar(a, v);
            }
            51 => {
                let (chave, nome) = (self.texto(b), self.texto(c));
                // O registro do Windows é quase sempre do instalador; o idioma do jogo é a exceção que não dá para ignorar.
                if tem(regra!("lang|locale|idioma", "i"), &nome) && !tem(regra!("uninstall|gamevicio|tribo", "i"), &chave) {
                    return nao_da(format!("idioma no registro do Windows: {chave} {nome}"));
                }
            }
            52 => {
                self.falhou();
                self.guardar(a, "");
                if a >= 0 {
                    self.de_fora.insert(a as usize);
                }
            }
            54 => {
                let alca = self.da_variavel(a);
                if let Some(x) = self.abertos.remove(&alca).filter(|x| x.mudou && x.escreve) {
                    self.escrever(&x.nome, &x.d)?;
                }
            }
            55 => {
                let nome = self.caminho(d)?;
                self.abrir_arquivo(a, b, c, nome)?;
            }
            56 => {
                let (alca, t) = (self.da_variavel(a), self.texto(b));
                self.por_texto(&alca, &t, c != 0)?;
            }
            57 => {
                let (alca, limite) = (self.da_variavel(a), self.numero(c));
                self.tirar_texto(&alca, b, limite, d != 0);
            }
            58 => {
                let (alca, para) = (self.da_variavel(a), self.numero(c) as i64);
                match self.abertos.get_mut(&alca) {
                    None => self.falhou(),
                    Some(x) => {
                        let de = match d {
                            1 => x.em,
                            2 => x.d.len(),
                            _ => 0,
                        };
                        x.em = (de as i64 + para).max(0) as usize;
                        let em = x.em;
                        self.guardar(b, em);
                    }
                }
            }
            59 => {
                let alca = self.da_variavel(a);
                self.buscas.remove(&alca);
            }
            60 => {
                let alca = self.da_variavel(b);
                self.proximo_achado(a, &alca);
            }
            61 => {
                let modelo = self.caminho(c)?;
                let alca = (1000 + self.contador).to_string();
                self.contador += 1;
                let nomes = self.combinam(&modelo).iter().map(|n| base(n).to_string()).collect();
                self.buscas.insert(alca.clone(), nomes);
                self.guardar(b, &alca);
                self.proximo_achado(a, &alca);
            }
            // Tela, registro do Windows, atalhos e desinstalador: nada que mude o jogo.
            _ => {}
        }
        Ok(0)
    }

    fn calcular(&mut self, x: i32, y: i32, conta: i32) -> i32 {
        match conta {
            0 => x.wrapping_add(y),
            1 => x.wrapping_sub(y),
            2 => x.wrapping_mul(y),
            3 | 10 if y == 0 => {
                self.falhou();
                0
            }
            3 => x.wrapping_div(y),
            10 => x.wrapping_rem(y),
            4 => x | y,
            5 => x & y,
            6 => x ^ y,
            7 => (x == 0) as i32,
            8 => (x != 0 || y != 0) as i32,
            9 => (x != 0 && y != 0) as i32,
            11 => x.wrapping_shl(y as u32),
            _ => x.wrapping_shr(y as u32),
        }
    }

    fn na_pilha(&mut self, a: i32, b: i32, c: i32) -> R<()> {
        if c != 0 {
            let n = self.pilha.len();
            if c < 0 || n <= c as usize {
                return nao_da("pilha");
            }
            self.pilha.swap(n - 1, n - 1 - c as usize);
        } else if b != 0 {
            let v = self.pilha.pop();
            if v.is_none() {
                self.falhou();
            }
            self.guardar(a, v.unwrap_or_default());
        } else {
            let t = self.texto(a);
            self.pilha.push(t);
        }
        Ok(())
    }

    /// Quantos valores foram postos na pilha logo antes: são os argumentos da chamada.
    fn postos_antes(&self, em: usize) -> usize {
        let mut n = 0;
        for p in self.o.roteiro.passos[..em].iter().rev() {
            if p.codigo == 31 && p.a[1] == 0 && p.a[2] == 0 {
                n += 1;
            } else if ![13, 20, 5].contains(&p.codigo) {
                break;
            }
        }
        n
    }

    /// Quantos valores são tirados da pilha logo depois: são as respostas da chamada.
    fn tirados_depois(&self, em: usize) -> usize {
        self.o.roteiro.passos[em + 1..].iter().take_while(|p| p.codigo == 31 && p.a[1] != 0 && p.a[2] == 0).count()
    }

    fn extrair(&mut self, modo: i32, nome: &str, onde: i32) -> R<()> {
        if modo & 7 == 1 && self.conteudo(nome).is_some() {
            return Ok(());
        }
        match (self.o.arquivo_em)(onde) {
            Some(c) => self.por(nome, Some(c)),
            // Créditos e notas que o instalador deixa em Arquivos de Programas não fazem falta.
            None if !Self::no_jogo(nome) || pacote::e_do_instalador(&normal(nome).replace('\\', "/"), 0) => {}
            None => return nao_da(format!("não saiu do pacote: {nome}")),
        }
        Ok(())
    }

    fn programa(&self, comando: &str) -> R<()> {
        // O desinstalador da tradução anterior e propagandas.
        if tem(regra!("desinst|https?:", "i"), comando) {
            return Ok(());
        }
        nao_da(format!("programa {}", comando.chars().take(80).collect::<String>()))
    }

    // ---- arquivos .ini ----

    fn linhas_do_ini(&mut self, nome: &str) -> R<Vec<String>> {
        if self.conteudo(nome).is_none() {
            return Ok(Vec::new());
        }
        let t: String = self.ler(nome)?.iter().map(|b| *b as char).collect();
        Ok(t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect())
    }

    /// (começo da seção, fim dela, linha da chave)
    fn achar_no_ini(linhas: &[String], secao: &str, chave: &str) -> Option<(usize, usize, Option<usize>)> {
        let titulo = format!("[{}]", secao.to_lowercase());
        let comeco = linhas.iter().position(|l| l.trim().to_lowercase() == titulo)?;
        let fim = linhas[comeco + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(linhas.len(), |i| comeco + 1 + i);
        let em = linhas[comeco + 1..fim].iter().position(|l| l.split('=').next().unwrap_or("").trim().to_lowercase() == chave.to_lowercase());
        Some((comeco, fim, em.map(|i| comeco + 1 + i)))
    }

    fn por_no_ini(&mut self, arquivo: &str, onde: [i32; 3]) -> R<()> {
        let [secao, chave, valor] = onde.map(|o| self.texto(o));
        if !Self::no_jogo(arquivo) {
            return Ok(());
        }
        if chave.is_empty() || onde[2] == 0 {
            return nao_da("apaga linhas de um .ini");
        }
        let mut linhas = self.linhas_do_ini(arquivo)?;
        let linha = format!("{chave}={valor}");
        match Self::achar_no_ini(&linhas, &secao, &chave) {
            Some((_, _, Some(em))) => linhas[em] = linha,
            None => linhas.extend([format!("[{secao}]"), linha, String::new()]),
            Some((comeco, fim, None)) => {
                let mut lugar = fim;
                while lugar > comeco + 1 && linhas[lugar - 1].trim().is_empty() {
                    lugar -= 1;
                }
                linhas.insert(lugar, linha);
            }
        }
        let d: Vec<u8> = linhas.join("\r\n").chars().map(|c| c as u32 as u8).collect();
        self.escrever(arquivo, &d)
    }

    fn do_ini(&mut self, arquivo: &str, secao: i32, chave: i32) -> R<String> {
        let linhas = self.linhas_do_ini(arquivo)?;
        match Self::achar_no_ini(&linhas, &self.texto(secao), &self.texto(chave)) {
            Some((_, _, Some(em))) => Ok(linhas[em].split_once('=').map_or(linhas[em].as_str(), |l| l.1).trim().to_string()),
            _ => {
                self.falhou();
                Ok(String::new())
            }
        }
    }

    // ---- leitura e escrita aos pedaços ----

    fn abrir_arquivo(&mut self, variavel: i32, acesso: i32, modo: i32, nome: String) -> R<()> {
        let conteudo = self.conteudo(&nome);
        // 1 e 2 = cria do zero; 3 = só se existir; 4 = abre ou cria.
        if conteudo.is_none() && modo == 3 {
            self.falhou();
            self.guardar(variavel, "");
            return Ok(());
        }
        let novo = conteudo.is_none() || modo == 2;
        let d = match conteudo {
            Some(c) if !novo => std::fs::read(c)?,
            _ => Vec::new(),
        };
        let alca = (500 + self.contador).to_string();
        self.contador += 1;
        self.abertos.insert(alca.clone(), Aberto { nome, d, em: 0, escreve: acesso & 0x4000_0000 != 0, mudou: novo });
        self.guardar(variavel, alca);
        Ok(())
    }

    fn por_texto(&mut self, alca: &str, t: &str, byte: bool) -> R<()> {
        let largo = self.o.roteiro.largo;
        let Some(x) = self.abertos.get_mut(alca) else {
            self.falhou();
            return Ok(());
        };
        if largo && !byte && !t.is_ascii() {
            return nao_da("escreve texto com acento");
        }
        let d = if byte { vec![inteiro(t, 10).unwrap_or(0) as u8] } else { para_ansi(t) };
        let fim = x.em + d.len();
        if fim > 512 * 1024 * 1024 {
            return nao_da("arquivo grande demais");
        }
        if x.d.len() < fim {
            x.d.resize(fim, 0);
        }
        x.d[x.em..fim].copy_from_slice(&d);
        x.em = fim;
        x.mudou = true;
        Ok(())
    }

    fn tirar_texto(&mut self, alca: &str, variavel: i32, limite: i32, byte: bool) {
        let Some(x) = self.abertos.get_mut(alca).filter(|x| x.em < x.d.len()) else {
            self.falhou();
            return self.guardar(variavel, "");
        };
        if byte {
            let b = x.d[x.em];
            x.em += 1;
            return self.guardar(variavel, b);
        }
        let comeco = x.em;
        let maior = x.d.len().min(comeco + if limite > 0 { limite as usize } else { 1023 });
        let mut fim = comeco;
        while fim < maior {
            let c = x.d[fim];
            fim += 1;
            if c == 10 || c == 0 {
                break;
            }
            if c == 13 {
                fim += (x.d.get(fim) == Some(&10)) as usize;
                break;
            }
        }
        x.em = fim;
        let t = ansi(&x.d[comeco..fim]);
        self.guardar(variavel, t);
    }

    fn proximo_achado(&mut self, variavel: i32, alca: &str) {
        let nome = self.buscas.get_mut(alca).and_then(|b| b.pop_front());
        if nome.is_none() {
            self.falhou();
        }
        self.guardar(variavel, nome.unwrap_or_default());
    }

    /// Põe no jogo tudo o que há numa pasta de verdade.
    fn por_pasta(&mut self, pasta: &Path, para: &str) {
        for n in pacote::percorrer(pasta) {
            self.por(&format!("{para}\\{}", n.replace('/', "\\")), Some(pasta.join(&n)));
        }
    }

    // ---- o que cada extensão faz, refeito aqui; as de tela não fazem nada ----

    fn descompactar(&mut self, a: &[String]) -> R<Vec<String>> {
        let l: Vec<&String> = a.iter().filter(|x| !x.starts_with('/')).collect();
        let arquivo = l.first().map(|x| x.as_str()).unwrap_or("");
        let nome = self.absoluto(arquivo);
        let Some(origem) = self.conteudo(&nome) else { return nao_da(format!("falta {arquivo}")) };
        let para = l.get(1).filter(|p| !p.is_empty()).map_or(self.saida(), |p| self.absoluto(p));
        self.abrir_em(&origem, "", &para)?;
        Ok(vec!["success".into()])
    }

    fn abrir_em(&mut self, origem: &Path, senha: &str, para: &str) -> R<()> {
        match (self.o.abrir)(origem, senha) {
            Some(p) => {
                self.por_pasta(&p, para);
                Ok(())
            }
            None => nao_da(format!("não abriu {}", origem.display())),
        }
    }

    /// Só o que dá para refazer: descompactar com o unzip que vem no instalador.
    fn comando(&mut self, a: &[String]) -> R<Vec<String>> {
        let linha = a.iter().find(|x| !x.starts_with('/')).cloned().unwrap_or_default();
        let palavras: Vec<String> = regra!(r#""([^"]*)"|(\S+)"#).find_iter(&linha).map(|m| super::regras::do_achado(&m, &linha, 1).or(super::regras::do_achado(&m, &linha, 2)).unwrap_or("").to_string()).collect();
        let pronto = Ok(vec!["0".to_string(), String::new()]);
        if !tem(regra!(r"^unzip(?:\.exe)?$", "i"), base(palavras.first().map_or("", |p| p))) {
            self.programa(&linha)?;
            return pronto;
        }
        let em = palavras.iter().position(|p| p == "-d");
        // Como no original: depois do -d vem a pasta, e só ela pode sobrar.
        let soltas: Vec<&String> = palavras.iter().enumerate().skip(1).filter(|(i, p)| !p.starts_with('-') && em.is_none_or(|e| *i != e + 1)).map(|(_, p)| p).collect();
        let [arquivo] = soltas[..] else { return nao_da(format!("programa {linha}")) };
        let nome = self.absoluto(arquivo.strip_suffix('"').unwrap_or(arquivo));
        let Some(origem) = self.conteudo(&nome) else { return nao_da(format!("falta {arquivo}")) };
        let senha = palavras.iter().find_map(|p| p.strip_prefix("-P").filter(|s| !s.is_empty())).unwrap_or("").to_string();
        let para = em.and_then(|e| palavras.get(e + 1)).map_or(self.saida(), |p| self.absoluto(p));
        self.abrir_em(&origem, &senha, &para)?;
        pronto
    }

    /// Chamadas a funções de DLLs. As do GameVicio com PureLZMA fazem só a cópia de segurança dele.
    fn do_sistema(&mut self, a: &[String]) -> R<()> {
        let chamada = a.first().cloned().unwrap_or_default();
        let nucleo = tem(regra!(r"^\s*(?:kernel32(?:\.dll)?|kernel)::(\w+)", "i"), &chamada);
        let copia = tem(regra!("::PureLZMA_DLL_", "i"), &chamada);
        // Partes do Windows que o instalador usa para desenhar a tela ou perguntar algo ao sistema.
        let inofensiva = tem(regra!(r"^\s*(?:(?:user32|gdi32|shell32|comctl32|comdlg32|uxtheme|ole32|oleaut32|winmm|dwmapi|advapi32|msimg32|gdiplus)(?:\.dll)?::|\*)", "i"), &chamada);
        let arriscada = regra!("copy(?!mem)|move|delete|createfile|writefile|createprocess|winexec|loadlibrary|writeprivate|replacefile|shellexecute|shfileoperation", "i");
        if !copia && (!inofensiva && !nucleo || !chamada.trim_start().starts_with('*') && tem(arriscada, chamada.split('(').next().unwrap_or(""))) {
            return nao_da(format!("função {}", chamada.chars().take(120).collect::<String>()));
        }
        let resposta = if copia { "1" } else { "0" };
        for m in regra!(r"\.\s*(?:(r)(\d)|(s)\b)", "i").find_iter(&chamada) {
            match super::regras::do_achado(&m, &chamada, 1) {
                None => self.pilha.push(resposta.into()),
                Some(r) => {
                    let n: usize = super::regras::do_achado(&m, &chamada, 2).and_then(|n| n.parse().ok()).unwrap_or(0);
                    self.variaveis.insert(n + if r == "R" { 10 } else { 0 }, resposta.into());
                }
            }
        }
        Ok(())
    }

    /// `dados` e `tirados`: valores postos na pilha logo antes da chamada e tirados logo depois. Os argumentos ficam na ordem em
    /// que a extensão lê: o último posto na pilha primeiro.
    fn extensao(&mut self, dll: &str, acao: &str, dados: usize, tirados: usize) -> R<()> {
        let de = self.pilha.len().saturating_sub(dados);
        let mut a: Vec<String> = self.pilha.split_off(de);
        a.reverse();
        let arg = |i: usize| a.get(i).cloned().unwrap_or_default();
        if dll == "system.dll" {
            match acao {
                "call" => self.do_sistema(&a)?,
                "alloc" => self.pilha.push("1".into()),
                _ => {}
            }
            return Ok(());
        }
        let respostas = match format!("{dll}::{acao}").as_str() {
            "nsexec.dll::exec" | "nsexec.dll::exectolog" | "nsexec.dll::exectostack" => self.comando(&a)?,
            "vpatch.dll::vpatchfile" => {
                let (remendo, de, para) = (arg(0), arg(1), arg(2));
                if self.conteudo(&de).is_none() {
                    vec!["An error occured while patching".into()]
                } else {
                    match remendar(&self.ler(&remendo)?, &self.ler(&de)?).ok_or(Parada::NaoDa("VPAT".into()))? {
                        Remendo::Atual => vec!["OK, new version already installed".into()],
                        Remendo::Outra => vec!["No suitable patches were found".into()],
                        Remendo::Pronto(d) => {
                            self.escrever(&para, &d)?;
                            vec!["OK".into()]
                        }
                    }
                }
            }
            "crccheck.dll::gencrc" => vec![if self.conteudo(&arg(0)).is_some() { crc(&self.ler(&arg(0))?).to_string() } else { "0".into() }],
            "textreplace.dll::_findinfile" => vec![if self.conteudo(&arg(0)).is_some() { contar(&self.ler(&arg(0))?, &para_ansi(&arg(1))).to_string() } else { "-1".into() }],
            "textreplace.dll::_replaceinfile" => {
                if tem(regra!(r"\/(?:PI|PO)=1", "i"), &arg(4)) {
                    return nao_da("troca de texto");
                }
                let alvo = if arg(1).is_empty() { arg(0) } else { arg(1) };
                let (antes, depois) = (para_ansi(&arg(2)), para_ansi(&arg(3)));
                let d = self.ler(&arg(0))?;
                let n = contar(&d, &antes);
                if n > 0 {
                    let (mut novo, mut em) = (Vec::with_capacity(d.len()), 0);
                    for i in memchr::memmem::find_iter(&d, &antes) {
                        novo.extend_from_slice(&d[em..i]);
                        novo.extend_from_slice(&depois);
                        em = i + antes.len();
                    }
                    novo.extend_from_slice(&d[em..]);
                    self.escrever(&alvo, &novo)?;
                }
                vec![n.to_string()]
            }
            "nsisunz.dll::unzip" | "nsisunz.dll::unziptolog" | "nsisunz.dll::unziptostack" | "nsis7z.dll::extract" | "nsis7z.dll::extractwithdetails" => self.descompactar(&a)?,
            // Só mostram coisas: janelas, animações, sons e textos.
            _ if acao == "_unload" || tem(regra!(r"^(?:nsdialogs|installoptions|animate|marquee|newadvsplash|advsplash|splash|nsisslideshow|animgif|delay|webctrl|nsweb|aero|nxs|nxstr|banner|buttonevent|buttonlinker|brandingurl|bgimage|skin\w*|notifyicon|tooltips|scrolllicense|linker|langdll|userinfo|findprocdll|killproc\w*|accesscontrol|uac|bass|wansis|dialogs|dialogsex|logex|taskbarprogress|w7tbp|realprogress|time)\.dll$"), dll) => {
                self.pilha.extend((0..tirados).map(|_| "0".to_string()));
                return Ok(());
            }
            _ => return nao_da(format!("extensão {dll}::{acao} {}", a.join(" | ").chars().take(160).collect::<String>())),
        };
        // A primeira resposta é a de cima da pilha.
        self.pilha.extend(respostas.into_iter().take(tirados).rev().collect::<Vec<_>>());
        Ok(())
    }

    // ---- resultado ----

    /// Arquivos que o roteiro tem em mais de uma versão, quando a escolha entre elas foi um palpite. As que ficaram de fora sem
    /// ter outra no lugar mostram que o palpite pode ter deixado algo para trás.
    pub fn variantes(&mut self) -> R<Vec<(String, Vec<PathBuf>)>> {
        let mut lista: Vec<(String, Vec<PathBuf>)> = Vec::new();
        if !self.palpite {
            return Ok(lista);
        }
        let mut saida = JOGO.to_string();
        for em in 0..self.o.roteiro.passos.len() {
            let p = self.o.roteiro.passos[em];
            if p.codigo != 20 && !(p.codigo == 11 && p.a[1] != 0) {
                continue;
            }
            let onde = p.a[if p.codigo == 20 { 1 } else { 0 }];
            let desconhecido = self.variaveis_em(onde).iter().any(|v| *v != V_COPIA_DA_SAIDA && self.variaveis.get(v).is_none_or(|x| x.is_empty()));
            let t = self.texto(onde);
            let b = t.as_bytes();
            let nome = if b.len() > 1 && b[0].is_ascii_alphabetic() && b[1] == b':' { t } else { format!("{saida}\\{t}") };
            if p.codigo == 11 {
                saida = nome;
                continue;
            }
            if self.visitados.contains(&em) || desconhecido || !Self::no_jogo(&nome) {
                continue;
            }
            let k = normal(&nome);
            let Some(outra) = (self.o.arquivo_em)(p.a[2]).filter(|_| !pacote::e_do_instalador(&k.replace('\\', "/"), 0)) else { continue };
            let Some(escolhida) = self.arquivos.get(&k.to_lowercase()).and_then(|a| a.2.clone()) else { return nao_da(format!("depende de uma escolha: {nome}")) };
            if escolhida == outra {
                continue;
            }
            match lista.iter_mut().find(|l| l.0 == k) {
                Some(l) => l.1.push(outra),
                None => lista.push((k, vec![escolhida, outra])),
            }
        }
        Ok(lista)
    }

    /// O que ficou diferente na pasta do jogo.
    pub fn mudancas(&mut self) -> Vec<Mudanca> {
        let copia = regra!(r"\\(?:[^\\]*(?:backup|bkp)[^\\]*\\.*|[^\\]*\.(?:bak|bkp|old|orig\w*|backup|tr|gv)|__[^\\]*)$", "i");
        let mut anotados: Vec<_> = self.arquivos.iter().filter(|(k, _)| k.starts_with("g:\\jogo\\")).map(|(_, x)| x.clone()).collect();
        anotados.sort_by_key(|x| x.0);
        let mut lista = Vec::new();
        for (_, nome, conteudo) in anotados {
            let real = self.no_disco(&nome);
            if conteudo == real {
                continue;
            }
            // Cópia que o instalador guarda do original: a Medusa tem a dela.
            if real.is_none() && conteudo.as_ref().is_some_and(|c| c.starts_with(self.o.jogo)) && tem(copia, &nome) {
                continue;
            }
            let relativo = match &real {
                Some(r) => r.strip_prefix(self.o.jogo).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default(),
                None => nome[JOGO.len() + 1..].replace('\\', "/"),
            };
            lista.push(Mudanca { nome: relativo, de: conteudo });
        }
        lista
    }
}

fn contar(d: &[u8], t: &[u8]) -> usize {
    if t.is_empty() { 0 } else { memchr::memmem::find_iter(d, t).count() }
}

pub fn crc(d: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(d);
    c.sum()
}

// ---- remendo VPatch (.pat) ----

#[derive(Debug, PartialEq)]
pub enum Remendo {
    /// O arquivo já está remendado.
    Atual,
    /// É de outra versão.
    Outra,
    Pronto(Vec<u8>),
}

/// O remendo traz a assinatura do arquivo original e a do resultado: só serve para a versão certa, e o resultado é conferido.
pub fn remendar(remendo: &[u8], origem: &[u8]) -> Option<Remendo> {
    let n32 = |i: usize| remendo.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    if !remendo.starts_with(b"VPAT") {
        return None;
    }
    let palavra = n32(4)?;
    let com_md5 = palavra >= 0x8000_0000;
    let t = if com_md5 { 16 } else { 4 };
    let assinar = |d: &[u8]| -> Vec<Vec<u8>> {
        if com_md5 {
            return vec![<md5::Md5 as md5::Digest>::digest(d).to_vec()];
        }
        vec![crc(d).to_le_bytes().to_vec(), (!crc(d)).to_le_bytes().to_vec()]
    };
    let dele = assinar(origem);
    let (mut em, mut ja) = (8, false);
    for _ in 0..palavra & 0xff_ffff {
        let blocos = n32(em)?;
        let (antes, depois) = (remendo.get(em + 4..em + 4 + t)?, remendo.get(em + 4 + t..em + 4 + t * 2)?);
        let corpo = n32(em + 4 + t * 2)? as usize;
        em += 8 + t * 2;
        if dele.iter().any(|a| a == antes) {
            let r = montar(remendo, em, blocos, origem)?;
            return assinar(&r).iter().any(|a| a == depois).then_some(Remendo::Pronto(r));
        }
        ja |= dele.iter().any(|a| a == depois);
        em += corpo;
    }
    Some(if ja { Remendo::Atual } else { Remendo::Outra })
}

fn montar(remendo: &[u8], mut em: usize, blocos: u32, origem: &[u8]) -> Option<Vec<u8>> {
    let mut s = Vec::new();
    for _ in 0..blocos {
        let tipo = *remendo.get(em)?;
        em += 1;
        if tipo == 255 {
            em += 8;
            continue;
        }
        let largura = match tipo {
            1 | 5 => 1,
            2 | 6 => 2,
            3 | 7 => 4,
            _ => return None,
        };
        let tamanho = remendo.get(em..em + largura)?.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize);
        em += largura;
        if tipo <= 3 {
            let de = u32::from_le_bytes(remendo.get(em..em + 4)?.try_into().ok()?) as usize;
            em += 4;
            s.extend_from_slice(origem.get(de..de + tamanho)?);
        } else {
            s.extend_from_slice(remendo.get(em..em + tamanho)?);
            em += tamanho;
        }
    }
    Some(s)
}

// ---- o instalador inteiro ----

/// Segue o instalador do começo ao fim.
pub fn simular(o: Opcoes) -> R<Execucao> {
    let roteiro = o.roteiro;
    let mut x = Execucao::nova(o);
    if roteiro.ao_abrir >= 0 {
        // Sem o jogo no registro do Windows, muitos desistem aqui; as variáveis já postas continuam valendo.
        if let Err(Parada::Cancelada) = x.rodar(roteiro.ao_abrir as i64, 0) {
            return Err(Parada::Cancelada);
        }
    }
    x.pilha.clear();
    x.mensagens.clear();
    x.variaveis.insert(V_PASTA, JOGO.into());
    x.variaveis.insert(V_SAIDA, JOGO.into());
    x.a_serio = true;
    for s in &roteiro.secoes {
        if s.codigo >= 0 && s.opcoes & 1 != 0 {
            x.rodar(s.codigo as i64, 0)?;
        }
    }
    Ok(x)
}

pub struct Seguido {
    /// Pasta do jogo de onde os caminhos partem.
    pub pasta: PathBuf,
    pub origem: PathBuf,
    pub itens: Vec<Item>,
    /// Arquivos que o instalador tira do jogo.
    pub tirados: Vec<String>,
    /// O roteiro cita o .exe deste jogo nesta pasta, ou troca arquivos que existem nela.
    pub pasta_certa: bool,
}

/// Em que pasta a pessoa instalaria: a que deixa o .exe do jogo onde o roteiro espera, ou onde os arquivos encaixam. A segunda
/// lista é a das que o roteiro confirma.
fn onde_instalar(raiz: &Path, programa: &Path, citados: &[String], itens: &[Item]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut certas: Vec<PathBuf> = Vec::new();
    let partes: Vec<String> = programa.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
    for c in citados {
        let c = c.to_lowercase();
        let querem: Vec<&str> = c.split('\\').collect();
        if partes.len() < querem.len() || partes[partes.len() - querem.len()..] != querem[..] {
            continue;
        }
        if let Some(p) = programa.ancestors().nth(querem.len()).filter(|p| p.starts_with(raiz) && !certas.iter().any(|c| c == p)) {
            certas.push(p.into());
        }
    }
    let mut pastas = certas.clone();
    let (arquivos, _) = pacote::planejar(itens);
    let e = pacote::encaixar(raiz, programa, &arquivos);
    let resto = [(e.existem > 0).then_some(e.pasta), Some(raiz.into()), programa.parent().map(PathBuf::from)];
    for p in resto.into_iter().flatten() {
        if !pastas.contains(&p) {
            pastas.push(p);
        }
    }
    (pastas, certas)
}

/// Pasta nova dentro da de trabalho.
fn nova_pasta(trabalho: &Path, nome: &str) -> std::io::Result<PathBuf> {
    let p = trabalho.join(format!("{nome}-{}", crate::nucleo::util::codigo_novo()));
    std::fs::create_dir_all(&p)?;
    Ok(p)
}

/// Faz o que o instalador faria no jogo, sem abri-lo. `trabalho`: pasta vazia; `extraido`: onde os arquivos dele ficam.
pub fn seguir(instalador: &Path, trabalho: &Path, extraido: &Path, raiz: &Path, programa: &Path, parou: &dyn Fn() -> bool) -> Result<Result<Seguido, Parada>, Falha> {
    let Some(roteiro) = roteiro::abrir(instalador) else { return Ok(nao_da("roteiro desconhecido")) };
    let itens = pacote::listar(instalador, "")?;
    pacote::extrair(instalador, extraido, "", parou)?;

    let mut por_posicao: HashMap<i64, PathBuf> = HashMap::new();
    for (nome, i) in pacote::nomes_extraidos(&itens).iter().zip(&itens) {
        let arquivo = extraido.join(nome);
        if let Some(p) = i.posicao.map(|p| p as i64).filter(|p| !i.pasta && !por_posicao.contains_key(p)) {
            // Quando cada arquivo foi compactado à parte, o 7-Zip não diz o tamanho; se um não saísse inteiro, ele acusaria.
            if std::fs::metadata(&arquivo).is_ok_and(|m| m.is_file() && (m.len() == i.tamanho || i.tamanho == 0)) {
                por_posicao.insert(p, arquivo);
            }
        }
    }
    let abrir = |arquivo: &Path, senha: &str| {
        let p = nova_pasta(trabalho, "zip").ok()?;
        pacote::extrair(arquivo, &p, senha, parou).ok().map(|_| p)
    };
    let arquivo_em = |p: i32| por_posicao.get(&(p as i64)).cloned();

    let mut problema: Option<Parada> = None;
    let (pastas, certas) = onde_instalar(raiz, programa, &roteiro.programas, &itens);
    for pasta in &pastas {
        if parou() {
            return Err(Falha::Cancelada);
        }
        let do_jogo = nova_pasta(trabalho, "jogo")?;
        let tentar = || -> R<Seguido> {
            let mut x = simular(Opcoes { roteiro: &roteiro, jogo: pasta, trabalho: &do_jogo, abrir: &abrir, arquivo_em: &arquivo_em, parou })?;
            for (nome, opcoes) in x.variantes()? {
                let alvo = super::fatos::no_disco(pasta, &nome.split('\\').skip(2).collect::<Vec<_>>().join("/"));
                match variantes::escolher(&alvo, &opcoes, &|a| abrir(a, "")) {
                    Some(melhor) => x.por(&nome, Some(melhor)),
                    None => return nao_da(format!("qual versão de {nome}")),
                }
            }
            let mudancas = x.mudancas();
            let mut r = juntar(pasta, mudancas, trabalho)?;
            r.pasta_certa |= certas.contains(pasta);
            if r.itens.is_empty() { Err(Parada::Recusado(x.mensagens.last().cloned().unwrap_or_default())) } else { Ok(r) }
        };
        match tentar() {
            Ok(r) => return Ok(Ok(r)),
            Err(Parada::Cancelada) => return Err(Falha::Cancelada),
            Err(p @ Parada::Recusado(_)) => {
                problema.get_or_insert(p);
            }
            Err(p) => problema = Some(p),
        }
    }
    Ok(Err(problema.unwrap_or(Parada::NaoDa("nenhuma pasta".into()))))
}

/// Junta os arquivos prontos numa pasta só, com os nomes que terão no jogo.
fn juntar(pasta: &Path, mudancas: Vec<Mudanca>, trabalho: &Path) -> std::io::Result<Seguido> {
    let origem = nova_pasta(trabalho, "pronto")?;
    let mut s = Seguido { pasta: pasta.into(), origem, itens: Vec::new(), tirados: Vec::new(), pasta_certa: false };
    for m in mudancas {
        let Some(de) = m.de else {
            s.tirados.push(m.nome);
            continue;
        };
        let tamanho = std::fs::metadata(&de)?.len();
        let novo = !pasta.join(&m.nome).exists();
        if novo && pacote::e_do_instalador(&m.nome, tamanho) {
            continue;
        }
        s.pasta_certa |= !novo;
        let alvo = s.origem.join(&m.nome);
        std::fs::create_dir_all(alvo.parent().unwrap_or(&s.origem))?;
        // Um arquivo do próprio jogo é copiado: um atalho para ele mudaria junto quando o jogo fosse alterado.
        if !de.starts_with(trabalho) || std::fs::hard_link(&de, &alvo).is_err() {
            std::fs::copy(&de, &alvo)?;
        }
        s.itens.push(Item { caminho: m.nome, tamanho, ..Default::default() });
    }
    Ok(s)
}
