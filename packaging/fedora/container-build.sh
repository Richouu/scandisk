#!/bin/sh
# Exécuté dans un conteneur fedora:<version> par ../build-in-container.sh : construit le RPM
# en utilisateur non root (sources et archive vendor lues dans /src/dist), copie les RPM
# dans /out, puis l'installe et vérifie l'installation.
set -eu
dnf -y -q install rust cargo rpm-build gcc desktop-file-utils libappstream-glib rpmlint glib2 >/dev/null
# Dossier personnel /build : son chemin, embarqué dans les binaires, ne dit rien de la machine.
useradd -m -d /build builder
su builder -c 'set -e; mkdir -p ~/rpmbuild/SOURCES
    cp /src/dist/scandisk-*.tar.gz ~/rpmbuild/SOURCES/
    rpmbuild -ba /src/packaging/fedora/scandisk.spec > ~/rpmbuild.log 2>&1 || { tail -60 ~/rpmbuild.log; exit 1; }'
cp /build/rpmbuild/RPMS/x86_64/*.rpm /build/rpmbuild/SRPMS/*.rpm /out/
rpm=$(ls /build/rpmbuild/RPMS/x86_64/scandisk-[0-9]*.x86_64.rpm)
echo "--- rpmlint"; rpmlint "$rpm" /src/packaging/fedora/scandisk.spec 2>/dev/null | grep -E ': [EW]:|badness' || true
dnf -y -q install "$rpm" >/dev/null
. /src/packaging/linux/check-install.sh
