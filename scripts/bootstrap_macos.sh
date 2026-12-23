#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run from the pinned Servo checkout. Production builds need neither the
# development linters nor cargo-binstall, which Mach otherwise builds from source.
set -euo pipefail
brewfile=python/servo/platform/Brewfile
if ! diff -q <(printf 'brew "cmake"\nbrew "pkg-config"\n') "$brewfile" >/dev/null; then
    echo "Servo changed its macOS dependencies. Using upstream bootstrap."
    exec ./mach bootstrap --yes --skip-lints --skip-nextest
fi
if ! cmake --version || ! pkg-config --version; then
    HOMEBREW_NO_AUTO_UPDATE=1 brew bundle install --no-upgrade --file "$brewfile"
    cmake --version
    pkg-config --version
fi
# Honor rust-toolchain.toml and the official pinned GStreamer packages.
rustup show active-toolchain || rustup toolchain install
if [[ ! -x /Library/Frameworks/GStreamer.framework/Versions/1.0/bin/pkg-config ]] ||
    ! /Library/Frameworks/GStreamer.framework/Versions/1.0/bin/pkg-config --exists gstreamer-1.0; then
    ./mach bootstrap-gstreamer --force
fi
test -d /Library/Frameworks/GStreamer.framework/Versions/1.0
