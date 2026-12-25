# Medusa

**Launcher de jogos para Windows, de código aberto, que funciona no seu PC, sem conta e sem servidor próprio.**

> [!IMPORTANT]
> A Medusa é um **fork do [Hydra Launcher](https://github.com/hydralauncher/hydra)** (licença MIT), feito a partir da versão 3.9.9 e do fork [Orthrus](https://github.com/mentalblank/orthrus). É um projeto independente, sem ligação com a equipe do Hydra. O crédito pelo aplicativo original é dela.

> [!WARNING]
> **Projeto em fase de testes.** Podem aparecer erros. Se encontrar um, [abra uma issue](https://github.com/krizmi7/medusa/issues).

**[Baixar a versão mais recente](https://github.com/krizmi7/medusa/releases/latest)** · [Diferenças para o Hydra](#principais-diferenças-para-o-hydra) · [Como funciona](#como-funciona) · [Guia de uso](docs/GUIA.md) · [Documentação](docs/README.md) · [Privacidade](https://krizmi7.github.io/medusa/privacidade.html)

## O que ela faz

- **Biblioteca:** reúne os jogos com capas, coleções, favoritos e tempo de jogo. Aceita qualquer jogo pelo `.exe` e descobre sozinha qual jogo é (pelo nome, pelo `.exe` e pelos arquivos da pasta).
- **Catálogo:** mostra os jogos das fontes `.json` que você adicionar, com dados públicos da Steam.
- **Downloads:** baixa por torrent, por link direto e por serviços debrid (Real-Debrid, AllDebrid, Premiumize e TorBox).
- **Saves:** acha onde cada jogo salva, guarda os saves e sincroniza com o **seu** Google Drive, com histórico de versões.
- **Conquistas:** acompanha as conquistas, inclusive em jogos sem Steam (provadas pelo save), e mostra de onde veio cada uma.
- **Traduções:** procura no [Central de Traduções](https://www.centraldetraducoes.net.br) a tradução para português do Brasil do jogo, feita por fãs, aplica e deixa voltar ao original.
- **Perfil:** tem XP e nível calculados no PC, pela raridade das conquistas.
- **Versões:** mantém várias versões do mesmo jogo em uma entrada só, cada uma com os seus saves.
- **Compatibilidade:** reconhece alguns erros conhecidos e aplica correções só aos jogos que ela abre.
- **Big Picture:** a biblioteca, o catálogo, os downloads e as conquistas em tela cheia, para usar no sofá com controle Xbox, PlayStation ou Nintendo.
- **Modo Lite:** uma tela mais leve, para PCs fracos.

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

1. Baixe o `Medusa-<versão>-portatil.zip` em [Releases](https://github.com/krizmi7/medusa/releases/latest).
2. Extraia em uma pasta comum. Evite `Arquivos de Programas`.
3. Abra o `Medusa.exe`. Não precisa instalar.

Tudo fica na pasta `dados`, dentro da pasta da Medusa. Para atualizar, feche a Medusa e extraia a versão nova por cima: o zip não traz a pasta `dados`, então a sua continua lá. Para guardar os dados no Windows (`%APPDATA%\Medusa`), apague o arquivo `medusa-portatil.txt` antes de abrir pela primeira vez.

**O Windows ou o antivírus avisou?** A Medusa ainda não tem assinatura digital, então o SmartScreen mostra "aplicativo não reconhecido". Baixe só desta página e compare o SHA-256 do arquivo com o que está na versão lançada:

```powershell
Get-FileHash .\Medusa-1.4-portatil.zip
```

## Como funciona

```mermaid
flowchart LR
    UI["① Interface<br>(React)"] -->|você clica| EXE["② Medusa.exe<br>(Rust, Tauri)"]
    EXE -->|repassa| NODE["③ Serviços<br>(Node.js)"]
    NODE -->|guarda| DB[("④ Dados no PC")]
    NODE -->|copia| SAVE["④ Saves<br>(Ludusavi)"]
    NODE -->|baixa| DL["④ Downloads<br>(libtorrent)"]
    NODE -->|busca| STEAM["④ Dados da Steam<br>(públicos)"]
    SAVE -->|opcional| DRIVE["⑤ Seu Drive<br>(Rclone)"]
```

Leia da esquerda para a direita. Na etapa ④, a Medusa usa só a parte que o seu pedido precisa. A resposta volta pelo mesmo caminho até a tela.

O `Medusa.exe` abre as janelas e conversa com um processo Node.js que fica no mesmo PC. É nesse processo que rodam a biblioteca, os downloads, as conquistas e os saves. O Node.js vai junto no zip.

### Catálogo e recomendações

1. Você adiciona fontes em **Ajustes → Downloads**. Cada fonte é um `.json` com nomes e links.
2. A Medusa junta as fontes, reconhece o mesmo jogo escrito de formas diferentes e busca capas e descrições em páginas públicas.
3. "Descobertas para você" compara esses jogos com os que você mais joga. O cálculo é feito no PC.

### Saves e Google Drive

1. A Medusa acha onde cada jogo salva, nesta ordem: a pasta que você escolheu, o manifesto do [Ludusavi](https://github.com/mtkennerly/ludusavi) (cerca de 19 mil jogos, atualizado sozinho toda semana), a regra do motor do jogo, o que ela viu o jogo gravar na última partida, a pasta do emulador e uma busca pelo nome do jogo.
2. Antes de abrir o jogo, ela confere se existe um save mais novo no Drive. Ao fechar, envia o que mudou.
3. Se o PC e o Drive tiverem saves diferentes, uma janela mostra as versões com data e tamanho, e você escolhe.
4. Antes de trocar um save do PC, ela guarda uma cópia para recuperação.

As horas jogadas também vão para o Drive, separadas por PC, e voltam junto quando você restaura um save em outro PC. Nada é contado duas vezes.

A conexão usa o [Rclone](https://github.com/rclone/rclone) e uma chave do Google **criada por você**. O **Assistente do Google Drive**, que vem junto, mostra cada passo. A permissão é a `drive.file`: a Medusa só enxerga os arquivos que ela mesma criou no Drive. Sem internet, os saves ficam no PC e são enviados depois.

### Conquistas, XP e nível

A lista oficial de conquistas da Steam do jogo é o gabarito, e nenhuma conquista é marcada por suposição. Cada uma mostra de onde veio a prova:

- **Steam:** lida da cópia que a Steam guarda no seu PC.
- **Goldberg/Emulador:** lida dos arquivos do emulador que já está no jogo.
- **Local da Medusa:** comprovada pelo save ou avisada pelo próprio jogo, com regras gerais, que valem para qualquer jogo do tipo:
  - **jogos da GOG**: a Medusa recebe a conquista direto do jogo, sem o GOG Galaxy e sem trocar arquivos (versões recentes da DLL da GOG);
  - **RPG Maker** (XP, VX, VX Ace, MV e MZ): "derrotar X" vira a vitória na batalha contra X e "obter X" vira ter o item X no inventário;
  - **jogos que guardam o próprio registro de conquistas**: Ren'Py, Unity (registro do Windows) e saves em JSON, INI ou XML.

Quando o save não consegue provar uma conquista, como finais e missões, a página do jogo mostra o motivo. Detalhes no [guia de uso](docs/GUIA.md#conquistas).

Se o jogo já usa o Goldberg ou o GSE, a Medusa pode completar a lista de conquistas na configuração dele. Ela guarda uma cópia antes.

A Medusa não baixa nenhuma DLL. Se você guardar a do Goldberg em Configurações → Compatibilidade → Conquistas, ela é usada só nos jogos que rodam sem a Steam e precisam dela para gravar conquistas, e a original fica na pasta do jogo para voltar quando quiser.

O XP depende de quantos jogadores da Steam têm a conquista: as comuns valem cerca de 10 e as mais raras chegam a 350. Completar um jogo dá um bônus. Nada é enviado para a Steam.

### Compatibilidade

Os componentes recomendados (.NET, DirectX e Visual C++) vêm do repositório público do Hydra, em uma versão fixa. Cada arquivo é conferido antes de ser executado.

## Privacidade e segurança

- A Medusa não tem conta, não tem telemetria e não envia dados para quem a desenvolve.
- Ela se conecta às fontes que você adiciona, aos sites dos downloads, à Steam, a páginas públicas de informações sobre jogos, ao Central de Traduções (com a Medusa em português), ao GitHub (componentes) e, se você ligar, ao Google Drive.
- Em torrents, outras pessoas conectadas ao mesmo arquivo podem ver o seu endereço IP, como em qualquer programa de torrent.
- A autorização do Google fica gravada na pasta `dados`, **sem criptografia**. Não compartilhe essa pasta. Se perder o PC ou o pen drive, [remova o acesso na sua conta Google](https://myaccount.google.com/permissions).

Leia a [Política de Privacidade](https://krizmi7.github.io/medusa/privacidade.html).

## Como ajudar

- Teste e conte o que quebrou em uma [issue](https://github.com/krizmi7/medusa/issues/new/choose). O formulário mostra o que informar.
- A Medusa ainda procura uma identidade visual definitiva. Se você é designer ou ilustrador, mande a sua ideia em uma issue.
- Quer mexer no código? Comece pelo [mapa do repositório](docs/README.md#mapa-do-repositório) e veja [como compilar](docs/COMPILAR.md).

## Uso de inteligência artificial

Boa parte do código, dos textos e das ferramentas da Medusa foi escrita com assistentes de IA.

## Créditos e licença

- [Hydra Launcher](https://github.com/hydralauncher/hydra), Copyright © 2024 Los Broxas: o aplicativo original.
- [Orthrus](https://github.com/mentalblank/orthrus): o fork usado como ponto de partida.
- [Ludusavi](https://github.com/mtkennerly/ludusavi), [Rclone](https://github.com/rclone/rclone), [libtorrent](https://libtorrent.org), [Tauri](https://tauri.app), [Node.js](https://nodejs.org), [7-Zip](https://www.7-zip.org) e [innoextract](https://constexpr.org/innoextract/).

Distribuída sob a [licença MIT](LICENSE). Os componentes de terceiros mantêm as próprias licenças.
