// SPDX-License-Identifier: MPL-2.0
//! Compile and check the isolated kernels. Only the child measures scan time.
#![forbid(unsafe_code)]

use fastrand::Rng;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Args {
    output: PathBuf,
    verify: bool,
    sanitize: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let mut opts = Args::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--output" => opts.output = args.next().ok_or("missing output file")?.into(),
            "--verify-only" => opts.verify = true,
            "--sanitize" => opts.sanitize = true,
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    if opts.output.as_os_str().is_empty() {
        return Err("--output is required".into());
    }
    if opts.sanitize && !opts.verify {
        return Err("sanitizer builds are correctness-only".into());
    }
    Ok(opts)
}

fn compiler(key: &str, default: &str) -> Result<Command> {
    let value = env::var(key).unwrap_or_else(|_| default.into());
    let argv = shlex::split(&value).ok_or("unmatched quote in compiler command")?;
    let (tool, flags) = argv.split_first().ok_or("empty compiler command")?;
    let mut cmd = Command::new(tool);
    cmd.args(flags);
    Ok(cmd)
}

// Keep compiler and test hangs bounded, including a kernel that never reads
// stdin. Temporary files avoid pipe-buffer limits and are removed on close.
fn run(cmd: &mut Command, input: &[u8]) -> Result<String> {
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(input)?;
    stdin.rewind()?;
    let mut stdout = tempfile::tempfile()?;
    let mut child = cmd.stdin(stdin).stdout(stdout.try_clone()?).spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(format!("{cmd:?} failed with {status}").into());
            }
            break;
        }
        if start.elapsed() >= Duration::from_secs(120) {
            let _ = child.kill();
            child.wait()?;
            return Err(format!("{cmd:?} timed out").into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    stdout.rewind()?;
    let mut text = String::new();
    stdout.read_to_string(&mut text)?;
    Ok(text)
}

fn version(mut cmd: Command) -> Result<String> {
    let text = run(cmd.arg("--version"), &[])?;
    Ok(text.lines().next().ok_or("missing tool version")?.to_owned())
}

fn build(dir: &Path, sanitize: bool, asm: bool) -> Result<()> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"));
    let flags = ["-O3", "-Wall", "-Wextra", "-Werror"];
    let mut extra = Vec::new();
    if sanitize {
        extra.extend([
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            "-fno-pie",
        ]);
    }
    let mut link = compiler("CXX", "c++")?;
    link.current_dir(dir).args(flags).args(&extra).arg("-std=c++17");
    if sanitize {
        link.arg("-no-pie");
    }
    if asm {
        link.arg("-DSCORCH_X86_64_ASM");
    }
    link.arg(src.join("driver.cpp"));
    for (file, object, standard, mut cmd) in [
        ("count.c", "c.o", "-std=c11", compiler("CC", "cc")?),
        ("count.cpp", "cpp.o", "-std=c++17", compiler("CXX", "c++")?),
    ] {
        cmd.current_dir(dir).args(flags).args(&extra).arg(standard);
        run(cmd.arg("-c").arg(src.join(file)).args(["-o", object]), &[])?;
        link.arg(object);
    }
    if asm {
        let mut cc = compiler("CC", "cc")?;
        cc.current_dir(dir).arg("-c").arg(src.join("count_x86_64.S"));
        run(cc.args(["-o", "asm.o"]), &[])?;
        link.arg("asm.o");
    }
    run(link.args(["-o", "native"]), &[])?;
    let mut rust = Command::new("rustc");
    rust.current_dir(dir).args(["--edition=2021", "-C", "opt-level=3"]);
    rust.arg(src.join("reference.rs"));
    run(rust.args(["-o", "reference"]), &[])?;
    Ok(())
}

// A histogram is independent of the reference implementation's filter/count.
fn expected(bytes: &[u8], needle: u8) -> usize {
    let mut bins = [0usize; 256];
    for &byte in bytes {
        bins[usize::from(byte)] += 1;
    }
    bins[usize::from(needle)]
}

