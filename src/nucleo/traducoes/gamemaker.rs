//! Leva as frases de um jogo do GameMaker traduzido para outra versão do mesmo jogo.
//!
//! As frases ficam no meio do código, sem nome. O que diz qual é qual é o lugar: a rotina em que a frase está e o que o código faz
//! em volta dela. As duas versões são alinhadas rotina por rotina, e cada frase do jogo recebe a que ocupa o mesmo lugar na
//! tradução. Do arquivo traduzido só vêm frases e desenhos de letras acentuadas: o código continua sendo o do jogo instalado.
//!
//! Do arquivo de dados (data.win) é lido só o necessário para trocar textos. Ao gravar, o que já existe fica no lugar: o que é
//! novo entra no fim do bloco de frases, e só as páginas de imagem e os sons, que vêm depois, mudam de posição.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::adaptar::Adaptado;
use super::frases::{e_frase, mesmos_codigos};
use super::regras::{decompor, regra, tem, trocar};
use super::Falha;

fn n16(d: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn n32(d: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize)
}
fn por32(d: &mut [u8], i: usize, v: usize) {
    d[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes());
}
fn por16(d: &mut [u8], i: usize, v: usize) {
    d[i..i + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

// ---- imagens ----

pub struct Imagem {
    pub largura: usize,
    pub altura: usize,
    /// 4 bytes por ponto.
    pub pontos: Vec<u8>,
}

const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10];

/// Só RGBA de 8 bits, sem entrelaçamento: é como os jogos guardam as páginas de letras.
pub fn ler_png(d: &[u8]) -> Option<Imagem> {
    let b32 = |i: usize| Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
    if !d.starts_with(PNG) || d.get(24..29)? != [8, 6, d[26], d[27], 0] {
        return None;
    }
    let (largura, altura) = (b32(16)?, b32(20)?);
    if largura > 1 << 15 || altura > 1 << 15 {
        return None;
    }
    let (mut partes, mut em) = (Vec::new(), 8);
    while em + 12 <= d.len() {
        let t = b32(em)?;
        match &d[em + 4..em + 8] {
            b"IDAT" => partes.extend_from_slice(d.get(em + 8..em + 8 + t)?),
            b"IEND" => break,
            _ => {}
        }
        em += t + 12;
    }
    let mut cru = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&partes[..]), &mut cru).ok()?;
    let fila = largura * 4;
    if cru.len() < (fila + 1) * altura {
        return None;
    }
    let mut p = vec![0u8; fila * altura];
    for y in 0..altura {
        let filtro = cru[y * (fila + 1)];
        for x in 0..fila {
            let em = y * fila + x;
            let esquerda = if x >= 4 { p[em - 4] as i32 } else { 0 };
            let cima = if y > 0 { p[em - fila] as i32 } else { 0 };
            let canto = if x >= 4 && y > 0 { p[em - fila - 4] as i32 } else { 0 };
            let palpite = match filtro {
                1 => esquerda,
                2 => cima,
                3 => (esquerda + cima) >> 1,
                4 => {
                    let (a, b, c) = ((cima - canto).abs(), (esquerda - canto).abs(), (esquerda + cima - 2 * canto).abs());
                    if a <= b && a <= c { esquerda } else if b <= c { cima } else { canto }
                }
                _ => 0,
            };
            p[em] = cru[y * (fila + 1) + 1 + x].wrapping_add(palpite as u8);
        }
    }
    Some(Imagem { largura, altura, pontos: p })
}

pub fn gravar_png(i: &Imagem) -> Option<Vec<u8>> {
    let mut s = PNG.to_vec();
    let mut bloco = |nome: &[u8], d: &[u8]| {
        s.extend((d.len() as u32).to_be_bytes());
        let de = s.len();
        s.extend(nome);
        s.extend(d);
        let c = super::nsis::crc(&s[de..]);
        s.extend(c.to_be_bytes());
    };
    let mut cabeca = Vec::new();
    cabeca.extend((i.largura as u32).to_be_bytes());
    cabeca.extend((i.altura as u32).to_be_bytes());
    cabeca.extend([8, 6, 0, 0, 0]);
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    for fila in i.pontos.chunks(i.largura * 4) {
        std::io::Write::write_all(&mut z, &[0]).ok()?;
        std::io::Write::write_all(&mut z, fila).ok()?;
    }
    bloco(b"IHDR", &cabeca);
    bloco(b"IDAT", &z.finish().ok()?);
    bloco(b"IEND", &[]);
    Some(s)
}

#[derive(Clone, Copy)]
struct Area {
    x: usize,
    y: usize,
    largura: usize,
    altura: usize,
}

#[derive(Clone)]
struct Desenho {
    imagem: Rc<Imagem>,
    area: Area,
}

fn copiar_area(de: &Imagem, a: Area, para: &mut Imagem, x: usize, y: usize) {
    for f in 0..a.altura {
        let (o, d) = (((a.y + f) * de.largura + a.x) * 4, ((y + f) * para.largura + x) * 4);
        para.pontos[d..d + a.largura * 4].copy_from_slice(&de.pontos[o..o + a.largura * 4]);
    }
}

// ---- o arquivo ----

/// Uma instrução, já com os nomes no lugar dos números que mudam de uma versão para outra.
struct Instrucao {
    /// O que ela faz, com variável, função ou número.
    que: String,
    /// Frase empurrada por ela: posição na lista de frases.
    frase: Option<usize>,
    /// Função chamada e quantos valores ela recebe.
    chama: Option<(Rc<str>, usize)>,
}

#[derive(Clone)]
struct Letra {
    c: usize,
    d: Vec<u8>,
}

struct Fonte {
    indice: usize,
    /// Nome da letra, sem os recados que alguns estúdios põem nele.
    nome: String,
    em: usize,
    /// Onde fica a quantidade de caracteres.
    quantas_em: usize,
    letras: Vec<Letra>,
    /// Posição da área dela na lista de imagens.
    area_em: usize,
}

