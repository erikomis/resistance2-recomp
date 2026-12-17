#!/bin/zsh
# Copies Resistance 2's decrypted EBOOT.elf, saves/install data, and PS3_GAME
# into the Android app's internal storage over adb (run-as), streamed via tar.
#
#   android/push_data.sh             elf data disc
#   android/push_data.sh elf data    only ELF and saves/install
#   android/push_data.sh disc        only PS3_GAME (~11 GB)
export PATH=/opt/homebrew/bin:$PATH
here=${0:A:h}; R=${here:h}
RES_ROOT=${RES_ROOT:-$R}
source "$R/tools/env.sh"
PKG=io.github.resistance2recomp
ELF=${RES_ELF:-$E}
DATA=${RES_DATA}
DISC=${RES_DISC:-$PS3_VFS_ROOT}
parts=(${@:-elf data disc})

die() { print -u2 "push: $*"; exit 1; }
adb get-state >/dev/null 2>&1 || die "no device on adb (USB debugging, then Allow)"
adb shell run-as $PKG true 2>/dev/null || die "$PKG is not installed as a debug APK (android/package_apk.sh --install)"

on_dev() { adb shell run-as $PKG sh -c "'$1'"; }
send() {
    local from=$1 dest=$2; shift 2
    echo "push: $from -> files/$dest ($*)"
    on_dev "mkdir -p files/$dest"
    python3 -I "$here/tar_stream.py" "$from" "$@" \
        | adb exec-in run-as $PKG sh -c "tar -xf - -C files/$dest" || die "copy of $from failed"
}

free_kb=$(adb shell df -k /data | awk 'NR==2{print $4}')
echo "push: device has $((free_kb / 1024 / 1024)) GB free in /data"

for p in $parts; do
    case $p in
    elf)
        [ -f "$ELF" ] || die "missing $ELF"
        send "${ELF:h}" elf "${ELF:t}" ;;
    data)
        [ -d "$DATA/dev_hdd0" ] && send "$DATA" . dev_hdd0
        [ -d "$DATA/dev_hdd1" ] && send "$DATA" . dev_hdd1
        true ;;
    disc)
        [ -d "$DISC/PS3_GAME" ] || die "missing $DISC/PS3_GAME"
        need=$(du -sk "$DISC/PS3_GAME" | cut -f1)
        [ "$free_kb" -gt $((need + 4*1024*1024)) ] || die "not enough space on the device for PS3_GAME"
        items=(PS3_GAME); [ -f "$DISC/PS3_DISC.SFB" ] && items+=(PS3_DISC.SFB)
        send "$DISC" disc $items ;;
    *) die "unknown part $p (elf data disc)" ;;
    esac
done
on_dev "du -sh files/* 2>/dev/null"

