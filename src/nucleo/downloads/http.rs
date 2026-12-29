//! Baixa um arquivo (ou uma lista deles) por um link direto, continuando de onde parou.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use regex::Regex;

use crate::motor::registrar;
use crate::nucleo::rede;

const NAVEGADOR: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:144.0) Gecko/20100101 Firefox/144.0";
const TENTATIVAS: u32 = 10;
/// Sem chegar nada por este tempo, a conexão é refeita.
const PARADO: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default)]
pub struct Parte {
    pub url: String,
    pub nome: Option<String>,
    pub cabecalhos: Vec<(String, String)>,
    pub tamanho: Option<u64>,
    /// O endereço ainda precisa ser liberado pelo serviço (listas do AllDebrid).
    pub trancado: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fase {
    Baixando,
    Pronto,
    Falhou,
}

#[derive(Clone, Debug)]
pub struct Situacao {
    pub fase: Fase,
    /// O arquivo de agora, a partir da pasta do download.
    pub nome: String,
    pub baixados: u64,
    pub total: u64,
    pub velocidade: f64,
    /// (prontos, todos), quando são vários arquivos.
    pub arquivos: Option<(usize, usize)>,
    pub erro: Option<String>,
}

pub struct Baixada {
    pasta: PathBuf,
    parar: AtomicBool,
    baixados: AtomicU64,
    situacao: Mutex<Situacao>,
    ritmo: Mutex<(Instant, u64)>,
    acabou: AtomicBool,
}

enum Fim {
    Pronto,
    Parou,
    /// Tentar de novo resolve.
    Conexao(String),
    /// O endereço não vale mais: só com outro.
    Endereco(String),
    Fatal(String),
}

/// Um nome vindo da internet nunca sai da pasta do download.
fn nome_seguro(nome: &str) -> Option<String> {
    let base = nome.rsplit(['/', '\\']).next().unwrap_or("");
    let limpo: String = base.chars().map(|c| if "<>:\"|?*".contains(c) { '_' } else { c }).filter(|c| !c.is_control()).collect();
    Some(limpo.trim().to_string()).filter(|n| !n.is_empty() && n != "." && n != "..")
}

pub fn caminho_seguro(nome: &str) -> Option<String> {
    let partes: Vec<String> = nome.split(['/', '\\']).filter_map(nome_seguro).collect();
    Some(partes.join("/")).filter(|n| !n.is_empty())
}

/// Onde está um download de vários arquivos: a pasta deles, ou o arquivo por onde a extração começa.
fn nome_do_conjunto(partes: &[Parte]) -> Option<String> {
    let nomes: Vec<&str> = partes.iter().filter_map(|p| p.nome.as_deref()).collect();
    let pasta = nomes.first()?.split_once('/').map(|(p, _)| p);
    match pasta {
        Some(p) if nomes.iter().all(|n| n.split_once('/').is_some_and(|(x, _)| x == p)) => Some(p.into()),
        _ => nomes.iter().find(|n| super::extrair::primeiro_pedaco(n)).or(nomes.first()).map(|n| n.to_string()),
    }
}

/// O nome que o endereço traz: depois de "#", ou no fim do caminho.
pub fn nome_do_endereco(url: &str) -> Option<String> {
    let (sem, depois) = url.split_once('#').unwrap_or((url, ""));
    if depois.contains('.') && !depois.starts_with("http") {
        return nome_seguro(&percent_decode_str(depois).decode_utf8_lossy());
    }
    let caminho = sem.split('?').next()?.split_once("://")?.1.split_once('/')?.1;
    let nome = percent_decode_str(caminho.rsplit('/').next()?).decode_utf8_lossy().into_owned();
    if nome.contains('.') { nome_seguro(&nome) } else { None }
}

fn nome_do_cabecalho(texto: &str) -> Option<String> {
    static NOVO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)filename\*\s*=\s*([^;]+)"#).unwrap());
    static ANTIGO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)filename\s*=\s*("[^"]*"|[^;]+)"#).unwrap());
    let tirar = |t: &str| {
        let t = t.trim().trim_matches(['"', '\'']);
        nome_seguro(&percent_decode_str(t).decode_utf8().map_or_else(|_| t.to_string(), |d| d.into_owned()))
    };
    NOVO.captures(texto).and_then(|c| tirar(c[1].split_once("''").map_or(&c[1], |(_, n)| n))).or_else(|| ANTIGO.captures(texto).and_then(|c| tirar(&c[1])))
}

