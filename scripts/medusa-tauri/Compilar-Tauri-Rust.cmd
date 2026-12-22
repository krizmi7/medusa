@echo off
rem Recompila so o Medusa.exe (Rust) e monta a pasta de novo. Use depois de um Compilar-Tauri.cmd completo.
set "HL_ETAPA=rust"
call "%~dp0..\..\Compilar-Tauri.cmd"
