# A Medusa sem Electron (Tauri 2 + WebView2)

> A numeração recomeçou em 1.1. Os números 4.x citados abaixo são das versões de teste anteriores.

Esta pasta transforma a Medusa 4.0.1 (Electron, código de 14/12/2026) na **Medusa 4.1.0 (Tauri)** sem reescrever a
interface nem os serviços. Licença: MIT, como antes. Nenhum código do Hydra Neo foi usado.

## O que mudou

| Antes (Electron) | Agora (Tauri) |
|---|---|
| `Medusa.exe` com Chromium + Node embutidos (~200 MB) | `Medusa.exe` em Rust (alguns MB) + `runtime\node.exe` |
| A interface roda no Chromium do Electron | A interface roda no **WebView2** que já vem no Windows 10/11 |
| Processo principal (`src/main`) dentro do Electron | O **mesmo** `src/main`, num Node.js comum, sem Chromium |
| `window.electron` via preload isolado | O mesmo preload, injetado como script de inicialização |

```
Medusa.exe (Rust/Tauri) ── janelas WebView2 (interface React, a mesma de antes)
     │  socket local 127.0.0.1 (JSON, uma mensagem por linha)
runtime\node.exe resources\app\main.mjs (src/main: biblioteca, downloads, conquistas, Drive...)
```

O código da Medusa continua escrito "para o Electron". Na compilação Tauri, o pacote `electron` é
trocado por `tauri/shim/electron-main.cjs`, que implementa a parte da API que a Medusa usa
(`app`, `BrowserWindow`, `ipcMain`, `dialog`, `shell`, `Tray`, `Menu`, `Notification`, `screen`,
`powerSaveBlocker`, `net`...) pedindo as coisas de janela/sistema ao `Medusa.exe`. Assim a versão
Electron e a versão Tauri saem do **mesmo código-fonte**: dá para manter as duas enquanto testa.

## Arquivos

- `shim/electron-main.cjs` — o "electron" do processo principal (Node).
- `shim/electron-toolkit.cjs`, `shim/electron-log.cjs` — substituem `@electron-toolkit/utils` e `electron-log` (mesmos arquivos de log de antes).
- `shim/electron-renderer.js` — o "electron" do preload (`contextBridge`, `ipcRenderer`).
- `shim/medusa-window.js` — botões minimizar/maximizar/fechar sobre o cabeçalho, arrastar a janela pelas áreas `-webkit-app-region: drag`, endereços `local:`/`gradient:`, links externos no navegador, atalhos do navegador desligados.
- `frontend-extra/medusa-dialog.html` — caixa de mensagem no visual da Medusa (aceita mais de 3 botões, usada no conflito de saves).
- `src-tauri/` — o `Medusa.exe` em Rust: `host.rs` (ligação com o Node), `windows.rs`, `tray.rs`, `dialogs.rs`, `protocols.rs`, `native.rs`, `boot.rs`.
- `build/build.mjs` — `prepare` (gera `out/tauri/app`) e `package` (monta `dist-tauri/Medusa-<versão>`).

## Compilar

Na raiz do projeto: **`Compilar-Tauri.cmd`**. Usa as mesmas ferramentas portáteis do `Compilar.cmd`
(Node 22, Yarn, Python 3.9, MinGW e Rust GNU na pasta `toolchain`), nada é instalado no sistema.

