// SPDX-License-Identifier: MPL-2.0
// Cargo cfg values are crate-local. Keep native, UI and policy builds in sync.
pub fn enabled() -> bool {
    println!("cargo:rustc-check-cfg=cfg(ignite_blood)");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD_BUNDLE");
    let bundle = std::env::var_os("SCORCH_BLOOD_BUNDLE").is_some();
    match std::env::var("SCORCH_BLOOD").as_deref() {
        Err(std::env::VarError::NotPresent) => bundle,
        Ok("0") => false,
        Ok("1") => true,
        _ => panic!("SCORCH_BLOOD must be 0 or 1"),
    }
}
