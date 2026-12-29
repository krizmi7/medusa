# Medusa

**Launcher de jogos para Windows e Linux, de código aberto, que funciona no seu PC, sem conta e sem servidor próprio.**

> [!IMPORTANT]
> A Medusa é um **fork do [Hydra Launcher](https://github.com/hydralauncher/hydra)** (licença MIT), feito a partir da versão 3.9.9 e do fork [Orthrus](https://github.com/mentalblank/orthrus). É um projeto independente, sem ligação com a equipe do Hydra. O crédito pelo aplicativo original é dela.

> [!WARNING]
> **Projeto em fase de testes.** Podem aparecer erros. Se encontrar um, [abra uma issue](https://github.com/krizmi7/medusa/issues).

**[Baixar a versão mais recente](https://github.com/krizmi7/medusa/releases)** · [Diferenças para o Hydra](#principais-diferenças-para-o-hydra) · [Como funciona](#como-funciona) · [Guia de uso](docs/GUIA.md) · [Documentação](docs/README.md) · [Privacidade](https://krizmi7.github.io/medusa/privacidade.html)

> [!NOTE]
> **Na 1.5, a Medusa foi reescrita em Rust**, com um só programa para a interface e o motor. Ela ficou mais leve e mais rápida e ganhou uma versão para Linux.

## O que ela faz

- **Biblioteca:** reúne os jogos com capas, coleções, favoritos e tempo de jogo. Aceita qualquer jogo pelo `.exe` e descobre sozinha qual jogo é (pelo nome, pelo `.exe` e pelos arquivos da pasta).
- **Catálogo:** mostra os jogos das fontes `.json` que você adicionar, com dados públicos da Steam.
- **Downloads:** baixa por torrent, por link direto e pelo Real-Debrid.
- **Saves:** acha onde cada jogo salva, guarda os saves e sincroniza com o **seu** Google Drive, com histórico de versões.
- **Conquistas:** acompanha as conquistas, inclusive em jogos sem Steam (provadas pelo save), e mostra de onde veio cada uma.
- **Traduções:** procura no [Central de Traduções](https://www.centraldetraducoes.net.br) a tradução para português do Brasil do jogo, feita por fãs, aplica e deixa voltar ao original.
- **Perfil:** tem XP e nível calculados no PC, pela raridade das conquistas.
- **Versões:** mantém várias versões do mesmo jogo em uma entrada só, cada uma com os seus saves.
- **Compatibilidade:** no Windows, reconhece alguns erros conhecidos e aplica correções só aos jogos que ela abre. No Linux, abre os jogos de Windows pelo Proton.
- **Big Picture:** a biblioteca, o catálogo, os downloads e as conquistas em tela cheia, para usar no sofá com controle Xbox, PlayStation ou Nintendo.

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
| **Base técnica** | Electron, com o Chromium incluído | Programa próprio em Rust, sem navegador por dentro |
| **Sistemas** | Windows e Linux | Windows 10 e 11, e Linux |

As fontes no formato `.json` do Hydra continuam funcionando.

A Medusa não usa código do Hydra 5 ("Hydra Neo"), porque a licença dele não é compatível com a MIT.

## Baixar e usar

### Windows 10 e 11

1. Baixe o `Medusa-<versão>-portatil.zip` em [Releases](https://github.com/krizmi7/medusa/releases).
2. Extraia em uma pasta comum. Evite `Arquivos de Programas`.
3. Abra o `Medusa.exe`. Não precisa instalar.

Tudo fica na pasta `dados`, dentro da pasta da Medusa. Para guardar os dados no Windows (`%APPDATA%\Medusa`), apague o arquivo `medusa-portatil.txt` antes de abrir pela primeira vez.

**Já usa a 1.4 ou uma versão anterior?** Feche a Medusa, extraia a nova em outra pasta e copie a pasta `dados` da antiga para o lado do `Medusa.exe` novo. Copie, não mova: assim a antiga continua inteira se você quiser voltar.

**O Windows ou o antivírus avisou?** A Medusa ainda não tem assinatura digital, então o SmartScreen mostra "aplicativo não reconhecido". Baixe só desta página e compare o SHA-256 do arquivo com o que está na versão lançada:

```powershell
Get-FileHash .\Medusa-1.5-portatil.zip
```

### Linux

1. Baixe o `Medusa-<versão>-x86_64.AppImage` em [Releases](https://github.com/krizmi7/medusa/releases).
2. Nas propriedades do arquivo, permita a execução.
3. Abra o arquivo. Não precisa instalar.

Os dados ficam em `~/.config/Medusa`. Os jogos de Windows abrem pelo Proton, e você pode escolher a versão dele em **Configurações → Proton**. Até agora, a versão de Linux foi testada com placa AMD.

## Como funciona

```mermaid
flowchart LR
    UI["① Você<br>clica"] --> EXE["② Medusa<br>(Rust)"]
    EXE -->|guarda| DB[("③ Dados no PC")]
    EXE -->|copia| SAVE["③ Saves<br>(Ludusavi)"]
    EXE -->|baixa| DL["③ Downloads<br>(libtorrent)"]
    EXE -->|busca| STEAM["③ Dados da Steam<br>(públicos)"]
    SAVE -->|opcional| DRIVE["④ Seu Drive<br>(Rclone)"]
```

Leia da esquerda para a direita. Na etapa ③, a Medusa usa só a parte que o seu pedido precisa.

A interface, a biblioteca, os downloads diretos, as conquistas e a sincronização dos saves rodam em um só programa, no seu PC. Alguns programas de apoio vão junto e só abrem quando são necessários: o Ludusavi (saves), o Rclone (Google Drive), o de torrents e o 7-Zip.

### Catálogo e recomendações

1. Você adiciona fontes em **Configurações → Downloads**. Cada fonte é um `.json` com nomes e links.
2. A Medusa junta as fontes, reconhece o mesmo jogo escrito de formas diferentes e busca capas e descrições em páginas públicas.
3. "Descobertas para você" compara esses jogos com os que você mais joga. O cálculo é feito no PC.

### Saves e Google Drive

1. A Medusa acha onde cada jogo salva, nesta ordem: a pasta que você escolheu, o manifesto do [Ludusavi](https://github.com/mtkennerly/ludusavi) (cerca de 19 mil jogos, atualizado sozinho toda semana), a regra do motor do jogo, o que ela viu o jogo gravar na última partida, a pasta do emulador e uma busca pelo nome do jogo.
2. Antes de abrir o jogo, ela confere se existe um save mais novo no Drive. Ao fechar, envia o que mudou.
3. Se o PC e o Drive tiverem saves diferentes, uma janela mostra as versões com data e tamanho, e você escolhe.
4. Antes de trocar um save do PC, ela guarda uma cópia para recuperação.

As horas jogadas também vão para o Drive, separadas por PC, e voltam junto quando você restaura um save em outro PC. Nada é contado duas vezes.

A conexão usa o [Rclone](https://github.com/rclone/rclone) e uma chave do Google **criada por você**. O assistente, dentro da própria Medusa, mostra cada passo. A permissão é a `drive.file`: a Medusa só enxerga os arquivos que ela mesma criou no Drive. Sem internet, os saves ficam no PC e são enviados depois.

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

No Windows, os componentes recomendados (.NET, DirectX e Visual C++) vêm do repositório público do Hydra, em uma versão fixa. Cada arquivo é conferido antes de ser executado.

## Privacidade e segurança

- A Medusa não tem conta, não tem telemetria e não envia dados para quem a desenvolve.
- Ela se conecta às fontes que você adiciona, aos sites dos downloads, à Steam, a páginas públicas de informações sobre jogos, ao Central de Traduções (com a Medusa em português), ao GitHub (componentes) e, se você ligar, ao Google Drive.
- Em torrents, outras pessoas conectadas ao mesmo arquivo podem ver o seu endereço IP, como em qualquer programa de torrent.
- A autorização do Google fica gravada na pasta de dados da Medusa, **sem criptografia**. Não compartilhe essa pasta. Se perder o PC ou o pen drive, [remova o acesso na sua conta Google](https://myaccount.google.com/permissions).

Leia a [Política de Privacidade](https://krizmi7.github.io/medusa/privacidade.html).

## Como ajudar

- Teste e conte o que quebrou em uma [issue](https://github.com/krizmi7/medusa/issues/new/choose). O formulário mostra o que informar.
- A Medusa ainda procura uma identidade visual definitiva. Se você é designer ou ilustrador, mande a sua ideia em uma issue.
- Quer mexer no código? O da 1.5 está no ramo [`linux`](https://github.com/krizmi7/medusa/tree/linux), que serve para Windows e Linux. Comece pelo [LEIA-ME](https://github.com/krizmi7/medusa/blob/linux/LEIA-ME.md) dele. O código no ramo `main` é o da 1.4.

## Uso de inteligência artificial

Boa parte do código, dos textos e das ferramentas da Medusa foi escrita com assistentes de IA.

## Créditos e licença

- [Hydra Launcher](https://github.com/hydralauncher/hydra), Copyright © 2024 Los Broxas: o aplicativo original.
- [Orthrus](https://github.com/mentalblank/orthrus): o fork usado como ponto de partida.
- [Ludusavi](https://github.com/mtkennerly/ludusavi), [Rclone](https://github.com/rclone/rclone), [libtorrent](https://libtorrent.org), [egui](https://github.com/emilk/egui), [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher), [7-Zip](https://www.7-zip.org) e [innoextract](https://constexpr.org/innoextract/).

Distribuída sob a [licença MIT](LICENSE). Os componentes de terceiros mantêm as próprias licenças.
