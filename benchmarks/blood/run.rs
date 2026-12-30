// SPDX-License-Identifier: MPL-2.0
//! One clock, allocation and process for all three implementations.
use std::hint::black_box;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn scorch_find_in_slice(data: *const u8, len: usize, needle: u8) -> usize;
    fn scorch_html_end(data: *const u8, len: usize) -> usize;
    fn scorch_ascii_slice(data: *const u8, len: usize) -> i32;
    fn scorch_swap_rb(data: *mut u8, blocks: usize);

    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn blood_last_trap_code() -> i32;
    fn bench_tag(data: *const u8, len: usize) -> u64;
    fn bench_end(data: *const u8, len: usize) -> u64;
    fn bench_ascii(data: *const u8, len: usize) -> i32;
    fn bench_swap(data: *mut u8, len: usize);
}

const ROUNDS: usize = 15;
const NAMES: [&str; 3] = ["Rust", "AVX2", "Blood"];
type Kernel = fn(&mut [u8]) -> usize;

struct Case {
    label: &'static str,
    kernels: [Kernel; 3],
    pixels: bool,
}

// SAFETY: compare() and validate() supply at least 32 initialized bytes,
// exclusive for writes. Pixel sizes are multiples of 32. The launcher checks
// CPU support before invoking this Haswell-targeted executable.
const TAG: Case = Case {
    label: "tag",
    kernels: [
        |d| d.iter().position(|&b| b == b'<').unwrap_or(d.len()),
        |d| unsafe { scorch_find_in_slice(d.as_ptr(), d.len(), b'<') },
        |d| unsafe { bench_tag(d.as_ptr(), d.len()) as usize },
    ],
    pixels: false,
};
const END: Case = Case {
    label: "token",
    kernels: [
        |d| {
            d.iter()
                .position(|b| b.is_ascii_whitespace() || *b == b'>')
                .unwrap_or(d.len())
        },
        |d| unsafe { scorch_html_end(d.as_ptr(), d.len()) },
        |d| unsafe { bench_end(d.as_ptr(), d.len()) as usize },
    ],
    pixels: false,
};
const ASCII: Case = Case {
    label: "ascii",
    kernels: [
        |d| d.is_ascii() as usize,
        |d| unsafe { scorch_ascii_slice(d.as_ptr(), d.len()) as usize },
        |d| unsafe { bench_ascii(d.as_ptr(), d.len()) as usize },
    ],
    pixels: false,
};
const SWAP: Case = Case {
    label: "swap",
    kernels: [
        |d| {
            // Give LLVM the same fixed-size shuffle as the two SIMD versions.
            for block in d.as_chunks_mut::<32>().0 {
                for p in block.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
            }
            0
        },
        |d| {
            unsafe { scorch_swap_rb(d.as_mut_ptr(), d.len() / 32) };
            0
        },
        |d| {
            unsafe { bench_swap(d.as_mut_ptr(), d.len()) };
            0
        },
    ],
    pixels: true,
};

fn check_trap() {
    // SAFETY: the current thread is registered for the duration of main.
    assert_eq!(unsafe { blood_last_trap_code() }, 0, "Blood runtime trap");
}

fn validate(case: &Case, input: &[u8], offset: usize) {
    assert!(input.len() >= 32 && (!case.pixels || input.len() % 32 == 0));
    let mut original = vec![0xad; input.len() + offset + 32];
    let range = offset..offset + input.len();
    original[range.clone()].copy_from_slice(input);
    let mut expected = original.clone();
    let result = (case.kernels[0])(&mut expected[range.clone()]);
    for i in 1..3 {
        let mut actual = original.clone();
        let got = (case.kernels[i])(&mut actual[range.clone()]);
        check_trap();
        assert_eq!(
            got,
            result,
            "{} {} len={} offset={offset}",
            case.label,
            NAMES[i],
            input.len()
        );
        assert!(
            actual == expected,
            "{} {} data or guard mismatch",
            case.label,
            NAMES[i]
        );
    }
}

