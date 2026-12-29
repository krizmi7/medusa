//! O motor.

pub mod abrir;
pub mod alvo;
pub mod atalhos;
pub mod banco;
pub mod capas;
pub mod conquistas;
pub mod conta;
pub mod copias;
pub mod dns;
pub mod downloads;
pub mod identificar;
pub mod iguais;
pub mod instalar;
pub mod jogos;
pub mod leituras;
pub mod partidas;
pub mod perfil;
pub mod pistas;
pub mod processos;
pub mod progresso;
#[cfg(not(windows))]
pub mod proton;
#[cfg(windows)]
#[path = "proton_windows.rs"]
pub mod proton;
#[cfg(windows)]
pub mod nativo;
#[cfg(windows)]
pub mod componentes;
pub mod rede;
pub mod rubi;
pub mod saves;
pub mod tempo;
pub mod traducoes;
pub mod util;
pub mod versoes;
pub mod vitrine;

use std::sync::Arc;

use serde_json::{json, Value};

use crate::motor::Motor;

type Parte = fn(&Arc<Motor>, &Value) -> Result<Value, String>;

fn t(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// Quem atende cada pedido da interface.
pub fn parte(canal: &str, args: &Value) -> Option<Parte> {
    Some(match canal {
        "openGame" => |m, a| abrir::abrir_jogo(m, &abrir::Pedido::da_interface(a)).map(|_| Value::Null),
        "closeGame" => |_, a| {
            partidas::fechar_jogo(&util::chave(a));
            Ok(Value::Null)
        },
        "addGameToLibrary" => |_, a| jogos::adicionar(a),
        "addCustomGameToLibrary" => |_, a| jogos::adicionar_pelo_programa(a),
        "removeGameFromLibrary" => |_, a| jogos::remover(&util::chave(a)),
        "deleteGameFolder" => |_, a| jogos::apagar_baixado(&util::chave(a)),
        "addGameToFavorites" => |_, a| jogos::favorito(&util::chave(a), true),
        "removeGameFromFavorites" => |_, a| jogos::favorito(&util::chave(a), false),
        "toggleGameGamemode" => |_, a| jogos::por_campo(&util::chave(a), "autoRunGamemode", a[2].clone()),
        "toggleGameMangohud" => |_, a| jogos::por_campo(&util::chave(a), "autoRunMangohud", a[2].clone()),
        "toggleAutomaticCloudSync" => |_, a| jogos::por_campo(&util::chave(a), "automaticCloudSync", a[2].clone()),
        "updateLaunchOptions" => |_, a| jogos::opcoes_de_abertura(&util::chave(a), &a[2]),
        "updateExecutablePath" => |_, a| jogos::programa(&util::chave(a), &a[2]),
        "changeGamePlayTime" => |_, a| jogos::tempo_de_jogo(&util::chave(a), &a[2]),
        "selectGameProtonPath" => |_, a| jogos::escolher_proton(&util::chave(a), &a[2]),
        "selectGameWinePrefix" => |_, a| jogos::escolher_prefixo(&util::chave(a), &a[2]),
        "openGameWinetricks" => |m, a| jogos::abrir_winetricks(m, &util::chave(a)),
        "copyCustomGameAsset" => |_, a| jogos::copiar_imagem(a),
        "updateCustomGame" => |_, a| jogos::editar_do_programa(&a[0]),
        "updateGameCustomAssets" => |_, a| jogos::editar_do_catalogo(&a[0]),
        "resetGameAchievements" => |_, a| jogos::zerar_conquistas(&util::chave(a)),
        "transferGameFiles" => |_, a| Ok(jogos::mudar_de_pasta(&util::chave(a), t(&a[2]))),
        "cancelGameTransfer" => |_, a| {
            jogos::cancelar_mudanca(&util::chave(a));
            Ok(Value::Null)
        },
        "createCollection" => |_, a| jogos::criar_colecao(t(&a[0])),
        "renameCollection" => |_, a| jogos::renomear_colecao(t(&a[0]), t(&a[1])),
        "deleteCollection" => |_, a| jogos::apagar_colecao(t(&a[0])),
        "assignGameToCollection" => |_, a| jogos::por_nas_colecoes(&util::chave(a), &a[2]),
        "createGameShortcut" => |_, a| atalhos::do_jogo(&util::chave(a), t(&a[2])),
        "createSteamShortcut" => |_, a| atalhos::por_na_steam(&util::chave(a)),
        "deleteSteamShortcut" => |_, a| atalhos::tirar_da_steam(&util::chave(a)),
        "autoLaunch" => |_, a| atalhos::iniciar_junto(a[0]["enabled"] == true, a[0]["minimized"] == true).map(|_| Value::Null).map_err(|e| e.to_string()),
        "openGameExecutablePath" => |_, a| {
            let jogo = banco::pegar(banco::JOGOS, &util::chave(a));
            Some(t(&jogo["executablePath"])).filter(|p| !p.is_empty()).map_or(Ok(()), crate::sistema::mostrar_na_pasta).map(|_| Value::Null)
        },
        "openGameInstallerPath" => |_, a| {
            let d = banco::pegar(leituras::DOWNLOADS, &util::chave(a));
            let (pasta, nome) = (t(&d["downloadPath"]), t(&d["folderName"]));
            if !pasta.is_empty() && !nome.is_empty() {
                crate::sistema::mostrar_na_pasta(&util::juntar(pasta, nome))?;
            }
            Ok(Value::Null)
        },
        "openGameSaveFolder" => |_, a| if std::path::Path::new(t(&a[2])).is_dir() { crate::sistema::abrir(t(&a[2])).map(|_| json!(true)) } else { Err("a pasta não existe mais".into()) },
        "getInstalledProtonVersions" => |m, _| Ok(proton::instalados(&m.pastas)),
        "isGamemodeAvailable" => |_, _| Ok(json!(proton::tem_gamemode())),
        "isMangohudAvailable" => |_, _| Ok(json!(proton::tem_mangohud())),
        "isWinetricksAvailable" => |_, _| Ok(json!(leituras::tem_winetricks())),
        "isPortableVersion" => |m, _| Ok(json!(m.pastas.programa.with_file_name("medusa-portatil.txt").exists())),
        "getDefaultWinePrefixSelectionPath" => |m, _| Ok(json!(m.pastas.dados.join("wine-prefixes").to_string_lossy())),
        "getUserPreferences" => |_, _| Ok(leituras::preferencias()),
        "exportBackup" => |_, a| copias::exportar(&a[0]),
        "openBackupArchive" => |_, _| copias::olhar(),
        "restoreBackup" => |m, a| copias::restaurar(m, t(&a[0]), &a[1]),
        "openBackupsFolder" => |_, _| copias::abrir_pasta(),
        "getGameBackupPreview" => |_, a| copias::previa(&format!("{}:{}", t(&a[1]), t(&a[0]))),
        "uploadSaveGame" => |_, a| copias::copiar_save(&format!("{}:{}", t(&a[1]), t(&a[0]))),
        "exportGameSave" => |_, a| copias::exportar_save(&util::chave(a)),
        "importGameSave" => |_, a| copias::importar_save(&util::chave(a)),
        "showOpenDialog" => |_, a| Ok(crate::sistema::escolher(&a[0])),
        "showItemInFolder" => |_, a| crate::sistema::mostrar_na_pasta(t(&a[0])).map(|_| Value::Null),
        "updateUserPreferences" => |m, a| {
            leituras::mudar_preferencias(&a[0])?;
            if a[0]["language"].is_string() {
                crate::ingles::escolher();
                crate::bandeja::atualizar();
            }
            m.avisar(crate::motor::Aviso::Canal { pagina: String::new(), canal: "on-user-preferences-updated".into(), args: json!([]) });
            Ok(Value::Null)
        },
        "showAchievementTestNotification" => |_, _| {
            crate::avisos::testar();
            Ok(Value::Null)
        },
        "getLibrary" => |_, _| Ok(leituras::biblioteca()),
        "getGameByObjectId" => |_, a| Ok(leituras::jogo(&util::chave(a))),
        "getGameAssets" => |_, a| Ok(leituras::ficha(t(&a[0]), t(&a[1])).unwrap_or_else(|| vitrine::jogo::buscar_capas(t(&a[0])))),
        "getGameShopDetails" => |_, a| vitrine::jogo::detalhes(t(&a[0]), t(&a[1]), t(&a[2])),
        "getSteamReviews" => |_, a| Ok(vitrine::jogo::avaliacoes(t(&a[0]), t(&a[1]))),
        "getCatalogueTags" => |_, _| Ok(vitrine::catalogo::etiquetas()),
        "addDownloadSource" => |_, a| vitrine::fontes::importar(t(&a[0])),
        "removeDownloadSource" => |_, a| vitrine::fontes::remover(a[0] == true, t(&a[1])).map(|_| Value::Null),
        "updateDownloadSource" => |_, a| vitrine::fontes::atualizar(t(&a[0]), &a[1]).map(|_| Value::Null),
        "reorderDownloadSources" => |_, a| vitrine::fontes::reordenar(&a[0]).map(|_| Value::Null),
        "syncDownloadSources" => |_, _| vitrine::fontes::sincronizar().map(|_| Value::Null),
        "getUnlockedAchievements" => |_, a| {
            let chave = format!("{}:{}", t(&a[1]), t(&a[0]));
            conquistas::vigia::primeira_vez(&chave);
            Ok(conquistas::registro::do_jogo(&chave))
        },
        "getCollections" => |_, _| Ok(leituras::colecoes()),
        "getDownloadSources" => |_, _| Ok(leituras::fontes()),
        "getDownloadLayoutState" => |_, _| Ok(leituras::ordem_dos_downloads()),
        "getDefaultDownloadsPath" => |_, _| Ok(json!(leituras::pasta_padrao())),
        "startGameDownload" => |_, a| Ok(downloads::pedido_novo(&a[0], false)),
        "addGameToQueue" => |_, a| Ok(downloads::pedido_novo(&a[0], true)),
        "extractGameDownload" => |_, a| Ok(json!(downloads::extrair::pedir(&util::chave(a)))),
        "deleteArchive" => |_, a| if downloads::extrair::apagar_arquivo(std::path::Path::new(t(&a[0]))) { Ok(json!(true)) } else { Err("o arquivo não foi apagado".into()) },
        "openGameInstaller" => |m, a| instalar::abrir_o_baixado(m, &util::chave(a)).map(|v| json!(v)),
        "authenticateRealDebrid" => |_, a| downloads::sites::conta_do_real_debrid(t(&a[0])),
        "pauseGameDownload" => |_, a| Ok(json!(downloads::pausar_este(&util::chave(a)))),
        "resumeGameDownload" => |_, a| downloads::continuar(&util::chave(a), a[2] == "queueIfActive").map(|v| json!(v)),
        "cancelGameDownload" => |_, a| Ok(json!(downloads::cancelar_este(&util::chave(a)))),
        "dismissDownload" => |_, a| {
            downloads::dispensar(&util::chave(a));
            Ok(Value::Null)
        },
        "pauseGameSeed" => |_, a| downloads::mudar_semeadura(&util::chave(a), false).map(|_| Value::Null),
        "resumeGameSeed" => |_, a| downloads::mudar_semeadura(&util::chave(a), true).map(|_| Value::Null),
        "updateDownloadQueuePosition" => |_, a| Ok(json!(downloads::mudar_na_fila(&util::chave(a), a[2] == "up"))),
        "getTorrentFiles" => |_, a| Ok(downloads::arquivos_do_torrent(t(&a[0]))),
        "getGameInstallerActionType" => |_, a| Ok(leituras::o_que_fazer(&util::chave(a))),
        "getAvailableDrives" => |_, _| Ok(leituras::discos()),
        "getDiskFreeSpace" => |_, a| leituras::espaco_livre(t(&a[0])),
        "selectGameBackupPath" => |_, a| saves::locais::escolher(t(&a[1]), a[2].as_str()).map(|_| Value::Null),
        "checkSteamShortcut" => |_, a| Ok(json!(leituras::tem_atalho_na_steam(&util::chave(a)))),
        "leveldbPut" if args[3] == "json" => |_, a| banco::por(t(&a[2]), t(&a[0]), &a[1]).map(|_| Value::Null),
        "leveldbGet" => |_, a| Ok(banco::pegar(t(&a[1]), t(&a[0]))),
        "hydraApiCall" => return rota(t(&args[0]["method"]), t(&args[0]["url"])),
        _ => return None,
    })
}

/// As rotas internas (/local/…).
fn rota(metodo: &str, url: &str) -> Option<Parte> {
    Some(match (metodo, url) {
        ("get", "/local/preferences") => |_, _| Ok(leituras::ajustes_da_medusa()),
        ("get", "/local/profile") => |_, _| Ok(leituras::perfil()),
        ("get", "/local/progression") => |_, _| Ok(progresso::resumo()),
        ("get", "/local/achievements/overview") => |_, _| Ok(conquistas::registro::de_tudo()),
        ("get", "/local/profile/achievements") => |_, _| Ok(leituras::conquistas_feitas()),
        ("get", "/local/profile/achievement-totals") => |_, _| Ok(leituras::totais_de_conquistas()),
        ("get", "/local/drive/status") => |_, _| Ok(leituras::chave_do_drive()),
        ("get", "/local/drive/account") => |_, _| Ok(perfil::conta_do_drive()),
        ("post", "/local/achievements/tracking") => |_, a| conquistas::situacao::contar(&a[0]["data"]),
        ("post", "/local/mod-dll") => |_, a| conquistas::dll::pelos_ajustes(&a[0]["data"]),
        ("post", "/local/mod-dll/game") => |_, a| conquistas::dll::no_jogo(&a[0]["data"]),
        ("post", "/local/translations") => |_, a| traducoes::do_jogo(&a[0]["data"]),
        ("post", "/local/translations/downloads") => |_, a| traducoes::downloads_que_servem(&a[0]["data"]),
        ("post", "/local/translations/job") => |_, a| traducoes::trabalho(&a[0]["data"]),
        ("post", "/local/translations/apply") => |_, a| traducoes::aplicar(&a[0]["data"]),
        ("post", "/local/translations/verify") => |_, a| traducoes::conferir_de_novo(&a[0]["data"]),
        ("post", "/local/translations/close") => |_, a| traducoes::fechar(&a[0]["data"]),
        ("post", "/local/translations/remove") => |_, a| traducoes::remover(&a[0]["data"]),
        ("post", "/local/drive") => |_, a| saves::ligar::pelos_ajustes(&a[0]["data"]),
        ("post", "/local/drive/check-key") => |_, a| Ok(json!({ "result": saves::ligar::conferir_com_o_google(&a[0]["data"]) })),
        ("post", "/local/drive/credentials") => |_, a| saves::ligar::com_a_chave(&a[0]["data"]),
        ("post", "/local/profile") => |_, a| perfil::salvar(&a[0]["data"]),
        ("post", "/local/profile/pull") => |_, a| perfil::baixar(a[0]["data"]["force"] == true).map(|c| json!(c)),
        ("post", "/local/drive/state") => |_, a| Ok(saves::estado(&a[0]["data"])),
        ("post", "/local/drive/test") => |_, _| Ok(saves::testar_drive()),
        ("post", "/local/drive/sync") => |_, a| saves::pelo_botao(&a[0]["data"], saves::sincronizar::Fase::Manual),
        ("post", "/local/drive/restore") => |_, a| saves::pelo_botao(&a[0]["data"], saves::sincronizar::Fase::Restaurar),
        ("post", "/local/saves/info") => |_, a| saves::info(&a[0]["data"]),
        ("post", "/local/saves/versions") => |_, a| saves::versoes(&a[0]["data"]),
        ("post", "/local/saves/relocate") => |_, a| saves::procurar(&a[0]["data"]),
        ("post", "/local/saves/choice") => |_, a| Ok(saves::escolha(t(&a[0]["data"]["token"]))),
        ("post", "/local/saves/choice/answer") => |_, a| Ok(json!(saves::responder_escolha(t(&a[0]["data"]["token"]), a[0]["data"]["choice"].as_str()))),
        ("post", u) if u.starts_with("/local/versions") => |m, a| versoes::atender(m, t(&a[0]["url"]).trim_start_matches("/local/versions"), &a[0]["data"]),
        ("post", "/catalogue/search") => |_, a| Ok(vitrine::catalogo::pesquisa(&a[0]["data"])),
        ("get", "/catalogue/search/suggestions") => |_, a| Ok(vitrine::catalogo::sugestoes_da_busca(&a[0]["params"])),
        ("get", u) if u.starts_with("/catalogue/") => |_, a| Ok(vitrine::sugestoes::lista(t(&a[0]["url"]).trim_start_matches("/catalogue/"), &a[0]["params"])),
        ("get", u) if u.starts_with("/games/steam/") => |_, a| {
            let mut partes = t(&a[0]["url"]).split('/').skip(3);
            let (id, parte) = (partes.next().unwrap_or(""), partes.next().unwrap_or(""));
            Ok(match parte {
                "download-sources" => vitrine::catalogo::downloads(id, &a[0]["params"]["downloadSourceIds"])?,
                "linux-support" => vitrine::linux::do_jogo(id),
                "linux-tests" => vitrine::linux::testes(id),
                "assets" => vitrine::catalogo::capas_do_jogo(id),
                "how-long-to-beat" => Value::Null,
                _ => return Err("pedido desconhecido".into()),
            })
        },
        _ => return None,
    })
}
