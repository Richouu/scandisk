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

# Code de suivi d'essai : son préfixe est ajouté aux préfixes internes par son empreinte.
SOURCE_GUARD_HASHES=$(printf 'ZQX' | sha256sum | cut -c1-16)
export SOURCE_GUARD_HASHES
fixture
printf 'Suivi : ZQX-12\n' > "$TMP/src/docs/notes.txt"
expect 'code de suivi interne refusé sous docs/' 1
fixture
printf 'Suivi : ZQX-12\n' > "$TMP/src/vendor/x/notes.txt"
expect 'même code admis sous vendor/' 0
unset SOURCE_GUARD_HASHES
fixture
printf 'Suivi : ZQX-12\n' > "$TMP/src/docs/notes.txt"
expect 'même identifiant admis quand son préfixe n'\''est pas interne' 0

if [ "$(id -u)" -ne 0 ]; then
    fixture
    printf 'x\n' > "$TMP/src/docs/illisible.txt"
    chmod 000 "$TMP/src/docs/illisible.txt"
    expect 'fichier illisible : sources refusées' 1
    chmod 644 "$TMP/src/docs/illisible.txt"
fi

[ "$failures" -eq 0 ] && echo "Garde des sources : tout est conforme." || exit 1
