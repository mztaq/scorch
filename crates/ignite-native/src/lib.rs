// SPDX-License-Identifier: MPL-2.0
//! Optional isolated byte scanning backends. No browser integration yet.
#![deny(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Rust,
    C,
    Assembly,
}

impl Backend {
    pub const fn available(self) -> bool {
        match self {
            Self::Rust => true,
            Self::C => cfg!(ignite_native_c),
            Self::Assembly => cfg!(ignite_native_asm),
        }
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

#[cfg(ignite_native_c)]
#[allow(unsafe_code)]
mod ffi {
    unsafe extern "C" {
        fn scorch_count_c(data: *const u8, size: usize, needle: u8) -> usize;
        fn scorch_histogram(data: *const u8, size: usize, bins: *mut usize);
        #[cfg(ignite_native_cpp)]
        fn scorch_common_prefix(a: *const u8, b: *const u8, size: usize) -> usize;
        #[cfg(ignite_native_asm)]
        fn scorch_count_sse2(data: *const u8, size: usize, needle: u8) -> usize;
    }

    pub(super) fn c(data: &[u8], needle: u8) -> usize {
        if data.is_empty() {
            return 0;
        }
        // SAFETY: slice is valid for its exact length and remains alive;
        // the C routine reads only those bytes and does not retain the pointer.
        unsafe { scorch_count_c(data.as_ptr(), data.len(), needle) }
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

    #[cfg(ignite_native_cpp)]
    pub(super) fn prefix(a: &[u8], b: &[u8]) -> usize {
        let size = a.len().min(b.len());
        if size == 0 {
            return 0;
        }
        // SAFETY: both immutable slices are readable for at least size bytes.
        // The C++ routine reads only that shared range and retains no pointers.
        unsafe { scorch_common_prefix(a.as_ptr(), b.as_ptr(), size) }
    }

    #[cfg(ignite_native_asm)]
    pub(super) fn assembly(data: &[u8], needle: u8) -> usize {
        if data.is_empty() {
            return 0;
        }
        // SAFETY: same slice contract; native Linux x86-64 System V ABI
        // guarantees SSE2. The routine bounds every vector load.
        unsafe { scorch_count_sse2(data.as_ptr(), data.len(), needle) }
    }
}

/// Explicit backend selection. Unavailable returns None, not a fallback result.
pub fn count_with(backend: Backend, data: &[u8], needle: u8) -> Option<usize> {
    match backend {
        Backend::Rust => Some(count_rust(data, needle)),
        #[cfg(ignite_native_c)]
        Backend::C => Some(ffi::c(data, needle)),
        #[cfg(ignite_native_asm)]
        Backend::Assembly => Some(ffi::assembly(data, needle)),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

/// Opt-in preferred backend, not a claim of superiority for every length.
pub const fn selected_backend() -> Backend {
    if cfg!(ignite_native_asm) {
        Backend::Assembly
    } else if cfg!(ignite_native_c) {
        Backend::C
    } else {
        Backend::Rust
    }
}

pub fn count_byte(data: &[u8], needle: u8) -> usize {
    count_with(selected_backend(), data, needle).expect("selected backend is available")
}

pub const fn histogram_backend() -> Backend {
    if cfg!(ignite_native_c) {
        Backend::C
    } else {
        Backend::Rust
    }
}

pub const fn prefix_is_native() -> bool {
    cfg!(ignite_native_cpp)
}

/// Exact histogram of all 256 byte values.
pub fn histogram(data: &[u8]) -> [usize; 256] {
    #[cfg(ignite_native_c)]
    {
        ffi::histogram(data)
    }
    #[cfg(not(ignite_native_c))]
    {
        let mut bins = [0; 256];
        for &byte in data {
            bins[usize::from(byte)] += 1;
        }
        bins
    }
}

/// Length of the shared byte prefix, bounded by the shorter slice.
pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    #[cfg(ignite_native_cpp)]
    {
        ffi::prefix(a, b)
    }
    #[cfg(not(ignite_native_cpp))]
    {
        a.iter().zip(b).take_while(|(a, b)| a == b).count()
    }
}
