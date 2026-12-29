//! Ícone perto do relógio, pelo protocolo do próprio sistema (StatusNotifierItem).

use std::sync::Mutex;

use ksni::blocking::{Handle, TrayMethods};
use super::{abrir, recentes};
use crate::ingles::tr;
use crate::motor::{motor, registrar};
use crate::nucleo::abrir::Pedido;

struct Icone {
    imagem: Vec<ksni::Icon>,
    /// Os jogos mais recentes, para abrir direto daqui.
    jogos: Vec<(String, Pedido)>,
}

static ABERTO: Mutex<Option<Handle<Icone>>> = Mutex::new(None);

impl ksni::Tray for Icone {
    fn id(&self) -> String {
        "medusa".into()
    }
    fn title(&self) -> String {
        "Medusa".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.imagem.clone()
    }
    fn activate(&mut self, _x: i32, _y: i32, _xdg: Option<String>) {
        motor().mostrar();
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        fn item(nome: &str, fazer: impl Fn() + Send + Sync + 'static) -> ksni::MenuItem<Icone> {
            ksni::menu::StandardItem { label: nome.replace('_', "__"), activate: Box::new(move |_: &mut Icone, _| fazer()), ..Default::default() }.into()
        }
        let mut lista = vec![item(&tr("Abrir Medusa"), || motor().mostrar()), ksni::MenuItem::Separator];
        for (nome, pedido) in &self.jogos {
            let pedido = pedido.clone();
            lista.push(item(nome, move || abrir(pedido.clone())));
        }
        if !self.jogos.is_empty() {
            lista.push(ksni::MenuItem::Separator);
        }
        lista.push(item(&tr("Fechar"), || motor().sair()));
        lista
    }
}

pub fn criar() {
    // A resposta do sistema pode demorar: não segura a abertura.
    std::thread::spawn(move || {
        let imagem = image::load_from_memory(include_bytes!("../../recursos/icone.png"))
            .map(|foto| {
                let foto = foto.resize_exact(48, 48, image::imageops::FilterType::Triangle).into_rgba8();
                let mut data = foto.into_raw();
                // O protocolo pede ARGB.
                data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1));
                vec![ksni::Icon { width: 48, height: 48, data }]
            })
            .unwrap_or_default();
        // Aberta junto com o computador, a barra de tarefas pode ainda não estar pronta: espera por ela.
        match (Icone { imagem, jogos: recentes() }).assume_sni_available(true).spawn() {
            Ok(aberto) => *ABERTO.lock().unwrap() = Some(aberto),
            Err(erro) => registrar(&format!("bandeja indisponível: {erro}")),
        }
    });
}

/// Refaz a lista dos jogos recentes.
pub fn atualizar() {
    std::thread::spawn(|| {
        let jogos = recentes();
        if let Some(aberto) = ABERTO.lock().unwrap().as_ref() {
            aberto.update(|icone| icone.jogos = jogos);
        }
    });
}

/// Aqui o ícone some junto com o programa.
pub fn tirar() {}
