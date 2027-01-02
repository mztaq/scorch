// SPDX-License-Identifier: MPL-2.0
//! Compare the same kernels linked into Ignite Native.
#![forbid(unsafe_code)]

use fastrand::Rng;
use ignite_native::{count_with, Backend};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Args {
    output: PathBuf,
    verify: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let mut opts = Args::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--output" => opts.output = args.next().ok_or("missing output file")?.into(),
            "--verify-only" => opts.verify = true,
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    if opts.output.as_os_str().is_empty() {
        return Err("--output is required".into());
    }
    Ok(opts)
}

// Independent oracle for all available byte counters.
fn expected(bytes: &[u8], needle: u8) -> usize {
    let mut bins = [0usize; 256];
    for &byte in bytes {
        bins[usize::from(byte)] += 1;
    }
    bins[usize::from(needle)]
}

fn scan(kind: Backend, data: &[u8], needle: u8, offset: usize, reps: u32) -> Result<f64> {
    let bytes = &data[offset..];
    let count = expected(bytes, needle);
    let start = Instant::now();
    for _ in 0..reps {
        if black_box(count_with(kind, black_box(bytes), black_box(needle))) != Some(count) {
            return Err(format!(
                "{kind:?} mismatch at length {}, needle {needle}, offset {offset}",
                bytes.len()
            )
            .into());
        }
    }
    Ok(start.elapsed().as_nanos() as f64 / f64::from(reps))
}

fn name(kind: &Backend) -> &'static str {
    match kind {
        Backend::BloodScalar => "blood_scalar",
        Backend::Blood => "blood",
        Backend::Assembly => "asm",
        Backend::Avx2 => "avx2",
        Backend::Avx512 => "avx512",
        Backend::Neon => "neon",
    }
}

fn cases(rng: &mut Rng) -> Vec<(Vec<u8>, u8, usize)> {
    let mut rows = vec![
        (vec![], 0, 0),
        (vec![255; 257], 255, 0),
        (vec![0; 257], 255, 0),
        ((0..=255).collect(), 0, 0),
    ];
    for n in [
        0, 1, 7, 15, 16, 17, 31, 32, 33, 63, 64, 65, 255, 256, 257, 4097,
    ] {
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

fn timings(kinds: &[Backend], rng: &mut Rng) -> Result<Vec<Value>> {
    let mut results = Vec::new();
    for (size, reps) in [(4096, 1024), (1048576, 128)] {
        let mut data = vec![0; size];
        rng.fill(&mut data);
        let mut samples = vec![[0.0; 7]; kinds.len()];
        let mut order: Vec<_> = (0..kinds.len()).collect();
        for round in 0..7 {
            rng.shuffle(&mut order);
            for &i in &order {
                samples[i][round] = scan(kinds[i], &data, 10, 0, reps)?;
            }
        }
        for (kind, values) in kinds.iter().zip(samples) {
            let mut sorted = values;
            sorted.sort_by(f64::total_cmp);
            results.push(json!({
                "implementation": name(kind), "bytes": size,
                "iterations_per_sample": reps, "median_ns_per_scan": sorted[3],
                "samples_ns_per_scan": values
            }));
        }
    }
    Ok(results)
}

fn main() -> Result<()> {
    let opts = parse(env::args().skip(1))?;
    let kinds: Vec<_> = [
        Backend::BloodScalar,
        Backend::Blood,
        Backend::Assembly,
        Backend::Avx2,
        Backend::Avx512,
        Backend::Neon,
    ]
    .into_iter()
    .filter(|kind| kind.available())
    .collect();
    let mut rng = Rng::with_seed(20261222);
    let inputs = cases(&mut rng);
    for (data, needle, offset) in &inputs {
        for kind in &kinds {
            scan(*kind, data, *needle, *offset, 1)?;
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
        timings(&kinds, &mut rng)?
    };
    let version = std::process::Command::new("rustc")
        .arg("--version")
        .output()?;
    let report = json!({
        "platform": env::consts::OS, "machine": env::consts::ARCH,
        "implementations": kinds.iter().map(name).collect::<Vec<_>>(),
        "verified_cases_per_implementation": inputs.len(),
        "assembly_instrumented": false, "results": rows,
        "compilers": {"rust": String::from_utf8(version.stdout)?.trim()}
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
    fn verification_requires_output() {
        let args = |s: &str| parse(s.split_whitespace().map(String::from));
        assert!(args("--output a --sanitize").is_err());
        assert!(args("--output a --verify-only").unwrap().verify);
        assert!(args("--verify-only").is_err());
    }
}
