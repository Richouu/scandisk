#!/bin/sh
# Vérifie la garde des sources de packaging/source-tarball.sh (mode --check) sur des
# dossiers jetables : notes Markdown à la racine, cachées ou non, refusées ; identifiants
# ordinaires de la forme « MFT-1 » admis.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf -- "$TMP"' EXIT
failures=0
skipped=0

# Commandes de remplacement pour simuler une erreur de lecture, même en root : `ls` échoue
# toujours ; `grep` échoue quand ses arguments contiennent FAIL_ON, sinon il appelle le vrai.
mkdir -p "$TMP/bin-ls" "$TMP/bin-grep" "$TMP/bin-sed" "$TMP/bin-sort" "$TMP/bin-sha256sum"
for tool in ls sed sort sha256sum; do
    printf '#!/bin/sh\nexit 2\n' > "$TMP/bin-$tool/$tool"
    chmod +x "$TMP/bin-$tool/$tool"
done
printf '#!/bin/sh\ncase " $* " in *"$FAIL_ON"*) exit 2 ;; esac\nexec %s "$@"\n' "$(command -v grep)" > "$TMP/bin-grep/grep"
chmod +x "$TMP/bin-grep/grep"

fixture() {
    rm -rf "$TMP/src" && mkdir -p "$TMP/src/docs" "$TMP/src/vendor/x"
    printf '# ScanDisk\n' > "$TMP/src/README.md"
    printf '# ScanDisk\n' > "$TMP/src/README.fr.md"
    printf '## 1.0\n' > "$TMP/src/CHANGELOG.md"
    printf '## 1.0\n' > "$TMP/src/CHANGELOG.fr.md"
    printf 'MFT-1, GNU-2, UTF-8, ISO-9660, SHA-256\n' > "$TMP/src/docs/DECISIONS.md"
}

expect() {
    label=$1 want=$2
    if ${GUARD_PATH:+env PATH="$GUARD_PATH"} sh "$ROOT/packaging/source-tarball.sh" --check "$TMP/src" > /dev/null 2>&1; then got=0; else got=1; fi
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
else
    echo "SKIP   fichier illisible : root lit tout (lecture en échec simulée plus bas)"
    skipped=$((skipped + 1))
fi

# Erreurs de lecture simulées par les commandes de remplacement (valables aussi en root).
fixture
GUARD_PATH="$TMP/bin-grep:$PATH"
FAIL_ON='aucun argument ne contient ceci'
export FAIL_ON
expect 'grep de remplacement sans erreur : sources admises' 0
FAIL_ON='-rIoE'
expect 'lecture en échec pendant la recherche des codes : sources refusées' 1
FAIL_ON='\.md$'
expect 'grep en échec sur la liste des fichiers : sources refusées' 1
FAIL_ON='-vxE'
expect 'grep en échec sur les notes Markdown : sources refusées' 1
GUARD_PATH="$TMP/bin-ls:$PATH"
expect 'ls en échec : sources refusées' 1
# sed, sort et sha256sum ne servent qu'avec au moins un identifiant trouvé (MFT-1…).
for tool in sed sort sha256sum; do
    GUARD_PATH="$TMP/bin-$tool:$PATH"
    expect "$tool en échec sur les identifiants : sources refusées" 1
done
unset GUARD_PATH FAIL_ON

if [ "$failures" -ne 0 ]; then
    exit 1
fi
if [ "$skipped" -ne 0 ]; then
    echo "Garde des sources : conforme, $skipped cas sauté(s) (SKIP ci-dessus)."
else
    echo "Garde des sources : tout est conforme."
fi
