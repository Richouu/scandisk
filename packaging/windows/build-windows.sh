#!/bin/sh
# Construit ScanDisk pour Windows (64 bits) depuis Linux : exécutables allégés et archive
# portable dist/scandisk-<version>-windows-x64.zip, et l'exécutable seul
# dist/scandisk-<version>-portable.exe (il suffit de le copier sur une clé USB). Avec
# --installer, compile aussi l'installateur Inno Setup (ISCC.exe sous Wine : chemin dans
# $ISCC, sinon ~/.cache/scandisk-innosetup, sinon l'emplacement par défaut de $WINEPREFIX).
#
# Prérequis : rustup avec la cible x86_64-pc-windows-gnu, mingw-w64-gcc, python3.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
target=x86_64-pc-windows-gnu
name="scandisk-$version-windows-x64"
stage="$root/dist/$name"

# Chemins de construction remplacés par des noms neutres dans les messages d'erreur embarqués
# (dossier des sources, cache des crates). Variable encodée : le chemin peut contenir des espaces.
sep=$(printf '\037')
CARGO_ENCODED_RUSTFLAGS="${RUSTFLAGS:+$(printf %s "$RUSTFLAGS" | tr -s ' ' "$sep")$sep}--remap-path-prefix=$root=scandisk-$version$sep--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
export CARGO_ENCODED_RUSTFLAGS
(cd "$root" && CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --locked -p scandisk-gui -p scandisk-cli --target "$target")

# Une DLL absente d'un ancien Windows empêcherait ScanDisk d'y démarrer.
python3 -I "$root/packaging/windows/check-imports.py" \
    "$root/target/$target/release/scandisk.exe" "$root/target/$target/release/scandisk-cli.exe"

rm -rf "$stage"
mkdir -p "$stage"
cp "$root/target/$target/release/scandisk.exe" "$root/target/$target/release/scandisk-cli.exe" "$stage/"

# Icône générée par build.rs (la plus récente si plusieurs compilations coexistent).
icon=$(ls -t "$root"/target/$target/release/build/scandisk-gui-*/out/scandisk.ico | head -n 1)
cp "$icon" "$root/dist/scandisk.ico"

# Fichiers texte en CRLF, pour le Bloc-notes et les anciens éditeurs Windows.
crlf() { sed 's/\r*$/\r/' "$1" > "$2"; }
crlf "$root/packaging/windows/LISEZMOI.txt" "$stage/LISEZMOI.txt"
crlf "$root/packaging/windows/README.txt" "$stage/README.txt"
# Exécutable seul, portable : il range ses préférences à côté de lui.
cp "$stage/scandisk.exe" "$root/dist/scandisk-$version-portable.exe"
crlf "$root/LICENSE" "$stage/LICENSE.txt"
(cd "$root" && cargo metadata --locked --format-version 1 --filter-platform "$target") | python3 -I -c '
import json, sys
metadata = json.load(sys.stdin)
used = {node["id"] for node in metadata["resolve"]["nodes"]}
for package in sorted(metadata["packages"], key=lambda p: p["name"]):
    if package["source"] and package["id"] in used:
        print(package["name"], package["version"] + ":", package["license"], end="\r\n")
' > "$stage/LICENSE.dependencies.txt"
# Polices embarquées.
sed 's/$/\r/' "$root"/crates/scandisk-gui/fonts/*-LICENSE.txt >> "$stage/LICENSE.dependencies.txt"

python3 -I - "$root/dist" "$name" << 'PY'
import os, sys, zipfile
dist, name = sys.argv[1], sys.argv[2]
archive = os.path.join(dist, name + ".zip")
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zip_file:
    for file in sorted(os.listdir(os.path.join(dist, name))):
        zip_file.write(os.path.join(dist, name, file), f"{name}/{file}")
print(archive)
PY

if [ "${1:-}" = "--installer" ]; then
    # Inno Setup : $ISCC, sinon le préfixe Wine dédié (~/.cache/scandisk-innosetup, voir
    # docs/DECISIONS.md), sinon l'installation par défaut du préfixe Wine courant.
    cache="$HOME/.cache/scandisk-innosetup/wine"
    if [ -z "${ISCC:-}" ] && [ -z "${WINEPREFIX:-}" ] && [ -f "$cache/drive_c/InnoSetup6/ISCC.exe" ]; then
        export WINEPREFIX="$cache"
        ISCC="$cache/drive_c/InnoSetup6/ISCC.exe"
    fi
    iscc=${ISCC:-"${WINEPREFIX:-$HOME/.wine}/drive_c/Program Files (x86)/Inno Setup 6/ISCC.exe"}
    if [ ! -f "$iscc" ]; then
        echo "ISCC.exe introuvable : installez Inno Setup sous Wine ou indiquez son chemin dans ISCC." >&2
        exit 1
    fi
    # winemenubuilder désactivé : Wine ne doit rien ajouter au bureau ni au menu de l'hôte.
    WINEDEBUG=-all WINEDLLOVERRIDES=winemenubuilder.exe=d wine "$iscc" /Q \
        "/DAppVersion=$version" "/DStageDir=$(winepath -w "$stage")" \
        "/DIconFile=$(winepath -w "$root/dist/scandisk.ico")" \
        "/O$(winepath -w "$root/dist")" "$(winepath -w "$root/packaging/windows/scandisk.iss")"
    echo "$root/dist/scandisk-$version-windows-x64-setup.exe"
fi
