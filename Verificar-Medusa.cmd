@echo off
rem Medusa - verificacoes: typecheck (main e interface) + testes de XP e conquistas locais.
rem Resultado em logs-verificacao\verificacao.log (e .status = OK ou FALHOU).
setlocal
cd /d "%~dp0"
set "NODE=%~dp0..\toolchain\node\node.exe"
if not exist "%NODE%" set "NODE=node"
set "OUT=%~dp0logs-verificacao"
if not exist "%OUT%" mkdir "%OUT%"
set "LOG=%OUT%\verificacao.log"
set "BS=E:\Torrent jogos\Black Souls Remastered V 0.6.7h PT-BR"
set "FALHA=0"

echo Medusa - verificacao %date% %time% > "%LOG%"

echo === typecheck: processo principal ===>> "%LOG%"
"%NODE%" node_modules\typescript\bin\tsc --noEmit -p tsconfig.node.json --composite false >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] typecheck node>> "%LOG%") else (echo [OK] typecheck node>> "%LOG%")

echo === typecheck: interface ===>> "%LOG%"
"%NODE%" node_modules\typescript\bin\tsc --noEmit -p tsconfig.web.json --composite false >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] typecheck web>> "%LOG%") else (echo [OK] typecheck web>> "%LOG%")

echo === testes: XP e nivel ===>> "%LOG%"
"%NODE%" scripts\medusa\test-progression.cjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-progression>> "%LOG%") else (echo [OK] test-progression>> "%LOG%")

echo === testes: conquistas locais (BLACK SOULS) ===>> "%LOG%"
if exist "%BS%\Game.ini" (
  "%NODE%" scripts\medusa\test-black-souls.mjs "%BS%" >> "%LOG%" 2>&1
) else (
  "%NODE%" scripts\medusa\test-black-souls.mjs >> "%LOG%" 2>&1
)
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-black-souls>> "%LOG%") else (echo [OK] test-black-souls>> "%LOG%")

echo === testes: localizador de saves ===>> "%LOG%"
if exist "%BS%\Game.ini" (
  "%NODE%" scripts\medusa\test-save-locator.cjs "%BS%" >> "%LOG%" 2>&1
) else (
  "%NODE%" scripts\medusa\test-save-locator.cjs >> "%LOG%" 2>&1
)
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-save-locator>> "%LOG%") else (echo [OK] test-save-locator>> "%LOG%")

echo === testes: memoria, fontes e encerramento ===>> "%LOG%"
"%NODE%" scripts\medusa\test-eficiencia.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-eficiencia>> "%LOG%") else (echo [OK] test-eficiencia>> "%LOG%")

echo === testes: registro de conquistas ===>> "%LOG%"
"%NODE%" scripts\medusa\test-conquistas.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-conquistas>> "%LOG%") else (echo [OK] test-conquistas>> "%LOG%")
"%NODE%" scripts\medusa\test-identificador.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-identificador>> "%LOG%") else (echo [OK] test-identificador>> "%LOG%")

echo === testes: senha do Rclone ===>> "%LOG%"
"%NODE%" scripts\medusa\test-rclone.cjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-rclone>> "%LOG%") else (echo [OK] test-rclone>> "%LOG%")

echo === testes: recados com o assistente do Drive ===>> "%LOG%"
"%NODE%" scripts\medusa\test-drive-link.cjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-drive-link>> "%LOG%") else (echo [OK] test-drive-link>> "%LOG%")

echo === testes: identificacao de jogos pelo .exe ===>> "%LOG%"
"%NODE%" scripts\medusa\test-identificacao.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-identificacao>> "%LOG%") else (echo [OK] test-identificacao>> "%LOG%")

echo === testes: capas da biblioteca ===>> "%LOG%"
"%NODE%" scripts\medusa\test-capas.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-capas>> "%LOG%") else (echo [OK] test-capas>> "%LOG%")
"%NODE%" scripts\medusa\test-idiomas.cjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-idiomas>> "%LOG%") else (echo [OK] test-idiomas>> "%LOG%")

echo === testes: tempo de jogo e horas nos saves ===>> "%LOG%"
"%NODE%" scripts\medusa\test-drive.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-drive>> "%LOG%") else (echo [OK] test-drive>> "%LOG%")
"%NODE%" scripts\medusa\test-tempo.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-tempo>> "%LOG%") else (echo [OK] test-tempo>> "%LOG%")
"%NODE%" scripts\medusa\test-downloads.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-downloads>> "%LOG%") else (echo [OK] test-downloads>> "%LOG%")
"%NODE%" scripts\medusa\test-rpgmaker.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-rpgmaker>> "%LOG%") else (echo [OK] test-rpgmaker>> "%LOG%")
"%NODE%" scripts\medusa\test-registros.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-registros>> "%LOG%") else (echo [OK] test-registros>> "%LOG%")

echo === testes: jogos repetidos na biblioteca ===>> "%LOG%"
"%NODE%" scripts\medusa\test-duplicados.mjs >> "%LOG%" 2>&1
if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-duplicados>> "%LOG%") else (echo [OK] test-duplicados>> "%LOG%")

echo === testes: saves e Google Drive (simulado) ===>> "%LOG%"
if exist scripts\ambiente\test-saves.cjs (
  "%NODE%" scripts\ambiente\test-saves.cjs >> "%LOG%" 2>&1
  if errorlevel 1 (set "FALHA=1" & echo [FALHOU] test-saves>> "%LOG%") else (echo [OK] test-saves>> "%LOG%")
)

if "%FALHA%"=="0" (echo OK> "%OUT%\verificacao.status") else (echo FALHOU> "%OUT%\verificacao.status")
echo.
type "%OUT%\verificacao.status"
echo Detalhes: %LOG%
if "%FALHA%"=="1" if not defined HL_NOPAUSE pause
exit /b %FALHA%
