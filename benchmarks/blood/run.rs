// SPDX-License-Identifier: MPL-2.0
//! One clock, allocation and process for all three implementations.
use std::hint::black_box;
use std::time::Instant;

unsafe extern "C" {
    fn scorch_find_in_slice(data: *const u8, len: usize, needle: u8) -> usize;
    fn scorch_html_end(data: *const u8, len: usize) -> usize;
    fn scorch_ascii_slice(data: *const u8, len: usize) -> i32;
    fn scorch_swap_rb(data: *mut u8, blocks: usize);

    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn blood_last_trap_code() -> i32;
    fn bench_compare(shell: *const u8, shell_len: usize, css: *const u8, css_len: usize) -> bool;
    fn bench_tag(data: *const u8, len: usize) -> u64;
    fn bench_end(data: *const u8, len: usize) -> u64;
    fn bench_ascii(data: *const u8, len: usize) -> i32;
    fn bench_swap(data: *mut u8, len: usize);
}

type Kernel = fn(&mut [u8]) -> usize;
type Case = [Kernel; 3];

// SAFETY: compare() and validate() supply at least 32 initialized bytes,
// exclusive for writes. Pixel sizes are multiples of 32. The launcher checks
// CPU support before invoking this Haswell-targeted executable.
const TAG: Case = [
    |d| d.iter().position(|&b| b == b'<').unwrap_or(d.len()),
    |d| unsafe { scorch_find_in_slice(d.as_ptr(), d.len(), b'<') },
    |d| unsafe { bench_tag(d.as_ptr(), d.len()) as usize },
];
const END: Case = [
    |d| {
        d.iter()
            .position(|b| b.is_ascii_whitespace() || *b == b'>')
            .unwrap_or(d.len())
    },
    |d| unsafe { scorch_html_end(d.as_ptr(), d.len()) },
    |d| unsafe { bench_end(d.as_ptr(), d.len()) as usize },
];
const ASCII: Case = [
    |d| d.is_ascii() as usize,
    |d| unsafe { scorch_ascii_slice(d.as_ptr(), d.len()) as usize },
    |d| unsafe { bench_ascii(d.as_ptr(), d.len()) as usize },
];
const SWAP: Case = [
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
];

// SAFETY: the Blood caller lends a mutable slice for this synchronous batch.
#[unsafe(no_mangle)]
unsafe extern "C" fn scorch_measure(
    op: u8,
    backend: u8,
    ptr: *mut u8,
    len: usize,
    reps: u64,
) -> u64 {
    assert!(len >= 32 && (op != 3 || len % 32 == 0));
    let f = [&TAG, &END, &ASCII, &SWAP][op as usize][backend as usize];
    let buf = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
    let result = if reps == 0 {
        f(buf) as u64
    } else {
        let start = Instant::now();
        for _ in 0..reps {
            black_box(f(black_box(&mut *buf)));
        }
        start.elapsed().as_nanos() as u64
    };
    assert_eq!(unsafe { blood_last_trap_code() }, 0);
    result
}

fn main() {
    let shell = include_bytes!("../../crates/scorch-ui/desktop/shell.html");
    let css = include_bytes!("../../crates/scorch-ui/desktop/style.css");
    // SAFETY: both embedded slices are static, and all calls run on this thread.
    unsafe {
        assert_eq!(blood_thread_enter(), 0);
        let passed = bench_compare(shell.as_ptr(), shell.len(), css.as_ptr(), css.len());
        assert_eq!(blood_last_trap_code(), 0);
        blood_thread_leave();
        assert!(passed);
    }
}
