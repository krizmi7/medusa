# Scripts

Para compilar ou testar, use os dois arquivos da raiz: `Compilar-Tauri.cmd` e `Verificar-Medusa.cmd`. Eles chamam o que
está aqui. O passo a passo está em [docs/COMPILAR.md](../docs/COMPILAR.md).

| Pasta ou arquivo | O que tem |
| --- | --- |
| `medusa` | Testes. Os arquivos de exemplo ficam em `fixtures` |
| `ambiente` | Preparação das ferramentas de compilação e o teste de saves com um Drive simulado |
| `medusa-tauri` | Etapas da compilação. `Compilar-Tauri-Rust.cmd` refaz o `Medusa.exe` sem recompilar a interface |
| `build-native-addon.cjs` | Compila o módulo em Rust da pasta `native` |
| `postinstall.cjs`, `generate-release-notes.cjs`, `upload-build.cjs` | Vieram do Hydra. A compilação com o Tauri não depende deles |