fn scan(dir: &Path, kind: &str, data: &[u8], needle: u8, offset: usize, reps: u32) -> Result<f64> {
    let mut cmd = if kind == "rust" {
        Command::new(dir.join("reference"))
    } else {
        let mut native = Command::new(dir.join("native"));
        native.arg(kind);
        native
    };
    cmd.args([needle.to_string(), offset.to_string(), reps.to_string()]);
    let report: Value = serde_json::from_str(&run(&mut cmd, data)?)?;
    let count = expected(&data[offset..], needle);
    if report["count"].as_u64() != Some(count as u64) {
        let len = data.len();
        let details = format!("length {len}, needle {needle}, offset {offset}");
        return Err(format!("{kind} mismatch at {details}").into());
    }
    let ns = report["elapsed_ns"].as_u64().ok_or("missing elapsed_ns")?;
    Ok(ns as f64 / f64::from(reps))
}

fn cases(rng: &mut Rng) -> Vec<(Vec<u8>, u8, usize)> {
    let mut rows = vec![
        (vec![], 0, 0),
        (vec![255; 257], 255, 0),
        (vec![0; 257], 255, 0),
        ((0..=255).collect(), 0, 0),
    ];
    for n in [0, 1, 7, 15, 16, 17, 31, 32, 33, 63, 64, 65, 255, 256, 257, 4097] {
        for offset in [0, 1, 7, 15] {
            let mut data = vec![0; n + offset];
            rng.fill(&mut data);
            for needle in [0, 10, 255] {
                rows.push((data.clone(), needle, offset));
            }
        }
    }
    rows
}

fn timings(dir: &Path, kinds: &[&str], rng: &mut Rng) -> Result<Vec<Value>> {
    let mut results = Vec::new();
    for (size, reps) in [(4096, 1024), (1048576, 128)] {
        let mut data = vec![0; size];
        rng.fill(&mut data);
        let mut samples = vec![[0.0; 7]; kinds.len()];
        let mut order: Vec<_> = (0..kinds.len()).collect();
        for round in 0..7 {
            rng.shuffle(&mut order);
            for &i in &order {
                samples[i][round] = scan(dir, kinds[i], &data, 10, 0, reps)?;
            }
        }
        for (kind, values) in kinds.iter().zip(samples) {
            let mut sorted = values;
            sorted.sort_by(f64::total_cmp);
            results.push(json!({
                "implementation": kind, "bytes": size,
                "iterations_per_sample": reps, "median_ns_per_scan": sorted[3],
                "samples_ns_per_scan": values
            }));
        }
    }
    Ok(results)
}

fn main() -> Result<()> {
    let opts = parse(env::args().skip(1))?;
    let asm = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let mut kinds = vec!["rust", "c", "cpp"];
    if asm {
        kinds.push("asm");
    }
    let dir = tempfile::Builder::new().prefix("scorch-kernels-").tempdir()?;
    build(dir.path(), opts.sanitize, asm)?;
    let mut rng = Rng::with_seed(20261222);
    let inputs = cases(&mut rng);
    for (data, needle, offset) in &inputs {
        for kind in &kinds {
            scan(dir.path(), kind, data, *needle, *offset, 1)?;
        }
    }
    println!(
        "Verified {} cases across {} implementations",
        inputs.len(),
        kinds.len()
    );
    let rows = if opts.verify {
        Vec::new()
    } else {
        timings(dir.path(), &kinds, &mut rng)?
    };
    let platform = run(Command::new("uname").args(["-s", "-r"]), &[])?;
    let report = json!({
        "platform": platform.trim(), "machine": env::consts::ARCH,
        "implementations": kinds, "verified_cases_per_implementation": inputs.len(),
        "sanitized_c_cpp": opts.sanitize, "assembly_instrumented": false,
        "results": rows,
        "compilers": {
            "c": version(compiler("CC", "cc")?)?,
            "cpp": version(compiler("CXX", "c++")?)?,
            "rust": version(Command::new("rustc"))?
        }
    });
    let text = serde_json::to_string_pretty(&report)?;
    if let Some(parent) = opts.output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(opts.output, format!("{text}\n"))?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_cases_and_oracle() {
        let rows = cases(&mut Rng::with_seed(20261222));
        assert_eq!(rows.len(), 196);
        for (bytes, target, offset) in rows {
            let slice = &bytes[offset..];
            let count = slice.iter().filter(|&&b| b == target).count();
            assert_eq!(expected(slice, target), count);
        }
    }

    #[test]
    fn sanitizer_must_not_report_timings() {
        let args = |s: &str| parse(s.split_whitespace().map(String::from));
        assert!(args("--output a --sanitize").is_err());
        assert!(args("--output a --sanitize --verify-only").is_ok());
        assert!(args("--verify-only").is_err());
    }
}
