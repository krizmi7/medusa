# Assistente do Google Drive

Programa separado, em C#, que guia a criação da chave do Google e conecta a conta à Medusa. Vai junto no zip, ao lado do
`Medusa.exe`. Para usar, veja o [guia](../docs/GUIA.md#google-drive).

| Arquivo | O que tem |
| --- | --- |
| `Assistente.Core.cs` | Validação da chave, conexão e gravação |
| `Assistente.UI.cs`, `Assistente.Controles.cs` | Janela e botões |
| `Assistente.Testes.cs` | Testes |
| `compilar-assistente.cmd` | Compila com o .NET Framework que já vem no Windows |
