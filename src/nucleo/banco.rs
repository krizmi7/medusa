//! O banco de dados da Medusa (LevelDB), o mesmo arquivo e o mesmo formato de sempre.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::RwLock;

use leveldb_sys::*;
use serde_json::Value;

struct Aberto(*mut leveldb_t);
// O LevelDB aceita chamadas de várias threads ao mesmo tempo; o RwLock só protege o abrir e o fechar.
unsafe impl Send for Aberto {}
unsafe impl Sync for Aberto {}

static BANCO: RwLock<Option<Aberto>> = RwLock::new(None);

/// As divisões do banco.
pub const JOGOS: &str = "games";

fn erro(e: *mut i8) -> Result<(), String> {
    if e.is_null() {
        return Ok(());
    }
    let texto = unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned();
    unsafe { leveldb_free(e.cast()) };
    Err(texto)
}

/// Chave dentro de uma divisão, no formato de sempre.
pub fn chave(divisao: &str, chave: &str) -> String {
    format!("!{divisao}!{chave}")
}

pub fn abrir(pasta: &Path) -> Result<(), String> {
    let mut banco = BANCO.write().unwrap();
    if banco.is_some() {
        return Ok(());
    }
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let caminho = CString::new(pasta.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut e = ptr::null_mut();
    unsafe {
        let o = leveldb_options_create();
        leveldb_options_set_create_if_missing(o, 1);
        leveldb_options_set_compression(o, Compression::Snappy);
        leveldb_options_set_max_open_files(o, 200);
        // Metade do que o LevelDB guardaria sozinho: o banco da Medusa é pequeno.
        let cache = leveldb_cache_create_lru(2 << 20);
        leveldb_options_set_cache(o, cache);
        let db = leveldb_open(o, caminho.as_ptr(), &mut e);
        leveldb_options_destroy(o);
        erro(e)?;
        *banco = Some(Aberto(db));
    }
    Ok(())
}

pub fn fechar() {
    if let Some(Aberto(db)) = BANCO.write().unwrap().take() {
        unsafe { leveldb_close(db) };
    }
}

/// Copia os arquivos do banco com ele parado: ninguém lê nem grava enquanto isso.
pub fn copiar_para(pasta: &Path, para: &Path) -> Result<(), String> {
    let _parado = BANCO.write().unwrap();
    let copiar = || -> std::io::Result<()> {
        std::fs::create_dir_all(para)?;
        for e in std::fs::read_dir(pasta)?.flatten().filter(|e| e.path().is_file() && e.file_name() != "LOCK") {
            std::fs::copy(e.path(), para.join(e.file_name()))?;
        }
        Ok(())
    };
    copiar().map_err(|e| e.to_string())
}

fn com<T>(f: impl FnOnce(*mut leveldb_t) -> Result<T, String>) -> Result<T, String> {
    match BANCO.read().unwrap().as_ref() {
        Some(Aberto(db)) => f(*db),
        None => Err("o banco de dados está fechado".into()),
    }
}

pub fn ler(chave: &str) -> Result<Option<String>, String> {
    com(|db| unsafe {
        let o = leveldb_readoptions_create();
        let (mut e, mut n) = (ptr::null_mut(), 0usize);
        let v = leveldb_get(db, o, chave.as_ptr().cast(), chave.len(), &mut n, &mut e);
        leveldb_readoptions_destroy(o);
        erro(e)?;
        if v.is_null() {
            return Ok(None);
        }
        let texto = String::from_utf8_lossy(std::slice::from_raw_parts(v.cast(), n)).into_owned();
        leveldb_free(v.cast());
        Ok(Some(texto))
    })
}

/// Grava e apaga de uma vez só: ou tudo fica, ou nada. `None` apaga.
pub fn gravar_varios(mudancas: &[(String, Option<String>)]) -> Result<(), String> {
    com(|db| unsafe {
        let lote = leveldb_writebatch_create();
        for (c, v) in mudancas {
            match v {
                Some(v) => leveldb_writebatch_put(lote, c.as_ptr().cast(), c.len(), v.as_ptr().cast(), v.len()),
                None => leveldb_writebatch_delete(lote, c.as_ptr().cast(), c.len()),
            }
        }
        let o = leveldb_writeoptions_create();
        let mut e = ptr::null_mut();
        leveldb_write(db, o, lote, &mut e);
        leveldb_writeoptions_destroy(o);
        leveldb_writebatch_destroy(lote);
        erro(e)
    })
}

pub fn gravar(chave: String, valor: String) -> Result<(), String> {
    gravar_varios(&[(chave, Some(valor))])
}

/// De onde até onde ler: `None` não tem limite, e o bool diz se a própria chave entra.
#[derive(Default)]
pub struct Faixa {
    pub de: Option<(String, bool)>,
    pub ate: Option<(String, bool)>,
    pub ao_contrario: bool,
    pub quantos: usize,
}

impl Faixa {
    pub fn da_divisao(divisao: &str) -> Faixa {
        // Depois do "!" vem o '"' na tabela de letras: tudo que começa com "!divisao!" fica entre os dois.
        Faixa { de: Some((format!("!{divisao}!"), true)), ate: Some((format!("!{divisao}\""), false)), ao_contrario: false, quantos: usize::MAX }
    }
}

pub fn percorrer(faixa: &Faixa, com_valores: bool, mut f: impl FnMut(&str, &str)) -> Result<(), String> {
    com(|db| unsafe {
        let o = leveldb_readoptions_create();
        let i = leveldb_create_iterator(db, o);
        let pegar = |ler: unsafe extern "C" fn(*const leveldb_iterator_t, *const usize) -> *const i8| {
            let n = 0usize;
            let p = ler(i, &n);
            let n = ptr::read_volatile(&n);
            std::slice::from_raw_parts(p.cast::<u8>(), n)
        };
        let comeco = if faixa.ao_contrario { &faixa.ate } else { &faixa.de };
        match (comeco, faixa.ao_contrario) {
            (None, false) => leveldb_iter_seek_to_first(i),
            (None, true) => leveldb_iter_seek_to_last(i),
            (Some((c, entra)), contrario) => {
                leveldb_iter_seek(i, c.as_ptr().cast(), c.len());
                if contrario {
                    // Para trás: o último que ainda cabe.
                    if leveldb_iter_valid(i) == 0 {
                        leveldb_iter_seek_to_last(i);
                    } else {
                        let achada = pegar(leveldb_iter_key);
                        if achada > c.as_bytes() || achada == c.as_bytes() && !entra {
                            leveldb_iter_prev(i);
                        }
                    }
                } else if leveldb_iter_valid(i) != 0 && !entra && pegar(leveldb_iter_key) == c.as_bytes() {
                    leveldb_iter_next(i);
                }
            }
        }
        let mut n = 0;
        while n < faixa.quantos && leveldb_iter_valid(i) != 0 {
            let c = pegar(leveldb_iter_key);
            let passou = if faixa.ao_contrario {
                faixa.de.as_ref().is_some_and(|(de, entra)| c < de.as_bytes() || c == de.as_bytes() && !entra)
            } else {
                faixa.ate.as_ref().is_some_and(|(ate, entra)| c > ate.as_bytes() || c == ate.as_bytes() && !entra)
            };
            if passou {
                break;
            }
            let v = if com_valores { pegar(leveldb_iter_value) } else { &[] };
            f(&String::from_utf8_lossy(c), &String::from_utf8_lossy(v));
            n += 1;
            if faixa.ao_contrario {
                leveldb_iter_prev(i);
            } else {
                leveldb_iter_next(i);
            }
        }
        let mut e = ptr::null_mut::<i8>();
        leveldb_iter_get_error(i, (&raw mut e).cast());
        leveldb_iter_destroy(i);
        leveldb_readoptions_destroy(o);
        erro(e)
    })
}

// ---- em JSON, para o resto do motor ----

pub fn pegar(divisao: &str, qual: &str) -> Value {
    let c = if divisao.is_empty() { qual.to_string() } else { chave(divisao, qual) };
    ler(&c).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

pub fn por(divisao: &str, qual: &str, valor: &Value) -> Result<(), String> {
    let c = if divisao.is_empty() { qual.to_string() } else { chave(divisao, qual) };
    gravar(c, valor.to_string())
}

/// Tudo de uma divisão: (chave, valor).
pub fn apagar(divisao: &str, qual: &str) -> Result<(), String> {
    gravar_varios(&[(chave(divisao, qual), None)])
}

pub fn todos(divisao: &str) -> Vec<(String, Value)> {
    let mut lista = Vec::new();
    let comeco = divisao.len() + 2;
    let _ = percorrer(&Faixa::da_divisao(divisao), true, |c, v| {
        if let Ok(v) = serde_json::from_str(v) {
            lista.push((c[comeco..].to_string(), v));
        }
    });
    lista
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use serde_json::json;
    use std::sync::{Mutex, MutexGuard};

    static UM_POR_VEZ: Mutex<()> = Mutex::new(());

    /// Um banco vazio só para o teste.
    pub(crate) fn banco_de_teste(nome: &str) -> MutexGuard<'static, ()> {
        let vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
        fechar();
        let pasta = std::env::temp_dir().join(format!("medusa-banco-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        abrir(&pasta).unwrap();
        vez
    }

    #[test]
    fn grava_le_e_percorre() {
        let _vez = banco_de_teste("basico");
        por(JOGOS, "steam:10", &json!({ "title": "Ação" })).unwrap();
        por(JOGOS, "steam:20", &json!({ "title": "B" })).unwrap();
        por("gamesOutros", "x", &json!(1)).unwrap();
        por("", "userPreferences", &json!({ "drive": true })).unwrap();
        assert_eq!(pegar(JOGOS, "steam:10")["title"], "Ação");
        assert_eq!(pegar("", "userPreferences")["drive"], true);
        assert_eq!(pegar(JOGOS, "nada"), Value::Null);
        assert_eq!(todos(JOGOS).iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["steam:10", "steam:20"]);

        gravar_varios(&[(chave(JOGOS, "steam:30"), Some("3".into())), (chave(JOGOS, "steam:10"), None)]).unwrap();
        assert_eq!(todos(JOGOS).len(), 2);
        ["steam:20", "steam:30"].iter().for_each(|c| apagar(JOGOS, c).unwrap());
        assert!(todos(JOGOS).is_empty());
        assert_eq!(pegar("gamesOutros", "x"), 1);
    }

    #[test]
    fn nao_abre_duas_vezes_ao_mesmo_tempo() {
        let _vez = banco_de_teste("tranca");
        assert!(por(JOGOS, "a", &json!(1)).is_ok());
        fechar();
        assert!(por(JOGOS, "a", &json!(1)).is_err());
    }
}
