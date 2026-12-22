@echo off
rem A Medusa: compila o Assistente do Google Drive com o csc do .NET Framework 4 (vem no Windows).
rem Resultado: assistente\Assistente-Google-Drive-Medusa.exe e assistente\compilar.log
setlocal
cd /d "%~dp0"
set "CSC=%SystemRoot%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%SystemRoot%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
"%CSC%" /nologo /target:winexe /optimize+ /codepage:65001 /platform:anycpu /win32icon:"%~dp0..\build\icon.ico" ^
  /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /r:Microsoft.VisualBasic.dll ^
  /out:"%~dp0Assistente-Google-Drive-Medusa.exe" ^
  "%~dp0Assistente.Core.cs" "%~dp0Assistente.Controles.cs" "%~dp0Assistente.UI.cs" "%~dp0Assistente.Testes.cs" > "%~dp0compilar.log" 2>&1
set "RC=%errorlevel%"
echo codigo %RC% >> "%~dp0compilar.log"
exit /b %RC%
