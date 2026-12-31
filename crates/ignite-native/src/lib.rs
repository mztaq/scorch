// SPDX-License-Identifier: MPL-2.0
//! Optional native byte scanning, text and pixel backends.
#![deny(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg_attr(ignite_blood, path = "blood.rs")]
pub mod portable;

pub mod decisions;
pub mod pixels;
pub mod scan;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Rust,
    Blood,
    Assembly,
    Avx2,
    Avx512,
    Neon,
}

impl Backend {
    /// Whether this backend implements byte counting on the current CPU.
    pub fn available(self) -> bool {
        match self {
            Self::Rust => true,
            Self::Blood => cfg!(ignite_blood),
            Self::Assembly => cfg!(ignite_native_x86),
            Self::Avx2 => avx2_available(),
            Self::Avx512 => avx512_available(),
            Self::Neon => neon_available(),
        }
    }
}

/// Rust's standard feature detection checks CPU and OS AVX support.
pub fn avx2_available() -> bool {
    #[cfg(ignite_native_x86)]
    {
        std::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(ignite_native_x86))]
    {
        false
    }
}

/// AVX-512 backend requires both AVX-512 feature subsets and POPCNT.
/// Rust feature detection also checks whether the OS enables vector state.
pub fn avx512_available() -> bool {
    #[cfg(ignite_native_x86)]
    {
        std::is_x86_feature_detected!("avx512f")
            && std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("popcnt")
    }
    #[cfg(not(ignite_native_x86))]
    {
        false
    }
}

/// Advanced SIMD is baseline on Apple Silicon, but keep feature detection explicit.
pub fn neon_available() -> bool {
    #[cfg(ignite_native_neon)]
    {
        std::arch::is_aarch64_feature_detected!("neon")
    }
    #[cfg(not(ignite_native_neon))]
    {
        false
    }
}

/// Premultiply complete eight-pixel blocks in place and report full opacity.
/// None means the buffer is untouched and needs the portable implementation.
pub fn premultiply_rgba8_blocks(blocks: &mut [[u8; 32]]) -> Option<bool> {
    #[cfg(ignite_blood)]
    if !pixels::supported() {
        return portable::pixels::transform(blocks.as_flattened_mut(), None);
    }
    #[cfg(ignite_native_x86)]
    {
        ffi::premultiply(blocks)
    }
    #[cfg(ignite_native_neon)]
    {
        pixels::premultiply(blocks)
    }
    #[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
    {
        let _ = blocks;
        None
    }
}

/// Portable word-at-a-time scan. Each byte lane uses its own high bit,
/// avoiding carries across lanes. No alignment or endian requirement.
pub fn count_rust(data: &[u8], needle: u8) -> usize {
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let repeated = u64::from_ne_bytes([needle; 8]);
    let (words, remainder) = data.as_chunks::<8>();
    let mut total = 0;
    for word in words {
        let x = u64::from_ne_bytes(*word) ^ repeated;
        let zero_high_bits = !((x & LOW).wrapping_add(LOW) | x | LOW) & HIGH;
        total += zero_high_bits.count_ones() as usize;
    }
    total + remainder.iter().filter(|&&byte| byte == needle).count()
}

