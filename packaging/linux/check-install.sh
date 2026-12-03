# Vérifications communes après installation d'un paquet Linux de ScanDisk (lu par les
# scripts container-build.sh, dans le conteneur). Échoue à la première anomalie.
echo "--- vérifications"
missing=$(ldd /usr/bin/scandisk /usr/bin/scandisk-cli | grep -c 'not found' || true)
[ "$missing" = 0 ] || { echo "bibliothèques manquantes"; exit 1; }
for lib in libwayland-client.so.0 libxkbcommon.so.0 libxkbcommon-x11.so.0 libEGL.so.1 libvulkan.so.1 libX11.so.6 libXcursor.so.1 libXi.so.6 libXrandr.so.2; do
    ldconfig -p | grep -q "$lib" || { echo "absente : $lib (chargée à l'exécution)"; exit 1; }
done
echo "OK  bibliothèques"
desktop-file-validate /usr/share/applications/org.scandisk.ScanDisk.desktop && echo "OK  .desktop"
mkdir -p /tmp/t
scandisk-cli /usr/share --save /tmp/t/a.scandisk -q 2>/dev/null
cp /tmp/t/a.scandisk /tmp/t/sans-extension
for f in /tmp/t/a.scandisk /tmp/t/sans-extension; do
    gio info -a standard::content-type "$f" | grep -q 'application/x-scandisk' || { echo "type non reconnu : $f"; exit 1; }
done
echo "OK  type application/x-scandisk (extension et signature)"
gio mime application/x-scandisk | head -n 1 | grep -q org.scandisk.ScanDisk.desktop && echo "OK  ScanDisk ouvre les .scandisk"
scandisk-cli --version 2>/dev/null || true