struct Paginas {
    fichas: Vec<usize>,
    passo: usize,
    /// Em que campo de cada ficha está a posição do conteúdo.
    campo: usize,
}

pub struct Arquivo<'a> {
    d: &'a [u8],
    pub frases: Vec<String>,
    /// (rotina, começo, tamanho), na ordem do arquivo.
    codigo: Vec<(String, usize, usize)>,
    onde: HashMap<String, usize>,
    blocos: Vec<([u8; 4], usize, usize)>,
    nomes: HashMap<usize, Rc<str>>,
    paginas: std::cell::OnceCell<Option<Paginas>>,
    imagens: RefCell<HashMap<usize, Option<Rc<Imagem>>>>,
}

impl<'a> Arquivo<'a> {
    /// Nada: não é do GameMaker ou é de uma versão que ainda não sabemos ler.
    pub fn abrir(d: &'a [u8]) -> Option<Arquivo<'a>> {
        if !d.starts_with(b"FORM") {
            return None;
        }
        let mut a = Arquivo { d, frases: Vec::new(), codigo: Vec::new(), onde: HashMap::new(), blocos: Vec::new(), nomes: HashMap::new(), paginas: Default::default(), imagens: Default::default() };
        let mut em = 8;
        while em + 8 <= d.len() {
            let t = n32(d, em + 4)?;
            a.blocos.push((d[em..em + 4].try_into().ok()?, em + 8, t));
            em += 8 + t;
        }
        // Primeira versão do código com a posição relativa e os nomes em corrente.
        if *d.get(a.bloco(b"GEN8")?.0 + 1)? < 15 {
            return None;
        }
        a.frases = a.lista(b"STRG")?.into_iter().map(|em| a.texto_em(em + 4)).collect::<Option<_>>()?;
        a.ler_nomes(b"FUNC", 4, 12, 4)?;
        a.ler_nomes(b"VARI", 12, 20, 12)?;
        for em in a.lista(b"CODE")? {
            let de = (em as i64 + 12 + n32(d, em + 12)? as u32 as i32 as i64) as usize;
            let nome = a.texto_em(n32(d, em)?)?;
            let r = (nome.clone(), de, n32(d, em + 4)?);
            match a.onde.get(&nome) {
                Some(i) => a.codigo[*i] = r,
                None => {
                    a.onde.insert(nome, a.codigo.len());
                    a.codigo.push(r);
                }
            }
        }
        (!a.frases.is_empty() && !a.codigo.is_empty()).then_some(a)
    }

    fn bloco(&self, nome: &[u8; 4]) -> Option<(usize, usize)> {
        self.blocos.iter().rev().find(|b| b.0 == *nome).map(|b| (b.1, b.2))
    }

    fn lista(&self, nome: &[u8; 4]) -> Option<Vec<usize>> {
        let (em, _) = self.bloco(nome)?;
        let n = n32(self.d, em)?;
        self.d.get(em + 4..(em + 4).checked_add(n.checked_mul(4)?)?).map(|l| l.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).collect())
    }

    /// Vai até o zero do fim, como o jogo lê: ferramentas de tradução erram o tamanho das frases com acento.
    fn texto_em(&self, em: usize) -> Option<String> {
        let d = self.d.get(em..).filter(|_| em > 0)?;
        Some(String::from_utf8_lossy(&d[..memchr::memchr(0, d)?]).into_owned())
    }

    /// Cada uso de uma função ou variável aponta para o uso seguinte.
    fn ler_nomes(&mut self, nome: &[u8; 4], cabeca: usize, passo: usize, conta: usize) -> Option<()> {
        let (de, t) = self.bloco(nome)?;
        let total = if nome == b"FUNC" { n32(self.d, de)? } else { t.saturating_sub(cabeca) / passo };
        for i in 0..total {
            let em = de + cabeca + i * passo;
            let rotulo: Rc<str> = self.texto_em(n32(self.d, em)?)?.into();
            let mut uso = n32(self.d, em + conta + 4)?;
            for _ in 0..n32(self.d, em + conta)? as u32 as i32 {
                if uso + 8 > self.d.len() {
                    return None;
                }
                // A partir de certa versão, a corrente aponta para o nome e não para a instrução.
                self.nomes.insert(uso, rotulo.clone());
                uso += n32(self.d, uso + 4)? & 0x7ff_ffff;
            }
        }
        Some(())
    }

    fn instrucoes(&self, nome: &str) -> Option<Vec<Instrucao>> {
        let Some(i) = self.onde.get(nome) else { return Some(Vec::new()) };
        let (_, de, tamanho) = &self.codigo[*i];
        let (mut l, mut em) = (Vec::new(), *de);
        while em < de + tamanho {
            let palavra = n32(self.d, em)? as u32;
            let (tipo, valor) = (palavra >> 24, palavra >> 16 & 15);
            let rotulo = || self.nomes.get(&em).or(self.nomes.get(&(em + 4))).cloned().unwrap_or_else(|| "?".into());
            let curto = palavra as i16;
            let mut x = Instrucao { que: format!("{tipo:x}"), frase: None, chama: None };
            let mut t = 4;
            match tipo {
                0xc0..=0xc3 => {
                    // Bytes a mais de cada tipo de valor empurrado.
                    let extra = [8, 4, 4, 8, 4, 4, 4].get(valor as usize).copied().unwrap_or(0);
                    t += extra;
                    match valor {
                        6 => x.frase = Some(n32(self.d, em + 4)?),
                        5 => x.que = format!("v:{}", rotulo()),
                        15 => x.que = format!("n:{curto}"),
                        _ => x.que = format!("n:{}", self.d.get(em + 4..em + 4 + extra)?.iter().map(|b| format!("{b:02x}")).collect::<String>()),
                    }
                }
                0x84 => x.que = format!("n:{curto}"),
                0x45 if valor != 15 => {
                    t += 4;
                    x.que = format!("=:{}", rotulo());
                }
                0xd9 => {
                    t += 4;
                    let nome = rotulo();
                    x.que = format!("f:{nome}");
                    x.chama = Some((nome, palavra as usize & 0xffff));
                }
                0xff if valor == 2 => t += 4,
                _ => {}
            }
            l.push(x);
            em += t;
        }
        Some(l)
    }

