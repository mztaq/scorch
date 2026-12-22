#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Apply Scorch branding and the reviewed Ignite text overlay to pinned Servo."""
import argparse
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REVISION = (ROOT / "engine" / "servo-revision.txt").read_text().strip()


def replace_once(path: Path, old: str, new: str) -> None:
    source = path.read_text(encoding="utf-8")
    if source.count(new) == 1:
        return
    if source.count(old) == 1:
        path.write_text(source.replace(old, new, 1), encoding="utf-8")
    else:
        raise RuntimeError(f"Unexpected upstream source: {path}")


def integrate_ignite(checkout: Path) -> None:
    """Wire the reviewed text length hook without changing any parser or security policy."""
    import os

    base = checkout / "components" / "shared" / "base"
    relative = Path(os.path.relpath(ROOT / "crates" / "ignite-native", base)).as_posix()
    replace_once(
        base / "Cargo.toml",
        "[dependencies]\naccesskit",
        f'[dependencies]\nignite-native = {{ path = "{relative}", features = ["native-asm"] }}\naccesskit',
    )
    replace_once(
        base / "text.rs",
        "        Self(string.bytes().map(len_utf16_for_utf8_byte).sum())\n\n        // TODO: after upgrading to a Rust version (1.99?) that includes that PR,\n        // replace the above with:\n\n        // // `EncodeUtf16::count` is optimized in https://github.com/rust-lang/rust/pull/159467\n        // Self(string.encode_utf16().count())",
        "        if let Some(units) = ignite_native::utf16_len_accelerated(string) {\n            return Self(units as u32);\n        }\n        Self(string.bytes().map(len_utf16_for_utf8_byte).sum())",
    )
    # A local dependency with no Cargo dependencies. Preserve every pinned
    # upstream version and make --locked builds work without a lockfile refresh.
    lock = checkout / "Cargo.lock"
    replace_once(
        lock,
        '[[package]]\nname = "image"\n',
        '[[package]]\nname = "ignite-native"\nversion = "0.1.0"\n\n'
        '[[package]]\nname = "image"\n',
    )
    # Scope the dependency entry to the exact upstream package stanza.
    source = lock.read_text(encoding="utf-8")
    start = source.index('[[package]]\nname = "servo-base"\n')
    end = source.find("\n[[package]]", start + 1)
    if end == -1:
        end = len(source)
    block = source[start:end]
    if ' "ignite-native",\n' not in block:
        marker = ' "crossbeam-channel",\n'
        if block.count(marker) != 1:
            raise RuntimeError("Unexpected servo-base lockfile entry")
        lock.write_text(
            source[:start] + block.replace(marker, marker + ' "ignite-native",\n', 1)
            + source[end:],
            encoding="utf-8",
        )
    replace_once(
        base / "text.rs",
        "    fn test_utf16_length() {",
        "    fn test_utf16_length() {\n"
        '        for seed in ["a", "é", "漢", "😀", "aé漢😀"] {\n'
        "            let text = seed.repeat(4097);\n"
        "            assert_eq!(\n"
        "                Utf16CodeUnits::length_of(AssumeUnder4GB, &text),\n"
        "                Utf16CodeUnits(text.encode_utf16().count() as u32)\n"
        "            );\n"
        "        }",
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkout", type=Path)
    checkout = parser.parse_args().checkout.resolve()
    actual = subprocess.check_output(
        ["git", "-C", str(checkout), "rev-parse", "HEAD"], text=True
    ).strip()
    if actual != REVISION:
        raise SystemExit(f"Expected Servo {REVISION}, got {actual}")
    shell = checkout / "ports" / "servoshell"
    replace_once(
        shell / "desktop" / "headed_window.rs",
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "Servo";',
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "Scorch";',
    )
    replace_once(
        shell / "desktop" / "headed_window.rs",
        '.unwrap_or_else(|| INITIAL_WINDOW_TITLE.to_string());',
        '.map(|title| format!("{title} | Scorch"))\n            .unwrap_or_else(|| INITIAL_WINDOW_TITLE.to_string());',
    )
    replace_once(
        shell / "Cargo.toml",
        'FileDescription = "ServoShell"',
        'FileDescription = "Scorch (experimental Servo desktop baseline)"',
    )
    replace_once(
        shell / "Cargo.toml",
        'ProductName = "ServoShell"',
        'ProductName = "Scorch"',
    )
    integrate_ignite(checkout)
    icons = ROOT / "assets" / "icons"
    shutil.copyfile(icons / "png" / "scorch-64.png", checkout / "resources" / "servo_64.png")
    shutil.copyfile(icons / "scorch.ico", checkout / "resources" / "servo.ico")
    print(f"Scorch overlay applied to Servo {actual}")


if __name__ == "__main__":
    main()
