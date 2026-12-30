// SPDX-License-Identifier: MPL-2.0
// A cfg emitted by ignite-native is local to that crate. Select the same
// bindings in each policy crate. The native build validates the SDK and host.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(ignite_blood)");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD");
    if std::env::var("SCORCH_BLOOD").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=ignite_blood");
    }
}
