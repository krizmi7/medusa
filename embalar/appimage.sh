#!/bin/bash
# Monta o AppImage da Medusa.
#   embalar/appimage.sh <pasta Medusa-<versão> já montada> <binário> <runtime do AppImage> <saída>
# Da Medusa de sempre vêm só os programas de apoio (Rclone, Ludusavi, 7-Zip, torrents, umu) e as listas de nomes. O motor em
# Node e a interface em HTML não entram.
set -e
MEDUSA=$1 BINARIO=$2 RUNTIME=$3 SAIDA=$4
AQUI=$(cd "$(dirname "$0")/.." && pwd)
PASTA=$(mktemp -d)
trap 'rm -rf "$PASTA"' EXIT
A=$PASTA/Medusa.AppDir
R=$A/usr/bin/resources
mkdir -p "$R/libre" "$A/usr/share/licenses"
cp -r "$MEDUSA/resources/"{7zzs,achievement.wav,icon.png,LICENSE-Hydra.txt,ludusavi,medusa-downloads,umu-run} "$R/"
cp "$MEDUSA/resources/libre/"{rclone,save-rules.json,steam-names.json,titles.json,LICENSE-ludusavi-manifest.txt,Ludusavi-manifest-README.md,Rclone-README.txt,THIRD-PARTY-HYDRA.txt} "$R/libre/"
cp "$MEDUSA/medusa-versao.txt" "$R/"
install -m755 "$BINARIO" "$A/usr/bin/Medusa"
cp "$AQUI/LICENSE-Medusa.txt" "$A/usr/share/licenses/"
cp "$AQUI/recursos/fontes/"*.txt "$AQUI/recursos/icones/"*.txt "$A/usr/share/licenses/"
cat > "$A/medusa.desktop" <<'FIM'
[Desktop Entry]
Type=Application
Name=Medusa
Comment=Launcher de jogos
Comment[en]=Game launcher
Exec=Medusa %u
Icon=medusa
Terminal=false
Categories=Game;
StartupWMClass=medusa
FIM
cp "$AQUI/recursos/icone.png" "$A/medusa.png"
ln -s medusa.png "$A/.DirIcon"
ln -s usr/bin/Medusa "$A/AppRun"
mksquashfs "$A" "$PASTA/fs" -root-owned -noappend -comp zstd -Xcompression-level 19 -b 32K -no-progress > /dev/null
cat "$RUNTIME" "$PASTA/fs" > "$SAIDA"
chmod 755 "$SAIDA"
ls -la "$SAIDA"
