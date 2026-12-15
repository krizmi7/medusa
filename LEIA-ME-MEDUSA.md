# Medusa no Windows

> A numeração recomeçou em 1.1. Os números 4.x citados abaixo são das versões de teste anteriores.

O Medusa é o antigo **Hydra Livre**, com nova identidade. Ele é derivado do Hydra Launcher (licença MIT);
os créditos e a licença originais estão em `LICENSE-Hydra.txt` e `libre/THIRD-PARTY-HYDRA.txt`.

## Troca de nome sem perda de dados

- Quem já usava o Hydra Livre continua com a mesma pasta de dados (`%APPDATA%\Hydra Livre Local`): biblioteca,
  configurações, conquistas, perfil, conexão com o Google Drive e estado dos saves seguem iguais.
  Instalações novas usam `%APPDATA%\Medusa`.
- No Google Drive a pasta do Medusa se chama `Medusa Launcher` (saves, histórico e perfil) desde a 4.0.1. Até a
  4.0.0 ela se chamava `HydraLivre`: a 4.0.1 renomeia a pasta antiga sozinha na primeira vez que usa o Drive (ou junta
  o conteúdo dela à nova, sem sobrescrever nada, se as duas existirem). Atualize o Medusa em todos os PCs: as versões
  até a 4.0.0 só enxergam a pasta `HydraLivre`. Não renomeie a pasta à mão.
- Atalhos e links antigos (`hydralivre://`) continuam funcionando; os novos usam `medusa://`.
- A Medusa não registra mais o `hydralauncher://` (protocolo do Hydra original). Fontes entram pelo arquivo .json
  (Ajustes → Downloads → Adicionar fonte). Se uma versão antiga tinha pegado esse link para si, ela o devolve ao abrir.
- O instalador do Medusa é separado do antigo. Depois de abrir o Medusa uma vez, o "Hydra Livre Local" pode ser
  desinstalado: a desinstalação não apaga a pasta de dados.

## Fechar no X

Desde a 4.0.1, clicar no X fecha o Medusa (opção "Encerrar o Medusa em vez de apenas minimizá-lo ao fechar" ligada
por padrão).
Quem preferir que o X apenas esconda o Medusa na bandeja pode desmarcar a opção em **Ajustes → Geral**; quem já tinha
escolhido isso antes continua com a escolha.

## Independência do Hydra

- Nenhum serviço do Hydra é usado: catálogo, perfil, conquistas e saves funcionam no PC ou no seu Google Drive.
- Componentes recomendados para jogos: vêm do repositório público do Hydra Launcher
  (`hydralauncher/hydra-common-redist`), mas sempre numa versão fixa e com cada arquivo conferido (SHA-256) antes de
  rodar como administrador — se o repositório mudar ou sumir, nada diferente é executado.
- Código completo: `tools\43-gerar-codigo-fonte.cmd` gera `Medusa-<versão>-codigo-fonte.zip` (não depende do ZIP do
  Hydra nem do kit de reconstrução).

## Modo Lite

Em **Ajustes → Geral** (logo abaixo do Big Picture) ou no item **Modo Lite** da barra lateral. O Medusa reinicia numa
janela compacta, sem aceleração de vídeo, efeitos ou tarefas de fundo dispensáveis. **Interface completa**, no rodapé
da janela compacta, reinicia de volta. O topo da janela compacta mostra só o nome (Medusa Lite), sem o emblema. Downloads em andamento são retomados depois do reinício; com um jogo aberto a
troca é recusada, para não perder o tempo de jogo nem o envio do save.

## Google Drive

1. Abra **Configurações → Salvar no Drive**. Use o Client ID e o Client Secret de um cliente OAuth **App para computador** com a API do Google Drive habilitada. Clique em **Salvar e reconectar o Google Drive** e autorize no navegador. Se já houver uma conexão, ative **Salvar no meu Google Drive**.
2. Em outro PC, autorize com a mesma conta do Google e o mesmo Client ID. O Rclone usa o escopo `drive.file`, voltado aos arquivos criados pelo aplicativo OAuth.
3. A sincronização automática busca um backup antes de jogar e envia as alterações ao fechar. Para usar sem abrir o jogo, vá em **Configurações do jogo → Backups → Sincronizar no Google Drive**.
4. Para jogos ausentes do manifesto do Ludusavi, adicione o executável à biblioteca. Em **Backups → Gerenciar arquivos**, selecione o modo manual e a pasta específica dos saves. Nos dois PCs, use o mesmo nome na biblioteca para esse jogo.

## Quando há duas versões

O app compara o conteúdo do save local e a última revisão sincronizada com o histórico no Drive. Escolha a versão local, uma das revisões no Drive ou **Decidir depois**. O app preserva as revisões anteriores. As cópias locais de recuperação ficam em `%APPDATA%\Hydra Livre Local\libre\saves`, na pasta do jogo, com prefixo `recovery-`.

A restauração valida os caminhos locais e confere os arquivos após a aplicação. Arquivos extras existentes no PC são preservados. Dados do Registro permanecem no backup do Ludusavi e podem ser tratados por ele. A sincronização automática abrange arquivos de save no Windows.

## Verificação

A partir da pasta do projeto com as dependências instaladas:

```powershell
node scripts/hydralivre/test-saves.cjs
```

A suíte usa perfis fictícios e um diretório local como destino do Rclone. A conta real do Google Drive pode ser validada no próprio app.

