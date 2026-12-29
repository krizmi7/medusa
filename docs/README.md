# Documentação da Medusa

## O que você procura?

| Quero… | Vá para |
| --- | --- |
| Baixar e instalar | [Baixar e usar](../README.md#baixar-e-usar) |
| Aprender a usar (Google Drive, saves, conquistas, traduções) | [Guia de uso](GUIA.md) |
| Contar um erro ou dar uma ideia | [Abrir uma issue](https://github.com/krizmi7/medusa/issues/new/choose) |
| Saber como avisar de uma falha de segurança | [Segurança](../.github/SECURITY.md) |
| Compilar a 1.5 e entender o código dela | [LEIA-ME do ramo `linux`](https://github.com/krizmi7/medusa/blob/linux/LEIA-ME.md) |
| Compilar a 1.4 e rodar os testes dela | [Como compilar a 1.4](COMPILAR.md) |
| Entender o `Medusa.exe` da 1.4 e a ligação com o Node.js | [Medusa com Tauri](../tauri/README.md) |
| Mudar a aparência da interface da 1.4 | [Guia de estilo](STYLE_GUIDE.md) |
| Ver de quem é cada parte usada | [Créditos](CREDITOS.txt) e [licença](../LICENSE) |

> [!NOTE]
> O código da **1.5**, em Rust, para Windows e Linux, está no ramo [`linux`](https://github.com/krizmi7/medusa/tree/linux). O
> mapa dele e as instruções para compilar estão no [LEIA-ME](https://github.com/krizmi7/medusa/blob/linux/LEIA-ME.md). O que vem abaixo descreve o código
> da **1.4**, que está neste ramo.

## Mapa do repositório

### O aplicativo

| Pasta | O que tem |
| --- | --- |
| [`src/renderer`](../src/renderer) | Interface em React |
| [`src/big-picture`](../src/big-picture) | Interface para usar com controle |
| [`src/main`](../src/main) | Serviços: biblioteca, downloads, conquistas e saves |
| [`src/main/services/achievements`](../src/main/services/achievements) | Conquistas: Steam, emuladores e provas pelo save |
| [`libre`](../libre) | Catálogo, recomendações, XP, localização de saves e sincronização com o Drive |
| [`tauri`](../tauri) | `Medusa.exe` em Rust e a ligação com o Node.js |
| [`native`](../native) | Módulo em Rust para a busca de nomes e processos |
| [`python_rpc`](../python_rpc) | Serviço de torrent |
| [`assistente`](../assistente) | Assistente do Google Drive, em C# |

### Apoio

| Pasta ou arquivo | O que tem |
| --- | --- |
| [`Compilar-Tauri.cmd`](../Compilar-Tauri.cmd) | Compila a Medusa inteira |
| [`Verificar-Medusa.cmd`](../Verificar-Medusa.cmd) | Confere os tipos e roda os testes |
| [`scripts`](../scripts) | Testes e etapas da compilação |
| [`resources`](../resources), [`build`](../build) | Ícones, som e imagens |
| [`binaries`](../binaries), [`ludusavi`](../ludusavi) | 7-Zip e configuração do Ludusavi |
| [`downloader`](../downloader) | Instalador online. Não faz parte do zip publicado |
| `index.html`, `privacidade.html` | O [site da Medusa](https://krizmi7.github.io/medusa/). Precisam ficar na raiz |

Os outros arquivos da raiz (`package.json`, `tsconfig*.json`, `electron.vite.config.ts` e os que começam com ponto)
são configurações que as ferramentas procuram ali.

### Quero mudar…

| O quê | Comece por |
| --- | --- |
| Uma tela | `src/renderer/src/pages` |
| Os textos da interface | `src/locales`. Os textos próprios da Medusa são escritos em português no código, com `l("...")`, e traduzidos em `src/locales/medusa` |
| Como um jogo é reconhecido | `src/main/services/game-identification.ts` e `game-clues.ts` |
| Onde os saves são procurados | `src/main/services/save-locations.ts` e `libre/save-locator.cjs` |
| A sincronização com o Drive | `libre/cloud.cjs` e `src/main/services/libre-account.ts` |
| As conquistas provadas pelo save | `src/main/services/achievements/save-progress.ts` |
| As horas jogadas | `src/main/services/playtime-ledger.ts` |
