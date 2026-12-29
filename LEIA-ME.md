# Medusa

Launcher de jogos local e sem contas, inteiro em Rust: a interface e o motor. Até a 1.4 a Medusa era feita em Tauri e Node; os
dados são os mesmos.

- `src/`: o programa. `telas/` tem uma tela por arquivo; `nucleo/` é o motor: jogos e Proton (`abrir`, `partidas`, `proton`),
  `downloads/`, `saves/` (Google Drive), `conquistas/`, `vitrine/` (catálogo e loja), `traducoes/`, conta, perfil e cópias.
- `motor/`: catálogo, busca, sugestões, fichas da loja e compatibilidade com Linux.
- `src/ingles.rs` e `recursos/ingles.json`: a Medusa em inglês. O texto em português do código é a chave.
- `embalar/appimage.sh`: monta o AppImage. De uma `Medusa-1.4.0` já montada vêm só os programas de apoio (Rclone, Ludusavi,
  7-Zip, o programa de torrents e o umu) e as listas de nomes.
- `recursos/`: ícones e fontes (as licenças estão junto).
- `testes/dados/`: jogos e arquivos de mentira para os testes, e respostas gravadas da Medusa original.

## Compilar

    cargo test
    cargo build --release
    embalar/appimage.sh <Medusa-1.4.0> <medusa> <runtime do AppImage> <saída.AppImage>

Licença MIT (`LICENSE-Medusa.txt`). Ícones: Octicons (GitHub) e Phosphor Icons, os dois MIT; fontes Noto Sans e Space Grotesk,
OFL. As licenças estão em `recursos/`.
