@echo off
rem Etapas da compilacao Tauri. Chamado por Compilar-Tauri.cmd (HL_T e HL_LOGS definidos).
setlocal
call "%~dp0..\hydralivre\env.cmd"
for %%I in ("%~dp0..\..") do set "R=%%~fI"
cd /d "%R%"
set "L=%HL_LOGS%"
set "LOG=%L%\02-compilar.log"
del "%L%\compilacao.status" 2>nul
echo Inicio %date% %time% > "%LOG%"
rem HL_ETAPA=rust: pula as etapas JavaScript/Python ja feitas (refaz processo principal, Medusa.exe e pasta).
if /i "%HL_ETAPA%"=="rust" goto prepare
rem HL_ETAPA=interface: pula dependencias e Python (refaz modulo nativo, interface, processo principal, Medusa.exe e pasta).
if /i "%HL_ETAPA%"=="interface" goto interface

echo [%time%] yarn install >> "%LOG%"
echo [1/8] Dependencias JavaScript...
call yarn install --frozen-lockfile --ignore-scripts --network-timeout 600000 > "%L%\02a-yarn.log" 2>&1
if errorlevel 1 goto fail

rem :interface vem antes do modulo nativo: os nomes de jogos em Rust (titles.rs) ficam sempre em dia.
:interface
echo [%time%] modulo nativo >> "%LOG%"
echo [2/8] Modulo nativo (Rust, para o Node)...
call node scripts\build-native-addon.cjs > "%L%\02b-native.log" 2>&1
if errorlevel 1 goto fail
if /i "%HL_ETAPA%"=="interface" goto react

echo [%time%] python rpc >> "%LOG%"
echo [3/8] Servico de torrent (Python)...
if exist medusa-downloads rmdir /s /q medusa-downloads
python python_rpc\setup.py build > "%L%\02c-python.log" 2>&1
if errorlevel 1 goto fail

:react
echo [%time%] interface >> "%LOG%"
echo [4/8] Interface (React)...
call node_modules\.bin\electron-vite build > "%L%\02d-interface.log" 2>&1
if errorlevel 1 goto fail

:prepare
echo [%time%] prepare >> "%LOG%"
echo [5/8] Processo principal sem Electron...
call node tauri\build\build.mjs prepare > "%L%\02e-prepare.log" 2>&1
if errorlevel 1 goto fail

:cargo
echo [%time%] cargo >> "%LOG%"
echo [6/8] Medusa.exe (Rust/Tauri) - a primeira vez demora bastante...
set "CARGO_TARGET_DIR=%R%\tauri\src-tauri\target"
call cargo build --release --manifest-path tauri\src-tauri\Cargo.toml > "%L%\02f-cargo.log" 2>&1
if errorlevel 1 goto fail

echo [%time%] package >> "%LOG%"
echo [7/8] Montando a pasta da Medusa...
call node tauri\build\build.mjs package > "%L%\02g-package.log" 2>&1
if errorlevel 1 goto fail

echo [%time%] zip >> "%LOG%"
echo [8/8] Compactando...
set /p DIST=<"%R%\dist-tauri\saida.txt"
for %%I in ("%DIST%") do set "DISTNAME=%%~nxI"
if exist "%R%\dist-tauri\%DISTNAME%-tauri.zip" del "%R%\dist-tauri\%DISTNAME%-tauri.zip"
rem O zip e para distribuir: sem dados de teste e sem ferramentas de desenvolvedor.
tar -a -c -f "%R%\dist-tauri\%DISTNAME%-tauri.zip" --exclude "%DISTNAME%/dados" --exclude "%DISTNAME%/medusa-devtools.txt" -C "%R%\dist-tauri" "%DISTNAME%" >> "%LOG%" 2>&1

dir /b "%R%\dist-tauri" >> "%LOG%"
echo [%time%] OK >> "%LOG%"
echo OK> "%L%\compilacao.status"
exit /b 0
:fail
echo [%time%] FALHOU >> "%LOG%"
echo ERRO> "%L%\compilacao.status"
exit /b 1
