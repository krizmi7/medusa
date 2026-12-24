# Medusa

**Launcher de jogos para Windows, de código aberto, sem conta e sem servidor próprio.**

**[Baixar](https://github.com/krizmi7/medusa/releases/latest)** · [Guia de uso](docs/GUIA.md) · [Relatar um erro](https://github.com/krizmi7/medusa/issues/new/choose) · [Privacidade](https://krizmi7.github.io/medusa/privacidade.html)

> [!NOTE]
> Em **fase de testes**. Fork independente do [Hydra Launcher](https://github.com/hydralauncher/hydra), sem ligação com a equipe dele.

## O que ela faz

| Parte | O que você tem |
| --- | --- |
| **Biblioteca** | Capas, coleções e tempo de jogo. Reconhece o jogo pelo `.exe` |
| **Downloads** | Torrent, link direto e debrid, pelas fontes que você adicionar |
| **Saves** | Acha onde o jogo salva e, se você quiser, envia para o seu Google Drive |
| **Conquistas** | Mostra a origem de cada uma e dá XP pela raridade |
| **Big Picture** | Tela cheia, para usar com controle |
| **Modo Lite** | Tela mais leve, para PCs fracos |

A Medusa **não hospeda, não indexa e não inclui jogos**. Baixe só o que você tem direito de usar.

## Diferenças para o Hydra

| | Hydra 3.9.9 | Medusa |
| --- | --- | --- |
| **Conta** | Do Hydra, para os recursos online | Não tem: o perfil fica no PC |
| **Catálogo** | Vem do servidor do Hydra | Montado no PC |
| **Saves na nuvem** | Hydra Cloud, por assinatura | Seu Google Drive |
| **Amigos e avaliações** | Tem | Não tem |
| **Conquistas** | Enviadas à conta | Ficam no PC, com origem e XP |
| **Base** | Electron | Tauri e WebView2 |
| **Sistemas** | Windows e Linux | Windows 10 e 11 |

As fontes `.json` do Hydra continuam funcionando.

## Como usar

| Para… | Faça assim |
| --- | --- |
| **Instalar** | Baixe o [zip](https://github.com/krizmi7/medusa/releases/latest), extraia fora de `Arquivos de Programas` e abra o `Medusa.exe` |
| **Atualizar** | Feche a Medusa e extraia a versão nova por cima |
| **Cuidar dos seus dados** | Eles ficam na pasta `dados`. **Não compartilhe essa pasta:** ela guarda o acesso ao seu Google Drive, sem criptografia |

## Ajude o projeto

| Se você… | Então |
| --- | --- |
| **Achou um erro** | [Abra uma issue](https://github.com/krizmi7/medusa/issues/new/choose) |
| **É designer** | A Medusa procura uma identidade visual. Mande a sua ideia em uma issue |
| **Quer mexer no código** | Veja a [documentação](docs/README.md) |

## Créditos

Feita a partir do [Hydra Launcher](https://github.com/hydralauncher/hydra) (© 2024 Los Broxas) e do [Orthrus](https://github.com/mentalblank/orthrus), com [outros projetos abertos](docs/CREDITOS.txt). Boa parte do código e dos textos foi escrita com assistentes de IA.

[Licença MIT](LICENSE). Os componentes de terceiros mantêm as próprias licenças.
