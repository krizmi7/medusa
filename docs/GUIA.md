# Guia de uso da Medusa

[Dados e atualização](#dados-e-atualização) · [Catálogo e downloads](#catálogo-e-downloads) · [Google Drive](#google-drive) · [Saves](#onde-a-medusa-procura-os-saves) · [Horas](#horas-jogadas) · [Conquistas](#conquistas) · [Perfil](#perfil) · [Capas](#capas-da-biblioteca) · [Modo Lite](#modo-lite) · [Fechar no X](#fechar-no-x)

## Dados e atualização

Tudo fica na pasta `dados`, dentro da pasta da Medusa. Para guardar no Windows (`%APPDATA%\Medusa`), apague o arquivo
`medusa-portatil.txt` antes de abrir pela primeira vez.

A Medusa não se atualiza sozinha. Quando sair uma versão nova, feche a Medusa e extraia o zip por cima: ele não traz a
pasta `dados`, então a sua continua lá.

Não dá para arrastar arquivos do Windows para a janela da Medusa. Use o botão de escolher arquivo.

## Catálogo e downloads

Adicione fontes em **Ajustes → Downloads**. Cada fonte é um `.json` com nomes e links. A Medusa junta as fontes,
reconhece o mesmo jogo escrito de formas diferentes e busca capas e descrições em páginas públicas. As recomendações são
calculadas no PC, pelos jogos que você mais joga.

Ela baixa por torrent, por link direto e pelos serviços Real-Debrid, AllDebrid, Premiumize e TorBox. Em torrents, outras
pessoas conectadas ao mesmo arquivo podem ver o seu endereço IP.

Os componentes recomendados (.NET, DirectX e Visual C++) vêm do repositório público do Hydra, em uma versão fixa. Cada
arquivo é conferido antes de ser executado.

## Google Drive

1. Abra **Ajustes → Salvar no Drive** e clique em **Criar a minha chave com o assistente**. O **Assistente do Google
   Drive**, que vem junto, mostra cada passo no Google, conecta a conta e liga a opção sozinho.
2. Se você já tem a chave, escolha o arquivo `client_secret_….json` baixado do Google Cloud. O navegador abre para
   você autorizar o acesso.
3. Em outro PC, conecte com a mesma conta do Google e a mesma chave.

A permissão usada é a `drive.file`: a Medusa só enxerga os arquivos que ela mesma criou. Tudo fica na pasta
**Medusa Launcher** do seu Drive:

- `BIBLIOTECA.json`: jogos, horas jogadas (separadas por PC), coleções, favoritos e conquistas com a origem.
- `PERFIL.json`: nome, avatar e nível.
- `FONTES.json.gz`: as fontes de jogos que você adicionou.
- `Saves/`: os saves de cada jogo, com histórico de versões. Cada backup leva também as horas daquele jogo.

Antes de abrir um jogo, a Medusa confere se há um save mais novo no Drive; ao fechar, envia o que mudou. Sem internet,
tudo fica no PC e é enviado depois. Para sincronizar sem abrir o jogo, use **Sincronizar agora** na aba de saves da página do jogo.

A autorização do Google fica gravada na pasta `dados`, **sem criptografia**. Não compartilhe essa pasta. Se perder o PC
ou o pen drive, [remova o acesso na sua conta Google](https://myaccount.google.com/permissions).

### Quando o PC e o Drive têm saves diferentes

Uma janela mostra as versões com data e tamanho. Escolha a do PC, uma das versões do Drive ou **Decidir depois**.
Antes de trocar um save do PC, a Medusa guarda uma cópia de recuperação (pasta `libre\saves` dos dados, prefixo
`recovery-`). Arquivos extras que existam no PC não são apagados.

## Onde a Medusa procura os saves

Ela segue esta ordem e usa o primeiro lugar que der certo:

1. a pasta que você escolheu na aba **Saves** do jogo;
2. o [manifesto do Ludusavi](https://github.com/mtkennerly/ludusavi-manifest) (cerca de 19 mil jogos, vindo da
   PCGamingWiki), atualizado sozinho uma vez por semana;
3. a regra do motor do jogo (RPG Maker, Ren'Py, Unity, Unreal, GameMaker, Godot);
4. o que ela aprendeu na última partida (arquivos gravados enquanto o jogo estava aberto);
5. a pasta do emulador Goldberg/GSE;
6. uma busca pelo nome do jogo nas pastas comuns de save.

## Horas jogadas

A Medusa conta o tempo enquanto o jogo está aberto. As horas de cada PC ficam separadas: ao juntar com o Drive, nada
é contado duas vezes nem perdido. Se o próprio jogo grava as horas no save (como os do RPG Maker), esse valor vira o
mínimo, para as horas acompanharem o progresso depois de restaurar um save.

## Conquistas

Nenhuma conquista é marcada por suposição. A lista oficial da Steam do jogo é o gabarito, e cada conquista mostra de
onde veio a prova:

- **Steam:** lida da cópia que a Steam guarda no seu PC.
- **Goldberg/Emulador:** lida dos arquivos do emulador que já está no jogo.
- **Local da Medusa:** comprovada pelo save. Funciona em:
  - **qualquer jogo de RPG Maker** (XP, VX, VX Ace, MV, MZ) com conquistas na Steam: "derrotar X" vira a vitória na
    batalha contra X (uma marca que o jogo grava só quando você vence) e "obter X" vira ter o item X no inventário;
  - **jogos que guardam o próprio registro de conquistas**: o arquivo `persistent` do Ren'Py, o registro do Windows
    usado por jogos Unity e saves em JSON, INI ou XML. Só valem os nomes internos exatos das conquistas da Steam,
    marcados como feitos;
  - Cuphead e BLACK SOULS, com regras próprias.

Quando o save não consegue provar uma conquista (finais, missões, conversas), a página do jogo mostra o motivo.

Se o jogo já usa o Goldberg ou o GSE, a Medusa pode completar a lista de conquistas na configuração dele. Ela guarda uma
cópia antes e não instala nem troca nenhuma DLL.

O XP depende de quantos jogadores da Steam têm a conquista: as comuns valem cerca de 10 e as mais raras chegam a 350.
Completar um jogo dá um bônus. Nada é enviado para a Steam.

## Perfil

Em **Editar perfil** você troca o avatar, o banner e o fundo da página. Com um banner escolhido, **Aparência do banner**
tem duas opções: **Imagem original**, com as cores e o brilho da imagem, e **Imagem escurecida**, mais discreta. A
escolha vai junto com o perfil para o Drive.

## Capas da biblioteca

A Medusa procura a capa de cada jogo nesta ordem: a que você escolheu, a capa vertical da Steam, a da Wikipédia e a imagem
larga da loja. A imagem aparece sempre inteira: se não tiver o formato da capa, o espaço que sobra recebe a própria imagem
desfocada. Sem nenhuma, aparece o ícone do jogo com o nome.

## Modo Lite

Em **Ajustes → Geral** ou no item **Modo Lite** da barra lateral. A Medusa reinicia numa janela compacta, sem
aceleração de vídeo, efeitos ou tarefas de fundo dispensáveis. **Interface completa**, no rodapé, volta ao normal.
Downloads em andamento continuam depois do reinício. Com um jogo aberto, a troca é recusada.

## Fechar no X

Por padrão, o X fecha a Medusa. Para que ele só esconda a janela na bandeja, desmarque **Encerrar o Medusa em vez de
apenas minimizá-lo ao fechar** em **Ajustes → Geral**.
