#!/bin/sh
# Exécuté dans un conteneur archlinux par ../build-in-container.sh : construit le paquet en
# utilisateur non root (réglages génériques x86-64, pas ceux de CachyOS), le copie dans
# /out, puis l'installe et vérifie l'installation. Seuls les outils de construction sont
# installés d'avance : les dépendances d'exécution viennent du `depends` du paquet, au
# moment de pacman -U, pour que check-install.sh vérifie aussi le PKGBUILD.
set -eu
pacman -Syu --noconfirm --needed base-devel rust namcap glib2 desktop-file-utils >/dev/null
# Dossier personnel /build : son chemin, embarqué dans le paquet (.BUILDINFO, cache des
# crates), ne dit rien de la machine.
useradd -m -d /build builder
mkdir /build/b
cp /src/packaging/arch/PKGBUILD /src/dist/scandisk-*[0-9].tar.gz /build/b/
chown -R builder /build/b
su builder -c 'cd ~/b && makepkg --noconfirm --nodeps > makepkg.log 2>&1 || { tail -60 makepkg.log; exit 1; }'
pkg=$(ls /build/b/scandisk-*-x86_64.pkg.tar.zst)
cp "$pkg" /out/
echo "--- namcap"; namcap "$pkg" | grep -v 'Dependency included, but may not be needed' || true
pacman -U --noconfirm "$pkg" >/dev/null
. /src/packaging/linux/check-install.sh
