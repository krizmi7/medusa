//! Descompacta só o começo de um instalador NSIS, onde fica o roteiro dele. Os arquivos em si saem pelo 7-Zip, que não mostra o
//! roteiro. O formato LZMA e o BZip2 são públicos; o do NSIS é o BZip2 sem as assinaturas.

use std::io::Read;

type Dados = Result<Vec<u8>, String>;

struct Faixa<'a> {
    d: &'a [u8],
    em: usize,
    faixa: u32,
    codigo: u32,
}

impl Faixa<'_> {
    fn proximo(&mut self) -> Result<(), String> {
        if self.faixa < 1 << 24 {
            if self.em > self.d.len() + 8 {
                return Err("LZMA".into());
            }
            self.faixa <<= 8;
            self.codigo = self.codigo << 8 | self.d.get(self.em).copied().unwrap_or(0) as u32;
            self.em += 1;
        }
        Ok(())
    }
    fn bit(&mut self, p: &mut u16) -> Result<usize, String> {
        let limite = (self.faixa >> 11) * *p as u32;
        let r = if self.codigo < limite {
            self.faixa = limite;
            *p += (2048 - *p) >> 5;
            0
        } else {
            self.faixa -= limite;
            self.codigo -= limite;
            *p -= *p >> 5;
            1
        };
        self.proximo()?;
        Ok(r)
    }
    fn arvore(&mut self, p: &mut [u16], bits: u32) -> Result<usize, String> {
        let mut no = 1;
        for _ in 0..bits {
            no = no << 1 | self.bit(&mut p[no])?;
        }
        Ok(no - (1 << bits))
    }
    /// `base` pode ser negativa em relação ao nó: nas distâncias, o primeiro nó é o 1.
    fn ao_contrario(&mut self, p: &mut [u16], bits: u32, base: usize) -> Result<usize, String> {
        let (mut no, mut valor) = (1, 0);
        for i in 0..bits {
            let b = self.bit(&mut p[base + no])?;
            no = no << 1 | b;
            valor |= b << i;
        }
        Ok(valor)
    }
    fn direto(&mut self, bits: u32) -> Result<usize, String> {
        let mut valor = 0;
        for _ in 0..bits {
            self.faixa >>= 1;
            let um = self.codigo >= self.faixa;
            if um {
                self.codigo -= self.faixa;
            }
            valor = valor << 1 | um as usize;
            self.proximo()?;
        }
        Ok(valor)
    }
}

struct Tamanhos {
    escolha: [u16; 2],
    baixo: Vec<u16>,
    medio: Vec<u16>,
    alto: Vec<u16>,
}

impl Tamanhos {
    fn novo() -> Tamanhos {
        Tamanhos { escolha: [1024; 2], baixo: vec![1024; 128], medio: vec![1024; 128], alto: vec![1024; 256] }
    }
    fn ler(&mut self, f: &mut Faixa, posicao: usize) -> Result<usize, String> {
        if f.bit(&mut self.escolha[0])? == 0 {
            return f.arvore(&mut self.baixo[posicao << 3..], 3);
        }
        if f.bit(&mut self.escolha[1])? == 0 {
            return Ok(8 + f.arvore(&mut self.medio[posicao << 3..], 3)?);
        }
        Ok(16 + f.arvore(&mut self.alto, 8)?)
    }
}