#[cfg(any(ignite_native_x86, ignite_native_neon))]
#[allow(unsafe_code)]
mod ffi {
    unsafe extern "C" {
        fn scorch_histogram(data: *const u8, size: usize, bins: *mut usize);
        fn scorch_common_prefix(a: *const u8, b: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_premultiply_avx2(data: *mut u8, blocks: usize) -> i32;
        #[cfg(ignite_native_x86)]
        fn scorch_count_sse2(data: *const u8, size: usize, needle: u8) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_count_avx2(data: *const u8, size: usize, needle: u8) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_prefix_avx2(a: *const u8, b: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_count_avx512(data: *const u8, size: usize, needle: u8) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_prefix_avx512(a: *const u8, b: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_utf16_avx2(data: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_x86)]
        fn scorch_utf16_avx512(data: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_neon)]
        fn scorch_count_neon(data: *const u8, size: usize, needle: u8) -> usize;
        #[cfg(ignite_native_neon)]
        fn scorch_prefix_neon(a: *const u8, b: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_neon)]
        fn scorch_utf16_neon(data: *const u8, size: usize) -> usize;
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn premultiply(blocks: &mut [[u8; 32]]) -> Option<bool> {
        if !super::avx2_available() {
            return None;
        }
        // SAFETY: AVX2 is present. Each exclusively borrowed block provides
        // exactly 32 readable and writable bytes. The leaf uses unaligned
        // accesses, checks the count before loading, and retains no pointer.
        Some(unsafe { scorch_premultiply_avx2(blocks.as_mut_ptr().cast(), blocks.len()) != 0 })
    }

    pub(super) fn histogram(data: &[u8]) -> [usize; 256] {
        let mut bins = [0; 256];
        if !data.is_empty() {
            // SAFETY: data is readable for its length; bins is a separate
            // writable array of 256 usize values. No pointers are retained.
            unsafe { scorch_histogram(data.as_ptr(), data.len(), bins.as_mut_ptr()) };
        }
        bins
    }

    pub(super) fn prefix(a: &[u8], b: &[u8]) -> usize {
        let size = a.len().min(b.len());
        if size == 0 {
            return 0;
        }
        // SAFETY: both immutable slices are readable for at least size bytes.
        // The assembly routine reads only that shared range and retains no pointers.
        unsafe { scorch_common_prefix(a.as_ptr(), b.as_ptr(), size) }
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn avx2(data: &[u8], needle: u8) -> Option<usize> {
        if !super::avx2_available() {
            return None;
        }
        if data.is_empty() {
            return Some(0);
        }
        // SAFETY: AVX2 is detected, the slice is readable for its exact length,
        // and the kernel bounds every load and retains no pointer.
        Some(unsafe { scorch_count_avx2(data.as_ptr(), data.len(), needle) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn prefix_avx2(a: &[u8], b: &[u8]) -> Option<usize> {
        if !super::avx2_available() {
            return None;
        }
        let size = a.len().min(b.len());
        if size == 0 {
            return Some(0);
        }
        // SAFETY: AVX2 is detected and both slices are readable for size bytes.
        Some(unsafe { scorch_prefix_avx2(a.as_ptr(), b.as_ptr(), size) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn avx512(data: &[u8], needle: u8) -> Option<usize> {
        if !super::avx512_available() {
            return None;
        }
        if data.is_empty() {
            return Some(0);
        }
        // SAFETY: all required CPU/OS features are detected; the kernel
        // bounds its reads to the live immutable slice.
        Some(unsafe { scorch_count_avx512(data.as_ptr(), data.len(), needle) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn prefix_avx512(a: &[u8], b: &[u8]) -> Option<usize> {
        if !super::avx512_available() {
            return None;
        }
        let size = a.len().min(b.len());
        if size == 0 {
            return Some(0);
        }
        // SAFETY: features are detected; both slices are readable for size.
        Some(unsafe { scorch_prefix_avx512(a.as_ptr(), b.as_ptr(), size) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn utf16_avx2(text: &str) -> Option<usize> {
        if !super::avx2_available() || !std::is_x86_feature_detected!("popcnt") {
            return None;
        }
        // SAFETY: str is valid UTF-8, reads are bounded, CPU/OS features checked.
        Some(unsafe { scorch_utf16_avx2(text.as_ptr(), text.len()) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn utf16_avx512(text: &str) -> Option<usize> {
        if !super::avx512_available() {
            return None;
        }
        // SAFETY: str is valid UTF-8, reads are bounded, CPU/OS features checked.
        Some(unsafe { scorch_utf16_avx512(text.as_ptr(), text.len()) })
    }

    #[cfg(ignite_native_neon)]
    pub(super) fn neon(data: &[u8], needle: u8) -> Option<usize> {
        if !super::neon_available() {
            return None;
        }
        if data.is_empty() {
            return Some(0);
        }
        // SAFETY: NEON is detected; the slice is readable for its exact length.
        Some(unsafe { scorch_count_neon(data.as_ptr(), data.len(), needle) })
    }

    #[cfg(ignite_native_neon)]
    pub(super) fn prefix_neon(a: &[u8], b: &[u8]) -> Option<usize> {
        if !super::neon_available() {
            return None;
        }
        let size = a.len().min(b.len());
        if size == 0 {
            return Some(0);
        }
        // SAFETY: both slices are readable for size bytes; NEON is detected.
        Some(unsafe { scorch_prefix_neon(a.as_ptr(), b.as_ptr(), size) })
    }

    #[cfg(ignite_native_neon)]
    pub(super) fn utf16_neon(text: &str) -> Option<usize> {
        if !super::neon_available() {
            return None;
        }
        // SAFETY: str is valid UTF-8, and bounded loads require detected NEON.
        Some(unsafe { scorch_utf16_neon(text.as_ptr(), text.len()) })
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn assembly(data: &[u8], needle: u8) -> usize {
        if data.is_empty() {
            return 0;
        }
        // SAFETY: same slice contract; the x86-64 target ABI guarantees SSE2. The routine bounds every vector load.
        unsafe { scorch_count_sse2(data.as_ptr(), data.len(), needle) }
    }
}

/// Explicit backend selection. Unavailable returns None, not a fallback result.
pub fn count_with(backend: Backend, data: &[u8], needle: u8) -> Option<usize> {
    match backend {
        Backend::Rust => Some(count_rust(data, needle)),
        #[cfg(ignite_blood)]
        Backend::Blood => Some(portable::count(data, needle)),
        #[cfg(ignite_native_x86)]
        Backend::Assembly => Some(ffi::assembly(data, needle)),
        #[cfg(ignite_native_x86)]
        Backend::Avx2 => ffi::avx2(data, needle),
        #[cfg(ignite_native_x86)]
        Backend::Avx512 => ffi::avx512(data, needle),
        #[cfg(ignite_native_neon)]
        Backend::Neon => ffi::neon(data, needle),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

/// Opt-in preferred backend, not a claim of superiority for every length.
pub fn selected_backend() -> Backend {
    if avx2_available() {
        Backend::Avx2
    } else if cfg!(ignite_native_x86) {
        Backend::Assembly
    } else if neon_available() {
        Backend::Neon
    } else if cfg!(ignite_blood) {
        Backend::Blood
    } else {
        Backend::Rust
    }
}

/// Conservative size policy from initial CI measurements, not universal tuning.
/// Use AVX-512 for large counts, AVX2 for medium counts, SSE2 for short counts.
pub fn count_backend_for_len(size: usize) -> Backend {
    if size >= 4096 && avx512_available() {
        Backend::Avx512
    } else if cfg!(ignite_native_x86) && size < 64 {
        Backend::Assembly
    } else {
        selected_backend()
    }
}

pub fn count_byte(data: &[u8], needle: u8) -> usize {
    count_with(count_backend_for_len(data.len()), data, needle)
        .expect("selected backend is available")
}

pub const fn histogram_backend() -> Backend {
    if cfg!(any(ignite_native_x86, ignite_native_neon)) {
        Backend::Assembly
    } else if cfg!(ignite_blood) {
        Backend::Blood
    } else {
        Backend::Rust
    }
}

pub const fn prefix_is_native() -> bool {
    cfg!(any(ignite_native_x86, ignite_native_neon))
}

/// Exact histogram of all 256 byte values.
pub fn histogram(data: &[u8]) -> [usize; 256] {
    #[cfg(any(ignite_native_x86, ignite_native_neon))]
    {
        ffi::histogram(data)
    }
    #[cfg(all(ignite_blood, not(any(ignite_native_x86, ignite_native_neon))))]
    {
        portable::histogram(data)
    }
    #[cfg(not(any(ignite_blood, ignite_native_x86, ignite_native_neon)))]
    {
        let mut bins = [0; 256];
        for &byte in data {
            bins[usize::from(byte)] += 1;
        }
        bins
    }
}

/// Length of the shared byte prefix, bounded by the shorter slice.
/// Not constant-time; do not use for comparing secrets.
pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    if a.len().min(b.len()) >= 64 {
        if let Some(size) = prefix_avx2(a, b).or_else(|| prefix_neon(a, b)) {
            return size;
        }
    }
    #[cfg(ignite_blood)]
    let fallback = portable::prefix;
    #[cfg(not(ignite_blood))]
    let fallback = prefix_rust;
    prefix_asm(a, b).unwrap_or_else(|| fallback(a, b))
}

/// Explicit portable prefix comparison for differential tests and benchmarks.
pub fn prefix_rust(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// Explicit baseline assembly backend. Returns None if unavailable.
pub fn prefix_asm(a: &[u8], b: &[u8]) -> Option<usize> {
    #[cfg(any(ignite_native_x86, ignite_native_neon))]
    {
        Some(ffi::prefix(a, b))
    }
    #[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
    {
        let _ = (a, b);
        None
    }
}

/// Explicit AVX2 backend; None if not built or unsupported by CPU/OS.
pub fn prefix_avx2(a: &[u8], b: &[u8]) -> Option<usize> {
    #[cfg(ignite_native_x86)]
    {
        ffi::prefix_avx2(a, b)
    }
    #[cfg(not(ignite_native_x86))]
    {
        let _ = (a, b);
        None
    }
}

/// Explicit Advanced SIMD prefix backend.
pub fn prefix_neon(a: &[u8], b: &[u8]) -> Option<usize> {
    #[cfg(ignite_native_neon)]
    {
        ffi::prefix_neon(a, b)
    }
    #[cfg(not(ignite_native_neon))]
    {
        let _ = (a, b);
        None
    }
}

/// Explicit experimental AVX-512 backend. Never automatically selected.
pub fn prefix_avx512(a: &[u8], b: &[u8]) -> Option<usize> {
    #[cfg(ignite_native_x86)]
    {
        ffi::prefix_avx512(a, b)
    }
    #[cfg(not(ignite_native_x86))]
    {
        let _ = (a, b);
        None
    }
}

/// Explicit UTF-16 length backend, with valid UTF-8 enforced by the type.
pub fn utf16_len_with(backend: Backend, text: &str) -> Option<usize> {
    match backend {
        Backend::Rust => Some(text.encode_utf16().count()),
        #[cfg(ignite_blood)]
        Backend::Blood => Some(portable::utf16(text)),
        #[cfg(ignite_native_x86)]
        Backend::Avx2 => ffi::utf16_avx2(text),
        #[cfg(ignite_native_x86)]
        Backend::Avx512 => ffi::utf16_avx512(text),
        #[cfg(ignite_native_neon)]
        Backend::Neon => ffi::utf16_neon(text),
        _ => None,
    }
}

fn detect_utf16_backend() -> Option<Backend> {
    #[cfg(ignite_native_x86)]
    if avx2_available() && std::is_x86_feature_detected!("popcnt") {
        return Some(Backend::Avx2);
    }
    if neon_available() {
        Some(Backend::Neon)
    } else if cfg!(ignite_blood) {
        Some(Backend::Blood)
    } else {
        None
    }
}

/// Optional text acceleration; None preserves the caller's original implementation.
/// AVX2 on x86 or NEON on ARM64; AVX-512 remains explicit until measured.
/// The process-local benchmark switch forces the original upstream scalar path.
/// Read it only once, and only when a long enough text buffer is encountered.
pub fn utf16_len_accelerated(text: &str) -> Option<usize> {
    if text.len() < 64 {
        return None;
    }
    static TEXT_BACKEND: std::sync::OnceLock<(Option<Backend>, bool)> = std::sync::OnceLock::new();
    let (backend, proof) = TEXT_BACKEND.get_or_init(|| {
        let mode = std::env::var_os("SCORCH_BENCH_TEXT_BACKEND");
        let backend = if mode.as_deref() == Some(std::ffi::OsStr::new("scalar")) {
            None
        } else {
            detect_utf16_backend()
        };
        if mode.is_some() {
            eprintln!(
                "Scorch text benchmark backend: {:?}",
                backend.unwrap_or(Backend::Rust)
            );
        }
        let proof =
            mode.is_some() && std::env::var_os("SCORCH_BENCH_TEXT_PROOF").is_some_and(|v| v == "1");
        (backend, proof)
    });
    if *proof {
        // The harness runs this instrumentation in separate processes,
        // never in the timed comparison. No text content is logged.
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
        let slot = match text.len() {
            4096 => Some(0),
            4090 => Some(1),
            65536 => Some(2),
            65530 => Some(3),
            _ => None,
        };
        if let Some(slot) = slot {
            let count = CALLS[slot].fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if count.is_power_of_two() {
                eprintln!("Scorch text benchmark calls: {} {}", text.len(), count);
            }
        }
    }
    utf16_len_with((*backend)?, text)
}
