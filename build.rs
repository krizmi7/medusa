//! No Windows, o ícone, a versão e o que o programa declara ao sistema entram no próprio .exe.

fn main() {
    println!("cargo:rerun-if-changed=embalar");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let versao = std::env::var("CARGO_PKG_VERSION").unwrap();
    let modelo = std::fs::read_to_string("embalar/medusa.rc").unwrap();
    let aqui = std::env::current_dir().unwrap().join("embalar").to_string_lossy().replace('\\', "/");
    let pronto = modelo.replace("@VERSAO_COM_VIRGULAS@", &format!("{},0", versao.replace('.', ","))).replace("@VERSAO@", &versao).replace("@AQUI@", &aqui);
    let arquivo = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("medusa.rc");
    std::fs::write(&arquivo, pronto).unwrap();
    embed_resource::compile(&arquivo, embed_resource::NONE).manifest_required().unwrap();
}