    fn frase(&self, i: usize) -> &str {
        self.frases.get(i).map_or("", |f| f)
    }

    // ---- letras ----

    fn fontes(&self) -> Option<Vec<Fonte>> {
        let d = self.d;
        let mut l = Vec::new();
        for (indice, em) in self.lista(b"FONT")?.into_iter().enumerate() {
            // O cabeçalho cresceu com as versões: a lista de caracteres é a que aponta para logo depois dela.
            let quantas_em = [40, 44, 48, 52, 56, 60].iter().map(|n| em + n).find(|p| n32(d, *p).is_some_and(|n| n > 0 && n < 70_000 && n32(d, p + 4) == Some(p + 4 + n * 4)));
            let Some(quantas_em) = quantas_em else { continue };
            let mut letras = Vec::new();
            for i in 0..n32(d, quantas_em)? {
                let p = n32(d, quantas_em + 4 + i * 4)?;
                letras.push(Letra { c: n16(d, p)?, d: d.get(p..p + 16 + n16(d, p + 14)? * 4)?.to_vec() });
            }
            let nome = self.texto_em(n32(d, em + 4)?)?;
            let corte = regra!(r" *[(]| +-+ +").find(&nome).map_or(nome.len(), |m| m.start());
            l.push(Fonte { indice, nome: nome[..corte].into(), em, quantas_em, letras, area_em: n32(d, em + 28)? });
        }
        Some(l)
    }

    fn paginas(&self) -> Option<&Paginas> {
        self.paginas
            .get_or_init(|| {
                let fichas = self.lista(b"TXTR")?;
                let (de, t) = self.bloco(b"TXTR")?;
                let passo = if fichas.len() > 1 { fichas[1].checked_sub(fichas[0])? } else { 0 };
                if !(8..=64).contains(&passo) || fichas.iter().enumerate().any(|(i, em)| *em != fichas[0] + i * passo) {
                    return None;
                }
                let conteudo = |em: usize| em > de && em < de + t && self.d.get(em..).is_some_and(|c| [PNG, b"2zoq", b"fioq", b"DDS "].iter().any(|i| c.starts_with(i)));
                let campos: Vec<usize> = (0..passo / 4).map(|i| i * 4).filter(|c| fichas.iter().all(|em| n32(self.d, em + c).is_some_and(conteudo))).collect();
                (campos.len() == 1).then(|| Paginas { passo, campo: campos[0], fichas })
            })
            .as_ref()
    }

    /// Onde as letras de uma fonte podem estar desenhadas. Ferramentas de tradução às vezes erram a página por uma: quem chama
    /// confere pelo desenho qual é a certa.
    fn desenhos(&self, f: &Fonte) -> Option<Vec<Desenho>> {
        let c = |i: usize| n16(self.d, f.area_em + i * 2);
        let area = Area { x: c(0)?, y: c(1)?, largura: c(2)?, altura: c(3)? };
        // Recorte com bordas cortadas ou reduzido: as posições das letras não seriam as do recorte.
        if c(4)? != 0 || c(5)? != 0 || c(6)? != area.largura || c(7)? != area.altura {
            return Some(Vec::new());
        }
        let p = c(10)?;
        let mut l = Vec::new();
        for p in [Some(p), p.checked_sub(1), Some(p + 1)].into_iter().flatten() {
            if let Some(imagem) = self.pagina(p)?.filter(|i| area.x + area.largura <= i.largura && area.y + area.altura <= i.altura) {
                l.push(Desenho { imagem, area });
            }
        }
        Some(l)
    }

    fn pagina(&self, i: usize) -> Option<Option<Rc<Imagem>>> {
        if let Some(x) = self.imagens.borrow().get(&i) {
            return Some(x.clone());
        }
        let p = self.paginas()?;
        let imagem = p.fichas.get(i).and_then(|f| self.d.get(n32(self.d, f + p.campo)?..)).and_then(ler_png).map(Rc::new);
        self.imagens.borrow_mut().insert(i, imagem.clone());
        Some(imagem)
    }

    // ---- gravar ----

