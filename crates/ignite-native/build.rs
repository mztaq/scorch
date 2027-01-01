// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

mod backend;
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
    for cfg in ["ignite_native_x86", "ignite_native_neon"] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");
    }
    for variable in ["CC", "AR", "LLVM_PATH", "IGNITE_CC", "IGNITE_AR"] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    let source =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../benchmarks/native");
    for file in ["count_x86_64.S", "count_aarch64.S"] {
        println!("cargo:rerun-if-changed={}", source.join(file).display());
    }
    println!("cargo:rerun-if-changed=src/premultiply_x86_64.S");
    println!("cargo:rerun-if-changed=src/pixels_x86_64.S");
    println!("cargo:rerun-if-changed=src/pixels_aarch64.S");
    println!("cargo:rerun-if-changed=src/scan_x86_64.S");
    println!("cargo:rerun-if-changed=src/scan_aarch64.S");
    let target = env::var("TARGET").unwrap();
    let host = env::var("HOST").unwrap();
    build_blood(&target, &host);
    let windows = target == "x86_64-pc-windows-msvc";
    let x86 = windows
        || matches!(
            target.as_str(),
            "x86_64-unknown-linux-gnu" | "x86_64-apple-darwin"
        );
    let neon = target == "aarch64-apple-darwin";
    // Only the reviewed native ABI/toolchain combinations are enabled.
    // Cross-builds still use Rust.
    if env::var_os("CARGO_FEATURE_NATIVE_ASM").is_none() || (!x86 && !neon) || target != host {
        return;
    }

    let cc = if windows {
        tool("IGNITE_CC", "clang", true)
    } else {
        tool("CC", "cc", false)
    };
    let ar = if windows {
        tool("IGNITE_AR", "llvm-lib", true)
    } else {
        tool("AR", "ar", false)
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let asm = out.join("count_asm.o");
    let archive = out.join(if windows {
        "ignite_scan.lib"
    } else {
        "libignite_scan.a"
    });
    if archive.exists() {
        std::fs::remove_file(&archive).expect("remove previous archive");
    }
    let mut archive_command = Command::new(ar);
    if windows {
        let mut output = OsString::from("/OUT:");
        output.push(&archive);
        archive_command.arg(output);
    } else {
        archive_command.arg("crs").arg(&archive);
    }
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
    run(&mut archive_command);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ignite_scan");
}

fn build_blood(target: &str, host: &str) {
    println!("cargo:rerun-if-changed=backend.rs");
    println!("cargo:rerun-if-changed=blood");
    println!("cargo:rerun-if-changed=../scorch-ui/codec");
    println!("cargo:rerun-if-changed=bindings");
    println!("cargo:rerun-if-changed=../workspace.blood");
    if !backend::enabled() {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if let Some(dir) = env::var_os("SCORCH_BLOOD_BUNDLE") {
        let dir = PathBuf::from(dir);
        assert!(dir.is_absolute(), "expected an absolute Blood bundle path");
        let lib = match target {
            "x86_64-pc-windows-msvc" => "ignite_blood.dll",
            "x86_64-apple-darwin" => "libignite_blood.dylib",
            "x86_64-unknown-linux-gnu" if dir.join("libignite_blood.so").exists() => {
                "libignite_blood.so"
            }
            "x86_64-unknown-linux-gnu" | "aarch64-unknown-linux-gnu" | "aarch64-apple-darwin" => {
                "libignite_blood.a"
            }
            _ => panic!("unsupported Blood bundle target {target}"),
        };
        println!("cargo:rerun-if-changed={}", dir.display());
        let built = std::fs::read_to_string(dir.join("target.txt")).expect("read Blood target");
        assert_eq!(built.trim(), target, "wrong Blood bundle");
        assert!(dir.join(lib).is_file(), "missing {lib}");
        let abi = std::fs::read_to_string(dir.join("abi.txt")).expect("rebuild the Blood bundle");
        assert_eq!(abi.trim(), "ignite-desktop-v7", "incompatible Blood bundle");
        std::fs::copy(dir.join("ignite.rs"), out.join("ignite.rs")).expect("read Blood bindings");
        if !target.ends_with("windows-msvc") {
            println!("cargo:rustc-link-search=native={}", dir.display());
            let kind = if lib.ends_with(".a") {
                "static"
            } else {
                "dylib"
            };
            println!("cargo:rustc-link-lib={kind}=ignite_blood");
        }
        println!("cargo:rustc-cfg=ignite_blood");
        return;
    }
    assert!(
        target == host
            && matches!(
                target,
                "x86_64-unknown-linux-gnu" | "aarch64-unknown-linux-gnu" | "aarch64-apple-darwin"
            ),
        "Blood needs a native Linux GNU x86-64/ARM64 or Apple Silicon build"
    );
    let version = Command::new("blood")
        .arg("--version")
        .output()
        .expect("install Blood 0.0.28");
    assert!(
        version.status.success() && version.stdout.starts_with(b"blood 0.0.28 "),
        "expected Blood 0.0.28"
    );
    // Use baseline code generation. Only the assembly dispatcher selects AVX2.
    run(Command::new("blood")
        .current_dir("blood")
        .env(
            "BLOOD_CPU",
            if target.starts_with("x86_64") {
                "x86-64"
            } else {
                "generic"
            },
        )
        .args([
            "build",
            "ignite",
            "--offline",
            "--release",
            "--opt",
            "3",
            "--emit",
            "staticlib",
            "--emit-header",
        ])
        .arg(out.join("ignite.h"))
        .arg("-o")
        .arg(out.join("libignite_blood.a")));
    run(Command::new("blood")
        .current_dir("bindings")
        .args(["run", "--offline", "bindings.main", "--"])
        .arg(out.join("ignite.h"))
        .arg(out.join("ignite.rs")));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ignite_blood");
    println!("cargo:rustc-cfg=ignite_blood");
}
