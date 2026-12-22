#!/bin/sh
# Vérifie la gestion des points de montage sans droits root, dans un espace de noms
# de montage isolé (unshare). Les montages disparaissent avec l'espace de noms.
#
# Scénario : data/ (100 000 o), sous-volume btrfs subvol/ (36 000 o, si btrfs),
# tmpfs_mnt/ (tmpfs, 50 000 o) et bind_mnt/ (montage lié de data/). Puis, si btrfs, un
# sous-volume monté comme /home l'est sous « / » : home_mnt/ (70 000 o), le même monté une
# seconde fois, et subvol/ monté aussi à un autre endroit. Des tmpfs cachent à chaque endroit
# des dossiers différents (disque/, autre/, cache/), encore visibles à l'autre endroit.
#
# Usage : scripts/test-mounts.sh   (après cargo build --release, ou SCANDISK_CLI=<exécutable>)
set -eu
ROOT_DIR=$(cd "$(dirname "$0")/.." && pwd)
BIN=${SCANDISK_CLI:-"$ROOT_DIR/target/release/scandisk-cli"}
R="$ROOT_DIR/target/ns-test"
# Hors du dossier analysé, comme @home est hors de @.
HOME_SUBVOL="$ROOT_DIR/target/ns-test-home"

if [ "${1:-}" != "--inside" ]; then
    rm -rf "$R" "$HOME_SUBVOL"
    mkdir -p "$R/data" "$R/tmpfs_mnt" "$R/bind_mnt" "$R/home_mnt" "$R/home_again" "$R/subvol_again"
    : > "$R/fichier_lie"
    head -c 100000 /dev/urandom > "$R/data/a.bin"
    SUBVOL=0
    if btrfs subvolume create "$R/subvol" >/dev/null 2>&1; then
        head -c 30000 /dev/urandom > "$R/subvol/s.bin"
        mkdir "$R/subvol/cache"
        head -c 6000 /dev/urandom > "$R/subvol/cache/c.bin"
        SUBVOL=36000
        btrfs subvolume create "$HOME_SUBVOL" >/dev/null
        mkdir "$HOME_SUBVOL/disque" "$HOME_SUBVOL/autre"
        head -c 4000 /dev/urandom > "$HOME_SUBVOL/disque/temoin.bin"
        head -c 5000 /dev/urandom > "$HOME_SUBVOL/autre/temoin.bin"
        head -c 70000 /dev/urandom > "$HOME_SUBVOL/h.bin"
    fi
    status=0
    unshare -rm sh "$0" --inside "$SUBVOL" || status=$?
    rm -rf "$R" "$HOME_SUBVOL"
    exit "$status"
fi

SUBVOL=$2
mount -t tmpfs none "$R/tmpfs_mnt"
head -c 50000 /dev/urandom > "$R/tmpfs_mnt/t.bin"
mount --bind "$R/data" "$R/bind_mnt"

logical() {
    "$BIN" "$R" --depth 0 --top 0 -q "$@" --json - | grep -m1 '"logical"' | tr -dc '0-9'
}

check() {
    if [ "$2" = "$3" ]; then
        echo "OK     $1 : $2"
    else
        echo "ÉCHEC  $1 : obtenu $2, attendu $3"
        FAILED=1
    fi
}

FAILED=0
check "défaut (ni tmpfs ni montage lié)" "$(logical)" $((100000 + SUBVOL))
check "--cross-mounts (tmpfs, montage lié une seule fois)" "$(logical --cross-mounts)" $((100000 + SUBVOL + 50000))
if [ "$SUBVOL" != 0 ]; then
    mount --bind "$HOME_SUBVOL" "$R/home_mnt"
    mount --bind "$HOME_SUBVOL" "$R/home_again"
    mount --bind "$R/subvol" "$R/subvol_again"
    mount -t tmpfs none "$R/home_mnt/disque"
    head -c 9000 /dev/urandom > "$R/home_mnt/disque/x.bin"
    # Un fichier monté sur un autre ne se compte pas deux fois.
    mount --bind "$R/data/a.bin" "$R/fichier_lie"
    check "un seul endroit caché" "$(logical)" 215000
    check "un seul endroit caché, --cross-mounts" "$(logical --cross-mounts)" 274000
    mount -t tmpfs none "$R/home_again/autre"
    head -c 1000 /dev/urandom > "$R/home_again/autre/y.bin"
    mount -t tmpfs none "$R/subvol_again/cache"
    head -c 2000 /dev/urandom > "$R/subvol_again/cache/z.bin"
    check "chaque endroit cache autre chose" "$(logical)" 215000
    check "chaque endroit cache autre chose, --cross-mounts" "$(logical --cross-mounts)" 277000
    # Caché partout : plus visible, donc plus compté.
    mount -t tmpfs none "$R/home_again/disque"
    check "caché aux deux endroits" "$(logical)" 211000
    # Un montage posé au-dessus cache les endroits, et ce qu'ils portaient.
    mount -t tmpfs none "$R/home_mnt"
    check "premier endroit recouvert" "$(logical)" 206000
else
    echo "SAUTÉ  sous-volumes montés : pas de btrfs ici"
fi
exit "$FAILED"
