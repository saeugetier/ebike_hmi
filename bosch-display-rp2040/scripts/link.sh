#!/bin/sh
# Linker wrapper: runs rust-lld, then prints Flash/RAM usage (see memory.x).
LLD="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/bin/rust-lld"
"$LLD" "$@" || exit $?
OUT=""
while [ $# -gt 0 ]; do
    [ "$1" = "-o" ] && OUT="$2"
    shift
done
SIZE="$(command -v arm-none-eabi-size || command -v llvm-size || command -v size)"
[ -n "$SIZE" ] && [ -f "$OUT" ] || exit 0
"$SIZE" "$OUT" | awk 'NR==2 {
    flash = $1 + $2; ram = $2 + $3
    printf "Memory usage: Flash %d / %d B (%.1f%%), RAM %d / %d B (%.1f%%)\n",
        flash, 2096896, flash * 100 / 2096896, ram, 270336, ram * 100 / 270336
}' >&2
