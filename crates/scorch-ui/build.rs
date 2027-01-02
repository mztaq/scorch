// SPDX-License-Identifier: MPL-2.0
#[path = "../ignite-native/backend.rs"]
mod backend;
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../ignite-native/backend.rs");
    if !backend::enabled() {
        assert!(env::var_os("CARGO_FEATURE_SERVO_HOST").is_none(),
            "Scorch desktop needs SCORCH_BLOOD_BUNDLE pointing to a matching build artifact or SCORCH_BLOOD=1 with the pinned SDK");
        return;
    }
    for path in [
        "desktop",
        "assets",
        "codec",
        "../ignite-native/bindings",
        "../workspace.blood",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if let Some(dir) = env::var_os("SCORCH_BLOOD_BUNDLE") {
        let dir = PathBuf::from(dir);
        for file in ["before.txt", "after.txt"] {
            let source = dir.join(file);
            println!("cargo:rerun-if-changed={}", source.display());
            std::fs::copy(source, out.join(file)).expect("read packed Blood shell");
        }
        println!("cargo:rustc-cfg=ignite_blood");
        return;
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let status = Command::new("blood")
        .current_dir(root.join(".."))
        .args([
            "run",
            "--offline",
            "--release",
            "bindings.main",
            "--",
            "--shell",
        ])
        .arg(root.join("desktop"))
        .arg(out.join("before.txt"))
        .arg(out.join("after.txt"))
        .status()
        .expect("start the pinned Blood SDK");
    assert!(status.success(), "could not prepare the desktop shell");
    println!("cargo:rustc-cfg=ignite_blood");
}
