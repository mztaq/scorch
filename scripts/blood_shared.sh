#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run from the checkout. Generate the ABI and shell from the same sources
# as the library. The target machine needs no compiler SDK at runtime.
set -euo pipefail
target=${1:?expected target triple}
out=${2:?expected output directory}
[[ $(blood --version) == 'blood 0.0.28 '* ]]
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd crates
# Verify the checked-in matrix before invalidating a previous bundle.
matrix=$(mktemp)
trap 'rm -f "$matrix"' EXIT
blood run --offline bindings.main -- --platforms "$matrix"
tr -d '\r' < ignite-native/platforms.txt | cmp - "$matrix"
{
    read -r abi
    while read -r triple cpu cfg archive shared sources; do
        [[ $triple == "$target" ]] && break
    done
} < "$matrix"
if [[ ${triple:-} != "$target" ]]; then
    echo "Unsupported Blood target: $target" >&2
    exit 1
fi
if [[ ${3:-} == static || $shared == - ]]; then
    emit=staticlib
    lib=$archive
    other=$shared
else
    emit=cdylib
    lib=$shared
    other=$archive
fi
if [[ $lib == - || ( $other != - && -e "$out/$other" ) ]]; then
    echo "Unsupported library type or mixed bundle directory for $target" >&2
    exit 1
fi
rm -f "$out/target.txt" "$out/abi.txt"
BLOOD_CPU="$cpu" blood build ignite --offline --release --opt 3 --target "$target" \
    --emit "$emit" --emit-header "$out/ignite.h" -o "$out/$lib"
blood run --offline bindings.main -- "$out/ignite.h" "$out/ignite.rs"
blood run --offline --release shell_assets.main -- "$PWD/scorch-ui/desktop" "$out/before.txt" "$out/after.txt"
for f in "$lib" ignite.rs before.txt after.txt; do test -s "$out/$f"; done
printf '%s\n' "$abi" > "$out/abi.txt"
printf '%s\n' "$target" > "$out/target.txt"