    /// O mesmo arquivo com outras frases e letras a mais. Quem guarda a posição antiga de uma frase (nomes de objetos, salas e
    /// variáveis) continua lendo a antiga; só o código passa a ver a nova.
    fn gravar(&self, mudancas: &[(usize, String)], fontes: &[Ampliada]) -> Option<Vec<u8>> {
        const ALINHAR: usize = 128;
        let d = self.d;
        let (s_de, s_tam) = self.bloco(b"STRG")?;
        let lugar = self.blocos.iter().position(|b| &b.0 == b"STRG")?;
        if self.blocos[lugar + 1..].iter().map(|b| b.0).collect::<Vec<_>>() != [*b"TXTR", *b"AUDO"] {
            return None;
        }
        let fim = s_de + s_tam;
        let mut cabeca = d.get(..fim)?.to_vec();
        let mut novos: Vec<u8> = vec![0; (4 - fim % 4) % 4];
        let juntar = |novos: &mut Vec<u8>, b: &[u8]| {
            let em = fim + novos.len();
            novos.extend(b);
            // Sempre começando num múltiplo de 4 do arquivo.
            novos.resize(novos.len() + (4 - (fim + novos.len()) % 4) % 4, 0);
            em
        };
        for (i, texto) in mudancas {
            let mut b = (texto.len() as u32).to_le_bytes().to_vec();
            b.extend(texto.as_bytes());
            b.push(0);
            let em = juntar(&mut novos, &b);
            por32(&mut cabeca, s_de + 4 + i * 4, em);
        }

        let p = self.paginas()?;
        let folha = if fontes.is_empty() { None } else { Some(desenhar_folha(fontes)?) };
        for (i, x) in folha.iter().flat_map(|f| f.fontes.iter()).enumerate() {
            let a = folha.as_ref()?.lugares[i];
            for (c, v) in [a.x, a.y, a.largura, a.altura, 0, 0, a.largura, a.altura, a.largura, a.altura, p.fichas.len()].into_iter().enumerate() {
                por16(&mut cabeca, x.fonte.area_em + c * 2, v);
            }
            let mut b = d.get(x.fonte.em..x.fonte.quantas_em)?.to_vec();
            let maior = n32(&b, 24)?.max(x.letras.last()?.c);
            por32(&mut b, 24, maior);
            let base = fim + novos.len();
            let mut tabela = vec![0u8; 4 + x.letras.len() * 4];
            por32(&mut tabela, 0, x.letras.len());
            let mut proximo = base + b.len() + tabela.len();
            let mut corpos = Vec::new();
            for (n, l) in x.letras.iter().enumerate() {
                por32(&mut tabela, 4 + n * 4, proximo);
                let mut c = l.d.clone();
                if let Some((px, py)) = x.pontos.get(&l.c) {
                    por16(&mut c, 2, *px);
                    por16(&mut c, 4, *py);
                }
                proximo += c.len();
                corpos.extend(c);
            }
            b.extend(tabela);
            b.extend(corpos);
            juntar(&mut novos, &b);
            por32(&mut cabeca, self.bloco(b"FONT")?.0 + 4 + x.fonte.indice * 4, base);
        }

        // Imagens e sons vêm depois: andam um múltiplo do alinhamento e continuam alinhados.
        let pagina = match &folha {
            Some(f) => Some(gravar_png(&f.imagem)?),
            None => None,
        };
        let ((t_de, t_tam), (a_de, a_tam)) = (self.bloco(b"TXTR")?, self.bloco(b"AUDO")?);
        let andar = novos.len().div_ceil(ALINHAR) * ALINHAR;
        novos.resize(andar, 0);
        por32(&mut cabeca, s_de - 4, s_tam + andar);

        // Um ponteiro e uma ficha a mais, em múltiplos do alinhamento para o conteúdo não desalinhar.
        let crescer = if pagina.is_some() { (p.passo + 4).div_ceil(ALINHAR) * ALINHAR } else { 0 };
        let t_novo = t_de + andar;
        let quantas = p.fichas.len() + pagina.is_some() as usize;
        let primeiro = p.fichas.iter().filter_map(|f| n32(d, f + p.campo)).min()?;
        let mut indice = vec![0u8; primeiro.checked_sub(t_de)? + crescer];
        por32(&mut indice, 0, quantas);
        let fim_da_lista = if pagina.is_some() { 4 + quantas * 4 } else { p.fichas[0].checked_sub(t_de)? };
        let conteudos = d.get(primeiro..t_de + t_tam)?;
        let novo_em = primeiro + andar + crescer + conteudos.len();
        let sobra = if pagina.is_some() { (ALINHAR - novo_em % ALINHAR) % ALINHAR } else { 0 };
        for i in 0..quantas {
            let em = fim_da_lista + i * p.passo;
            por32(&mut indice, 4 + i * 4, t_novo + em);
            let origem = p.fichas[i.min(p.fichas.len() - 1)];
            indice.get_mut(em..em + p.passo)?.copy_from_slice(d.get(origem..origem + p.passo)?);
            por32(&mut indice, em + p.campo, if i < p.fichas.len() { n32(d, origem + p.campo)? + andar + crescer } else { novo_em + sobra });
        }
        let pagina: Vec<u8> = pagina.map(|b| vec![0; sobra].into_iter().chain(b).collect()).unwrap_or_default();
        let antes = t_novo + indice.len() + conteudos.len() + pagina.len();
        let sons_andam = (antes + 8 - a_de).div_ceil(ALINHAR) * ALINHAR;
        let t_final = a_de + sons_andam - 8 - t_novo;
        let mut sons = d.get(a_de..a_de + a_tam)?.to_vec();
        for i in 0..n32(d, a_de)? {
            let v = n32(&sons, 4 + i * 4)? + sons_andam;
            por32(&mut sons, 4 + i * 4, v);
        }
        let mut s = cabeca;
        s.reserve(novos.len() + indice.len() + conteudos.len() + pagina.len() + sons.len() + 512);
        s.extend(novos);
        s.extend(b"TXTR");
        s.extend((t_final as u32).to_le_bytes());
        s.extend(indice);
        s.extend(conteudos);
        s.extend(pagina);
        s.resize(s.len() + (a_de + sons_andam - 8).checked_sub(antes)?, 0);
        s.extend(b"AUDO");
        s.extend((a_tam as u32).to_le_bytes());
        s.extend(sons);
        let t = s.len() - 8;
        por32(&mut s, 4, t);
        Some(s)
    }
}

/// Uma fonte que ganha caracteres.
struct Ampliada {
    fonte: Fonte,
    /// Onde a fonte está desenhada hoje.
    dela: Desenho,
    /// Caracteres a mais, com o desenho de cada um.
    novas: Vec<(Letra, Desenho)>,
}

struct Desenhada<'a> {
    fonte: &'a Fonte,
    letras: Vec<Letra>,
    pontos: HashMap<usize, (usize, usize)>,
}

