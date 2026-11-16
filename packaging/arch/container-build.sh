#!/bin/sh
# Exécuté dans un conteneur archlinux par ../build-in-container.sh : construit le paquet en
# utilisateur non root (réglages génériques x86-64, pas ceux de CachyOS), le copie dans
# /out, puis l'installe et vérifie l'installation.
set -eu
pacman -Syu --noconfirm --needed base-devel rust namcap glib2 desktop-file-utils \
    hicolor-icon-theme shared-mime-info libxkbcommon wayland libglvnd vulkan-icd-loader \
    libx11 libxcursor libxi libxrandr >/dev/null
useradd -m builder
mkdir /home/builder/b
cp /src/packaging/arch/PKGBUILD /src/dist/scandisk-*[0-9].tar.gz /home/builder/b/
chown -R builder /home/builder/b
su builder -c 'cd ~/b && makepkg --noconfirm > makepkg.log 2>&1 || { tail -60 makepkg.log; exit 1; }'
pkg=$(ls /home/builder/b/scandisk-*-x86_64.pkg.tar.zst)
cp "$pkg" /out/
echo "--- namcap"; namcap "$pkg" | grep -v 'Dependency included, but may not be needed' || true
pacman -U --noconfirm "$pkg" >/dev/null
. /src/packaging/linux/check-install.sh
