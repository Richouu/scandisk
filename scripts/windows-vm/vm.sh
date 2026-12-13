#!/usr/bin/env bash
# VM Windows de test pour ScanDisk (QEMU/KVM, sans réseau, sans droits root).
#
#   vm.sh install <windows.iso>  crée la VM, installe Windows sans intervention, puis
#                                lance une première série de tests (30 à 60 min)
#   vm.sh test                   recompile, met à jour la clé USB, démarre la VM sans
#                                écran, exécute les tests et affiche le résultat
#   vm.sh package                teste l'installateur et l'archive portable de dist/
#                                (construits par packaging/windows/build-windows.sh)
#   vm.sh run                    démarre la VM avec écran, pour l'utiliser à la main
#   vm.sh results                réaffiche les derniers résultats
#
# Les fichiers sont échangés par une clé USB virtuelle FAT32 (usb.img, étiquette
# SCANDISK), lue et écrite côté Linux avec mtools, uniquement quand la VM est éteinte.
# Répertoire de la VM : $SCANDISK_VM_DIR (défaut ~/VMs/scandisk-win).
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
PROJECT=$(cd "$SCRIPT_DIR/../.." && pwd)
VM_DIR=${SCANDISK_VM_DIR:-$HOME/VMs/scandisk-win}
DISK=$VM_DIR/disk.raw
USB=$VM_DIR/usb.img
STAGE=$VM_DIR/stage
TARGET=x86_64-pc-windows-gnu
TEST_TIMEOUT=${SCANDISK_VM_TIMEOUT:-3600}
export MTOOLS_SKIP_CHECK=1

die() { echo "Erreur : $*" >&2; exit 1; }

qemu_base() {
    QEMU=(qemu-system-x86_64 -enable-kvm -machine q35 -cpu host
        -smp "${SCANDISK_VM_CPUS:-4}" -m "${SCANDISK_VM_RAM:-6G}"
        -rtc base=localtime -nic none
        -drive "file=$DISK,format=raw,if=none,id=hd0"
        -device ahci,id=ahci -device ide-hd,drive=hd0,bus=ahci.0,bootindex=1
        -device qemu-xhci,id=xhci -device usb-tablet
        -drive "file=$USB,format=raw,if=none,id=usb0"
        -device usb-storage,drive=usb0,removable=on
        -pidfile "$VM_DIR/qemu.pid")
}

# Fenêtre GTK/SDL si QEMU en dispose ; sinon écran accessible en VNC, sur la machine
# locale uniquement (port 5905), pour suivre l'installation avec un client VNC.
display_args() {
    local backends
    backends=$(qemu-system-x86_64 -display help 2>/dev/null)
    if [[ ${1:-} == headless ]]; then
        echo "-display none"
    elif [[ -n ${WAYLAND_DISPLAY:-}${DISPLAY:-} ]] && grep -qx gtk <<< "$backends"; then
        echo "-display gtk,zoom-to-fit=on"
    elif [[ -n ${WAYLAND_DISPLAY:-}${DISPLAY:-} ]] && grep -qx sdl <<< "$backends"; then
        echo "-display sdl"
    else
        echo ">> Écran de la VM en VNC : 127.0.0.1:5905" >&2
        echo "-display none -vnc 127.0.0.1:5"
    fi
}

ensure_off() {
    if [[ -f $VM_DIR/qemu.pid ]] && kill -0 "$(cat "$VM_DIR/qemu.pid")" 2>/dev/null; then
        die "la VM tourne déjà (pid $(cat "$VM_DIR/qemu.pid")) ; éteins-la d'abord"
    fi
}

# Fichiers texte Windows : fins de ligne CRLF ; PowerShell 5.1 veut un BOM UTF-8.
to_crlf() { sed 's/\r$//; s/$/\r/' "$1" > "$2"; }

