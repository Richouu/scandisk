#!/bin/sh
# Vérifie la garde des sources de packaging/source-tarball.sh (mode --check) sur des
# dossiers jetables : notes Markdown à la racine, cachées ou non, refusées ; identifiants
# ordinaires de la forme « MFT-1 » admis.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf -- "$TMP"' EXIT
failures=0

fixture() {
    rm -rf "$TMP/src" && mkdir -p "$TMP/src/docs" "$TMP/src/vendor/x"
    printf '# ScanDisk\n' > "$TMP/src/README.md"
    printf '# ScanDisk\n' > "$TMP/src/README.fr.md"
    printf '## 1.0\n' > "$TMP/src/CHANGELOG.md"
    printf 'MFT-1, GNU-2, UTF-8, ISO-9660, SHA-256\n' > "$TMP/src/docs/DECISIONS.md"
}

expect() {
    label=$1 want=$2
    if sh "$ROOT/packaging/source-tarball.sh" --check "$TMP/src" > /dev/null 2>&1; then got=0; else got=1; fi
    if [ "$got" = "$want" ]; then
        echo "OK     $label"
    else
        echo "ÉCHEC  $label : code $got, attendu $want"
        failures=$((failures + 1))
    fi
}

fixture
expect 'sources publiques et identifiants ordinaires admis' 0
fixture
printf 'note\n' > "$TMP/src/notes.md"
expect 'note Markdown à la racine refusée' 1
fixture
printf 'note\n' > "$TMP/src/.notes.md"
expect 'note Markdown cachée à la racine refusée' 1
fixture
printf 'note\n' > "$TMP/src/vendor/x/notes.md"
expect 'Markdown des crates embarquées ignoré' 0

[ "$failures" -eq 0 ] && echo "Garde des sources : tout est conforme." || exit 1
