#!/bin/sh
# Fabrique l'archive des sources dans dist/ : scandisk-<version>.tar.gz, et avec --vendor
# l'archive des crates (scandisk-<version>-vendor.tar.gz) pour construire hors ligne (Fedora).
# Avec --check <dossier>, vérifie seulement des sources déjà extraites (hors vendor/) : c'est
# ce que fait le %prep du paquet Fedora.
set -eu

# Sources publiques seulement : des sources qui contiennent encore des notes internes
# (fichier Markdown inattendu à la racine, caché ou non, code de suivi interne : préfixe, tiret, numéro)
# sont refusées. Construire depuis l'export publié. Les préfixes des codes de suivi internes
# ne figurent ici que par leur empreinte SHA-256 (16 premiers chiffres hexadécimaux) ; les
# autres identifiants de la même forme (UTF-8, MFT-1…) sont admis. SOURCE_GUARD_HASHES ajoute
# des empreintes à la liste (tests). Une source illisible fait aussi refuser les sources.
internal_prefixes="77e86824b1bccafe 5c745a8c841e0cac ${SOURCE_GUARD_HASHES:-}"

unreadable() {
    echo "Sources refusées : lecture impossible dans $1." >&2
    exit 1
}

check_sources() {
    dir=$1
    shift
    listing=$(cd "$dir" && ls -1A) || unreadable "$dir"
    status=0
    markdown=$(printf '%s\n' "$listing" | grep -E '\.md$') || status=$?
    [ "$status" -le 1 ] || unreadable "$dir"
    status=0
    internal=$(printf '%s\n' "$markdown" | grep -vxE '(README|CHANGELOG)(\.fr)?\.md') || status=$?
    [ "$status" -le 1 ] || unreadable "$dir"
    status=0
    matches=$(grep -rIoE --exclude-dir=target --exclude-dir=dist --exclude-dir=.git "$@" \
        '\b[A-Z]{2,8}-[0-9]+\b' "$dir") || status=$?
    [ "$status" -le 1 ] || unreadable "$dir"
    status=0
    prefixes=$(printf '%s\n' "$matches" | sed -n 's/.*:\([A-Z]*\)-[0-9]*$/\1/p') || status=$?
    [ "$status" -eq 0 ] || unreadable "$dir"
    prefixes=$(printf '%s\n' "$prefixes" | sort -u) || status=$?
    [ "$status" -eq 0 ] || unreadable "$dir"
    refused=''
    for prefix in $prefixes; do
        hash=$(printf '%s' "$prefix" | sha256sum | cut -c1-16) || status=$?
        [ "$status" -eq 0 ] && [ "${#hash}" -eq 16 ] || unreadable "$dir"
        case " $internal_prefixes " in
        *" $hash "*) refused="$refused|$prefix" ;;
        esac
    done
    codes=''
    if [ -n "$refused" ]; then
        codes=$(printf '%s\n' "$matches" | grep -E ":(${refused#|})-[0-9]+$")
    fi
    if [ -n "$internal$codes" ]; then
        echo "Sources refusées : notes internes dans $dir (construire depuis l'export publié)." >&2
        printf '%s\n' $internal >&2
        printf '%s\n' "$codes" | head -n 5 >&2
        exit 1
    fi
}

if [ "${1:-}" = "--check" ]; then
    check_sources "${2:?dossier des sources}" --exclude-dir=vendor
    exit 0
fi

root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
name="scandisk-$version"
dist="$root/dist"
check_sources "$root"
mkdir -p "$dist"

tar -C "$root/.." \
    --exclude="$(basename "$root")/target" \
    --exclude="$(basename "$root")/dist" \
    --exclude="$(basename "$root")/.git" \
    --exclude="$(basename "$root")/docs/images" \
    --exclude="$(basename "$root")/packaging/arch/src" \
    --exclude="$(basename "$root")/packaging/arch/pkg" \
    --exclude="$(basename "$root")/packaging/arch/*.tar.*" \
    --transform "s|^$(basename "$root")|$name|" \
    -czf "$dist/$name.tar.gz" "$(basename "$root")"
echo "$dist/$name.tar.gz"

if [ "${1:-}" = "--vendor" ]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    (cd "$root" && cargo vendor --locked --versioned-dirs "$work/vendor" > /dev/null)
    # Licences des crates embarquées, que le paquet doit déclarer.
    (cd "$root" && cargo metadata --locked --format-version 1) | python3 -I -c '
import json, sys
packages = json.load(sys.stdin)["packages"]
for package in sorted(packages, key=lambda p: p["name"]):
    if package["source"]:
        print(package["name"], package["version"] + ":", package["license"])
' > "$work/vendor/LICENSE.dependencies"
    # Et celles des polices embarquées.
    cat "$root"/crates/scandisk-gui/fonts/*-LICENSE.txt >> "$work/vendor/LICENSE.dependencies"
    tar -C "$work" -czf "$dist/$name-vendor.tar.gz" vendor
    echo "$dist/$name-vendor.tar.gz"
fi