/// Descompacta LZMA (com os 5 bytes de propriedades no começo) até ter `quanto` bytes.
pub fn lzma(d: &[u8], quanto: usize) -> Dados {
    let p = *d.first().ok_or("LZMA")? as usize;
    if p >= 225 || d.len() < 10 {
        return Err("LZMA".into());
    }
    let (lc, lp, pb) = (p % 9, p / 9 % 5, p / 45);
    let mut f = Faixa { d, em: 10, faixa: u32::MAX, codigo: u32::from_be_bytes(d[6..10].try_into().unwrap()) };
    let novas = |n: usize| vec![1024u16; n];
    let (mut literais, mut achado, mut rep, mut g0, mut g1, mut g2, mut longo) = (novas(0x300 << (lc + lp)), novas(12 << 4), novas(12), novas(12), novas(12), novas(12), novas(12 << 4));
    let (mut vagas, mut especial, mut alinhar) = (novas(4 << 6), novas(128), novas(16));
    let (mut tam, mut tam_rep) = (Tamanhos::novo(), Tamanhos::novo());
    let mut reps = [0usize; 4];
    let mut estado = 0usize;
    let mut s: Vec<u8> = Vec::with_capacity(quanto);
    while s.len() < quanto {
        let posicao = s.len() & ((1 << pb) - 1);
        if f.bit(&mut achado[(estado << 4) + posicao])? == 0 {
            let anterior = s.last().copied().unwrap_or(0) as usize;
            let base = 0x300 * (((s.len() & ((1 << lp) - 1)) << lc) + (anterior >> (8 - lc)));
            let mut simbolo = 1usize;
            if estado >= 7 {
                let mut igual = *s.len().checked_sub(reps[0] + 1).and_then(|i| s.get(i)).ok_or("LZMA")? as usize;
                while simbolo < 0x100 {
                    let esperado = igual >> 7 & 1;
                    igual <<= 1;
                    let b = f.bit(&mut literais[base + ((1 + esperado) << 8) + simbolo])?;
                    simbolo = simbolo << 1 | b;
                    if esperado != b {
                        break;
                    }
                }
            }
            while simbolo < 0x100 {
                simbolo = simbolo << 1 | f.bit(&mut literais[base + simbolo])?;
            }
            s.push(simbolo as u8);
            estado = match estado {
                0..=3 => 0,
                4..=9 => estado - 3,
                _ => estado - 6,
            };
            continue;
        }
        let tamanho;
        if f.bit(&mut rep[estado])? == 1 {
            if f.bit(&mut g0[estado])? == 0 {
                if f.bit(&mut longo[(estado << 4) + posicao])? == 0 {
                    estado = if estado < 7 { 9 } else { 11 };
                    let b = *s.len().checked_sub(reps[0] + 1).and_then(|i| s.get(i)).ok_or("LZMA")?;
                    s.push(b);
                    continue;
                }
            } else {
                let qual = if f.bit(&mut g1[estado])? == 0 { 1 } else { 2 + f.bit(&mut g2[estado])? };
                reps[..=qual].rotate_right(1);
            }
            tamanho = tam_rep.ler(&mut f, posicao)?;
            estado = if estado < 7 { 8 } else { 11 };
        } else {
            tamanho = tam.ler(&mut f, posicao)?;
            estado = if estado < 7 { 7 } else { 10 };
            let vaga = f.arvore(&mut vagas[tamanho.min(3) << 6..], 6)?;
            let mut distancia = vaga;
            if vaga >= 4 {
                let bits = (vaga >> 1) as u32 - 1;
                distancia = (2 | vaga & 1) << bits;
                if vaga < 14 {
                    distancia += f.ao_contrario(&mut especial, bits, distancia - vaga)?;
                } else {
                    distancia += f.direto(bits - 4)? * 16;
                    distancia += f.ao_contrario(&mut alinhar, 4, 0)?;
                }
            }
            if distancia == 0xffff_ffff {
                break;
            }
            reps.rotate_right(1);
            reps[0] = distancia;
        }
        if reps[0] >= s.len() {
            return Err("LZMA".into());
        }
        for _ in 0..(tamanho + 2).min(quanto - s.len()) {
            s.push(s[s.len() - reps[0] - 1]);
        }
    }
    Ok(s)
}

struct Bits<'a> {
    d: &'a [u8],
    em: usize,
}

impl Bits<'_> {
    fn ler(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0;
        for _ in 0..n {
            if self.em / 8 > self.d.len() + 8 {
                return Err("BZip2".into());
            }
            v = v << 1 | (self.d.get(self.em / 8).copied().unwrap_or(0) >> (7 - self.em % 8) & 1) as u32;
            self.em += 1;
        }
        Ok(v)
    }
}

/// Descompacta o BZip2 do NSIS até ter `quanto` bytes.
pub fn bzip2(d: &[u8], quanto: usize) -> Dados {
    let mut b = Bits { d, em: 0 };
    let mut s = Vec::new();
    while s.len() < quanto && b.ler(8)? == 0x31 {
        s.extend(bloco(&mut b)?);
    }
    s.truncate(quanto);
    Ok(s)
}