struct Folha<'a> {
    fontes: Vec<Desenhada<'a>>,
    lugares: Vec<Area>,
    imagem: Imagem,
}

/// Uma página nova com as fontes inteiras e, embaixo de cada uma, os caracteres a mais.
fn desenhar_folha(fontes: &[Ampliada]) -> Option<Folha<'_>> {
    const LARGURA: usize = 2048;
    let (mut desenhadas, mut tamanhos) = (Vec::new(), Vec::new());
    for f in fontes {
        let largura = f.dela.area.largura.max(256);
        let mut pontos = HashMap::new();
        let (mut x, mut y, mut linha) = (1, f.dela.area.altura + 1, 0);
        for (l, d) in &f.novas {
            if x + d.area.largura + 1 > largura {
                (x, y, linha) = (1, y + linha + 1, 0);
            }
            pontos.insert(l.c, (x, y));
            x += d.area.largura + 1;
            linha = linha.max(d.area.altura);
        }
        let mut letras: Vec<Letra> = f.fonte.letras.iter().cloned().chain(f.novas.iter().map(|n| n.0.clone())).collect();
        letras.sort_by_key(|l| l.c);
        desenhadas.push(Desenhada { fonte: &f.fonte, letras, pontos });
        tamanhos.push((largura, y + linha + 1));
    }
    let (mut x, mut y, mut linha) = (0, 0, 0);
    let mut lugares = Vec::new();
    for (largura, altura) in tamanhos {
        if x + largura > LARGURA {
            (x, y, linha) = (0, y + linha, 0);
        }
        lugares.push(Area { x, y, largura, altura });
        x += largura;
        linha = linha.max(altura);
    }
    let altura = (y + linha).next_power_of_two();
    if altura > 4096 || lugares.iter().any(|l| l.largura > LARGURA) {
        return None;
    }
    let mut imagem = Imagem { largura: LARGURA, altura, pontos: vec![0; LARGURA * altura * 4] };
    for ((f, d), l) in fontes.iter().zip(&desenhadas).zip(&lugares) {
        copiar_area(&f.dela.imagem, f.dela.area, &mut imagem, l.x, l.y);
        for (letra, de) in &f.novas {
            let (px, py) = d.pontos[&letra.c];
            copiar_area(&de.imagem, de.area, &mut imagem, l.x + px, l.y + py);
        }
    }
    Some(Folha { fontes: desenhadas, lugares, imagem })
}

// ---- frases guardadas por nome ----

type Guardadas = (HashMap<String, usize>, Vec<String>);

/// nome → posição da frase, na rotina que guarda os textos do idioma original, e todas as rotinas desse tipo.
fn guardadas(a: &Arquivo) -> Option<(Guardadas, HashSet<String>)> {
    let (mut melhor, mut pontos, mut tabelas): (Guardadas, usize, HashSet<String>) = Default::default();
    for (nome, _, _) in &a.codigo {
        let mut textos: Guardadas = Default::default();
        let mut recentes: Vec<usize> = Vec::new();
        for i in a.instrucoes(nome)? {
            recentes.extend(i.frase);
            let Some((funcao, _)) = i.chama else {
                if i.que.starts_with('=') {
                    recentes.clear();
                }
                continue;
            };
            // Os valores são empurrados de trás para a frente: a frase vem antes do nome.
            if let [.., valor, chave] = recentes[..] {
                let k = a.frase(chave);
                if ["ds_map_add", "ds_map_set", "ds_map_replace"].contains(&&*funcao) && tem(regra!(r"^[A-Za-z][\w.-]{2,}$"), k) && textos.0.insert(k.into(), valor).is_none() {
                    textos.1.push(k.into());
                }
            }
            recentes.clear();
        }
        if textos.0.len() < 20 {
            continue;
        }
        tabelas.insert(nome.clone());
        // Com vários idiomas no jogo, o original é o que usa letras simples.
        let p = textos.0.values().filter(|i| a.frase(**i).is_ascii() && a.frase(**i).as_bytes().windows(2).any(|p| p[0].is_ascii_alphabetic() && p[1].is_ascii_alphabetic())).count();
        if p > pontos {
            (melhor, pontos) = (textos, p);
        }
    }
    Some((melhor, tabelas))
}

// ---- alinhar as rotinas ----

struct Lugar {
    /// Posição na lista de frases.
    indice: usize,
    texto: String,
    /// O que o código faz antes e depois, com e sem os números.
    em_volta: Vec<String>,
    perto: String,
    codigos: String,
    fim: String,
    tamanho: f64,
    comprimento: usize,
    palavras: HashSet<String>,
    numeros: String,
    e_frase: bool,
}

