# Medusa

**Launcher de jogos para Windows 10 e 11, de código aberto, sem conta e sem servidor próprio.**

**[Baixar](https://github.com/krizmi7/medusa/releases/latest)** · [Guia de uso](docs/GUIA.md) · [Relatar um erro](https://github.com/krizmi7/medusa/issues/new/choose) · [Privacidade](https://krizmi7.github.io/medusa/privacidade.html)

> [!NOTE]
> A Medusa é um fork independente do [Hydra Launcher](https://github.com/hydralauncher/hydra) 3.9.9, sem ligação com a equipe do Hydra. Está em **fase de testes**: podem aparecer erros.

## O que ela faz

- **Biblioteca:** reúne seus jogos com capas, coleções e tempo de jogo. Reconhece sozinha os que você adiciona pelo `.exe`.
- **Downloads:** por torrent, link direto ou serviços debrid, a partir das fontes `.json` que você escolher.
- **Saves:** acha onde cada jogo salva e sincroniza com o **seu** Google Drive.
- **Conquistas:** mostra de onde veio cada uma e dá XP pela raridade. Nenhuma é marcada por suposição.
- **Big Picture:** tudo em tela cheia, para usar com controle.
- **Modo Lite:** uma tela mais leve, para PCs fracos.

A Medusa **não hospeda, não indexa e não inclui jogos**. Baixe só o que você tem direito de usar.

## O que muda em relação ao Hydra

- O perfil fica no seu PC, sem conta.
- Os saves vão para o seu Google Drive, sem assinatura.
- Não há amigos, avaliações nem comentários.
- Usa Tauri e o WebView2 do Windows no lugar do Electron.

As fontes no formato do Hydra continuam funcionando.

## Como usar

1. Baixe o `Medusa-<versão>-portatil.zip` em [Releases](https://github.com/krizmi7/medusa/releases/latest).
2. Extraia em uma pasta comum, fora de `Arquivos de Programas`.
3. Abra o `Medusa.exe`.

Para atualizar, feche a Medusa e extraia a versão nova por cima. Seus dados ficam na pasta `dados` e continuam lá.

> [!CAUTION]
> Não compartilhe a pasta `dados`. Se você ligar o Google Drive, a autorização da sua conta fica nela, sem criptografia.

## Como ajudar

Conte o que quebrou em uma [issue](https://github.com/krizmi7/medusa/issues/new/choose). A Medusa também procura uma identidade visual: se você é designer ou ilustrador, mande a sua ideia. Para mexer no código, veja a [documentação](docs/README.md).

## Créditos e licença

Feita a partir do [Hydra Launcher](https://github.com/hydralauncher/hydra) (Copyright © 2024 Los Broxas) e do fork [Orthrus](https://github.com/mentalblank/orthrus). Usa [outros projetos abertos](docs/CREDITOS.txt), como Ludusavi, Rclone e libtorrent.

Boa parte do código e dos textos foi escrita com assistentes de IA.

[Licença MIT](LICENSE). Os componentes de terceiros mantêm as próprias licenças.
