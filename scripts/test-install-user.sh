#!/bin/sh
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf -- "$TMP"' EXIT
FIXTURE="$TMP/ScanDisk"
mkdir -p "$FIXTURE/target/release" "$FIXTURE/packaging/linux"
cp "$ROOT/packaging/linux/install-user.sh" "$ROOT"/packaging/linux/org.scandisk.ScanDisk.* \
    "$FIXTURE/packaging/linux/"
printf '#!/bin/sh\nexit 0\n' > "$FIXTURE/target/release/scandisk"
chmod +x "$FIXTURE/target/release/scandisk"

unset XDG_CONFIG_HOME
export HOME="$TMP/home" XDG_DATA_HOME="$TMP/data"
BIN="$HOME/.local/bin"
PREFS="$HOME/.config/scandisk/preferences.json"
mkdir -p "$BIN"
printf '{"theme":"dark"}\n' > "$BIN/scandisk-preferences.json"
install_user() { sh "$FIXTURE/packaging/linux/install-user.sh"; }

install_user
test -f "$BIN/scandisk-installe.txt"
cmp "$BIN/scandisk-preferences.json" "$PREFS"
test "$(stat -c '%a' "$PREFS")" = 600
printf '{"theme":"light"}\n' > "$PREFS"
install_user
test "$(cat "$PREFS")" = '{"theme":"light"}'
test "$(cat "$BIN/scandisk-preferences.json")" = '{"theme":"dark"}'

export HOME="$TMP/fresh" XDG_CONFIG_HOME="$TMP/config"
install_user
test -f "$HOME/.local/bin/scandisk-installe.txt"
test ! -e "$XDG_CONFIG_HOME/scandisk/preferences.json"
mkdir -p "$XDG_CONFIG_HOME/scandisk"
printf '{"theme":"light"}\n' > "$XDG_CONFIG_HOME/scandisk/preferences.json"
install_user
test "$(cat "$XDG_CONFIG_HOME/scandisk/preferences.json")" = '{"theme":"light"}'

export HOME="$TMP/existing-config"
BIN="$HOME/.local/bin"
mkdir -p "$BIN"
printf '{"theme":"dark"}\n' > "$BIN/scandisk-preferences.json"
install_user
test "$(cat "$XDG_CONFIG_HOME/scandisk/preferences.json")" = '{"theme":"light"}'
test "$(cat "$BIN/scandisk-preferences.json")" = '{"theme":"dark"}'
