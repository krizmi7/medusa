# Compilar a Medusa

Você precisa do Windows e de internet. O script baixa as ferramentas (Node.js, Python, MinGW e Rust) para uma pasta
própria, sem instalar nada no sistema.

1. Baixe o código deste repositório.
2. Três arquivos grandes ficam fora do repositório. Copie-os do zip da versão lançada:

   | No zip da versão | No código |
   | --- | --- |
   | `resources\libre\rclone.exe` | `libre\rclone.exe` |
   | `resources\ludusavi\ludusavi.exe` | `ludusavi\ludusavi.exe` |
   | `resources\ludusavi\manifest.yaml` | `ludusavi\manifest.yaml` |

3. Rode `assistente\compilar-assistente.cmd` para gerar o assistente do Drive.
4. Rode `Compilar-Tauri.cmd`. O resultado fica em `dist-tauri`.

As ferramentas ficam na pasta `toolchain` ao lado do projeto, se ela existir; senão, em
`%LOCALAPPDATA%\Medusa-compilacao\toolchain`. Detalhes da compilação em [tauri/README-TAURI.md](tauri/README-TAURI.md).

## Testes

`Verificar-Medusa.cmd` confere os tipos (TypeScript) e roda os testes de `scripts\medusa` e `scripts\ambiente`:
identificação de jogos, conquistas pelo save, localização de saves, horas jogadas, junção de jogos repetidos e
sincronização com o Drive (com perfis fictícios e uma pasta local no lugar do Drive). O resultado fica em
`logs-verificacao\verificacao.log`.

## Onde fica cada parte

| Pasta | O que tem |
| --- | --- |
| `src/renderer` | Interface em React |
| `src/main` | Serviços: biblioteca, downloads, conquistas e saves |
| `src/main/services/achievements` | Conquistas: Steam, emuladores e provas pelo save |
| `libre` | Catálogo, recomendações, XP, localização de saves e sincronização |
| `tauri` | `Medusa.exe` em Rust e a ligação com o Node.js |
| `native` | Módulo em Rust para a busca de nomes e processos |
| `python_rpc` | Serviço de torrent |
| `assistente` | Assistente do Google Drive, em C# |
| `scripts/ambiente` | Preparação das ferramentas de compilação |
| `scripts/medusa` | Testes |
| `docs` | Guia de uso e guia de estilo da interface |
