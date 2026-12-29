//! O que a interface lembra entre uma vez e outra (largura da lista, buscas recentes, coleções trancadas…).

use std::path::PathBuf;

use serde_json::{json, Value};

pub struct Guardado {
    arquivo: PathBuf,
    v: Value,
}

impl Guardado {
    pub fn ler(arquivo: PathBuf) -> Guardado {
        let v = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
        Guardado { arquivo, v }
    }

    /// Endereço no estilo "/colecoes/abc".
    pub fn pegar(&self, onde: &str) -> &Value {
        self.v.pointer(onde).unwrap_or(&Value::Null)
    }

    pub fn por(&mut self, chave: &str, valor: Value) {
        if self.v[chave] == valor {
            return;
        }
        self.v[chave] = valor;
        if let Some(pasta) = self.arquivo.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        // Grava ao lado e troca: um desligamento no meio não estraga o arquivo.
        let novo = self.arquivo.with_extension("novo");
        if std::fs::write(&novo, self.v.to_string()).is_ok() {
            let _ = crate::so::renomear(&novo, &self.arquivo);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_e_le() {
        let arquivo = std::env::temp_dir().join(format!("medusa-guardado-{}.json", std::process::id()));
        let mut g = Guardado::ler(arquivo.clone());
        g.por("largura", json!(300));
        g.por("colecoes", json!({ "a": { "trancada": true } }));
        let g = Guardado::ler(arquivo.clone());
        assert_eq!(g.pegar("/largura"), 300);
        assert_eq!(g.pegar("/colecoes/a/trancada"), true);
        assert!(g.pegar("/nada/aqui").is_null());
        let _ = std::fs::remove_file(arquivo);
    }
}
