#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run from the checkout. Generate the ABI and shell from the same sources
# as the library. The target machine needs no compiler SDK at runtime.
set -euo pipefail
target=${1:?expected target triple}
out=${2:?expected output directory}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd crates
exec blood run --offline --release bindings.main -- --bundle "$target" "$out" "${3:-auto}"
