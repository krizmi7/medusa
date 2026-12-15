# Medusa

**Launcher de jogos para Windows, de código aberto, que funciona no seu PC, sem conta e sem servidor próprio.**

> [!IMPORTANT]
> A Medusa é um **fork do [Hydra Launcher](https://github.com/hydralauncher/hydra)** (licença MIT), feito a partir da versão 3.9.9 e do fork [Orthrus](https://github.com/mentalblank/orthrus). É um projeto independente, sem ligação com a equipe do Hydra. O crédito pelo aplicativo original é dela.

> [!WARNING]
> **Projeto em fase de testes.** Podem aparecer erros. Se encontrar um, [abra uma issue](https://github.com/krizmi7/medusa/issues).

**[Baixar a versão mais recente](https://github.com/krizmi7/medusa/releases)** · [Diferenças para o Hydra](#principais-diferenças-para-o-hydra) · [Como funciona](#como-funciona) · [Compilar](#compilar) · [Privacidade](https://krizmi7.github.io/medusa/privacidade.html)

## O que ela faz

- **Biblioteca:** reúne os jogos com capas, coleções, favoritos e tempo de jogo. Aceita qualquer jogo pelo `.exe`.
- **Catálogo:** mostra os jogos das fontes `.json` que você adicionar, com dados públicos da Steam.
- **Downloads:** baixa por torrent, por link direto e por serviços debrid (Real-Debrid, AllDebrid, Premiumize e TorBox).
- **Saves:** guarda os saves e sincroniza com o **seu** Google Drive, com histórico de versões.
- **Conquistas:** acompanha as conquistas e mostra de onde veio cada uma.
- **Perfil:** tem XP e nível calculados no PC, pela raridade das conquistas.
- **Versões:** mantém várias versões do mesmo jogo em uma entrada só, cada uma com os seus saves.
- **Compatibilidade:** reconhece alguns erros conhecidos e aplica correções só aos jogos que ela abre.
- **Telas:** tem Modo Lite, para PCs fracos, e Big Picture, para usar com controle.

A Medusa **não hospeda, não indexa e não inclui jogos**. As fontes são escolhidas por você. Baixe só o que você tem direito de usar.

## Principais diferenças para o Hydra

A comparação é com o Hydra 3.9.9, a versão de onde a Medusa partiu.

| | Hydra 3.9.9 | Medusa |
| --- | --- | --- |
| **Conta** | Conta do Hydra para perfil e recursos online | Sem conta: o perfil fica no PC |
| **Servidor** | Catálogo e perfil vêm da API do Hydra | Nenhum serviço do Hydra; o catálogo é montado no PC |
| **Saves na nuvem** | Hydra Cloud, por assinatura | Seu próprio Google Drive |
| **Recursos sociais** | Amigos, avaliações e comentários | Removidos |
| **Recomendações** | Listas prontas do servidor | Calculadas no PC, pelo que você joga |
| **Conquistas** | Lidas dos arquivos do jogo e enviadas à conta | Ficam no PC, com a origem identificada e XP por raridade |
| **Base técnica** | Electron, com o Chromium incluído | Tauri (Rust) e WebView2, que já vem no Windows |
| **Sistemas** | Windows e Linux | Windows 10 e 11 |

As fontes no formato `.json` do Hydra continuam funcionando.

A Medusa não usa código do Hydra 5 ("Hydra Neo"), porque a licença dele não é compatível com a MIT.

## Baixar e usar

1. Baixe o `Medusa-<versão>-portatil.zip` em [Releases](https://github.com/krizmi7/medusa/releases).
2. Extraia em uma pasta comum. Evite `Arquivos de Programas`.
3. Abra o `Medusa.exe`. Não precisa instalar.

Tudo fica na pasta `dados`, dentro da pasta da Medusa. Para atualizar, feche a Medusa e extraia a versão nova por cima: o zip não traz a pasta `dados`, então a sua continua lá. Para guardar os dados no Windows (`%APPDATA%\Medusa`), apague o arquivo `medusa-portatil.txt` antes de abrir pela primeira vez.

**O Windows ou o antivírus avisou?** A Medusa ainda não tem assinatura digital, então o SmartScreen mostra "aplicativo não reconhecido". Baixe só desta página e compare o SHA-256 do arquivo com o que está na versão lançada:

```powershell
Get-FileHash .\Medusa-4.1.1-portatil.zip
```

## Como funciona

```mermaid
flowchart LR
    UI["① Interface<br>(React)"] -->|você clica| EXE["② Medusa.exe<br>(Rust, Tauri)"]
    EXE -->|repassa| NODE["③ Serviços<br>(Node.js)"]
    NODE -->|guarda| DB[("④ Dados no PC")]
    NODE -->|busca| STEAM["④ Dados públicos<br>da Steam"]
    NODE -->|baixa| DL["④ Downloads<br>(libtorrent)"]
    NODE -->|copia| SAVE["④ Saves<br>(Ludusavi)"]
    SAVE -->|se você ligar| DRIVE["⑤ Seu Google Drive<br>(Rclone)"]
```

Leia da esquerda para a direita. Na etapa ④, a Medusa usa só a parte que o seu pedido precisa. A resposta volta pelo mesmo caminho até a tela.

O `Medusa.exe` abre as janelas e conversa com um processo Node.js que fica no mesmo PC. É nesse processo que rodam a biblioteca, os downloads, as conquistas e os saves. O Node.js vai junto no zip.

### Catálogo e recomendações

1. Você adiciona fontes em **Ajustes → Downloads**. Cada fonte é um `.json` com nomes e links.
2. A Medusa junta as fontes, reconhece o mesmo jogo escrito de formas diferentes e busca capas e descrições em páginas públicas.
3. "Descobertas para você" compara esses jogos com os que você mais joga. O cálculo é feito no PC.

### Downloads

O torrent roda em um processo separado, com a biblioteca libtorrent. Links diretos e serviços debrid são baixados pela própria Medusa. Os arquivos compactados podem ser extraídos sozinhos no final.

### Saves e Google Drive

1. O [Ludusavi](https://github.com/mtkennerly/ludusavi) sabe onde cada jogo guarda os saves. Se ele não conhecer o jogo, você escolhe a pasta.
2. Antes de abrir o jogo, a Medusa confere se existe um save mais novo no Drive. Ao fechar, ela envia o que mudou.
3. Se o PC e o Drive tiverem saves diferentes, uma janela mostra as versões com data e tamanho, e você escolhe.
4. Antes de trocar um save do PC, ela guarda uma cópia para recuperação.

A conexão usa o [Rclone](https://github.com/rclone/rclone) e uma chave do Google **criada por você**. O **Assistente do Google Drive**, que vem junto, mostra cada passo. A permissão é a `drive.file`: a Medusa só enxerga os arquivos que ela mesma criou no Drive. Sem internet, os saves ficam no PC e são enviados depois.

### Conquistas, XP e nível

Nenhuma conquista é marcada por suposição. Cada uma mostra de onde veio:

- **Steam:** lida da cópia que a Steam guarda no seu PC.
- **Goldberg/Emulador:** lida dos arquivos do emulador que já está no jogo.
- **Local da Medusa:** comprovada pelo save, em jogos compatíveis.

Se o jogo já usa o Goldberg ou o GSE, a Medusa pode completar a lista de conquistas na configuração dele. Ela guarda uma cópia antes e não instala nem troca nenhuma DLL.

O XP depende de quantos jogadores da Steam têm a conquista: as comuns valem cerca de 10 e as mais raras chegam a 350. Completar um jogo dá um bônus. Nada é enviado para a Steam.

### Compatibilidade

Os componentes recomendados (.NET, DirectX e Visual C++) vêm do repositório público do Hydra, em uma versão fixa. Cada arquivo é conferido antes de ser executado.

## Privacidade e segurança

- A Medusa não tem conta, não tem telemetria e não envia dados para quem a desenvolve.
- Ela se conecta às fontes que você adiciona, aos sites dos downloads, à Steam, a páginas públicas de informações sobre jogos, ao GitHub (componentes) e, se você ligar, ao Google Drive.
- Em torrents, outras pessoas conectadas ao mesmo arquivo podem ver o seu endereço IP, como em qualquer programa de torrent.
- A autorização do Google fica gravada na pasta `dados`, **sem criptografia**. Não compartilhe essa pasta. Se perder o PC ou o pen drive, [remova o acesso na sua conta Google](https://myaccount.google.com/permissions).

Leia a [Política de Privacidade](https://krizmi7.github.io/medusa/privacidade.html).

## Limitações conhecidas

- Só funciona no Windows 10 e 11, com o WebView2.
- Não se atualiza sozinha: confira a página de Releases.
- Não dá para arrastar arquivos do Windows para a janela da Medusa. Use o botão de escolher arquivo.

## Compilar

Você precisa do Windows e de internet. O script baixa as ferramentas (Node.js, Python, MinGW e Rust) para uma pasta própria, sem instalar nada no sistema.

1. Baixe o código deste repositório.
2. Três arquivos grandes ficam fora do repositório. Copie-os do zip da versão lançada:

   | No zip da versão | No código |
   | --- | --- |
   | `resources\libre\rclone.exe` | `libre\rclone.exe` |
   | `resources\ludusavi\ludusavi.exe` | `ludusavi\ludusavi.exe` |
   | `resources\ludusavi\manifest.yaml` | `ludusavi\manifest.yaml` |

3. Rode `assistente\compilar-assistente.cmd` para gerar o assistente do Drive.
4. Rode `Compilar-Tauri.cmd`. O resultado fica em `dist-tauri`.

`Verificar-Medusa.cmd` confere os tipos e roda os testes. Há mais detalhes em [tauri/README-TAURI.md](tauri/README-TAURI.md).

| Pasta | O que tem |
| --- | --- |
| `src/renderer` | Interface em React |
| `src/main` | Serviços: biblioteca, downloads, conquistas e saves |
| `libre` | Catálogo, recomendações, XP e sincronização |
| `tauri` | `Medusa.exe` em Rust e a ligação com o Node.js |
| `native` | Módulo em Rust para a busca de nomes e processos |
| `python_rpc` | Serviço de torrent |
| `assistente` | Assistente do Google Drive, em C# |

## Como ajudar

- Teste e conte o que quebrou em uma [issue](https://github.com/krizmi7/medusa/issues).
- A Medusa ainda procura uma identidade visual definitiva. Se você é designer ou ilustrador, mande a sua ideia em uma issue.

## Uso de inteligência artificial

Boa parte do código, dos textos e das ferramentas da Medusa foi escrita com assistentes de IA.

## Créditos e licença

- [Hydra Launcher](https://github.com/hydralauncher/hydra), Copyright © 2024 Los Broxas: o aplicativo original.
- [Orthrus](https://github.com/mentalblank/orthrus): o fork usado como ponto de partida.
- [Ludusavi](https://github.com/mtkennerly/ludusavi), [Rclone](https://github.com/rclone/rclone), [libtorrent](https://libtorrent.org), [Tauri](https://tauri.app), [Node.js](https://nodejs.org) e [7-Zip](https://www.7-zip.org).

Distribuída sob a [licença MIT](LICENSE). Os componentes de terceiros mantêm as próprias licenças.