Etapas e registros (em `logs-compilacao-tauri\`):

1. `02a-yarn.log` — dependências JavaScript
2. `02b-native.log` — módulo nativo `hydra-native`
3. `02c-python.log` — serviço de torrent (Python)
4. `02d-interface.log` — interface (electron-vite, só a parte `out/renderer` é usada)
5. `02e-prepare.log` — processo principal sem Electron + script das janelas
6. `02f-cargo.log` — `Medusa.exe` (a primeira vez baixa as bibliotecas Rust e demora uns 10–20 min)
7. `02g-package.log` — monta a pasta
8. zip em `dist-tauri\Medusa-<versão>-tauri.zip`

A versão fica em `src-tauri/tauri.conf.json` (e em `src-tauri/Cargo.toml`).

## Dados

A pasta de dados segue a mesma regra de `src/main/bootstrap-paths.ts`:
`medusa-portatil.txt` ao lado do `Medusa.exe` → `dados\`; senão `%APPDATA%\Hydra Livre Local` (se
tiver dados) ou `%APPDATA%\Medusa`. Biblioteca, conquistas, perfil, Drive e saves são os mesmos da
versão Electron. Para testar com os dados da versão portátil 4.0.1, copie `medusa-portatil.txt` e
a pasta `dados` para dentro de `dist-tauri\Medusa-<versão>`.

O cache do WebView2 fica em `<dados>\WebView2`. Os logs ficam em `<dados>\logs`:
`main-process.txt` (saída do Node), `medusa-host.txt` (Medusa.exe) e os de sempre (`info.txt`, `error.txt`...).

## Desempenho (4.1.1)

Medido numa cópia com 5 fontes (28.526 downloads, 13.839 jogos):

- **Regiões de arrastar nativas desligadas** (`native.rs → disable_native_drag_regions`). O wry liga
  `IsNonClientRegionSupportEnabled`, e o WebView2 cria uma janelinha nativa invisível para cada
  retângulo `-webkit-app-region: drag` do cabeçalho. Ele a reposiciona (`SetWindowPos`) a cada troca de
  página na thread principal do Medusa.exe: cerca de 0,9 s de CPU por troca, tempo em que as imagens, o
  favicon e as respostas da interface esperavam na fila (0,5 a 3 s cada). Agora a troca custa uns 5 ms.
  O comportamento de barra de título é feito pelo `medusa-window.js`:
  - arrastar começa depois de 3 px de movimento (`startDragging`);
  - duplo clique maximiza ou restaura;
  - botão direito abre o menu do sistema (`systemMenu` → `GetSystemMenu`/`TrackPopupMenu`).
- **`local:` e `gradient:` assíncronos** (`main.rs`): o arquivo é lido numa thread de trabalho, e não
  mais na thread das janelas. Há ETag (304 quando a capa não mudou), e continua `no-cache`.
- **Nomes de jogos em Rust** (`native/hydra-native/src/titles.rs`): a chave `key()` e o índice de
  ~127 mil nomes da loja. O índice é lido e montado numa thread de trabalho em cerca de 0,7 s; antes
  levava 1,5 a 3,9 s na thread do Node que atende a interface. O catálogo monta em metade do tempo.
  O resultado foi conferido contra o JS:
  - 168.948 nomes e 1.469.230 consultas, com zero diferenças;
  - catálogo inteiro idêntico (IDs, títulos, downloads, buscas e IDs antigos).
  Se o módulo nativo faltar ou for antigo, o JS continua valendo
  (`title-match.cjs → useNativeKey/wrapNameIndex`).
  Peculiaridade mantida de propósito: no JS, `ROMAN["constructor"]` devolve a função `Object`. Por
  isso a chave de nomes com a palavra "Constructor" é estranha, e o Rust reproduz isso para não mudar
  os IDs locais já salvos.

## Limitações conhecidas desta primeira versão

- **Arrastar arquivos do Windows para dentro da janela** não informa o caminho do arquivo
  (`getPathForFile` devolve vazio). Use o botão de escolher arquivo.
- **Preferências de visualização** guardadas só na interface (modo de grade/lista da biblioteca e do
  catálogo, largura da barra lateral) voltam ao padrão uma vez: eram do armazenamento do Electron.
- **Notificações do Windows**: simples (título e texto). As de conquista em jogo continuam com a
  janela própria da Medusa, como antes.
- **"Iniciar com o Windows"** e os atalhos `medusa://`: desligue e ligue de novo nas configurações
  para passarem a apontar para o novo `Medusa.exe`.
- Para abrir as ferramentas de desenvolvedor: defina `MEDUSA_DEVTOOLS=1` antes de abrir a Medusa.

## Lista de testes

- [ ] Abre sem erro; logs `main-process.txt` e `medusa-host.txt` sem `ERRO`
- [ ] Botões minimizar/maximizar/fechar; arrastar pelo cabeçalho; duplo clique maximiza; botão direito no cabeçalho abre o menu do sistema
- [ ] Fechar a janela deixa a Medusa na bandeja; menu da bandeja (Abrir, jogos recentes, Sair)
- [ ] Biblioteca, capas personalizadas (`local:`), catálogo, página de jogo, conquistas, perfil
- [ ] Download por torrent e por link; pausar/retomar; extração
- [ ] Abrir jogo (pasta de trabalho certa) e contagem de tempo
- [ ] Notificação de conquista na janela transparente (sem roubar o foco do jogo)
- [ ] Google Drive: conectar, enviar e baixar save, conflito de versões (caixa de mensagem)
- [ ] Modo Lite (reinicia na janela compacta e volta)
- [ ] Big Picture
- [ ] Modo portátil (pasta `dados`)
