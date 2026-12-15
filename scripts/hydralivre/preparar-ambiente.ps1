# Medusa - baixa ferramentas portateis (Node 22, Yarn 1, MinGit, Python 3.9, Rust GNU) em $T
param([Parameter(Mandatory)][string]$T, [Parameter(Mandatory)][string]$Logs, [Parameter(Mandatory)][string]$Root)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
New-Item -ItemType Directory -Force $T, $Logs | Out-Null
$log = Join-Path $Logs '01-preparar-ambiente.log'
"Inicio $(Get-Date -Format s)" | Set-Content $log
function Say($m){ $l = "[$(Get-Date -Format HH:mm:ss)] $m"; Add-Content $log $l; Write-Host $l }
function Native([string]$exe, [string[]]$a){
  $ErrorActionPreference = 'Continue'
  $out = & $exe @a 2>&1 | ForEach-Object { "$_" }
  $code = $LASTEXITCODE
  $out | Add-Content $log
  if($code -ne 0){ throw "$exe $($a -join ' ') saiu com codigo $code" }
}
function Fetch($url,$out){ if(!(Test-Path $out)){ Say "Baixando $url"; Invoke-WebRequest $url -OutFile "$out.part" -UseBasicParsing; Move-Item "$out.part" $out -Force } }
try {
  if(!(Test-Path "$T\node\node.exe")){
    Fetch 'https://nodejs.org/dist/v22.21.0/node-v22.21.0-win-x64.zip' "$T\node.zip"
    Native tar @('-xf', "$T\node.zip", '-C', $T); Rename-Item "$T\node-v22.21.0-win-x64" 'node'; Remove-Item "$T\node.zip"
  }
  $env:PATH = "$T\node;$env:PATH"
  if(!(Test-Path "$T\node\yarn.cmd")){ Native "$T\node\npm.cmd" @('install','-g','yarn@1.22.22','--prefix',"$T\node") }
  Say "node $(& "$T\node\node.exe" -v) / yarn $(& "$T\node\yarn.cmd" -v)"

  if(!(Test-Path "$T\git\cmd\git.exe")){
    Fetch 'https://github.com/git-for-windows/git/releases/download/v2.47.1.windows.1/MinGit-2.47.1-64-bit.zip' "$T\mingit.zip"
    New-Item -ItemType Directory -Force "$T\git" | Out-Null; Native tar @('-xf', "$T\mingit.zip", '-C', "$T\git"); Remove-Item "$T\mingit.zip"
  }
  Say "$(& "$T\git\cmd\git.exe" --version)"

  $py = "$T\python\tools\python.exe"
  if(!(Test-Path $py)){
    Fetch 'https://www.nuget.org/api/v2/package/python/3.9.13' "$T\python.zip"
    New-Item -ItemType Directory -Force "$T\python" | Out-Null; Native tar @('-xf', "$T\python.zip", '-C', "$T\python"); Remove-Item "$T\python.zip"
  }
  $env:PIP_CACHE_DIR = "$T\cache\pip"
  Native $py @('-m','pip','install','--disable-pip-version-check','--no-warn-script-location','-r',"$Root\requirements.txt")
  Native $py @('-c','import libtorrent, cx_Freeze; print("libtorrent", libtorrent.__version__, "cx_Freeze", cx_Freeze.__version__)')

  # MinGW-w64 (msvcrt, igual ao alvo x86_64-pc-windows-gnu do Rust): fornece dlltool/as/gcc
  if(!(Test-Path "$T\mingw64\bin\dlltool.exe")){
    $rels = Invoke-RestMethod 'https://api.github.com/repos/brechtsanders/winlibs_mingw/releases?per_page=40' -Headers @{ 'User-Agent' = 'HydraLivre' }
    $asset = $rels | Where-Object { -not $_.prerelease } | ForEach-Object { $_.assets } | Where-Object { $_.name -match '^winlibs-x86_64-posix-seh-gcc-[\d.]+-mingw-w64msvcrt-[\d.]+-r\d+\.zip$' } | Select-Object -First 1
    if(!$asset){ throw 'Pacote WinLibs (msvcrt) nao encontrado nos releases recentes' }
    Fetch $asset.browser_download_url "$T\mingw.zip"
    Native tar @('-xf', "$T\mingw.zip", '-C', $T); Remove-Item "$T\mingw.zip"
  }
  Native "$T\mingw64\bin\dlltool.exe" @('--version')

  # napi-build (alvo GNU) exige uma libnode.dll para o linker; com dyn-symbols nenhum simbolo e importado dela.
  if(!(Test-Path "$T\libnode\libnode.dll")){
    New-Item -ItemType Directory -Force "$T\libnode" | Out-Null
    Set-Content "$T\libnode\vazio.c" 'void hydra_livre_libnode_vazia(void) {}'
    Native "$T\mingw64\bin\gcc.exe" @('-shared', '-o', "$T\libnode\libnode.dll", "$T\libnode\vazio.c")
  }

  $env:RUSTUP_HOME = "$T\rustup"; $env:CARGO_HOME = "$T\cargo"
  if(!(Test-Path "$T\cargo\bin\cargo.exe")){
    Fetch 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe' "$T\rustup-init.exe"
    Native "$T\rustup-init.exe" @('-y','--default-host','x86_64-pc-windows-gnu','--default-toolchain','stable','--profile','minimal','--no-modify-path')
  }
  Native "$T\cargo\bin\cargo.exe" @('-V')
  Native "$T\cargo\bin\rustc.exe" @('-vV')
  Say "Espaco livre em C: $([math]::Round((Get-PSDrive C).Free/1GB,1)) GB"
  Say 'OK'
  exit 0
} catch {
  Say "ERRO: $_"
  exit 1
}
