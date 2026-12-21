#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Apply the minimal Scorch desktop branding overlay to the pinned Servo checkout."""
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
    icons = ROOT / "assets" / "icons"
    shutil.copyfile(icons / "png" / "scorch-64.png", checkout / "resources" / "servo_64.png")
    shutil.copyfile(icons / "scorch.ico", checkout / "resources" / "servo.ico")
    print(f"Scorch overlay applied to Servo {actual}")


if __name__ == "__main__":
    main()