fn preflight() {
    // Exercise both sides of vector boundaries, unaligned pointers, each
    // stop byte, non-stops (including vertical tab) and the no-match case.
    for n in [
        32, 33, 47, 63, 64, 65, 95, 127, 128, 129, 255, 256, 257, 511, 512, 513, 4095,
    ] {
        let mut data = vec![b'a'; n];
        for case in [&TAG, &END, &ASCII] {
            validate(case, &data, 0);
        }
        for at in [0, 1, 15, 16, 30, 31, n / 2, n - 2, n - 1] {
            for b in 0..=255 {
                data[at] = b;
                for case in [&TAG, &END, &ASCII] {
                    validate(case, &data, at % 32);
                }
            }
            data[at] = b'a';
        }
    }
    for blocks in 1..=33 {
        validate(&SWAP, &pixels(blocks * 32), blocks % 32);
    }
}

fn pixels(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 37 ^ (i >> 7)) as u8).collect()
}

fn batch(f: Kernel, buf: &mut [u8], reps: usize) -> Duration {
    let start = Instant::now();
    for _ in 0..reps {
        black_box(f(black_box(&mut *buf)));
    }
    let elapsed = start.elapsed();
    check_trap();
    elapsed
}

fn compare(case: &Case, label: &str, input: &[u8]) {
    validate(case, input, 0);
    let mut buf = input.to_vec();
    // Even batches undo the in-place swap, so every backend starts with
    // identical pixels. Calibrate separately to bound slow scalar cases.
    let mut reps = [2; 3];
    for (i, f) in case.kernels.iter().enumerate() {
        while batch(*f, &mut buf, reps[i]) < Duration::from_millis(3) && reps[i] < 1 << 23 {
            reps[i] *= 2;
        }
    }
    let mut samples = [[0.0; ROUNDS]; 3];
    for r in 0..ROUNDS {
        for slot in 0..3 {
            let i = (r + slot) % 3;
            let t = batch(case.kernels[i], &mut buf, reps[i]);
            samples[i][r] = t.as_nanos() as f64 / reps[i] as f64;
            assert!(buf == input, "batch modified input");
        }
    }
    let medians = samples.map(|mut row| {
        row.sort_by(f64::total_cmp);
        row[ROUNDS / 2]
    });
    println!(
        "| {} / {} | {} | {:.2} | {:.2} | {:.2} | {:.2} |",
        case.label,
        label,
        input.len(),
        medians[0],
        medians[1],
        medians[2],
        medians[1] / medians[2]
    );
    for (i, row) in samples.iter().enumerate() {
        for (r, ns) in row.iter().enumerate() {
            eprintln!(
                "{},{},{},{},{},{},{:.4}",
                case.label,
                label,
                input.len(),
                NAMES[i],
                r + 1,
                reps[i],
                ns
            );
        }
    }
}

fn main() {
    // SAFETY: register this single thread before calling any exports.
    assert_eq!(unsafe { blood_thread_enter() }, 0);
    preflight();
    eprintln!("operation,fixture,bytes,backend,round,repetitions,ns_per_call");
    println!(
        "Preflight passed. Median nanoseconds per call over {ROUNDS} rounds. Lower is faster.\n"
    );
    println!("| Operation / fixture | Bytes | Rust | AVX2 | Blood | AVX2 time / Blood time |");
    println!("|---|---:|---:|---:|---:|---:|");
    let shell = include_bytes!("../../crates/scorch-ui/desktop/shell.html");
    let css = include_bytes!("../../crates/scorch-ui/desktop/style.css");
    compare(&TAG, "shell next tag", &shell[1..]);
    compare(&END, "shell first token", &shell[1..]);
    let mut long = vec![b'x'; 4097];
    compare(&TAG, "absent", &long);
    long[4096] = b'<';
    compare(&TAG, "late", &long);
    for n in [64, 512, 4096] {
        long[n] = b'>';
        compare(&END, "late", &long[..=n]);
        long[n] = b'x';
    }
    compare(&ASCII, "shell CSS", css);
    let mut mixed = css.to_vec();
    mixed.extend_from_slice("/* café */".as_bytes());
    compare(&ASCII, "non-ASCII tail", &mixed);
    compare(&SWAP, "64x64", &pixels(64 * 64 * 4));
    compare(&SWAP, "1920x1080", &pixels(1920 * 1080 * 4));
    // SAFETY: no more calls into the Blood library after this point.
    unsafe { blood_thread_leave() };
}
