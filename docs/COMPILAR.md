# Compilar a Medusa 1.4

Para a 1.5, em Rust, veja o [LEIA-ME do ramo `linux`](https://github.com/krizmi7/medusa/blob/linux/LEIA-ME.md).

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
`%LOCALAPPDATA%\Medusa-compilacao\toolchain`. Detalhes da compilação em [tauri/README.md](../tauri/README.md).

## Testes

`Verificar-Medusa.cmd` confere os tipos (TypeScript) e roda os testes de `scripts\medusa` e `scripts\ambiente`:
identificação de jogos, conquistas pelo save, localização de saves, horas jogadas, junção de jogos repetidos e
sincronização com o Drive (com perfis fictícios e uma pasta local no lugar do Drive). O resultado fica em
`logs-verificacao\verificacao.log`.

## Onde fica cada parte

Veja o [mapa do repositório](README.md#mapa-do-repositório).
