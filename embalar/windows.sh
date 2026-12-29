#!/bin/bash
# Monta o zip portátil da Medusa para o Windows.
#   embalar/windows.sh <pasta da Medusa anterior já aberta> <Medusa.exe> <saída.zip>
# Da Medusa de sempre vêm só os programas de apoio (Rclone, Ludusavi, 7-Zip, innoextract, torrents, compatibilidade) e as
# listas de nomes. O motor em Node e a interface em HTML não entram.
set -e
MEDUSA=$(realpath "$1") BINARIO=$(realpath "$2") SAIDA=$(realpath -m "$3")
AQUI=$(cd "$(dirname "$0")/.." && pwd)
PASTA=$(mktemp -d)
trap 'rm -rf "$PASTA"' EXIT
D=$PASTA/Medusa
R=$D/resources
mkdir -p "$R/libre" "$D/licencas"
cp -r "$MEDUSA/resources/"{7z.exe,7z.dll,innoextract.exe,innoextract-LICENSE.txt,achievement.wav,icon.png,LICENSE-Hydra.txt,ludusavi,medusa-downloads} "$R/"
cp -r "$MEDUSA/resources/libre/"{rclone.exe,compat,save-rules.json,steam-names.json,titles.json,LICENSE-ludusavi-manifest.txt,Ludusavi-manifest-README.md,Rclone-README.txt,THIRD-PARTY-HYDRA.txt} "$R/libre/"
cp "$MEDUSA/medusa-portatil.txt" "$D/"
sed -n 's/^version = "\(.*\)"/\1/p' "$AQUI/Cargo.toml" | head -1 | sed 's/\.0$//' | tr -d '\n' > "$D/medusa-versao.txt"
cp "$BINARIO" "$D/Medusa.exe"
cp "$AQUI/LICENSE-Medusa.txt" "$D/licencas/"
cp "$AQUI/recursos/fontes/"*.txt "$AQUI/recursos/icones/"*.txt "$D/licencas/"
rm -f "$SAIDA"
(cd "$PASTA" && 7z a -tzip -mx=9 -bso0 -bsp0 "$SAIDA" Medusa)
ls -la "$SAIDA"
sha256sum "$SAIDA"
