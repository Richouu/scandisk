#!/bin/sh
# Vérifie la gestion des points de montage sans droits root, dans un espace de noms
# de montage isolé (unshare). Les montages disparaissent avec l'espace de noms.
#
# Scénario : data/ (100 000 o), sous-volume btrfs subvol/ (30 000 o, si btrfs),
# tmpfs_mnt/ (tmpfs, 50 000 o) et bind_mnt/ (montage lié de data/).
#
# Usage : scripts/test-mounts.sh   (après cargo build --release)
set -eu
ROOT_DIR=$(cd "$(dirname "$0")/.." && pwd)
BIN="$ROOT_DIR/target/release/scandisk-cli"
R="$ROOT_DIR/target/ns-test"

if [ "${1:-}" != "--inside" ]; then
    rm -rf "$R"
    mkdir -p "$R/data" "$R/tmpfs_mnt" "$R/bind_mnt"
    head -c 100000 /dev/urandom > "$R/data/a.bin"
    SUBVOL=0
    if btrfs subvolume create "$R/subvol" >/dev/null 2>&1; then
        head -c 30000 /dev/urandom > "$R/subvol/s.bin"
        SUBVOL=30000
    fi
    status=0
    unshare -rm sh "$0" --inside "$SUBVOL" || status=$?
    rm -rf "$R"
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
exit "$FAILED"
