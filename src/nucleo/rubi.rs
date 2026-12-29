//! Lê o que o Ruby grava com Marshal (os saves e os dados do RPG Maker XP, VX e VX Ace). Só lê: nada do arquivo é executado.

use std::rc::Rc;

/// Um valor. Objetos, listas e textos podem aparecer em mais de um lugar: ficam em `Lido::nos` e aqui vai o número deles.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Nada,
    Sim(bool),
    Int(i64),
    Simbolo(Rc<str>),
    No(usize),
}

#[derive(Debug)]
pub enum No {
    Texto(Vec<u8>),
    Num(f64),
    Lista(Vec<V>),
    Mapa(Vec<(V, V)>),
    /// Classe e variáveis, sem o @ da frente.
    Objeto(Rc<str>, Vec<(Rc<str>, V)>),
    /// O que a própria classe gravou (_dump: Table, Color…).
    #[allow(dead_code)]
    Bytes(Rc<str>, Vec<u8>),
}

#[derive(Debug)]
pub struct Lido {
    nos: Vec<No>,
    pub raiz: V,
}

struct Leitor<'a> {
    d: &'a [u8],
    em: usize,
    simbolos: Vec<Rc<str>>,
    nos: Vec<No>,
    fundo: u32,
}

type R<T> = Result<T, String>;

impl Leitor<'_> {
    fn byte(&mut self) -> R<u8> {
        let b = *self.d.get(self.em).ok_or("Marshal: fim inesperado do arquivo")?;
        self.em += 1;
        Ok(b)
    }
    fn bytes(&mut self) -> R<Vec<u8>> {
        let n = self.numero()?;
        self.tantos(n)
    }
    fn tantos(&mut self, n: i64) -> R<Vec<u8>> {
        let fim = usize::try_from(n).ok().and_then(|n| self.em.checked_add(n)).filter(|f| *f <= self.d.len()).ok_or("Marshal: tamanho inválido")?;
        let r = self.d[self.em..fim].to_vec();
        self.em = fim;
        Ok(r)
    }
    fn numero(&mut self) -> R<i64> {
        let c = self.byte()? as i8 as i64;
        match c {
            0 => Ok(0),
            5.. => Ok(c - 5),
            ..=-5 => Ok(c + 5),
            1.. => (0..c).try_fold(0, |x, i| Ok(x | (self.byte()? as i64) << (8 * i))),
            _ => (0..-c).try_fold(-1, |x, i| Ok(x & !(0xff << (8 * i)) | (self.byte()? as i64) << (8 * i))),
        }
    }
    fn conta(&mut self) -> R<usize> {
        usize::try_from(self.numero()?).map_err(|_| "Marshal: tamanho inválido".into())
    }
    fn simbolo(&mut self) -> R<Rc<str>> {
        match self.byte()? {
            b':' => {
                let nome: Rc<str> = String::from_utf8_lossy(&self.bytes()?).into();
                self.simbolos.push(nome.clone());
                Ok(nome)
            }
            b';' => {
                let i = self.conta()?;
                self.simbolos.get(i).cloned().ok_or_else(|| "Marshal: símbolo desconhecido".into())
            }
            b'I' => {
                // Com codificação: ela não interessa.
                let nome = self.simbolo()?;
                for _ in 0..self.conta()? {
                    self.simbolo()?;
                    self.valor()?;
                }
                Ok(nome)
            }
            outro => Err(format!("Marshal: símbolo esperado ({outro:#x})")),
        }
    }
    fn guardar(&mut self, no: No) -> usize {
        self.nos.push(no);
        self.nos.len() - 1
    }
    fn valor(&mut self) -> R<V> {
        self.fundo += 1;
        if self.fundo > 1500 {
            return Err("Marshal: fundo demais".into());
        }
        let r = self.valor_aqui();
        self.fundo -= 1;
        r
    }
    fn variaveis(&mut self) -> R<Vec<(Rc<str>, V)>> {
        let mut lista = Vec::new();
        for _ in 0..self.conta()? {
            let nome = self.simbolo()?;
            lista.push((nome.strip_prefix('@').map_or(nome.clone(), Rc::from), self.valor()?));
        }
        Ok(lista)
    }
    fn valor_aqui(&mut self) -> R<V> {
        Ok(match self.byte()? {
            b'0' => V::Nada,
            b'T' => V::Sim(true),
            b'F' => V::Sim(false),
            b'i' => V::Int(self.numero()?),
            b':' | b';' => {
                self.em -= 1;
                V::Simbolo(self.simbolo()?)
            }
            b'@' => {
                let i = self.conta()?;
                if i >= self.nos.len() {
                    return Err("Marshal: objeto desconhecido".into());
                }
                V::No(i)
            }
            b'I' => {
                let dentro = self.valor()?;
                let suas = self.variaveis()?;
                if let V::No(i) = dentro {
                    if let No::Objeto(_, v) = &mut self.nos[i] {
                        v.extend(suas);
                    }
                }
                dentro
            }
            b'"' => {
                let t = self.bytes()?;
                V::No(self.guardar(No::Texto(t)))
            }
            b'/' => {
                let t = self.bytes()?;
                self.byte()?;
                V::No(self.guardar(No::Texto(t)))
            }
            b'f' => {
                let t = self.bytes()?;
                let n = String::from_utf8_lossy(&t).parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0);
                V::No(self.guardar(No::Num(n)))
            }
            b'l' => {
                let menos = self.byte()? == b'-';
                let n = self.numero()?;
                let cru = self.tantos(n.saturating_mul(2))?;
                let n = cru.iter().rev().fold(0.0, |n, b| n * 256.0 + *b as f64);
                V::No(self.guardar(No::Num(if menos { -n } else { n })))
            }
            b'[' => {
                let i = self.guardar(No::Lista(Vec::new()));
                let mut l = Vec::new();
                for _ in 0..self.conta()? {
                    l.push(self.valor()?);
                }
                self.nos[i] = No::Lista(l);
                V::No(i)
            }
            tipo @ (b'{' | b'}') => {
                let i = self.guardar(No::Mapa(Vec::new()));
                let mut l = Vec::new();
                for _ in 0..self.conta()? {
                    l.push((self.valor()?, self.valor()?));
                }
                if tipo == b'}' {
                    self.valor()?;
                }
                self.nos[i] = No::Mapa(l);
                V::No(i)
            }
            tipo @ (b'o' | b'S') => {
                let i = self.guardar(No::Objeto("".into(), Vec::new()));
                let classe = self.simbolo()?;
                let _ = tipo;
                let v = self.variaveis()?;
                self.nos[i] = No::Objeto(classe, v);
                V::No(i)
            }
            b'u' => {
                let classe = self.simbolo()?;
                let b = self.bytes()?;
                V::No(self.guardar(No::Bytes(classe, b)))
            }
            b'U' => {
                let i = self.guardar(No::Objeto("".into(), Vec::new()));
                let classe = self.simbolo()?;
                let v = self.valor()?;
                self.nos[i] = No::Objeto(classe, vec![("__dump".into(), v)]);
                V::No(i)
            }
            b'C' | b'e' => {
                self.simbolo()?;
                self.valor()?
            }
            b'c' | b'm' | b'M' => {
                let t = self.bytes()?;
                V::No(self.guardar(No::Texto(t)))
            }
            outro => return Err(format!("Marshal: tipo desconhecido {outro:#x} na posição {}", self.em - 1)),
        })
    }
}

