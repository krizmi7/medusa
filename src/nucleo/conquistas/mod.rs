//! Conquistas: a lista de cada jogo, o que os emuladores gravam, o que o save comprova, o registro e os avisos.

pub mod arquivos;
pub mod dll;
pub mod emulador;
pub mod esquema;
pub mod formatos;
#[cfg(any(windows, test))]
pub mod galaxy;
pub mod instalacao;
pub mod local;
pub mod registro;
pub mod registros;
pub mod rpgmaker;
pub mod situacao;
#[cfg(any(windows, test))]
pub mod sozinho;
pub mod vigia;

use serde_json::Value;

use instalacao::Instalacao;

/// Entrega as conquistas ao GOG Galaxy.
pub fn pela_gog(i: &Instalacao) -> bool {
    let Some(programa) = i.programa.as_deref().filter(|_| !i.emulador_da_gog) else { return false };
    let da_steam = programa.to_string_lossy().to_lowercase().replace('\\', "/").contains("/steamapps/");
    i.gog.is_some() || i.tem_galaxy && !i.tem_steam_api && i.emuladores.is_empty() && !da_steam
}

/// De onde vêm as conquistas de um jogo.
pub fn origem(chave: &str, jogo: &Value, com_steam: bool) -> Option<&'static str> {
    let i = instalacao::ver(jogo);
    if local::leitor(chave, jogo, &i).is_some() {
        return Some("medusa-local");
    }
    let achados = arquivos::achar(jogo, false);
    if achados.iter().any(|(t, _)| *t == formatos::Tipo::Goldberg) {
        return Some("goldberg");
    }
    if !achados.is_empty() {
        return Some("emulador");
    }
    #[cfg(windows)]
    if matches!(galaxy::estado(chave, &i), Some(galaxy::Estado::Ligado | galaxy::Estado::Esperando)) {
        return Some("medusa-local");
    }
    if com_steam && arquivos::achar(jogo, true).iter().any(|(t, _)| *t == formatos::Tipo::Steam) {
        return Some("steam-importado");
    }
    (!i.com_goldberg.is_empty()).then_some("goldberg")
}
