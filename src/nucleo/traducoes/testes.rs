//! As mesmas respostas da Medusa original (testes/dados/traducoes/casos.jsonl.gz, gravadas dela), e a troca de arquivos com volta.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::combina::{self, Fatos};
use super::pacote::{self, Item, Tipo};
use super::troca::{self, GUARDADOS};
use super::versao::Comparacao;
use super::{adaptar, fatos, fluxo, frases, gamemaker, ja, nsis, roteiro, site, variantes, Falha};

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn base64(t: &str) -> Vec<u8> {
    let n = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    } as u32;
    let (mut s, mut v, mut b) = (Vec::new(), 0u32, 0);
    for c in t.bytes().filter(|c| *c != b'=') {
        v = v << 6 | n(c);
        b += 6;
        if b >= 8 {
            b -= 8;
            s.push((v >> b) as u8);
        }
    }
    s
}

fn bytes(v: &Value) -> Vec<u8> {
    base64(t(&v["b64"]))
}

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("medusa-trad-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn por(p: &Path, d: impl AsRef<[u8]>) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, d).unwrap();
}

fn casos() -> Vec<Value> {
    let f = std::fs::File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/traducoes/casos.jsonl.gz")).unwrap();
    let mut s = String::new();
    flate2::read::GzDecoder::new(f).read_to_string(&mut s).unwrap();
    s.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn itens_de(v: &Value) -> Vec<Item> {
    v.as_array().unwrap().iter().map(|e| Item { caminho: t(&e["path"]).into(), tamanho: e["size"].as_u64().unwrap(), pasta: e["folder"] == true, posicao: None }).collect()
}

#[test]
fn iguais_as_do_original() {
    let lugar = pasta("original");
    let nunca = || false;
    let mut feitos = 0;
    for c in casos() {
        let (nome, a, r) = (t(&c[0]), &c[1], &c[2]);
        match nome {
            "parseEntry" => assert_eq!(site::ler(&a[0]).unwrap_or(Value::Null), *r),
            "fitsDownload" => {
                let versoes: Vec<String> = a[1]["versions"].as_array().unwrap().iter().map(|v| t(v).into()).collect();
                assert_eq!(combina::serve_no_download(&a[0], &versoes, a[1]["store"].as_str(), a[1]["sameGame"] == true), *r == true, "{a}");
            }
            "officialPortuguese" => assert_eq!(combina::portugues_oficial(t(&a[0])), t(r)),
            "versionsInName" => assert_eq!(json!(fatos::versoes_no_nome(t(&a[0]))), *r),
            "planInstaller" => {
                let (itens, so_troca) = pacote::planejar(&itens_de(&a[0]));
                assert_eq!((json!(itens.iter().map(|i| &i.caminho).collect::<Vec<_>>()), so_troca), (json!(r["files"].as_array().unwrap().iter().map(|f| t(&f["path"])).collect::<Vec<_>>()), r["simple"] == true), "{a}");
            }
            "findTranslations" => {
                let j = &a[0];
                let loja = j["store"].as_str().map(|l| ["Steam", "GOG", "Epic Games"].into_iter().find(|x| *x == l).unwrap());
                let f = Fatos {
                    titulo: t(&j["title"]).into(),
                    lancado: j["releaseDate"].as_i64(),
                    requisitos: t(&j["requirements"]).into(),
                    loja,
                    versoes: j["versions"].as_array().unwrap().iter().map(|v| t(v).into()).collect(),
                    gerado: j["builtAt"].as_i64(),
                };
                let achadas: Vec<Value> = combina::achar(&f, a[1].as_array().unwrap()).iter().map(|x| json!([x.traducao["title"], x.veredito, x.razoes])).collect();
                assert_eq!(json!(achadas), *r, "{j}");
            }
            "adaptText" => {
                let x = adaptar::texto(&bytes(&a[0]), &bytes(&a[1]), a[2] == true);
                match (x, r.is_null()) {
                    (None, true) => {}
                    (Some(x), false) => {
                        assert_eq!(String::from_utf8_lossy(&x.d), String::from_utf8_lossy(&bytes(&r["bytes"])));
                        assert_eq!(json!([x.feitas, x.total, x.faltam]), json!([r["done"], r["total"], r["missing"]]));
                    }
                    (x, _) => panic!("{x:?} {r}"),
                }
            }
            "applyVPatch" => match nsis::remendar(&bytes(&a[0]), &bytes(&a[1])).unwrap() {
                nsis::Remendo::Pronto(d) => assert_eq!(d, bytes(r)),
                nsis::Remendo::Atual => assert_eq!(r, "atual"),
                nsis::Remendo::Outra => assert_eq!(r, "outra"),
            },
            "compareFiles" => {
                let (um, dois) = (lugar.join("a").join(t(&a[0])), lugar.join("b").join(t(&a[0])));
                por(&um, bytes(&a[1]));
                por(&dois, bytes(&a[2]));
                let x = super::versao::comparar(&um, &dois).map(|c| if c == Comparacao::Mesma { "mesma" } else { "outra" });
                assert_eq!(json!(x), *r, "{}", a[0]);
            }
            "readNsis" => {
                let i = lugar.join("i.exe");
                por(&i, bytes(&a[0]));
                let x = roteiro::abrir(&i).unwrap();
                assert_eq!(json!([x.programas, x.ao_abrir]), json!([r["programs"], r["onInit"]]));
                assert_eq!(json!(x.secoes.iter().map(|s| (s.opcoes, s.codigo)).collect::<Vec<_>>()), r["sections"]);
                assert_eq!(json!(x.passos.iter().map(|p| (p.codigo, p.a)).collect::<Vec<_>>()), json!(r["entries"].as_array().unwrap().iter().map(|e| (&e[0], &e[1])).collect::<Vec<_>>()));
                for (p, e) in x.passos.iter().zip(r["entries"].as_array().unwrap()) {
                    for (n, texto) in e[2].as_array().unwrap().iter().enumerate().filter(|(_, x)| !x.is_null()) {
                        let meus: Vec<Value> = x
                            .texto(p.a[n])
                            .into_iter()
                            .map(|p| match p {
                                roteiro::Pedaco::Texto(t) => json!(t),
                                roteiro::Pedaco::Variavel(v) => json!({ "variable": v }),
                                roteiro::Pedaco::Pasta(a, b) => json!({ "folder": [a, b] }),
                                roteiro::Pedaco::Idioma(i) => json!({ "language": i }),
                            })
                            .collect();
                        assert_eq!(json!(meus), *texto);
                    }
                }
            }
            "adaptGameMaker" => {
                let (jogo, outro) = (bytes(&a[0]), bytes(&a[1]));
                let x = gamemaker::adaptar(&jogo, &outro, &nunca).unwrap();
                assert_eq!(x.is_none(), r.is_null());
                let Some(x) = x else { continue };
                assert_eq!(json!([x.feitas, x.total, x.faltam]), json!([r["done"], r["total"], r["missing"]]));
                // O PNG da página nova pode sair com outra compressão: vale o que está dentro.
                gamemaker::conferir_iguais(&x.d, &bytes(&r["bytes"]));
            }
            _ => panic!("{nome}"),
        }
        feitos += 1;
    }
    assert!(feitos > 500, "{feitos}");
    let _ = std::fs::remove_dir_all(lugar);
}

#[test]
fn lzma_e_portugues() {
    let texto = "roteiro do instalador, roteiro do instalador; ".repeat(40);
    let d = base64("XQAAgAAAORvK7uXbMuBf/Hw5r2cFVCH0M+uqKtTRpkdgjnLo9Tq9gURxOo04Xqe17H//15AgAA==");
    assert_eq!(fluxo::lzma(&d, texto.len()).unwrap(), texto.as_bytes());
    for d in ["Não, você não. Senao".as_bytes().to_vec(), b"N\xe3o, voc\xea n\xe3o.".to_vec(), "Não, você não.".encode_utf16().flat_map(u16::to_le_bytes).collect()] {
        assert_eq!(ja::contar_portugues(&d), 3);
    }
    assert!(!frases::e_frase("textures/ui/icon") && frases::e_frase("Salvar o jogo"));
}

fn jogo_novo(nome: &str) -> PathBuf {
    let p = pasta(nome);
    por(&p.join("bin/jogo.exe"), "exe");
    por(&p.join("Dados/textos/en.txt"), "hello");
    por(&p.join("Dados/som.dat"), "som");
    p
}

fn tudo(p: &Path) -> Vec<(String, Vec<u8>)> {
    pacote::percorrer(p).into_iter().map(|n| (n.clone(), std::fs::read(p.join(n)).unwrap())).collect()
}

fn ler(p: &Path, n: &str) -> String {
    std::fs::read_to_string(p.join(n)).unwrap_or_else(|_| "(falta)".into())
}

#[test]
fn troca_e_volta() {
    let pacote_ = pasta("pacote");
    por(&pacote_.join("en"), "olá");
    por(&pacote_.join("novo"), "fonte");
    // Os nomes do pacote vêm com outras maiúsculas: para o jogo, é a mesma pasta.
    let arquivos = [(pacote_.join("en"), "dados/Textos/EN.txt".to_string()), (pacote_.join("novo"), "DADOS/extra/fonte.ttf".to_string())];
    let origem = json!({ "id": "1", "title": "Tradução" });
    let nada = || false;

    let p = jogo_novo("troca");
    let antes = tudo(&p);
    let r = troca::aplicar(&p, &arquivos, &origem, || {}, &[]).unwrap();
    assert_eq!((ler(&p, "Dados/textos/en.txt").as_str(), ler(&p, "Dados/extra/fonte.ttf").as_str()), ("olá", "fonte"));
    assert!(troca::inteira(&p, &r) && !tudo(&p).iter().any(|(n, _)| n.starts_with("dados")));
    assert_eq!(troca::desfazer(&p).unwrap(), (1, 0));
    assert_eq!(tudo(&p), antes);
    assert!(!p.join(GUARDADOS).exists() && !p.join("Dados/extra").exists());

    // Falha no meio: volta tudo. Fora da pasta: nem começa.
    let com_falta: Vec<_> = arquivos.iter().cloned().chain([(pacote_.join("falta"), "Dados/som.dat".to_string())]).collect();
    assert!(troca::aplicar(&p, &com_falta, &origem, || {}, &[]).is_err());
    assert_eq!(tudo(&p), antes);
    assert!(matches!(troca::aplicar(&p, &[(pacote_.join("en"), "../fora.txt".into())], &origem, || {}, &[]), Err(Falha::Texto(_))));

    // O que a tradução tira também volta.
    troca::aplicar(&p, &arquivos[..1], &origem, || {}, &["Dados/som.dat".into()]).unwrap();
    assert!(!p.join("Dados/som.dat").exists());
    troca::desfazer(&p).unwrap();
    assert_eq!(tudo(&p), antes);

    // O que o jogo atualizou depois não é sobrescrito ao desfazer.
    let r = troca::aplicar(&p, &arquivos, &origem, || {}, &[]).unwrap();
    por(&p.join("Dados/textos/en.txt"), "hello v2");
    std::fs::remove_file(p.join("Dados/extra/fonte.ttf")).unwrap();
    assert!(!troca::inteira(&p, &r));
    assert_eq!(troca::desfazer(&p).unwrap(), (0, 1));
    assert_eq!(ler(&p, "Dados/textos/en.txt"), "hello v2");

    // Pelo instalador original: só o que mudou fica guardado, e desfazer volta tudo. Fechada no meio, termina depois.
    for no_meio in [false, true] {
        let p = jogo_novo("instalador");
        let antes = tudo(&p);
        let retrato = troca::tirar_retrato(&p).unwrap();
        troca::guardar(&p, &retrato.arquivos.iter().map(|a| a.0.clone()).collect::<Vec<_>>(), |_| {}, &nada).unwrap();
        troca::comecar_instalador(&p, &origem, &retrato, true).unwrap();
        por(&p.join("Dados/textos/en.txt"), "traduzido");
        por(&p.join("Desinstalar.exe"), "x");
        std::fs::remove_file(p.join("Dados/som.dat")).unwrap();
        // Só a data mudou: não conta.
        std::fs::File::options().write(true).open(p.join("bin/jogo.exe")).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
        let r = if no_meio {
            troca::retomar(&p).unwrap();
            troca::registro(&p).unwrap()
        } else {
            troca::registrar_instalador(&p, &retrato, true, &origem).unwrap().unwrap()
        };
        let nomes = |q: &str| r[q].as_array().unwrap().iter().map(|f| t(&f["path"]).to_string()).collect::<Vec<_>>();
        assert_eq!((nomes("replaced"), nomes("added")), (vec!["Dados/textos/en.txt".into(), "Dados/som.dat".into()], vec!["Desinstalar.exe".to_string()]));
        assert!(!p.join(GUARDADOS).join("originais/bin/jogo.exe").exists());
        troca::desfazer(&p).unwrap();
        assert_eq!(tudo(&p), antes);
    }

    // PC desligado durante a cópia ou no meio da troca: o jogo volta ao original.
    let p = jogo_novo("queda");
    let antes = tudo(&p);
    let um = ["Dados/textos/en.txt".to_string()];
    troca::guardar(&p, &um, |_| {}, &nada).unwrap();
    troca::retomar(&p).unwrap();
    assert!(!p.join(GUARDADOS).exists());
    troca::guardar(&p, &um, |_| {}, &nada).unwrap();
    por(&p.join(GUARDADOS).join("pendente.json"), json!({ "mode": "automatico", "existing": um, "added": ["novo.txt"] }).to_string());
    por(&p.join("Dados/textos/en.txt"), "meta");
    por(&p.join("novo.txt"), "x");
    troca::retomar(&p).unwrap();
    assert_eq!(tudo(&p), antes);
}

#[test]
fn pasta_loja_e_encaixe() {
    let b = pasta("raiz");
    let em = |c: &str| {
        std::fs::create_dir_all(b.join(c)).unwrap();
        b.join(c)
    };
    assert_eq!(fatos::subir(&em("A/bin/x64")), Some(b.join("A")));
    assert_eq!(fatos::subir(&em("B")), Some(b.join("B")));
    em("C/Engine");
    assert_eq!(fatos::subir(&em("C/Projeto/Binaries/Win64")), Some(b.join("C")));
    // Pasta com vários jogos: nunca.
    assert_eq!(fatos::subir(&em("Jogos/bin")), Some(b.join("Jogos/bin")));
    assert_eq!(fatos::subir(&em("Jogos")), None);

    let p = jogo_novo("loja");
    let exe = p.join("bin/jogo.exe");
    assert_eq!(fatos::loja(&p, &exe), None);
    por(&p.join("steam_api64.dll"), "");
    assert_eq!(fatos::loja(&p, &exe), Some("Steam"));
    por(&p.join("goggame-123.info"), "");
    assert_eq!(fatos::loja(&p, &exe), Some("GOG"));
    let mut d = vec![0u8; 200];
    d[40..48].copy_from_slice(&[0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]);
    por(&exe, &d);
    let mut f = std::fs::File::options().write(true).open(&exe).unwrap();
    let mut por = |em: u64, n: u32| {
        use std::io::{Seek, Write};
        f.seek(std::io::SeekFrom::Start(em)).unwrap();
        f.write_all(&n.to_le_bytes()).unwrap();
    };
    por(48, 1 << 16 | 2);
    por(52, 3 << 16);
    assert_eq!(fatos::versoes_do_programa(&exe), ["1.2.3"]);

    let itens: Vec<Item> = ["Textos/en.txt", "SOM.dat"].iter().map(|c| Item { caminho: c.to_string(), ..Default::default() }).collect();
    let e = pacote::melhor_pasta(&p, &exe, &itens);
    assert_eq!((e.pasta, e.existem, e.total), (p.join("Dados"), 2, 2));

    let lista: Vec<pacote::Instalador> = ["Steam", "GOG"].iter().map(|l| pacote::Instalador { arquivo: format!("/p/{l}/Instalador.exe").into(), tipo: Tipo::Nsis }).collect();
    assert_eq!(pacote::escolher(&lista, Some("GOG")), Some(&lista[1]));
    assert_eq!(pacote::escolher(&lista, Some("Epic Games")), None);
    assert_eq!(pacote::escolher(&lista, None), None);
}

#[test]
fn ja_em_portugues() {
    let b = pasta("ja");
    let ver = |nome: &str, arquivos: &[(&str, &[u8])], oficial: bool| {
        for (a, d) in arquivos {
            por(&b.join(nome).join(a), d);
        }
        ja::sinal(&ja::Pergunta { raiz: b.join(nome), nomes: vec!["Jogo".into()], oficial, programas: vec![] })
    };
    let tipo = |v: Option<Value>| v.map(|v| t(&v["kind"]).to_string());
    let registro = |titulo: &str| {
        let mut d = vec![0u8; 400];
        d[..28].copy_from_slice(b"Inno Setup Uninstall Log (b)");
        d[192..192 + titulo.len()].copy_from_slice(titulo.as_bytes());
        d
    };
    let ingles = "You can not go there now, senor. Nao is not a word.\n".repeat(200);
    let portugues = "Você não pode ir lá.\n".repeat(20);
    assert_eq!(ver("a", &[("unins000.dat", &registro("\u{1}Tradução e Dublagem do Jogo"))], true), Some(json!({ "kind": "instalador", "name": "Tradução e Dublagem do Jogo" })));
    assert_eq!(ver("b", &[("unins000.dat", &registro("Jogo Deluxe")), ("text.txt", ingles.as_bytes())], false), None);
    assert_eq!(tipo(ver("c", &[("logo-ct.ico", b"x")], false)), Some("instalador".into()));
    assert_eq!(tipo(ver("Jogo v1 (PT-BR)", &[("a.txt", b"x")], false)), Some("nome".into()));
    let codificacoes: [(&str, Vec<u8>); 3] = [("utf8", portugues.clone().into()), ("latin1", portugues.chars().map(|c| c as u32 as u8).collect()), ("utf16", portugues.encode_utf16().flat_map(u16::to_le_bytes).collect())];
    for (n, d) in codificacoes {
        let d = [vec![1, 0, 0, 0], d].concat();
        assert_eq!(tipo(ver(&format!("texto-{n}"), &[("lang/en.bin", &d)], false)), Some("textos".into()));
        assert_eq!(ver(&format!("oficial-{n}"), &[("lang/en.bin", &d)], true), None);
        let fora = [("Backup/en.bin", &d[..]), (".medusa-traducao/originais/en.bin", &d), ("locales/pt-BR.pak", &d), ("EULA.txt", &d), ("Leia-me.txt", &d), ("a.txt", ingles.as_bytes())];
        assert_eq!(ver(&format!("fora-{n}"), &fora, false), None);
    }
}

// ---- NSIS ----

/// Um passo: (código, argumentos), com os textos no lugar dos números.
enum A {
    N(i32),
    T(&'static str),
}
use A::{N, T};

/// Um instalador NSIS mínimo, só com o roteiro.
fn instalador(passos: &[(u32, Vec<A>)]) -> Vec<u8> {
    let mut textos = vec![0u8];
    let mut entradas = Vec::new();
    for (codigo, args) in passos {
        let mut e = codigo.to_le_bytes().to_vec();
        for a in args {
            let n = match a {
                N(n) => *n,
                T(texto) => {
                    let em = textos.len() as i32;
                    let mut resto = *texto;
                    while let Some(p) = resto.find('$') {
                        textos.extend(resto[..p].bytes());
                        resto = &resto[p + 1..];
                        let (n, usado) = if resto.starts_with("INSTDIR") {
                            (21, 7)
                        } else if resto.starts_with("PLUGINSDIR") {
                            (26, 10)
                        } else {
                            let fim = resto.find(|c: char| !c.is_ascii_digit()).unwrap_or(resto.len());
                            (resto[..fim].parse().unwrap(), fim)
                        };
                        textos.extend([253, 0x80 | n as u8, 0x80]);
                        resto = &resto[usado..];
                    }
                    textos.extend(resto.chars().map(|c| c as u32 as u8));
                    textos.push(0);
                    em
                }
            };
            e.extend(n.to_le_bytes());
        }
        e.resize(28, 0);
        entradas.extend(e);
    }
    let base = 4 + 64 + 100;
    let mut secao = Vec::new();
    for v in [0i32, 0, 1, 0, passos.len() as i32] {
        secao.extend(v.to_le_bytes());
    }
    secao.resize(1048, 0);
    let mut cabeca = vec![0xffu8; base];
    let fim = base + 1048 + entradas.len();
    let lugares = [(base, 0), (base, 1), (base + 1048, passos.len()), (fim, 0), (fim + textos.len(), 0), (0, 0), (0, 0), (0, 0)];
    cabeca[..4].fill(0);
    for (i, (onde, quantos)) in lugares.iter().enumerate() {
        cabeca[4 + i * 8..8 + i * 8].copy_from_slice(&(*onde as u32).to_le_bytes());
        cabeca[8 + i * 8..12 + i * 8].copy_from_slice(&(*quantos as u32).to_le_bytes());
    }
    let dentro = [cabeca, secao, entradas, textos, vec![0; 8]].concat();
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut z, &(dentro.len() as u32).to_le_bytes()).unwrap();
    std::io::Write::write_all(&mut z, &dentro).unwrap();
    [b"MZ programa\xef\xbe\xad\xdeNullsoftInst".to_vec(), (dentro.len() as u32).to_le_bytes().to_vec(), vec![0; 4], z.finish().unwrap()].concat()
}

#[test]
fn segue_o_roteiro() {
    let b = pasta("nsis");
    let (jogo, trabalho) = (b.join("jogo"), b.join("trabalho"));
    std::fs::create_dir_all(&trabalho).unwrap();
    por(&jogo.join("Data/Text.PAK"), "original");
    por(&jogo.join("velho.txt"), "x");
    por(&jogo.join("jogo.exe"), "MZ");
    por(&b.join("novo"), "traduzido");
    let com = |passos: Vec<(u32, Vec<A>)>| {
        let i = b.join("i.exe");
        por(&i, instalador(&passos.into_iter().chain([(1, vec![])]).collect::<Vec<_>>()));
        roteiro::abrir(&i).unwrap()
    };
    let arquivo_em = |n: i32| (n == 7).then(|| b.join("novo"));
    let abrir = |_: &Path, _: &str| Some(trabalho.clone());
    let nunca = || false;
    macro_rules! opcoes {
        ($r:expr) => {
            nsis::Opcoes { roteiro: $r, jogo: &jogo, trabalho: &trabalho, abrir: &abrir, arquivo_em: &arquivo_em, parou: &nunca }
        };
    }

    let r = com(vec![
        (12, vec![T("$INSTDIR\\jogo.exe"), N(0), N(99)]),
        (11, vec![T("$INSTDIR\\Data"), N(1)]),
        (16, vec![T("$INSTDIR\\Data\\text.pak"), T("$INSTDIR\\Data\\text.bak")]),
        (20, vec![N(0), T("text.pak"), N(7)]),
        (20, vec![N(0), T("$INSTDIR\\nova\\fonte.ttf"), N(7)]),
        (21, vec![T("$INSTDIR\\velho.*"), N(0)]),
    ]);
    assert_eq!(r.programas, ["jogo.exe"]);
    let mut m: Vec<_> = nsis::simular(opcoes!(&r)).ok().unwrap().mudancas().into_iter().map(|m| (m.nome, m.de)).collect();
    m.sort();
    // A cópia .bak é do instalador: a Medusa guarda a dela. O nome no disco continua com as maiúsculas de antes.
    assert_eq!(m, [("Data/Text.PAK".to_string(), Some(b.join("novo"))), ("nova/fonte.ttf".into(), Some(b.join("novo"))), ("velho.txt".into(), None)]);
    assert_eq!(ler(&jogo, "Data/Text.PAK"), "original");

    // O que não dá para refazer, ou depende de uma escolha na tela, para tudo.
    let para = |passos| {
        let r = com(passos);
        let x = nsis::simular(opcoes!(&r)).err();
        match x {
            Some(nsis::Parada::NaoDa(_)) => "nao da",
            Some(nsis::Parada::Recusado(_)) => "recusado",
            _ => "passou",
        }
    };
    assert_eq!(para(vec![(31, vec![T("quickbms.exe jogo.pak"), N(0), N(0)]), (44, vec![T("$PLUGINSDIR\\nsExec.dll"), T("Exec")])]), "nao da");
    assert_eq!(para(vec![(20, vec![N(0), T("$40\\a.txt"), N(7)])]), "nao da");
    assert_eq!(para(vec![(20, vec![N(0), T("a.txt"), N(8)])]), "nao da");
    assert_eq!(para(vec![(22, vec![N(0x10), T("Versão incompatível")])]), "recusado");
    assert_eq!(para(vec![(2, vec![N(1)])]), "nao da");
    let r = com(vec![(26, vec![T("$40"), T("3"), N(0), N(3)]), (20, vec![N(0), T("$INSTDIR\\so-numa-opcao.txt"), N(7)])]);
    assert!(matches!(nsis::simular(opcoes!(&r)).ok().unwrap().variantes(), Err(nsis::Parada::NaoDa(m)) if m.contains("escolha")));

    // Quando a escolha vem do registro do Windows, quem decide é o conteúdo do jogo.
    let textos = |ids: &[&str], palavra: &str| ids.iter().map(|i| format!("id_{i}={palavra} {i}")).collect::<Vec<_>>().join("\r\n");
    por(&b.join("v1"), textos(&["a", "b", "c"], "frase"));
    por(&b.join("v2"), textos(&["a", "b", "c", "d", "e"], "frase"));
    let r = com(vec![
        (52, vec![N(10), N(0), T("Software\\Jogo"), T("Versao")]),
        (26, vec![T("$10"), T("Patch 2"), N(0), N(5)]),
        (20, vec![N(0), T("$INSTDIR\\data\\texto.txt"), N(2)]),
        (2, vec![N(6)]),
        (20, vec![N(0), T("$INSTDIR\\data\\texto.txt"), N(1)]),
    ]);
    let das_versoes = |n: i32| Some(b.join(format!("v{n}")));
    let alvo = jogo.join("Data/texto.txt");
    for (ids, certa) in [(&["a", "b", "c", "d", "e"][..], "v2"), (&["a", "b", "c"], "v1")] {
        por(&alvo, textos(ids, "phrase"));
        let v = nsis::simular(nsis::Opcoes { arquivo_em: &das_versoes, ..opcoes!(&r) }).ok().unwrap().variantes().ok().unwrap();
        assert_eq!(v, [("g:\\jogo\\data\\texto.txt".to_string(), vec![b.join("v1"), b.join("v2")])]);
        assert_eq!(variantes::escolher(&alvo, &v[0].1, &|_| None), Some(b.join(certa)));
    }
    por(&alvo, "outra coisa completamente diferente");
    assert_eq!(variantes::escolher(&alvo, &[b.join("v1"), b.join("v2")], &|_| None), None);
}

#[test]
fn pacote_de_outra_versao() {
    let b = pasta("adaptar");
    const PALAVRAS: [&str; 14] = ["fire", "the", "mountain", "sword", "of", "ancient", "kings", "door", "is", "closed", "find", "another", "way", "tonight"];
    let frase = |s: usize, p: usize| (0..1 + s * 7 % 13).map(|i| PALAVRAS[(s * p + i * 5) % 14]).collect::<Vec<_>>().join(" ");
    let ids: Vec<String> = (0..40u8).map(|i| format!("Item_{}{}", (b'a' + i % 26) as char, if i >= 26 { "z" } else { "" })).collect();
    let par = |nome: &str, dele: String, novo: String| {
        por(&b.join("jogo").join(nome), dele);
        por(&b.join("novo").join(nome), novo);
        super::versao::Par { nome: nome.into(), original: b.join("jogo").join(nome), traduzido: b.join("novo").join(nome) }
    };
    let junta = |l: Vec<String>| l.join("\n");
    let mut pares = vec![par("loc/a.int", junta(ids.iter().cloned().chain(["Extra_x".into()]).enumerate().map(|(n, i)| format!("{i}={}", frase(n, 1))).collect()), junta(ids.iter().enumerate().map(|(n, i)| format!("{i}={}", frase(n, 3))).collect()))];
    pares.push(par("scripts/main.lua", "x = 1 -- novo".into(), "x = 1".into()));
    pares.push(par("on.sh", "ls".into(), "ls -l".into()));
    pares.push(par("Credits.int", junta(ids.iter().map(|i| format!("{i}2=Some Person Here")).collect()), "A=1\nB=2\nC=3".into()));
    let nunca = || false;
    let r = adaptar::pacote(&pares, &[], &b.join("pronto"), &nunca).unwrap().unwrap();
    assert_eq!((r.feitas, r.total, r.arquivos.iter().map(|a| a.1.as_str()).collect::<Vec<_>>()), (40, 41, vec!["loc/a.int"]));
    pares.push(par("jogo.dll", "a".into(), "b".into()));
    assert!(adaptar::pacote(&pares, &[], &b.join("pronto"), &nunca).unwrap().is_none());
}

#[test]
fn separa_o_inno() {
    let b = pasta("inno");
    for n in ["tmp/isgsg.dll", "tmp/splash-jogo.png", "app/icone.ico", "app/1-Notes.rtf"] {
        por(&b.join(n), "x");
    }
    por(&b.join("app/Text/a.EN"), "oi");
    por(&b.join("app/Text/a.EN#Plataforma_Gog"), "oi");
    let (_, itens, so_troca) = pacote::ler_inno(&b).unwrap();
    assert_eq!((itens, so_troca), (vec![Item { caminho: "Text/a.EN".into(), tamanho: 2, ..Default::default() }], true));
    por(&b.join("app/Text/a.EN#Plataforma_Gog"), "tchau");
    assert!(!pacote::ler_inno(&b).unwrap().2);
}

/// Um pacote de verdade: feito e aberto com o 7-Zip.
#[test]
fn abre_pacotes() {
    let b = pasta("sete");
    if !pacote::sete_zip().exists() {
        return eprintln!("sem o 7-Zip para testar");
    }
    por(&b.join("p/Data/a.txt"), "um");
    por(&b.join("p/setup.exe"), b"MZ....NullsoftInst....");
    let zip = b.join("t.7z");
    let ok = std::process::Command::new(pacote::sete_zip()).args(["a", "-y", "-psenha", "-mhe=on"]).arg(&zip).arg("./p/.").current_dir(&b).output().unwrap();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stdout));
    let nunca = || false;
    assert!(matches!(pacote::extrair(&zip, &b.join("x"), "errada", &nunca), Err(Falha::Pacote(_))));
    pacote::extrair(&zip, &b.join("fora"), "senha", &nunca).unwrap();
    assert!(pacote::listar(&zip, "senha").unwrap().iter().any(|i| i.caminho.ends_with("Data/a.txt") && i.tamanho == 2 && !i.pasta));
    let l = pacote::instaladores(&b.join("fora"));
    assert_eq!(l.iter().map(|i| i.tipo).collect::<Vec<_>>(), [Tipo::Nsis]);
    assert!(matches!(pacote::extrair(&zip, &b.join("y"), "senha", &|| true), Err(Falha::Cancelada) | Ok(())));
}