/// "bytes 5-9/100" ou "bytes */100" → 100
fn total_da_faixa(texto: &str) -> Option<u64> {
    texto.rsplit_once('/')?.1.trim().parse().ok()
}

fn sem_espaco(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded | std::io::ErrorKind::FileTooLarge)
}

impl Baixada {
    /// `outro_link`: pede um endereço novo quando o de agora deixa de valer. `liberar`: destranca um endereço da lista.
    pub fn comecar(
        pasta: PathBuf,
        partes: Vec<Parte>,
        outro_link: impl Fn() -> Result<Vec<Parte>, String> + Send + 'static,
        liberar: impl Fn(&str) -> Result<String, String> + Send + 'static,
    ) -> Arc<Baixada> {
        let varios = (partes.len() > 1).then_some((0, partes.len()));
        let total = partes.iter().map(|p| p.tamanho).sum::<Option<u64>>().unwrap_or(0);
        let nome = partes.first().and_then(|p| p.nome.clone()).unwrap_or_default();
        let nova = Arc::new(Baixada {
            pasta,
            parar: AtomicBool::new(false),
            baixados: AtomicU64::new(0),
            situacao: Mutex::new(Situacao { fase: Fase::Baixando, nome, baixados: 0, total, velocidade: 0.0, arquivos: varios, erro: None }),
            ritmo: Mutex::new((Instant::now(), 0)),
            acabou: AtomicBool::new(false),
        });
        let b = nova.clone();
        let conjunto = if partes.len() > 1 { nome_do_conjunto(&partes) } else { None };
        std::thread::spawn(move || {
            let r = b.tudo(partes, outro_link, liberar);
            let mut s = b.situacao.lock().unwrap();
            match r {
                Ok(true) => {
                    (s.fase, s.velocidade) = (Fase::Pronto, 0.0);
                    if let Some(nome) = conjunto {
                        s.nome = nome;
                    }
                }
                Ok(false) => {}
                Err(e) => {
                    registrar(&format!("download parou: {e}"));
                    (s.fase, s.erro) = (Fase::Falhou, Some(e));
                }
            }
            drop(s);
            b.acabou.store(true, Ordering::SeqCst);
        });
        nova
    }

    pub fn situacao(&self) -> Situacao {
        let mut s = self.situacao.lock().unwrap();
        s.baixados = self.baixados.load(Ordering::Relaxed);
        let mut ritmo = self.ritmo.lock().unwrap();
        let passou = ritmo.0.elapsed().as_secs_f64();
        if passou >= 1.0 && s.fase == Fase::Baixando {
            let agora = s.baixados.saturating_sub(ritmo.1) as f64 / passou;
            // Suaviza: um segundo mais lento não faz o tempo restante pular.
            s.velocidade = if s.velocidade == 0.0 { agora } else { s.velocidade * 0.6 + agora * 0.4 };
            *ritmo = (Instant::now(), s.baixados);
        }
        s.clone()
    }

