// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

fn run(command: &mut Command) {
    let status = command.status().expect("start native tool");
    assert!(status.success(), "native tool failed: {command:?}");
}

fn tool(variable: &str, default: &str, windows: bool) -> OsString {
    if let Some(value) = env::var_os(variable) {
        return value;
    }
    if let Some(root) = env::var_os("LLVM_PATH").filter(|_| windows) {
        return PathBuf::from(root)
            .join("bin")
            .join(format!("{default}.exe"))
            .into_os_string();
    }
    default.into()
}

fn main() {
    for cfg in [
        "ignite_native_c",
        "ignite_native_x86",
        "ignite_native_neon",
        "ignite_native_cpp",
    ] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");
    }
    for variable in [
        "CC",
        "AR",
        "CXX",
        "LLVM_PATH",
        "IGNITE_CC",
        "IGNITE_CXX",
        "IGNITE_AR",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    let source =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../benchmarks/native");
    for file in [
        "count.c",
        "count_x86_64.S",
        "count_aarch64.S",
        "kernels.h",
        "prefix.cpp",
    ] {
        println!("cargo:rerun-if-changed={}", source.join(file).display());
    }
    println!("cargo:rerun-if-changed=src/premultiply_x86_64.S");
    println!("cargo:rerun-if-changed=src/pixels_x86_64.S");
    println!("cargo:rerun-if-changed=src/pixels_aarch64.S");
    println!("cargo:rerun-if-changed=src/scan_x86_64.S");
    println!("cargo:rerun-if-changed=src/scan_aarch64.S");
    let target = env::var("TARGET").unwrap();
    let host = env::var("HOST").unwrap();
    let windows = target == "x86_64-pc-windows-msvc";
    let x86 = windows
        || matches!(
            target.as_str(),
            "x86_64-unknown-linux-gnu" | "x86_64-apple-darwin"
        );
    let neon = target == "aarch64-apple-darwin";
    // Only the reviewed native ABI/toolchain combinations are enabled.
    // Cross-builds still use Rust.
    if env::var_os("CARGO_FEATURE_NATIVE_C").is_none() || (!x86 && !neon) || target != host {
        return;
    }

    let cc = if windows {
        tool("IGNITE_CC", "clang", true)
    } else {
        tool("CC", "cc", false)
    };
    let cxx = if windows {
        tool("IGNITE_CXX", "clang++", true)
    } else {
        tool("CXX", "c++", false)
    };
    let ar = if windows {
        tool("IGNITE_AR", "llvm-lib", true)
    } else {
        tool("AR", "ar", false)
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let c = out.join("count.o");
    let asm = out.join("count_asm.o");
    let archive = out.join(if windows {
        "ignite_scan.lib"
    } else {
        "libignite_scan.a"
    });
    let mut compile_c = Command::new(&cc);
    compile_c.args(["-O3", "-std=c11", "-Wall", "-Wextra", "-Werror", "-c"]);
    if windows {
        compile_c.arg("--target=x86_64-pc-windows-msvc");
    } else {
        compile_c.arg("-fPIC");
    }
    run(compile_c.arg(source.join("count.c")).arg("-o").arg(&c));

    let mut archive_command = Command::new(ar);
    if windows {
        let mut output = OsString::from("/OUT:");
        output.push(&archive);
        archive_command.arg(output);
    } else {
        archive_command.arg("crs").arg(&archive);
    }
    archive_command.arg(&c);
    if env::var_os("CARGO_FEATURE_NATIVE_ASM").is_some() {
        let assemble = |input: PathBuf, output: &std::path::Path| {
            let mut command = Command::new(&cc);
            command.arg("-c");
            if windows {
                command.arg("--target=x86_64-pc-windows-msvc");
            } else {
                command.arg("-fPIC");
            }
            run(command.arg(input).arg("-o").arg(output));
        };
        if x86 {
            let pixels = out.join("premultiply.o");
            assemble("src/premultiply_x86_64.S".into(), &pixels);
            archive_command.arg(pixels);
            assemble(source.join("count_x86_64.S"), &asm);
        } else {
            assemble(source.join("count_aarch64.S"), &asm);
        }
        let conversions = out.join("conversions.o");
        let source = if x86 {
            "src/pixels_x86_64.S"
        } else {
            "src/pixels_aarch64.S"
        };
        assemble(source.into(), &conversions);
        archive_command.arg(conversions);
        let scans = out.join("scans.o");
        let source = if x86 {
            "src/scan_x86_64.S"
        } else {
            "src/scan_aarch64.S"
        };
        assemble(source.into(), &scans);
        archive_command.arg(scans);
        archive_command.arg(&asm);
        let cfg = if x86 {
            "ignite_native_x86"
        } else {
            "ignite_native_neon"
        };
        println!("cargo:rustc-cfg={cfg}");
    }
    if env::var_os("CARGO_FEATURE_NATIVE_CPP").is_some() {
        let cpp = out.join("prefix.o");
        let mut compile_cpp = Command::new(cxx);
        compile_cpp.args([
            "-O3",
            "-std=c++17",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fno-exceptions",
            "-fno-rtti",
            "-c",
        ]);
        if windows {
            compile_cpp.arg("--target=x86_64-pc-windows-msvc");
        } else {
            compile_cpp.arg("-fPIC");
        }
        run(compile_cpp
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
