#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run from the checkout. Generate the ABI and shell from the same sources
# as the library. The target machine needs no compiler SDK at runtime.
set -euo pipefail
target=${1:?expected target triple}
out=${2:?expected output directory}
case "$target" in
    x86_64-pc-windows-msvc) lib=ignite_blood.dll ;;
    x86_64-apple-darwin) lib=libignite_blood.dylib ;;
    x86_64-unknown-linux-gnu) lib=libignite_blood.so ;;
    *) echo "Unsupported shared Blood target: $target" >&2; exit 1 ;;
esac
[[ $(blood --version) == 'blood 0.0.28 '* ]]
mkdir -p "$out"
out=$(cd "$out" && pwd)
rm -f "$out/target.txt"
cd crates
BLOOD_CPU=x86-64 blood build ignite --offline --release --opt 3 --target "$target" \
    --emit cdylib --emit-header "$out/ignite.h" -o "$out/$lib"
blood run --offline bindings.main -- "$out/ignite.h" "$out/ignite.rs"
blood run --offline --release shell_assets.main -- "$PWD/scorch-ui/desktop" "$out/before.txt" "$out/after.txt"
for f in "$lib" ignite.rs before.txt after.txt; do test -s "$out/$f"; done
printf '%s\n' "$target" > "$out/target.txt"
