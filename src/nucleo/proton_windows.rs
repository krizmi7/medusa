//! No Windows os jogos abrem direto: não há Proton nem prefixo. Só o que o resto do motor pergunta.

use serde_json::{json, Value};

use crate::pastas::Pastas;

pub fn vale(_caminho: &str) -> bool {
    false
}

pub fn instalados(_pastas: &Pastas) -> Value {
    json!([])
}

pub fn tem_gamemode() -> bool {
    false
}

pub fn tem_mangohud() -> bool {
    false
}

pub fn prefixo_do_jogo(_pastas: &Pastas, _escolhido: &str, _objeto: &str) -> String {
    String::new()
}