/// O primeiro valor do arquivo e o que sobra depois dele.
fn um(d: &[u8]) -> R<(Lido, usize)> {
    if d.get(..2) != Some(&[4, 8]) {
        return Err("Marshal: versão não suportada".into());
    }
    let mut l = Leitor { d, em: 2, simbolos: Vec::new(), nos: Vec::new(), fundo: 0 };
    let raiz = l.valor()?;
    Ok((Lido { nos: l.nos, raiz }, l.em))
}

pub fn ler(d: &[u8]) -> R<Lido> {
    um(d).map(|(l, _)| l)
}

/// Valores gravados um depois do outro (o save tem o cabeçalho e o conteúdo).
pub fn ler_seguidos(mut d: &[u8], quantos: usize) -> R<Vec<Lido>> {
    let mut lista = Vec::new();
    while d.len() >= 2 && lista.len() < quantos {
        let (l, usou) = um(d)?;
        lista.push(l);
        d = &d[usou..];
    }
    Ok(lista)
}

impl Lido {
    pub fn no(&self, v: &V) -> Option<&No> {
        if let V::No(i) = v { self.nos.get(*i) } else { None }
    }
    pub fn lista(&self, v: &V) -> &[V] {
        if let Some(No::Lista(l)) = self.no(v) { l } else { &[] }
    }
    pub fn mapa(&self, v: &V) -> &[(V, V)] {
        if let Some(No::Mapa(l)) = self.no(v) { l } else { &[] }
    }
    pub fn texto(&self, v: &V) -> Option<String> {
        if let Some(No::Texto(t)) = self.no(v) { Some(String::from_utf8_lossy(t).into_owned()) } else { None }
    }
    pub fn numero(&self, v: &V) -> Option<f64> {
        match v {
            V::Int(n) => Some(*n as f64),
            v => if let Some(No::Num(n)) = self.no(v) { Some(*n) } else { None },
        }
    }
    /// A variável de um objeto.
    pub fn campo(&self, v: &V, nome: &str) -> &V {
        match self.no(v) {
            Some(No::Objeto(_, campos)) => campos.iter().rev().find(|(n, _)| **n == *nome).map_or(&V::Nada, |(_, v)| v),
            _ => &V::Nada,
        }
    }
    /// O valor de uma chave que é símbolo.
    pub fn chave(&self, v: &V, nome: &str) -> &V {
        self.mapa(v).iter().find(|(c, _)| matches!(c, V::Simbolo(s) if **s == *nome)).map_or(&V::Nada, |(_, v)| v)
    }
}