build() {
    echo ">> Compilation Windows ($TARGET)"
    (cd "$PROJECT" &&
        cargo build --release --target "$TARGET" -p scandisk-cli -p scandisk-gui --quiet &&
        cargo test --target "$TARGET" --workspace --no-run --message-format=json 2>/dev/null) |
        python3 -I -c '
import json, sys
# Binaires de test, et chemin du CLI lancé par les tests (fixé à la compilation).
with open(sys.argv[1], "w") as cli:
    for line in sys.stdin:
        m = json.loads(line)
        if m.get("reason") != "compiler-artifact" or not m.get("executable"):
            continue
        if m["profile"]["test"]:
            print(m["executable"])
        elif m["target"]["name"] == "scandisk-cli":
            cli.write(m["executable"] + "\n")' "$VM_DIR/cargo-bin-exe.txt" > "$VM_DIR/testbins.txt"
}

# Remplit le dossier de préparation puis le copie sur la clé USB (VM éteinte).
stage_usb() {
    rm -rf "$STAGE" && mkdir -p "$STAGE/bin/tests"
    cp "$PROJECT/target/$TARGET/release/scandisk-cli.exe" "$PROJECT/target/$TARGET/release/scandisk.exe" "$STAGE/bin/"
    while read -r exe; do cp "$exe" "$STAGE/bin/tests/"; done < "$VM_DIR/testbins.txt"
    cp "$VM_DIR/cargo-bin-exe.txt" "$STAGE/bin/tests/"
    to_crlf "$SCRIPT_DIR/logon.cmd" "$STAGE/logon.cmd"
    { printf '\xef\xbb\xbf'; sed 's/\r$//; s/$/\r/' "$SCRIPT_DIR/run-tests.ps1"; } > "$STAGE/run-tests.ps1"
    [[ -f $VM_DIR/autounattend.xml ]] && cp "$VM_DIR/autounattend.xml" "$STAGE/autounattend.xml"
    : > "$STAGE/autorun.flag"
    mdeltree -i "$USB" ::/bin ::/results ::/package 2>/dev/null || true
    mdel -i "$USB" ::/autorun.flag 2>/dev/null || true
    mcopy -i "$USB" -s -o "$STAGE"/* ::/
}

# Clé USB pour le test des paquets : installateur et archive de dist/, sans les binaires.
stage_package() {
    local setup zip solo
    setup=$(ls -t "$PROJECT"/dist/scandisk-*-windows-x64-setup.exe 2>/dev/null | head -n 1)
    zip=$(ls -t "$PROJECT"/dist/scandisk-*-windows-x64.zip 2>/dev/null | head -n 1)
    solo=$(ls -t "$PROJECT"/dist/scandisk-*-portable.exe 2>/dev/null | head -n 1)
    [[ -n $setup && -n $zip && -n $solo ]] ||
        die "lance d'abord packaging/windows/build-windows.sh --installer"
    rm -rf "$STAGE" && mkdir -p "$STAGE/package"
    cp "$setup" "$zip" "$solo" "$STAGE/package/"
    to_crlf "$SCRIPT_DIR/logon.cmd" "$STAGE/logon.cmd"
    for script in run-tests.ps1 test-package.ps1; do
        { printf '\xef\xbb\xbf'; sed 's/\r$//; s/$/\r/' "$SCRIPT_DIR/$script"; } > "$STAGE/$script"
    done
    : > "$STAGE/autorun.flag"
    mdeltree -i "$USB" ::/bin ::/results ::/package 2>/dev/null || true
    mdel -i "$USB" ::/autorun.flag 2>/dev/null || true
    mcopy -i "$USB" -s -o "$STAGE"/* ::/
}

fetch_results() {
    rm -rf "$VM_DIR/results"
    mcopy -i "$USB" -s ::/results "$VM_DIR/" 2>/dev/null || die "aucun résultat sur la clé USB"
    show_results
}

show_results() {
    local file=$VM_DIR/results/results.txt
    [[ -f $file ]] || die "pas de résultats dans $VM_DIR/results"
    sed 's/^\xef\xbb\xbf//; s/\r$//' "$file"
    echo
    echo "Résultats complets : $VM_DIR/results/"
}

# Lit l'étiquette ISO 9660 (32 octets à l'offset 32808) pour deviner langue et édition.
iso_label() { dd if="$1" bs=1 skip=32808 count=32 status=none | tr -d ' \0'; }

cmd_install() {
    local iso=${1:-}
    [[ -f $iso ]] || die "usage : vm.sh install <windows.iso>"
    iso=$(realpath "$iso")
    [[ -e $DISK ]] && die "$DISK existe déjà (supprime $VM_DIR pour réinstaller)"
    [[ -w /dev/kvm ]] || die "/dev/kvm inaccessible"

    mkdir -p "$VM_DIR" && chmod 700 "$VM_DIR"
    # btrfs : pas de copie sur écriture pour une image de disque (fragmentation).
    chattr +C "$VM_DIR" 2>/dev/null || true

    local label lang index
    label=$(iso_label "$iso")
    lang=$(grep -oE '_[A-Z]{2}-[A-Z]{2}_' <<< "$label" | tr -d _ | sed -E 's/^(..)-(..)$/\L\1\E-\2/' || true)
    lang=${SCANDISK_VM_LANG:-${lang:-en-US}}
    # Serveur : index 2 = Standard avec expérience de bureau ; client : index 1.
    if [[ $label == SSS* || $label == *SERVER* ]]; then index=2; else index=1; fi
    index=${SCANDISK_VM_INDEX:-$index}
    echo ">> ISO « $label » : langue $lang, image n°$index"

    # Mot de passe de test aléatoire, propre à cette VM, jamais affiché.
    python3 -I -c 'import secrets,string; a=string.ascii_letters+string.digits; print("Sd-" + "".join(secrets.choice(a) for _ in range(16)) + "!9")' > "$VM_DIR/password"
    chmod 600 "$VM_DIR/password"
    sed -e "s/@LANG@/$lang/g" -e "s/@INDEX@/$index/g" -e "s/@PASSWORD@/$(cat "$VM_DIR/password")/g" \
        "$SCRIPT_DIR/autounattend.xml" > "$VM_DIR/autounattend.xml"
    chmod 600 "$VM_DIR/autounattend.xml"

    truncate -s "${SCANDISK_VM_DISK:-64G}" "$DISK"
    truncate -s 2G "$USB"
    mkfs.fat -F 32 -n SCANDISK "$USB" > /dev/null

    build
    stage_usb

    echo ">> Installation de Windows (redémarrages automatiques, puis tests et extinction)"
    qemu_base
    # shellcheck disable=SC2046
    "${QEMU[@]}" $(display_args) \
        -drive "file=$iso,media=cdrom,if=none,id=cd0,readonly=on" \
        -device ide-cd,drive=cd0,bus=ahci.1,bootindex=2
    fetch_results
}

cmd_test() {
    [[ -e $DISK ]] || die "VM absente : lance d'abord « vm.sh install <iso> »"
    ensure_off
    build
    stage_usb
    echo ">> Démarrage de la VM sans écran (délai max ${TEST_TIMEOUT}s)"
    qemu_base
    # shellcheck disable=SC2046
    timeout "$TEST_TIMEOUT" "${QEMU[@]}" $(display_args "${1:-headless}") ||
        die "la VM ne s'est pas éteinte à temps (délai ou plantage)"
    fetch_results
}

cmd_package() {
    [[ -e $DISK ]] || die "VM absente : lance d'abord « vm.sh install <iso> »"
    ensure_off
    stage_package
    echo ">> Démarrage de la VM sans écran (délai max ${TEST_TIMEOUT}s)"
    qemu_base
    # shellcheck disable=SC2046
    timeout "$TEST_TIMEOUT" "${QEMU[@]}" $(display_args headless) ||
        die "la VM ne s'est pas éteinte à temps (délai ou plantage)"
    fetch_results
}

cmd_run() {
    [[ -e $DISK ]] || die "VM absente : lance d'abord « vm.sh install <iso> »"
    ensure_off
    mdel -i "$USB" ::/autorun.flag 2>/dev/null || true
    qemu_base
    # shellcheck disable=SC2046
    "${QEMU[@]}" $(display_args)
}

case ${1:-} in
    install) cmd_install "${2:-}" ;;
    test) cmd_test "${2:-headless}" ;;
    package) cmd_package ;;
    run) cmd_run ;;
    results) show_results ;;
    *) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 1 ;;
esac
