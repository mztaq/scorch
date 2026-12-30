#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail
dest=${1:-}
cd "$(dirname "$0")"
[[ $(uname -sm) == "Linux x86_64" ]] || { echo "Requires Linux x86-64" >&2; exit 1; }
for flag in avx2 bmi1 bmi2 f16c fma movbe popcnt; do
    grep -qw "$flag" /proc/cpuinfo || { echo "Missing Haswell feature: $flag" >&2; exit 1; }
done
version=$(blood --version)
[[ $version == "blood 0.0.28 "* ]] || { echo "Expected Blood 0.0.28, got $version" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
native=../../crates/ignite-native/src
for unit in scan pixels; do
    clang -c "$native/${unit}_x86_64.S" -o "$tmp/$unit.o"
done
BLOOD_CPU=haswell blood build scorchbench --offline --release --opt 3 \
    --emit cdylib --emit-header "$tmp/bench.h" -o "$tmp/libbench.so" >&2
rustc --edition=2024 -D warnings -C opt-level=3 -C target-cpu=haswell run.rs \
    -C link-arg="$tmp/scan.o" -C link-arg="$tmp/pixels.o" \
    -L native="$tmp" -l dylib=bench -o "$tmp/compare"
LD_LIBRARY_PATH="$tmp${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$tmp/compare" 2>"$tmp/samples.csv" || {
    tail -20 "$tmp/samples.csv" >&2
    exit 1
}
if [[ -n $dest ]]; then
    cd "$OLDPWD"
    cp "$tmp/samples.csv" "$dest"
fi
