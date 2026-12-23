#!/bin/sh
# Archive portable Linux : dist/scandisk-<version>-linux-x64-portable.tar.gz (binaires,
# LISEZMOI et README, licences), et l'exécutable seul dist/scandisk-<version>-linux-x64-portable. Construite dans un conteneur Debian 12 pour que le
# binaire ne demande que la glibc 2.35 (mesuré) : il tourne alors sur Debian 12,
# Ubuntu 22.04, Fedora 36 et toutes les versions plus récentes (une construction sur CachyOS exigerait
# la glibc la plus récente et `-C target-cpu=native`).
#
# Télécharge au premier lancement l'image debian:12 et la chaîne Rust (rustup), gardée
# ensuite dans les volumes podman scandisk-portable-rustup et scandisk-portable-cargo.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
name="scandisk-$version-linux-x64-portable"
"$root/packaging/source-tarball.sh" > /dev/null
mkdir -p "$root/dist/linux-portable"
# Volumes nommés : la chaîne Rust et le cache des crates servent d'une fois sur l'autre.
podman run --rm -v "$root:/src:ro" -v "$root/dist/linux-portable:/out" \
    -v scandisk-portable-rustup:/root/.rustup -v scandisk-portable-cargo:/root/.cargo \
    docker.io/library/debian:12 sh -eu -c '
apt-get update -qq
apt-get install -y -qq curl ca-certificates gcc libc6-dev python3 > /dev/null
if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain stable
fi
. "$HOME/.cargo/env"
mkdir /build && tar xzf /src/dist/scandisk-'"$version"'.tar.gz -C /build
cd /build/scandisk-'"$version"'
CARGO_PROFILE_RELEASE_STRIP=symbols cargo build -q --release --locked -p scandisk-gui -p scandisk-cli
stage=/out/'"$name"'
rm -rf "$stage" && mkdir -p "$stage"
cp target/release/scandisk target/release/scandisk-cli "$stage/"
cp LICENSE "$stage/"
cp packaging/linux/LISEZMOI-portable.txt "$stage/LISEZMOI.txt"
cp packaging/linux/README-portable.txt "$stage/README.txt"
cargo metadata --locked --format-version 1 | python3 -I -c "
import json, sys
m = json.load(sys.stdin)
used = {n[\"id\"] for n in m[\"resolve\"][\"nodes\"]}
for p in sorted(m[\"packages\"], key=lambda p: p[\"name\"]):
    if p[\"source\"] and p[\"id\"] in used:
        print(p[\"name\"], p[\"version\"] + \":\", p[\"license\"])
" > "$stage/LICENSE.dependencies.txt"
# Polices embarquées.
cat crates/scandisk-gui/fonts/*-LICENSE.txt >> "$stage/LICENSE.dependencies.txt"
echo "glibc demandée : $(objdump -T "$stage/scandisk" 2>/dev/null | grep -o "GLIBC_[0-9.]*" | sort -uV | tail -n 1)"
cd /out && tar czf '"$name"'.tar.gz '"$name"'
'
mv "$root/dist/linux-portable/$name.tar.gz" "$root/dist/"
cp "$root/dist/linux-portable/$name/scandisk" "$root/dist/$name"
rm -rf "$root/dist/linux-portable/$name"
rmdir "$root/dist/linux-portable" 2>/dev/null || true
echo "$root/dist/$name.tar.gz"
