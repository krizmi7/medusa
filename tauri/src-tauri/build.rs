fn main() {
    // O ícone do Medusa.exe (icons/icon.ico) é embutido aqui. Sem estas linhas o Cargo não refaz
    // este passo quando só o ícone muda, e o .exe continua com o ícone antigo.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    tauri_build::build()
}
