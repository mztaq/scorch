// SPDX-License-Identifier: MPL-2.0
// Cargo cfg values are crate-local. Keep native, UI and policy builds in sync.
pub fn enabled() -> bool {
    println!("cargo:rustc-check-cfg=cfg(ignite_blood)");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD_BUNDLE");
    let bundle = std::env::var_os("SCORCH_BLOOD_BUNDLE").is_some();
    match std::env::var("SCORCH_BLOOD").as_deref() {
        Err(std::env::VarError::NotPresent) => bundle || source_runtime(),
        Ok("0") => false,
        Ok("1") => true,
        _ => panic!("SCORCH_BLOOD must be 0 or 1"),
    }
}

// Prefer the portable Blood implementations on standalone hosts with
// the pinned SDK. DLL-only and cross targets still need a matching bundle.
fn source_runtime() -> bool {
    println!("cargo:rerun-if-env-changed=PATH");
    let Ok(target) = std::env::var("TARGET") else {
        return false;
    };
    if std::env::var("HOST").as_deref() != Ok(target.as_str())
        || !matches!(
            target.as_str(),
            "x86_64-unknown-linux-gnu" | "aarch64-unknown-linux-gnu" | "aarch64-apple-darwin"
        )
    {
        return false;
    }
    std::process::Command::new("blood")
        .arg("--version")
        .output()
        .is_ok_and(|v| v.status.success() && v.stdout.starts_with(b"blood 0.0.28 "))
}
