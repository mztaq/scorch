// SPDX-License-Identifier: MPL-2.0
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ignite_blood)");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD");
    if env::var("SCORCH_BLOOD").as_deref() != Ok("1") {
        return;
    }
    for path in ["desktop", "assets", "../workspace.blood"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD_BUNDLE");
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
        .current_dir(root.join("assets"))
        .args(["run", "--offline", "--release", "shell_assets.main", "--"])
        .arg(root.join("desktop"))
        .arg(out.join("before.txt"))
        .arg(out.join("after.txt"))
        .status()
        .expect("start the pinned Blood SDK");
    assert!(status.success(), "could not prepare the desktop shell");
    println!("cargo:rustc-cfg=ignite_blood");
}