/// Marcas do próprio jogo no fim da frase ("/%%", "#"), que dizem a ele o que fazer em seguida.
fn fim_de(t: &str) -> &str {
    regra!(r#"[^\p{L}\p{N}\s.!?,:;"')\]]*$"#, "u").find(t).map_or("", |m| &t[m.range()])
}

/// As frases de uma rotina, na ordem, com o que há em volta.
fn lugares(a: &Arquivo, l: &[Instrucao], guardadas: &HashMap<String, usize>) -> Vec<Lugar> {
    // Buscar uma frase pelo nome dá no mesmo que ter a frase ali.
    let mut passos: Vec<(&str, Option<usize>)> = Vec::new();
    let mut i = 0;
    while i < l.len() {
        let x = &l[i];
        i += 1;
        // Conversões de tipo mudam conforme de onde a frase vem.
        if x.que == "7" {
            continue;
        }
        let Some(f) = x.frase else {
            passos.push((&x.que, None));
            continue;
        };
        let Some(pelo_nome) = guardadas.get(a.frase(f)) else {
            passos.push(("T", Some(f)));
            continue;
        };
        passos.push(("T", Some(*pelo_nome)));
        let depois = if l.get(i).is_some_and(|x| x.que == "7") { i + 1 } else { i };
        if l.get(depois).and_then(|x| x.chama.as_ref()).is_some_and(|c| c.1 == 1) {
            i = depois + 1;
        }
    }
    let mut saida = Vec::new();
    for (i, (_, indice)) in passos.iter().enumerate() {
        let Some(indice) = *indice else { continue };
        let em_volta: Vec<String> = passos[i.saturating_sub(3)..i].iter().chain(&passos[i + 1..passos.len().min(i + 4)]).map(|p| p.0.to_string()).collect();
        let t = a.frase(indice);
        saida.push(Lugar {
            indice,
            perto: em_volta.iter().map(|q| if q.starts_with("n:") { "n" } else { q }).collect::<Vec<_>>().join("|"),
            em_volta,
            codigos: trocar(regra!(r#"[\p{L}\p{N}\s.,!?'"-]+"#, "u"), t, ""),
            fim: fim_de(t).into(),
            tamanho: (t.encode_utf16().count() as f64 + 2.0).ln(),
            comprimento: t.encode_utf16().count(),
            palavras: regra!(r"\p{Lu}[\p{L}]{3,}|\d+", "u").find_iter(t).map(|m| t[m.range()].to_string()).collect(),
            numeros: regra!(r"\d+(?:\.\d+)*").find_iter(t).map(|m| &t[m.range()]).collect::<Vec<_>>().join(","),
            e_frase: e_frase(t),
            texto: t.into(),
        });
    }
    saida
}

/// O quanto duas frases parecem ser a mesma, uma em cada versão. Abaixo de zero, não são.
fn semelhanca(a: &Lugar, b: &Lugar) -> f64 {
    // Ao lado de uma frase, o código de sempre pode ter mudado só os números (posição na tela).
    let iguais = a.em_volta.iter().zip(&b.em_volta).filter(|(x, y)| x == y).count() as f64 / a.em_volta.len().max(1) as f64;
    let mut p = if iguais == 1.0 {
        2.0
    } else if a.perto == b.perto {
        1.0 + iguais / 2.0
    } else {
        -1.0
    };
    if a.texto == b.texto {
        return p + if a.comprimento > 3 { 4.0 } else { 1.0 };
    }
    // Uma frase não vira um nome interno, nem o contrário.
    if a.e_frase != b.e_frase {
        return -4.0;
    }
    let distancia = (a.tamanho - b.tamanho).abs();
    if distancia < 0.45 || a.comprimento.abs_diff(b.comprimento) <= 4 {
        p += 1.0;
    } else {
        // Bem mais longa: o jogo pode ter passado a montar a frase em pedaços.
        p -= if distancia < 0.8 { 0.6 } else { 2.5 };
    }
    if a.numeros != b.numeros && !a.numeros.is_empty() && !b.numeros.is_empty() {
        p -= 2.0;
    }
    if !a.fim.is_empty() || !b.fim.is_empty() {
        p += if a.fim == b.fim { 1.0 } else { -2.0 };
    }
    if !a.codigos.is_empty() || !b.codigos.is_empty() {
        p += if a.codigos == b.codigos { 1.0 } else { -0.3 };
    }
    p + a.palavras.intersection(&b.palavras).count().min(2) as f64
}

/// O melhor casamento em ordem entre as frases de duas rotinas.
fn casar(a: &[Lugar], b: &[Lugar]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 || n * m > 60_000_000 {
        return Vec::new();
    }
    let l = m + 1;
    let (mut antes, mut agora) = (vec![0f32; l], vec![0f32; l]);
    let mut passos = vec![0u8; (n + 1) * l];
    for i in 1..=n {
        agora[0] = 0.0;
        for j in 1..=m {
            let p = semelhanca(&a[i - 1], &b[j - 1]);
            let junto = antes[j - 1] as f64 + p;
            let (cima, lado) = (antes[j] as f64, agora[j - 1] as f64);
            let casa = p >= 1.0 && junto >= cima && junto >= lado;
            agora[j] = if casa { junto } else { cima.max(lado) } as f32;
            passos[i * l + j] = if casa { 1 } else if cima >= lado { 2 } else { 3 };
        }
        std::mem::swap(&mut antes, &mut agora);
    }
    let (mut pares, mut i, mut j) = (Vec::new(), n, m);
    while i > 0 && j > 0 {
        match passos[i * l + j] {
            1 => {
                i -= 1;
                j -= 1;
                pares.push((i, j));
            }
            2 => i -= 1,
            _ => j -= 1,
        }
    }
    pares.reverse();
    pares
}

/// Colisões têm no nome o número do outro objeto, que muda quando o jogo ganha objetos.
fn familia(nome: &str) -> Option<&str> {
    super::regras::grupo(regra!(r"^(.+_Collision_)\d+$"), nome, 1)
}

// ---- letras acentuadas ----

type Letras<'a> = HashMap<usize, &'a [u8]>;

fn letras_de(f: &Fonte) -> Letras<'_> {
    f.letras.iter().map(|l| (l.c, &l.d[..])).collect()
}

/// O desenho de uma letra dentro do desenho da fonte. Nada: fica fora dele.
fn letra_em(d: &Desenho, letra: &[u8]) -> Option<Desenho> {
    let v = |i| n16(letra, i);
    let (x, y, largura, altura) = (v(2)?, v(4)?, v(6)?, v(8)?);
    (x + largura <= d.area.largura && y + altura <= d.area.altura).then(|| Desenho { imagem: d.imagem.clone(), area: Area { x: d.area.x + x, y: d.area.y + y, largura, altura } })
}

/// Parte dos pontos iguais, contando só os que alguma das duas letras pinta. `abaixo`: linhas a mais no topo de b.
fn mesma_tinta(a: &Desenho, b: &Desenho, abaixo: i32) -> Option<f64> {
    let tinta = |d: &Desenho, x: usize, y: i32| x < d.area.largura && y >= 0 && (y as usize) < d.area.altura && d.imagem.pontos[((d.area.y + y as usize) * d.imagem.largura + d.area.x + x) * 4 + 3] > 127;
    let (mut pintados, mut iguais) = (0, 0);
    for y in 0..a.area.altura.max(b.area.altura) as i32 {
        for x in 0..a.area.largura.max(b.area.largura) {
            let (um, dois) = (tinta(a, x, y), tinta(b, x, y + abaixo));
            pintados += (um || dois) as usize;
            iguais += (um && dois) as usize;
        }
    }
    (pintados > 0).then(|| iguais as f64 / pintados as f64)
}

/// De 0 a 1: o quanto as letras sem acento das duas fontes são o mesmo desenho.
fn mesma_fonte(a: &Letras, da: &Desenho, b: &Letras, db: &Desenho, abaixo: i32) -> f64 {
    let (mut n, mut soma) = (0, 0.0);
    for c in 33..127 {
        let (Some(um), Some(dois)) = (a.get(&c), b.get(&c)) else { continue };
        let p = match (letra_em(da, um), letra_em(db, dois)) {
            (Some(x), Some(y)) => mesma_tinta(&x, &y, abaixo),
            _ => Some(0.0),
        };
        if let Some(p) = p {
            n += 1;
            soma += p;
        }
    }
    if n >= 40 { soma / n as f64 } else { 0.0 }
}

/// As fontes do jogo que ganham os caracteres que faltam, copiados da mesma fonte na tradução.
fn ampliar(jogo: &Arquivo, outro: &Arquivo, precisa: &[usize]) -> Option<Vec<Ampliada>> {
    let fontes = outro.fontes()?;
    let mut candidatas = Vec::new();
    for f in fontes.iter().filter(|f| f.letras.iter().any(|l| precisa.contains(&l.c))) {
        for d in outro.desenhos(f)? {
            candidatas.push((d, letras_de(f), &f.nome));
        }
    }
    let mut saida = Vec::new();
    for fonte in jogo.fontes()? {
        let letras = letras_de(&fonte);
        let faltam: Vec<usize> = precisa.iter().copied().filter(|c| !letras.contains_key(c)).collect();
        let desenho = jogo.desenhos(&fonte)?.into_iter().next();
        let Some(desenho) = desenho.filter(|_| letras.contains_key(&65) && !faltam.is_empty()) else { continue };
        let mut melhor: Option<(f64, usize, i32)> = None;
        for (i, (d, l, _)) in candidatas.iter().enumerate() {
            for abaixo in [0, 1, -1, 2, -2, 3, -3] {
                let p = mesma_fonte(&letras, &desenho, l, d, abaixo);
                if melhor.is_none_or(|m| p > m.0) {
                    melhor = Some((p, i, abaixo));
                }
            }
        }
        let Some((p, i, abaixo)) = melhor else { continue };
        let (d, l, nome) = &candidatas[i];
        // Com o mesmo nome, aceita a letra refeita num tamanho um pouco diferente.
        if p < if **nome == fonte.nome { 0.6 } else { 0.8 } {
            continue;
        }
        let novas: Vec<(Letra, Desenho)> = faltam.iter().filter_map(|c| l.get(c).and_then(|b| Some(letra_nova(*c, b, letra_em(d, b)?, abaixo)))).collect();
        drop(letras);
        if !novas.is_empty() {
            saida.push(Ampliada { fonte, dela: desenho, novas });
        }
    }
    Some(saida)
}

/// A letra na altura da fonte do jogo, sem os ajustes entre pares de letras, que são da outra fonte.
fn letra_nova(c: usize, original: &[u8], mut d: Desenho, abaixo: i32) -> (Letra, Desenho) {
    // Só tira linhas do topo; para descer uma letra seria preciso inventar linhas.
    let corte = (abaixo.min(d.area.altura as i32 - 1)).max(0) as usize;
    d.area.y += corte;
    d.area.altura -= corte;
    let mut b = original[..16].to_vec();
    por16(&mut b, 8, d.area.altura);
    por16(&mut b, 14, 0);
    (Letra { c, d: b }, d)
}

/// "ação" → "acao": para um jogo cujas fontes não têm acento e não puderam ganhar.
fn sem_acento(t: &str) -> String {
    decompor(t)
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'ª' => 'a',
            'º' => 'o',
            c => c,
        })
        .collect()
}

