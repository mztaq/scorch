// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

fn run(command: &mut Command) {
    let status = command.status().unwrap_or_else(|err| {
        panic!("cannot start {command:?}: {err}. Blood 0.0.28 or SCORCH_BLOOD_BUNDLE is required")
    });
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
    for cfg in ["ignite_native_x86", "ignite_native_neon", "ignite_storage"] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");
    }
    for variable in ["CC", "AR", "LLVM_PATH", "IGNITE_CC", "IGNITE_AR"] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    for path in [
        "platforms.txt",
        "blood",
        "bindings",
        "../scorch-ui/codec",
        "../scorch-ui/assets",
        "src/storage.rs",
        "../workspace.blood",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let target = env::var("TARGET").unwrap();
    let native = target == env::var("HOST").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD");
    println!("cargo:rerun-if-env-changed=SCORCH_BLOOD_BUNDLE");
    println!("cargo:rerun-if-env-changed=PATH");
    assert!(matches!(env::var("SCORCH_BLOOD").as_deref(), Err(env::VarError::NotPresent) | Ok("1")),
        "Blood is required. Unset SCORCH_BLOOD and install Blood 0.0.28 or set SCORCH_BLOOD_BUNDLE.");
    let mut matrix = include_str!("platforms.txt").lines();
    let abi = matrix.next().unwrap();
    let Some(line) = matrix.find(|line| line.split_whitespace().next() == Some(&target)) else {
        panic!("unsupported Blood target {target}");
    };
    let fields: Vec<_> = line.split_whitespace().collect();
    let [_, _, cfg, archive, shared, sources @ ..] = fields.as_slice() else {
        panic!("invalid Blood platform matrix");
    };
    if let Some(dir) = env::var_os("SCORCH_BLOOD_BUNDLE") {
        let dir = PathBuf::from(dir);
        assert!(dir.is_absolute(), "expected an absolute Blood bundle path");
        println!("cargo:rerun-if-changed={}", dir.display());
        for (file, expected) in [("target.txt", target.as_str()), ("abi.txt", abi)] {
            let value =
                std::fs::read_to_string(dir.join(file)).expect("read Blood bundle metadata");
            assert_eq!(value.trim(), expected, "incompatible Blood bundle {file}");
        }
        let present = |name: &str| name != "-" && dir.join(name).is_file();
        let (has_static, has_shared) = (present(archive), present(shared));
        assert_ne!(
            has_static, has_shared,
            "expected exactly one matching Blood library"
        );
        std::fs::copy(dir.join("ignite.rs"), out.join("ignite.rs")).expect("read Blood bindings");
        // Windows bindings import the named DLL directly.
        if !shared.ends_with(".dll") {
            let kind = if has_static { "static" } else { "dylib" };
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib={kind}=ignite_blood");
        }
    } else {
        assert!(
            native && *archive != "-",
            "this target requires SCORCH_BLOOD_BUNDLE"
        );
        run(Command::new("blood")
            .current_dir("..")
            .args([
                "run",
                "--offline",
                "bindings.main",
                "--",
                "--compile",
                &target,
            ])
            .arg(&out)
            .arg("static"));
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=ignite_blood");
    }
    // The Blood static archive delegates the toolkit loader to the final link.
    if target.ends_with("-linux-gnu") {
        println!("cargo:rustc-link-lib=dl");
    }

    if !native || sources.is_empty() || env::var_os("CARGO_FEATURE_NATIVE_ASM").is_none() {
        return;
    }
    let windows = shared.ends_with(".dll");
    let (cc, ar) = if windows {
        (
            tool("IGNITE_CC", "clang", true),
            tool("IGNITE_AR", "llvm-lib", true),
        )
    } else {
        (tool("CC", "cc", false), tool("AR", "ar", false))
    };
    let archive = out.join(if windows {
        "ignite_scan.lib"
    } else {
        "libignite_scan.a"
    });
    if archive.exists() {
        std::fs::remove_file(&archive).expect("remove previous archive");
    }
    let mut command = Command::new(ar);
    if windows {
        let mut output = OsString::from("/OUT:");
        output.push(&archive);
        command.arg(output);
    } else {
        command.arg("crs").arg(&archive);
    }
    for source in sources {
        println!("cargo:rerun-if-changed={source}");
        let object = out
            .join(std::path::Path::new(source).file_stem().unwrap())
            .with_extension("o");
        let flag = if windows {
            "--target=x86_64-pc-windows-msvc"
        } else {
            "-fPIC"
        };
        run(Command::new(&cc)
            .args(["-c", flag, source, "-o"])
            .arg(&object));
        command.arg(object);
    }
    run(&mut command);
    println!("cargo:rustc-cfg=ignite_storage");
    if *cfg != "ignite_storage" {
        println!("cargo:rustc-cfg={cfg}");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ignite_scan");
}
