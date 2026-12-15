@echo off
rem Medusa (Tauri) - recompila e abre a versao de teste com uma COPIA dos dados da versao portatil 4.0.1.
setlocal
cd /d "%~dp0"
set "ORIGEM=E:\Medusa-4.0.1-portatil"
set "DESTINO=%~dp0dist-tauri\Medusa-4.1.1"
set "HL_NOPAUSE=1"

echo === 1/3 Recompilando (interface, processo principal, Medusa.exe e pasta) ===
set "HL_ETAPA=interface"
call "%~dp0Compilar-Tauri.cmd"
if errorlevel 1 (
  echo A compilacao falhou. Veja logs-compilacao-tauri.
  pause
  exit /b 1
)

echo.
echo === 2/3 Copiando os dados de teste (copia; o original em E: nao e alterado) ===
if not exist "%DESTINO%\dados\hydra-db" (
  copy /y "%ORIGEM%\medusa-portatil.txt" "%DESTINO%\" >nul
  rem Sem os caches do Electron (Cache, GPUCache, Code Cache...) nem os redistribuiveis baixados.
  robocopy "%ORIGEM%\dados" "%DESTINO%\dados" /E /R:1 /W:1 /NFL /NDL /NJH /NP /XD Cache "Code Cache" GPUCache DawnGraphiteCache DawnWebGPUCache CommonRedist "Service Worker" blob_storage Crashpad
  if errorlevel 8 (
    echo Falha ao copiar os dados.
    pause
    exit /b 1
  )
) else (
  echo Dados de teste ja estao la.
)

echo.
echo === 3/3 Abrindo a Medusa (Tauri) ===
start "" "%DESTINO%\Medusa.exe"
exit /b 0