/// Instaladores de verdade, feitos com o makensis em cada compressão: o mesmo roteiro dá sempre no mesmo.
#[test]
fn instaladores_de_verdade() {
    if !pacote::sete_zip().exists() {
        return eprintln!("sem o 7-Zip para testar");
    }
    let b = pasta("makensis");
    let nunca = || false;
    let guardados = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/traducoes/nsis");
    let nomes = pacote::percorrer(&guardados);
    assert_eq!(nomes.len(), 6);
    for n in nomes {
        let (jogo, trabalho) = (b.join(&n).join("Jogos/Portal"), b.join(&n).join("trabalho"));
        por(&jogo.join("portal.exe"), "MZ");
        por(&jogo.join("Data/Textos/en.txt"), "hello");
        por(&jogo.join("velho.dat"), "x");
        por(&jogo.join("config.ini"), "[jogo]\r\nIdioma=english\r\nsom=1\r\n");
        let extraido = trabalho.join("instalador");
        std::fs::create_dir_all(&extraido).unwrap();
        assert_eq!(pacote::instaladores(&guardados).iter().find(|i| i.arquivo.ends_with(&n)).unwrap().tipo, Tipo::Nsis);
        let s = nsis::seguir(&guardados.join(&n), &trabalho, &extraido, &jogo, &jogo.join("portal.exe"), &nunca).unwrap();
        let s = s.unwrap_or_else(|p| panic!("{n}: {p:?}"));
        let mut itens: Vec<&str> = s.itens.iter().map(|i| i.caminho.as_str()).collect();
        itens.sort();
        assert_eq!(itens, ["Data/Textos/en.txt", "config.ini", "data/fonte0.ttf", "data/fonte1.ttf"], "{n}");
        assert!(s.pasta == jogo && s.pasta_certa && s.tirados == ["velho.dat"], "{n}");
        assert!(ler(&s.origem, "Data/Textos/en.txt").contains("trancada"));
        assert_eq!(ler(&s.origem, "config.ini"), "[jogo]\r\nidioma=portugues\r\nsom=1\r\n");
        // Em outra pasta, o instalador desistiria.
        std::fs::remove_file(jogo.join("portal.exe")).unwrap();
        let s = nsis::seguir(&guardados.join(&n), &trabalho, &extraido, &jogo, &jogo.join("outro.exe"), &nunca).unwrap();
        assert!(matches!(s, Err(nsis::Parada::Recusado(_))), "{n}");
    }
}
