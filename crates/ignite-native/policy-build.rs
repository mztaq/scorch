// SPDX-License-Identifier: MPL-2.0
mod backend;
fn main() {
    if backend::enabled() {
        println!("cargo:rustc-cfg=ignite_blood");
    }
}
