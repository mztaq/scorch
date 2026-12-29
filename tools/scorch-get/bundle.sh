#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Stage inside Servo's existing packaged resources tree on every desktop.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)
dest=${1:?pass the resources directory}/scorch-get
mkdir -p "$dest"
case "$(uname -s)" in
  Linux)
    gcc -o "$dest/scorch-get" "$src/scorch-get.S" -lcurl -pthread
    ;;
  Darwin)
    clang -arch x86_64 -o "$dest/scorch-get" "$src/scorch-get.S" -lcurl -pthread
    ;;
  MINGW*|MSYS*|UCRT*)
    gcc -o "$dest/scorch-get.exe" "$src/scorch-get.S" -lcurl -lwinpthread -lws2_32
    # Keep private UCRT64 dependencies together, away from Servo's own DLLs.
    copy_imports() {
      local dll file owner
      while read -r dll; do
        file="/ucrt64/bin/$dll"
        if [[ ! -f "$file" || -f "$dest/$dll" ]]; then continue; fi
        cp "$file" "$dest/$dll"
        owner=$(pacman -Qqo "$file")
        while read -r license; do
          [[ -f "$license" ]] || continue
          mkdir -p "$dest/licenses/$owner"
          cp "$license" "$dest/licenses/$owner/"
        done < <(pacman -Qql "$owner" | grep '/share/licenses/' || true)
        copy_imports "$file"
      done < <(objdump -p "$1" | awk '/DLL Name:/ {print $3}' | tr -d '\r')
    }
    copy_imports "$dest/scorch-get.exe"
    # Ensure the Windows loader does not need the developer's MSYS2 PATH.
    PATH=/c/Windows/System32:/c/Windows "$dest/scorch-get.exe" > "$dest/load-check.txt" || test "$?" -eq 1
    grep -q 'Usage: scorch-get' "$dest/load-check.txt"
    rm "$dest/load-check.txt"
    ;;
  *) echo "Unsupported build system" >&2; exit 1;;
esac
