@echo off
rem Requer HL_T (pasta das ferramentas portateis)
set "PATH=%HL_T%\node;%HL_T%\git\cmd;%HL_T%\python\tools;%HL_T%\python\tools\Scripts;%HL_T%\cargo\bin;%HL_T%\mingw64\bin;%HL_T%\libnode;%SystemRoot%\system32;%SystemRoot%;%SystemRoot%\System32\WindowsPowerShell\v1.0"
set "RUSTUP_HOME=%HL_T%\rustup"
set "CARGO_HOME=%HL_T%\cargo"
set "LIBNODE_PATH=%HL_T%\libnode"
set "YARN_CACHE_FOLDER=%HL_T%\cache\yarn"
set "ELECTRON_BUILDER_CACHE=%HL_T%\cache\electron-builder"
set "ELECTRON_CACHE=%HL_T%\cache\electron"
set "electron_config_cache=%HL_T%\cache\electron"
set "npm_config_cache=%HL_T%\cache\npm"
set "PIP_CACHE_DIR=%HL_T%\cache\pip"
set "CSC_IDENTITY_AUTO_DISCOVERY=false"
set "PYTHONUTF8=1"