    /// Para e espera o arquivo ser solto.
    pub fn parar(&self) {
        self.parar.store(true, Ordering::SeqCst);
        let inicio = Instant::now();
        while !self.acabou.load(Ordering::SeqCst) && inicio.elapsed() < PARADO + Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn apagar_pela_metade(&self) {
        let s = self.situacao.lock().unwrap();
        if s.fase != Fase::Pronto && !s.nome.is_empty() {
            let _ = std::fs::remove_file(self.pasta.join(&s.nome));
        }
    }

    fn parado(&self) -> bool {
        self.parar.load(Ordering::SeqCst)
    }

    fn dormir(&self, tempo: Duration) {
        let inicio = Instant::now();
        while inicio.elapsed() < tempo && !self.parado() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Ok(false): foi pausado.
    fn tudo(&self, mut partes: Vec<Parte>, outro_link: impl Fn() -> Result<Vec<Parte>, String>, liberar: impl Fn(&str) -> Result<String, String>) -> Result<bool, String> {
        let mut i = 0;
        let mut antes = 0;
        while i < partes.len() {
            let mut parte = partes[i].clone();
            let (mut tentativas, mut trocas) = (0, 0);
            loop {
                if self.parado() {
                    return Ok(false);
                }
                if parte.trancado {
                    parte.url = liberar(&parte.url)?;
                    parte.trancado = false;
                }
                let comecou = self.baixados.load(Ordering::Relaxed);
                let fim = self.uma_vez(&mut parte, antes, partes.len() == 1);
                // Se andou, o problema não é do endereço: as tentativas recomeçam.
                if self.baixados.load(Ordering::Relaxed) > comecou + 1024 * 1024 {
                    (tentativas, trocas) = (0, 0);
                }
                match fim {
                    Fim::Pronto => break,
                    Fim::Parou => return Ok(false),
                    Fim::Fatal(e) => return Err(e),
                    Fim::Endereco(e) => {
                        trocas += 1;
                        if trocas > 2 {
                            return Err(e);
                        }
                        registrar(&format!("o endereço do download deixou de valer ({e}); pedindo outro"));
                        self.dormir(Duration::from_secs(2));
                        let nome = parte.nome.clone();
                        partes = outro_link()?;
                        parte = partes.get(i).cloned().ok_or(e)?;
                        parte.nome = nome.or(parte.nome);
                    }
                    Fim::Conexao(e) => {
                        tentativas += 1;
                        // Sem internet não é culpa do link: espera a conexão voltar.
                        if !rede::conferir() {
                            tentativas -= 1;
                            self.dormir(Duration::from_secs(5));
                            continue;
                        }
                        if tentativas > TENTATIVAS {
                            return Err(e);
                        }
                        self.dormir(Duration::from_millis((1000u64 << (tentativas - 1).min(4)).min(15_000)));
                    }
                }
            }
            antes = self.baixados.load(Ordering::Relaxed);
            i += 1;
            if let Some(a) = self.situacao.lock().unwrap().arquivos.as_mut() {
                a.0 = i;
            }
        }
        Ok(true)
    }

    fn uma_vez(&self, parte: &mut Parte, antes: u64, sozinha: bool) -> Fim {
        let nome = parte.nome.clone().or_else(|| nome_do_endereco(&parte.url)).unwrap_or_else(|| "download".into());
        let mut arquivo = self.pasta.join(&nome);
        self.situacao.lock().unwrap().nome = nome.clone();
        if let Err(e) = std::fs::create_dir_all(arquivo.parent().unwrap_or(&self.pasta)) {
            return Fim::Fatal(format!("não foi possível gravar na pasta: {e}"));
        }
        let mut ja = std::fs::metadata(&arquivo).map_or(0, |m| m.len());
        self.baixados.store(antes + ja, Ordering::Relaxed);
        *self.ritmo.lock().unwrap() = (Instant::now(), antes + ja);

        let pedido = crate::nucleo::rede::agente().get(&*rede::endereco(&parte.url));
        let mut pedido = pedido.config().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(60))).timeout_per_read(Some(PARADO)).build();
        // Comprimido, o tamanho anunciado não seria o do arquivo.
        pedido = pedido.header("Accept-Encoding", "identity");
        if !parte.cabecalhos.iter().any(|(c, _)| c.eq_ignore_ascii_case("user-agent")) {
            pedido = pedido.header("User-Agent", NAVEGADOR);
        }
        for (c, v) in &parte.cabecalhos {
            pedido = pedido.header(c, v);
        }
        if ja > 0 {
            pedido = pedido.header("Range", format!("bytes={ja}-"));
        }
        let resposta = match pedido.call() {
            Ok(r) => r,
            Err(e) => return Fim::Conexao(e.to_string()),
        };
        let cabecalho = |c: &str| resposta.headers().get(c).and_then(|v| std::str::from_utf8(v.as_bytes()).ok()).unwrap_or("").to_string();
        let estado = resposta.status().as_u16();
        if estado == 416 && ja > 0 {
            // Já estava inteiro.
            return match total_da_faixa(&cabecalho("content-range")) {
                Some(total) if total == ja => {
                    self.anotar_total(total, sozinha);
                    Fim::Pronto
                }
                _ => Fim::Fatal("o arquivo no site mudou desde que o download começou. Cancele e baixe de novo.".into()),
            };
        }
        match estado {
            200..=299 => {}
            401 | 403 | 404 | 410 => return Fim::Endereco(format!("o site respondeu {estado}")),
            408 | 429 | 500..=599 => return Fim::Conexao(format!("o site respondeu {estado}")),
            _ => return Fim::Fatal(format!("o site respondeu {estado}")),
        }
        let tipo = cabecalho("content-type").to_lowercase();
        if tipo.contains("text/html") || tipo.contains("application/xhtml") {
            return Fim::Endereco("o site devolveu uma página em vez do arquivo".into());
        }
        // O site não sabe continuar: é preciso começar de novo, ou o arquivo sairia repetido.
        if ja > 0 && estado != 206 {
            ja = 0;
            self.baixados.store(antes, Ordering::Relaxed);
            *self.ritmo.lock().unwrap() = (Instant::now(), antes);
        }
        let total = total_da_faixa(&cabecalho("content-range")).or_else(|| cabecalho("content-length").parse::<u64>().ok().map(|n| n + ja));
        if let Some(t) = total {
            self.anotar_total(t, sozinha);
        }
        if ja == 0 && sozinha {
            if let Some(certo) = nome_do_cabecalho(&cabecalho("content-disposition")) {
                arquivo = self.pasta.join(&certo);
                self.situacao.lock().unwrap().nome = certo.clone();
                parte.nome = Some(certo);
            }
        }
        // Nas próximas tentativas, o mesmo arquivo.
        parte.nome.get_or_insert(nome);
        let aberto = if ja > 0 { OpenOptions::new().append(true).open(&arquivo) } else { File::create(&arquivo) };
        let mut destino = match aberto {
            Ok(a) => a,
            Err(e) => return Fim::Fatal(format!("não foi possível gravar o arquivo: {e}")),
        };
        let mut leitor = resposta.into_body().into_reader();
        let mut bytes = vec![0u8; 256 * 1024];
        let mut janela = (Instant::now(), 0u64);
        let mut feitos = ja;
        loop {
            if self.parado() {
                return Fim::Parou;
            }
            let n = match leitor.read(&mut bytes) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Fim::Conexao(e.to_string()),
            };
            if let Err(e) = destino.write_all(&bytes[..n]) {
                return Fim::Fatal(if sem_espaco(&e) { "acabou o espaço no disco".into() } else { format!("não foi possível gravar o arquivo: {e}") });
            }
            feitos += n as u64;
            self.baixados.fetch_add(n as u64, Ordering::Relaxed);
            if let Some(limite) = super::limite_de_velocidade() {
                janela.1 += n as u64;
                let devia = Duration::from_secs_f64(janela.1 as f64 / limite as f64);
                if devia > janela.0.elapsed() {
                    self.dormir(devia - janela.0.elapsed());
                }
                if janela.0.elapsed() > Duration::from_secs(2) {
                    janela = (Instant::now(), 0);
                }
            }
        }
        match total {
            Some(t) if feitos < t => Fim::Conexao("a conexão terminou antes do arquivo".into()),
            _ => Fim::Pronto,
        }
    }

    fn anotar_total(&self, total: u64, sozinha: bool) {
        if sozinha {
            self.situacao.lock().unwrap().total = total;
        }
    }
}

