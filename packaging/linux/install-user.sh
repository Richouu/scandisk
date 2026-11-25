#!/bin/sh
# Installation facultative pour l'utilisateur courant (aucun droit root) : binaire dans
# ~/.local/bin, lanceur, icône et type de fichier .scandisk pour le bureau (icône visible
# sous Wayland). ScanDisk fonctionne aussi sans installation : ./scandisk suffit.
# Pour un paquet système, voir packaging/arch et packaging/fedora.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN="$ROOT/target/release/scandisk"
[ -x "$BIN" ] || { echo "Compiler d'abord : cargo build --release -p scandisk-gui" >&2; exit 1; }
DATA=${XDG_DATA_HOME:-$HOME/.local/share}
ID=org.scandisk.ScanDisk
BIN_DIR="$HOME/.local/bin"
MARKER="$BIN_DIR/scandisk-installe.txt"
LEGACY_PREFS="$BIN_DIR/scandisk-preferences.json"
PREFS_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/scandisk"
PREFS="$PREFS_DIR/preferences.json"
if [ ! -f "$MARKER" ] && [ -f "$LEGACY_PREFS" ] && [ ! -e "$PREFS" ] && [ ! -L "$PREFS" ]; then
    mkdir -p "$PREFS_DIR"
    TMP_PREFS=$(mktemp "$PREFS_DIR/.preferences.XXXXXXXX")
    trap 'rm -f -- "$TMP_PREFS"' EXIT
    cat "$LEGACY_PREFS" > "$TMP_PREFS"
    mv -nT -- "$TMP_PREFS" "$PREFS"
    rm -f -- "$TMP_PREFS"
    trap - EXIT
fi
install -DTm644 /dev/null "$MARKER"
install -Dm755 "$BIN" "$BIN_DIR/scandisk"
install -Dm644 "$ROOT/packaging/linux/$ID.desktop" "$DATA/applications/$ID.desktop"
install -Dm644 "$ROOT/packaging/linux/$ID.svg" "$DATA/icons/hicolor/scalable/apps/$ID.svg"
install -Dm644 "$ROOT/packaging/linux/$ID.xml" "$DATA/mime/packages/$ID.xml"
command -v update-mime-database >/dev/null && update-mime-database "$DATA/mime" || true
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA/applications" || true
echo "ScanDisk installé : ~/.local/bin/scandisk (et dans le menu des applications)."