/// Frase que aparece na tela, e não nome de arquivo, de variável ou de configuração.
fn e_falada(t: &str) -> bool {
    e_frase(t) && (tem(regra!(r"\S\s+\S"), t) || tem(regra!(r"^\W*\p{Lu}", "u"), t))
}

/// Nada: não é do GameMaker, ou é de uma versão que não sabemos ler.
pub fn adaptar(do_jogo: &[u8], da_traducao: &[u8], parou: &dyn Fn() -> bool) -> Result<Option<Adaptado>, Falha> {
    let (Some(jogo), Some(outro)) = (Arquivo::abrir(do_jogo), Arquivo::abrir(da_traducao)) else { return Ok(None) };
    let (Some((g_jogo, tabelas)), Some((g_outro, _))) = (guardadas(&jogo), guardadas(&outro)) else { return Ok(None) };
    // Frase do jogo → traduções encontradas para ela e quantas vezes, na ordem em que apareceram.
    let mut votos: HashMap<usize, Vec<(String, usize)>> = HashMap::new();
    let mut votar = |i: usize, t: &str| {
        let v = votos.entry(i).or_default();
        match v.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 += 1,
            None => v.push((t.into(), 1)),
        }
    };
    let (mut frases, mut ja): (Vec<usize>, HashSet<usize>) = Default::default();
    let mut anotar = |i: usize| {
        if ja.insert(i) {
            frases.push(i);
        }
    };
    for nome in &g_jogo.1 {
        let i = g_jogo.0[nome];
        anotar(i);
        if let Some(j) = g_outro.0.get(nome) {
            votar(i, outro.frase(*j));
        }
    }
    let mut familias: HashMap<&str, Vec<&str>> = HashMap::new();
    for (nome, _, _) in &outro.codigo {
        if let Some(f) = familia(nome) {
            familias.entry(f).or_default().push(nome);
        }
    }
    for (vez, (nome, _, _)) in jogo.codigo.iter().enumerate() {
        if vez % 50 == 0 && parou() {
            return Err(Falha::Cancelada);
        }
        if tabelas.contains(nome) {
            continue;
        }
        let Some(l) = jogo.instrucoes(nome) else { return Ok(None) };
        let aqui = lugares(&jogo, &l, &g_jogo.0);
        aqui.iter().for_each(|l| anotar(l.indice));
        if aqui.is_empty() {
            continue;
        }
        // As rotinas da tradução que podem ser esta: a de mesmo nome ou as que só mudaram de número.
        let possiveis: Vec<&str> = match familia(nome) {
            Some(f) => familias.get(f).cloned().unwrap_or_default(),
            None => outro.onde.contains_key(nome).then_some(nome.as_str()).into_iter().collect(),
        };
        let mut melhor: Option<Vec<(usize, String)>> = None;
        for p in possiveis {
            let Some(l) = outro.instrucoes(p) else { return Ok(None) };
            let la = lugares(&outro, &l, &g_outro.0);
            let pares = casar(&aqui, &la);
            if melhor.as_ref().is_none_or(|m| pares.len() > m.len()) {
                melhor = Some(pares.into_iter().map(|(a, b)| (aqui[a].indice, la[b].texto.clone())).collect());
            }
        }
        for (i, t) in melhor.unwrap_or_default() {
            votar(i, &t);
        }
    }

    let mut mudancas: Vec<(usize, String)> = Vec::new();
    let (mut feitas, mut total, mut faltam) = (0, 0, 0);
    for i in frases {
        let original = jogo.frase(i);
        if !e_falada(original) {
            continue;
        }
        total += 1;
        let Some(v) = votos.get(&i) else {
            faltam += 1;
            continue;
        };
        let mais = v.iter().map(|x| x.1).max().unwrap_or(0);
        let traduzida = &v.iter().find(|x| x.1 == mais).unwrap().0;
        if traduzida == original {
            feitas += 1;
        } else if fim_de(original) == fim_de(traduzida) && mesmos_codigos(original, traduzida) {
            mudancas.push((i, traduzida.clone()));
            feitas += 1;
        }
    }

    let mut precisa: Vec<usize> = Vec::new();
    for c in mudancas.iter().flat_map(|m| m.1.chars()).map(|c| c as usize).filter(|c| *c > 126) {
        if !precisa.contains(&c) {
            precisa.push(c);
        }
    }
    let gravar = || -> Option<(Vec<u8>, Vec<(usize, String)>)> {
        let fontes = ampliar(&jogo, &outro, &precisa)?;
        let ja_tem = jogo.fontes()?.iter().all(|f| precisa.iter().all(|c| f.letras.iter().any(|l| l.c == *c)));
        let finais: Vec<(usize, String)> = if fontes.is_empty() && !ja_tem { mudancas.iter().map(|(i, t)| (*i, sem_acento(t))).collect() } else { mudancas.clone() };
        Some((jogo.gravar(&finais, &fontes)?, finais))
    };
    let Some((d, finais)) = gravar() else { return Ok(None) };
    // Relê o que gravou: cada frase precisa estar onde o jogo vai procurar.
    let certo = Arquivo::abrir(&d).is_some_and(|g| {
        let novas: HashMap<usize, &String> = finais.iter().map(|(i, t)| (*i, t)).collect();
        g.frases.len() == jogo.frases.len() && jogo.frases.iter().enumerate().all(|(i, t)| g.frases[i] == **novas.get(&i).unwrap_or(&t))
    });
    Ok(certo.then_some(Adaptado { d, feitas, total, faltam }))
}