pub fn tamanho_da_pasta(caminho: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(caminho) else { return 0 };
    if !m.is_dir() {
        return m.len();
    }
    std::fs::read_dir(caminho).into_iter().flatten().flatten().map(|e| tamanho_da_pasta(&e.path())).sum()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn nomes() {
        assert_eq!(nome_do_endereco("https://a.b/c/Jogo%20Bom.part1.rar?x=1").as_deref(), Some("Jogo Bom.part1.rar"));
        assert_eq!(nome_do_endereco("https://a.b/abc#Jogo.rar").as_deref(), Some("Jogo.rar"));
        assert_eq!(nome_do_endereco("https://a.b/abc"), None);
        assert_eq!(nome_do_cabecalho("attachment; filename=\"a;b.zip\"").as_deref(), Some("a;b.zip"));
        assert_eq!(nome_do_cabecalho("attachment; filename=\"x\"; filename*=UTF-8''a%C3%A7o.zip").as_deref(), Some("aço.zip"));
        assert_eq!(nome_do_cabecalho("attachment; filename=\"../../fora.sh\"").as_deref(), Some("fora.sh"));
        let lista = |nomes: &[&str]| nome_do_conjunto(&nomes.iter().map(|n| Parte { nome: Some(n.to_string()), ..Default::default() }).collect::<Vec<_>>());
        assert_eq!(lista(&["Jogo/a.bin", "Jogo/b/c.bin"]).as_deref(), Some("Jogo"));
        assert_eq!(lista(&["leia.txt", "J.part2.rar", "J.part1.rar"]).as_deref(), Some("J.part1.rar"));
        assert_eq!(caminho_seguro("a/../../b\\c.rar").as_deref(), Some("a/b/c.rar"));
    }

    /// Um site que responde na ordem: cada item é (cabeçalhos, corpo) e recebe o pedido.
    fn site(respostas: Vec<Box<dyn Fn(&str) -> Vec<u8> + Send>>) -> String {
        let porta = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = format!("http://{}/Jogo.rar", porta.local_addr().unwrap());
        std::thread::spawn(move || {
            for r in respostas {
                let (mut c, _) = porta.accept().unwrap();
                let mut dados = [0u8; 4096];
                let n = c.read(&mut dados).unwrap();
                let _ = c.write_all(&r(&String::from_utf8_lossy(&dados[..n]).to_lowercase()));
            }
        });
        endereco
    }
    fn esperar(b: &Baixada) -> Situacao {
        for _ in 0..400 {
            if b.acabou.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        b.situacao()
    }

    #[test]
    fn continua_troca_o_link_e_termina() {
        let pasta = std::env::temp_dir().join(format!("medusa-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let url = site(vec![
            // Link vencido.
            Box::new(|_| b"HTTP/1.1 403 Nao\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()),
            // Corta no meio.
            Box::new(|p| {
                assert!(!p.contains("range:"));
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nContent-Disposition: attachment; filename=\"Certo.rar\"\r\nConnection: close\r\n\r\n01234".to_vec()
            }),
            Box::new(|p| {
                assert!(p.contains("range: bytes=5-"), "{p}");
                b"HTTP/1.1 206 Parte\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nConnection: close\r\n\r\n56789".to_vec()
            }),
        ]);
        let parte = Parte { url, ..Default::default() };
        let outra = parte.clone();
        crate::nucleo::rede::fingir_conectado();
        let b = Baixada::comecar(pasta.clone(), vec![parte], move || Ok(vec![outra.clone()]), |u| Ok(u.into()));
        let s = esperar(&b);
        assert_eq!((s.fase, s.nome.as_str(), s.baixados, s.total), (Fase::Pronto, "Certo.rar", 10, 10), "{s:?}");
        assert_eq!(std::fs::read(pasta.join("Certo.rar")).unwrap(), b"0123456789");
        let _ = std::fs::remove_dir_all(pasta);
    }

    #[test]
    fn site_que_nao_continua_recomeca() {
        let pasta = std::env::temp_dir().join(format!("medusa-http2-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("Jogo.rar"), "velho").unwrap();
        let url = site(vec![Box::new(|_| b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnovo".to_vec())]);
        let b = Baixada::comecar(pasta.clone(), vec![Parte { url, ..Default::default() }], || Err("x".into()), |u| Ok(u.into()));
        assert_eq!(esperar(&b).fase, Fase::Pronto);
        assert_eq!(std::fs::read(pasta.join("Jogo.rar")).unwrap(), b"novo");
        let _ = std::fs::remove_dir_all(pasta);
    }
}
