#!/bin/bash
# gerar.sh <quantas> <semente> [gerar.cjs|lugares.cjs] : passa as situações pelo motor antigo. Depois: rust.sh test saves
mkdir -p /home/claude/rust-build/casos
docker run --rm --network none -v /home/claude/rust-build:/saida -v /home/claude/krizmi7:/k:ro -v /home/claude/medusa-rust:/m:ro medusa-linux-cmake /k/medusa/dist-tauri/Medusa-1.4.0/runtime/node /m/teste-saves/${3:-gerar.cjs} /k/medusa/libre /saida/casos "$1" "$2"
