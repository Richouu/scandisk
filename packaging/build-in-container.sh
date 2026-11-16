#!/bin/sh
# Construit et vérifie le paquet Fedora ou Arch dans un conteneur podman, pour que le
# binaire ne dépende pas de l'hôte (glibc de CachyOS trop récente pour Fedora, et
# `-C target-cpu=native` dans le makepkg.conf de CachyOS).
#
#   packaging/build-in-container.sh fedora [version]   (défaut : 44)
#   packaging/build-in-container.sh arch
#
# Paquets dans dist/fedora/ ou dist/arch/. Télécharge l'image et les outils de
# construction au premier lancement.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
target=${1:-}
case $target in
    fedora) image=registry.fedoraproject.org/fedora:${2:-44} ;;
    arch) image=docker.io/library/archlinux:latest ;;
    *) sed -n '5,7p' "$0" | sed 's/^# \{0,1\}//'; exit 1 ;;
esac
"$root/packaging/source-tarball.sh" --vendor > /dev/null
mkdir -p "$root/dist/$target"
podman run --rm -v "$root:/src:ro" -v "$root/dist/$target:/out" "$image" \
    sh /src/packaging/$target/container-build.sh
ls -1 "$root/dist/$target"
