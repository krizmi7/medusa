@echo off
rem Medusa (Tauri) - compila a versao sem Electron usando as mesmas ferramentas portateis do Compilar.cmd.
rem Nada e instalado no sistema: Node, Yarn, Git, Python 3.9, MinGW e Rust (GNU) ficam em HL_T.
rem Resultado: dist-tauri\Medusa-<versao>\ (pasta pronta) e dist-tauri\Medusa-<versao>-tauri.zip
setlocal
cd /d "%~dp0"
if not defined HL_T (
  if exist "%~dp0..\toolchain\node\node.exe" (
    for %%I in ("%~dp0..\toolchain") do set "HL_T=%%~fI"
  ) else (
    set "HL_T=%LOCALAPPDATA%\Medusa-compilacao\toolchain"
  )
)
if not defined HL_LOGS set "HL_LOGS=%~dp0logs-compilacao-tauri"
if not exist "%HL_LOGS%" mkdir "%HL_LOGS%"
echo Ferramentas: %HL_T%
echo Registros:   %HL_LOGS%
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\ambiente\preparar-ambiente.ps1" -T "%HL_T%" -Logs "%HL_LOGS%" -Root "%~dp0."
if errorlevel 1 (
  echo ERRO> "%HL_LOGS%\compilacao.status"
  echo Falha ao preparar as ferramentas. Veja %HL_LOGS%\01-preparar-ambiente.log
  if not defined HL_NOPAUSE pause
  exit /b 1
)
call "%~dp0scripts\medusa-tauri\compilar.cmd"
set "RC=%errorlevel%"
if "%RC%"=="0" (echo. & echo Pronto. Medusa Tauri em %~dp0dist-tauri) else (echo. & echo A compilacao falhou. Veja os registros em %HL_LOGS%)
if not defined HL_NOPAUSE pause
exit /b %RC%
