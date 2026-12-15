@echo off
rem Etapas de compilacao. Chamado por Compilar.cmd (HL_T e HL_LOGS definidos).
setlocal
call "%~dp0env.cmd"
for %%I in ("%~dp0..\..") do set "R=%%~fI"
cd /d "%R%"
set "L=%HL_LOGS%"
set "LOG=%L%\02-compilar.log"
del "%L%\compilacao.status" 2>nul
echo Inicio %date% %time% > "%LOG%"

echo [%time%] yarn install >> "%LOG%"
echo Instalando dependencias JavaScript...
call yarn install --frozen-lockfile --ignore-scripts --network-timeout 600000 > "%L%\02a-yarn.log" 2>&1
if errorlevel 1 goto fail

echo [%time%] modulo nativo (Rust) >> "%LOG%"
echo Compilando modulo nativo (Rust)...
call node scripts\build-native-addon.cjs > "%L%\02b-native.log" 2>&1
if errorlevel 1 goto fail

echo [%time%] python rpc (cx_Freeze) >> "%LOG%"
echo Empacotando servico de torrent (Python)...
if exist medusa-downloads rmdir /s /q medusa-downloads
python python_rpc\setup.py build > "%L%\02c-python.log" 2>&1
if errorlevel 1 goto fail

echo [%time%] typecheck (informativo) >> "%LOG%"
echo Verificando tipos...
call node_modules\.bin\tsc --noEmit -p tsconfig.node.json --composite false > "%L%\02d-typecheck.log" 2>&1
echo node exit %errorlevel% >> "%L%\02d-typecheck.log"
call node_modules\.bin\tsc --noEmit -p tsconfig.web.json --composite false >> "%L%\02d-typecheck.log" 2>&1
echo web exit %errorlevel% >> "%L%\02d-typecheck.log"

echo [%time%] electron-vite build >> "%LOG%"
echo Gerando o aplicativo...
call node_modules\.bin\electron-vite build > "%L%\02e-vite.log" 2>&1
if errorlevel 1 goto fail

rem winCodeSign contem links simbolicos de macOS que o Windows sem modo desenvolvedor nao extrai.
set "WCS=%ELECTRON_BUILDER_CACHE%\winCodeSign\winCodeSign-2.6.0"
if not exist "%WCS%\rcedit-x64.exe" (
  echo [%time%] winCodeSign >> "%LOG%"
  powershell -NoProfile -Command "$ProgressPreference='SilentlyContinue'; New-Item -ItemType Directory -Force '%ELECTRON_BUILDER_CACHE%\winCodeSign' | Out-Null; Invoke-WebRequest 'https://github.com/electron-userland/electron-builder-binaries/releases/download/winCodeSign-2.6.0/winCodeSign-2.6.0.7z' -OutFile '%ELECTRON_BUILDER_CACHE%\winCodeSign\wcs.7z' -UseBasicParsing" >> "%LOG%" 2>&1
  binaries\7z.exe x -y "-o%WCS%" "%ELECTRON_BUILDER_CACHE%\winCodeSign\wcs.7z" -xr!darwin >> "%LOG%" 2>&1
  del "%ELECTRON_BUILDER_CACHE%\winCodeSign\wcs.7z" 2>nul
)

echo [%time%] electron-builder >> "%LOG%"
echo Criando instalador e versao portatil...
rem Saida em "release"; se algum processo travar a pasta, usa "release-b".
set "OUT=release"
if exist "%OUT%" rmdir /s /q "%OUT%"
if exist "%OUT%" set "OUT=release-b"
if exist "%OUT%" rmdir /s /q "%OUT%"
>"%L%\saida.txt" echo %R%\%OUT%
call node_modules\.bin\electron-builder --win --publish never -c.directories.output=%OUT% > "%L%\02f-builder.log" 2>&1
if errorlevel 1 goto fail

dir /b "%OUT%" >> "%LOG%"
echo [%time%] OK >> "%LOG%"
echo OK> "%L%\compilacao.status"
exit /b 0
:fail
echo [%time%] FALHOU >> "%LOG%"
echo ERRO> "%L%\compilacao.status"
exit /b 1
