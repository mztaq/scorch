// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn run(command: &mut Command) {
    let status = command.status().expect("start native tool");
    assert!(status.success(), "native tool failed: {command:?}");
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ignite_native_c)");
    println!("cargo:rustc-check-cfg=cfg(ignite_native_asm)");
    println!("cargo:rustc-check-cfg=cfg(ignite_native_cpp)");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");
    println!("cargo:rerun-if-env-changed=CXX");
    let source =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../benchmarks/native");
    for file in ["count.c", "count_x86_64.S", "kernels.h", "prefix.cpp"] {
        println!("cargo:rerun-if-changed={}", source.join(file).display());
    }
    let target = env::var("TARGET").unwrap();
    let host = env::var("HOST").unwrap();
    // Only enable the reviewed ABI on native Linux x86-64 GNU builds.
    if env::var_os("CARGO_FEATURE_NATIVE_C").is_none()
        || target != "x86_64-unknown-linux-gnu"
        || target != host
    {
        return;
    }

    let cc = env::var_os("CC").unwrap_or_else(|| "cc".into());
    let ar = env::var_os("AR").unwrap_or_else(|| "ar".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let c = out.join("count.o");
    let asm = out.join("count_asm.o");
    let archive = out.join("libignite_scan.a");
    run(Command::new(&cc)
        .args([
            "-O3", "-std=c11", "-Wall", "-Wextra", "-Werror", "-fPIC", "-c",
        ])
        .arg(source.join("count.c"))
        .arg("-o")
        .arg(&c));
    let mut archive_command = Command::new(ar);
    archive_command.arg("crs").arg(&archive).arg(&c);
    if env::var_os("CARGO_FEATURE_NATIVE_ASM").is_some() {
        run(Command::new(&cc)
            .args(["-fPIC", "-c"])
            .arg(source.join("count_x86_64.S"))
            .arg("-o")
            .arg(&asm));
        archive_command.arg(&asm);
        println!("cargo:rustc-cfg=ignite_native_asm");
    }
    if env::var_os("CARGO_FEATURE_NATIVE_CPP").is_some() {
        let cxx = env::var_os("CXX").unwrap_or_else(|| "c++".into());
        let cpp = out.join("prefix.o");
        run(Command::new(cxx)
            .args([
                "-O3",
                "-std=c++17",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fPIC",
                "-fno-exceptions",
                "-fno-rtti",
                "-c",
            ])
            .arg(source.join("prefix.cpp"))
            .arg("-o")
            .arg(&cpp));
        archive_command.arg(&cpp);
        println!("cargo:rustc-cfg=ignite_native_cpp");
    }
    run(&mut archive_command);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ignite_scan");
    println!("cargo:rustc-cfg=ignite_native_c");
}