fn bloco(b: &mut Bits) -> Dados {
    const MAIOR: usize = 900_000;
    let ruim = || String::from("BZip2");
    let origem = b.ler(24)? as usize;
    let grupos = b.ler(16)?;
    let mut simbolos: Vec<u8> = Vec::new();
    for alto in 0..16 {
        if grupos & (0x8000 >> alto) == 0 {
            continue;
        }
        let usados = b.ler(16)?;
        simbolos.extend((0..16).filter(|baixo| usados & (0x8000 >> baixo) != 0).map(|baixo| (alto * 16 + baixo) as u8));
    }
    let alfabeto = simbolos.len() + 2;
    let quantas = b.ler(3)? as usize;
    let seletores = b.ler(15)? as usize;
    if !(2..=6).contains(&quantas) || seletores == 0 {
        return Err(ruim());
    }
    let mut ordem: Vec<usize> = (0..quantas).collect();
    let mut escolhidas = Vec::with_capacity(seletores);
    for _ in 0..seletores {
        let mut lugar = 0;
        while b.ler(1)? == 1 {
            lugar += 1;
            if lugar >= quantas {
                return Err(ruim());
            }
        }
        ordem[..=lugar].rotate_right(1);
        escolhidas.push(ordem[0]);
    }
    // Código canônico: para cada tamanho, o primeiro código e os símbolos em ordem.
    let mut tabelas: Vec<Vec<(usize, Vec<usize>)>> = Vec::new();
    for _ in 0..quantas {
        let mut tamanho = b.ler(5)? as i32;
        let mut tamanhos = Vec::new();
        for _ in 0..alfabeto {
            while b.ler(1)? == 1 {
                tamanho += if b.ler(1)? == 1 { -1 } else { 1 };
            }
            if !(1..=20).contains(&tamanho) {
                return Err(ruim());
            }
            tamanhos.push(tamanho);
        }
        let mut codigo = 0;
        tabelas.push(
            (0..=20)
                .map(|t| {
                    let itens: Vec<usize> = (0..alfabeto).filter(|i| t > 0 && tamanhos[*i] == t).collect();
                    let primeiro = codigo;
                    if t > 0 {
                        codigo = (codigo + itens.len()) << 1;
                    }
                    (primeiro, itens)
                })
                .collect(),
        );
    }
    let (mut dados, mut totais) = (Vec::<u32>::new(), [0u32; 257]);
    let (mut grupo, mut resta) = (0usize, 0);
    let mut recentes = simbolos.clone();
    let (mut seguidos, mut peso) = (0usize, 1usize);
    loop {
        if resta == 0 {
            grupo += 1;
            resta = 50;
        }
        resta -= 1;
        let tabela = &tabelas[*escolhidas.get(grupo - 1).ok_or_else(ruim)?];
        let mut codigo = 0usize;
        let mut simbolo = None;
        for (primeiro, itens) in &tabela[1..] {
            codigo = codigo << 1 | b.ler(1)? as usize;
            if codigo >= *primeiro && codigo - primeiro < itens.len() {
                simbolo = Some(itens[codigo - primeiro]);
                break;
            }
        }
        let simbolo = simbolo.ok_or_else(ruim)?;
        if simbolo < 2 {
            seguidos += peso << simbolo;
            peso <<= 1;
            if seguidos > MAIOR {
                return Err(ruim());
            }
            continue;
        }
        let mut por = |valor: u8, vezes: usize| {
            if dados.len() + vezes > MAIOR {
                return Err(ruim());
            }
            dados.resize(dados.len() + vezes, valor as u32);
            totais[valor as usize + 1] += vezes as u32;
            Ok(())
        };
        if seguidos > 0 {
            por(*recentes.first().ok_or_else(ruim)?, seguidos)?;
        }
        (seguidos, peso) = (0, 1);
        if simbolo == alfabeto - 1 {
            break;
        }
        recentes[..simbolo].rotate_right(1);
        por(recentes[0], 1)?;
    }
    if origem >= dados.len() {
        return Err(ruim());
    }
    for i in 0..256 {
        totais[i + 1] += totais[i];
    }
    for i in 0..dados.len() {
        let v = (dados[i] & 0xff) as usize;
        dados[totais[v] as usize] |= (i as u32) << 8;
        totais[v] += 1;
    }
    let mut s = Vec::new();
    let mut p = dados[origem] >> 8;
    let (mut repetido, mut ultimo) = (0, None);
    for _ in 0..dados.len() {
        let valor = (dados[p as usize] & 0xff) as u8;
        p = dados[p as usize] >> 8;
        if repetido == 4 {
            s.resize(s.len() + valor as usize, ultimo.unwrap_or(0));
            (repetido, ultimo) = (0, None);
            continue;
        }
        repetido = if ultimo == Some(valor) { repetido + 1 } else { 1 };
        ultimo = Some(valor);
        s.push(valor);
    }
    Ok(s)
}

/// Deflate sem cabeçalho, até `quanto` bytes. O que faltar no fim não é erro: só o começo interessa.
pub fn deflate(d: &[u8], quanto: usize) -> Dados {
    let mut s = Vec::new();
    let mut leitor = flate2::read::DeflateDecoder::new(d).take(quanto as u64);
    match leitor.read_to_end(&mut s) {
        Err(e) if s.is_empty() => Err(e.to_string()),
        _ => Ok(s),
    }
}