#[cfg(test)]
pub fn conferir_iguais(a: &[u8], b: &[u8]) {
    let (x, y) = (Arquivo::abrir(a).unwrap(), Arquivo::abrir(b).unwrap());
    assert_eq!(x.frases, y.frases);
    for (nome, _, _) in &x.codigo {
        let ver = |a: &Arquivo| a.instrucoes(nome).unwrap().iter().map(|i| (i.que.clone(), i.frase, i.chama.clone())).collect::<Vec<_>>();
        assert_eq!(ver(&x), ver(&y));
    }
    let letras = |a: &Arquivo| {
        a.fontes()
            .unwrap()
            .iter()
            .map(|f| {
                let d = a.desenhos(f).unwrap().remove(0);
                let desenhadas: Vec<Vec<u8>> = f
                    .letras
                    .iter()
                    .map(|l| {
                        let d = letra_em(&d, &l.d).unwrap();
                        (0..d.area.altura).flat_map(|y| d.imagem.pontos[((d.area.y + y) * d.imagem.largura + d.area.x) * 4..][..d.area.largura * 4].to_vec()).collect()
                    })
                    .collect();
                (f.nome.clone(), f.letras.iter().map(|l| (l.c, l.d.clone())).collect::<Vec<_>>(), desenhadas)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(letras(&x), letras(&y));
    assert_eq!(a[a.len() - 5..], b[b.len() - 5..]);
    assert_eq!(n32(a, 4), Some(a.len() - 8));
    // Fora do tamanho da página nova, os dois arquivos são o mesmo.
    let ate = x.bloco(b"TXTR").unwrap().0 - 4;
    assert_eq!(a[8..ate], b[8..ate]);
}
