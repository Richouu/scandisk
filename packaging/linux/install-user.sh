#!/bin/sh
# Installation facultative pour l'utilisateur courant (aucun droit root) : binaire dans
# ~/.local/bin, lanceur et icône pour le menu du bureau (icône visible sous Wayland).
# ScanDisk fonctionne aussi sans installation : ./scandisk suffit.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN="$ROOT/target/release/scandisk"
[ -x "$BIN" ] || { echo "Compiler d'abord : cargo build --release -p scandisk-gui" >&2; exit 1; }
DATA=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm755 "$BIN" "$HOME/.local/bin/scandisk"
install -Dm644 "$ROOT/packaging/linux/scandisk.desktop" "$DATA/applications/scandisk.desktop"
install -Dm644 "$ROOT/packaging/linux/scandisk.svg" "$DATA/icons/hicolor/scalable/apps/scandisk.svg"
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA/applications" || true
echo "ScanDisk installé : ~/.local/bin/scandisk (et dans le menu des applications)."
