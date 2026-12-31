#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run from the checkout. Generate the ABI and shell from the same sources
# as the library. The target machine needs no compiler SDK at runtime.
set -euo pipefail
target=${1:?expected target triple}
out=${2:?expected output directory}
emit=cdylib
cpu=x86-64
case "$target" in
    x86_64-pc-windows-msvc) lib=ignite_blood.dll ;;
    x86_64-apple-darwin) lib=libignite_blood.dylib ;;
    x86_64-unknown-linux-gnu)
        if [[ ${3:-} == static ]]; then
            emit=staticlib
            lib=libignite_blood.a
        else
            lib=libignite_blood.so
        fi ;;
    aarch64-unknown-linux-gnu|aarch64-apple-darwin)
        cpu=generic
        emit=staticlib
        lib=libignite_blood.a ;;
    *) echo "Unsupported Blood target: $target" >&2; exit 1 ;;
esac
[[ $(blood --version) == 'blood 0.0.28 '* ]]
mkdir -p "$out"
out=$(cd "$out" && pwd)
rm -f "$out/target.txt" "$out/abi.txt"
if [[ $lib == libignite_blood.a && -e "$out/libignite_blood.so" ]]; then
    echo "Use a separate directory for static and shared libraries" >&2
    exit 1
fi
cd crates
BLOOD_CPU="$cpu" blood build ignite --offline --release --opt 3 --target "$target" \
    --emit "$emit" --emit-header "$out/ignite.h" -o "$out/$lib"
blood run --offline bindings.main -- "$out/ignite.h" "$out/ignite.rs"
blood run --offline --release shell_assets.main -- "$PWD/scorch-ui/desktop" "$out/before.txt" "$out/after.txt"
for f in "$lib" ignite.rs before.txt after.txt; do test -s "$out/$f"; done
echo ignite-launcher-v3 > "$out/abi.txt"
printf '%s\n' "$target" > "$out/target.txt"
