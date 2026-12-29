//! Medusa: launcher de jogos local e sem contas.
//!
//! As telas ficam em telas/ e app.rs; o motor (catálogo, downloads, saves, conquistas, jogos), em nucleo/. Os dados são os
//! mesmos da Medusa de sempre.

// Sem isto, um terminal abre junto com a janela.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod avisos;
mod bandeja;
mod controle;
mod dados;
mod guardado;
mod icones;
mod imagens;
mod ingles;
mod motor;
mod nucleo;
mod pastas;
mod rico;
mod sistema;
mod so;
mod som;
mod telas;
mod teste;
mod tema;
mod titulo;
mod video;

use std::sync::atomic::Ordering;

use eframe::egui;

fn main() {
    #[cfg(target_os = "linux")]
    // A glibc guarda para si a memória das imagens já soltas; assim ela volta ao sistema.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 131_072);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 131_072);
    }
    if std::env::args().any(|a| a == "--quit") {
        return sistema::pedir_saida();
    }
    #[cfg(debug_assertions)]
    match std::env::args().nth(1).as_deref() {
        Some("--sites") => return teste::sites(),
        Some("--pistas") => return teste::pistas(),
        _ => {}
    }
    teste::ler_argumentos();
    let lugar = if teste::separado() || teste::com_roteiro() || teste::copia() { sistema::Lugar::Livre(None) } else { sistema::tomar_lugar() };
    let _lugar = match lugar {
        sistema::Lugar::Livre(ligacao) => ligacao,
        sistema::Lugar::Entregue => return,
        sistema::Lugar::Ocupado => {
            rfd::MessageDialog::new()
                .set_title("Medusa")
                .set_description("A outra Medusa está aberta e ainda não fechou. Ela pode estar terminando um save. Feche-a e tente de novo.")
                .show();
            return;
        }
    };
    let avisos = match motor::iniciar(pastas::Pastas::achar()) {
        Ok(avisos) => avisos,
        Err(erro) => {
            motor::registrar(&format!("ERRO ao iniciar: {erro}"));
            rfd::MessageDialog::new().set_title("Medusa").set_description(format!("A Medusa não conseguiu iniciar:\n{erro}")).show();
            std::process::exit(1);
        }
    };
    teste::encher();
    let caixa = app::Caixa::nova(avisos);
    // Depois que tudo abriu.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(40));
        sistema::soltar_memoria();
    });
    let args: Vec<String> = std::env::args().collect();
    // Pelo atalho de um jogo, a janela só aparece se a pessoa não pediu para ela sumir ao jogar.
    let so_o_jogo = nucleo::abrir::link_de_jogo(&args).is_some() && nucleo::leituras::preferencias()["hideToTrayOnGameStart"] == true;
    let escondida = so_o_jogo || args.iter().any(|a| a == "--hidden");
    let mut primeira = !escondida;
    loop {
        // Fechada na bandeja, a janela não existe: só o motor continua.
        let rota = if std::mem::take(&mut primeira) { None } else { caixa.esperar_janela() };
        motor::motor().com_janela.store(true, Ordering::SeqCst);
        motor::motor().janela_viva.store(true, Ordering::SeqCst);
        abrir_janela(caixa.clone(), rota);
        motor::motor().janela_viva.store(false, Ordering::SeqCst);
        // Fechando a Medusa, nenhuma janela nova: `motor::encerrar` termina o programa.
        while motor::motor().saindo.load(Ordering::SeqCst) && !caixa.reabrindo() {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        // Fechada, a janela devolve ao sistema o que usava.
        sistema::soltar_memoria();
        // Uma janela que fechou sem o motor pedir (o sistema a derrubou) conta como fechada pela pessoa.
        if !caixa.reabrindo() && motor::motor().com_janela.load(Ordering::SeqCst) && !motor::motor().saindo.load(Ordering::SeqCst) {
            motor::motor().pedir_para_fechar();
        }
    }
}

fn abrir_janela(caixa: app::Caixa, rota: Option<app::Rota>) {
    let guardada = app::JanelaGuardada::ler();
    let icone = image::load_from_memory(include_bytes!("../recursos/icone.png")).map(|f| f.resize(128, 128, image::imageops::FilterType::Triangle).into_rgba8());
    let mut janela = egui::ViewportBuilder::default()
        .with_title("Medusa")
        .with_app_id("medusa")
        .with_decorations(false)
        .with_inner_size([guardada.largura, guardada.altura])
        .with_min_inner_size([960.0, 600.0])
        .with_maximized(guardada.maximizada || teste::ligado());
    if let Ok(icone) = icone {
        janela = janela.with_icon(egui::IconData { width: icone.width(), height: icone.height(), rgba: icone.into_raw() });
    }
    let opcoes = eframe::NativeOptions {
        viewport: janela,
        persist_window: false,
        centered: true,
        run_and_return: true,
        ..Default::default()
    };
    let resultado = eframe::run_native("medusa", opcoes, Box::new(move |cc| Ok(Box::new(app::App::novo(cc, caixa, rota)))));
    motor::motor().ligar_tela(None);
    if let Err(erro) = resultado {
        motor::registrar(&format!("ERRO: a janela não abriu: {erro}"));
        motor::motor().sair();
        // `sair` termina o programa quando os saves em andamento acabam.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }
}
