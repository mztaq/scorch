// SPDX-License-Identifier: MPL-2.0
//! Bounded native conversions. All counts passed to assembly are in blocks.
pub fn supported() -> bool {
    crate::avx2_available() || crate::neon_available()
}

/// Tightly packed channels after the decoder has applied orientation.
pub enum Decoded<'a> {
    L8(&'a [u8]),
    La8(&'a [u8]),
    Rgb8(&'a [u8]),
    L16(&'a [u16]),
    La16(&'a [u16]),
    Rgb16(&'a [u16]),
    Rgba16(&'a [u16]),
}

#[derive(Clone, Copy)]
pub enum Transform {
    Swap,
    SwapPremultiply,
    Opaque { swap: bool },
}

#[cfg(any(ignite_native_neon, ignite_native_x86))]
#[allow(unsafe_code)]
mod ffi {
    use super::{Decoded, Transform};

    unsafe extern "C" {
        fn scorch_swap_rb(pixels: *mut u8, blocks: usize);
        fn scorch_duplicate_rgba(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_swap_premultiply(pixels: *mut u8, blocks: usize);
        fn scorch_force_opaque(pixels: *mut u8, blocks: usize, swap: usize);
        fn scorch_expand_l8(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_expand_la8(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_expand_rgb(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_expand_l16(src: *const u16, dst: *mut u8, blocks: usize);
        fn scorch_expand_la16(src: *const u16, dst: *mut u8, blocks: usize);
        fn scorch_expand_rgb16(src: *const u16, dst: *mut u8, blocks: usize);
        fn scorch_expand_rgba16(src: *const u16, dst: *mut u8, blocks: usize);
        #[cfg(ignite_native_neon)]
        fn scorch_premultiply_neon(pixels: *mut u8, blocks: usize) -> i32;
    }

    #[cfg(ignite_native_neon)]
    pub(super) fn premultiply(blocks: &mut [[u8; 32]]) -> Option<bool> {
        if !crate::neon_available() {
            return None;
        }
        // SAFETY: NEON is available and each block is exclusively writable.
        Some(unsafe { scorch_premultiply_neon(blocks.as_mut_ptr().cast(), blocks.len()) != 0 })
    }

    pub(super) fn transform(blocks: &mut [[u8; 32]], op: Transform) -> bool {
        if !super::supported() {
            return false;
        }
        let ptr = blocks.as_mut_ptr().cast();
        let count = blocks.len();
        // SAFETY: each routine reads and writes exactly 32 bytes per block.
        unsafe {
            match op {
                Transform::Swap => scorch_swap_rb(ptr, count),
                Transform::SwapPremultiply => scorch_swap_premultiply(ptr, count),
                Transform::Opaque { swap } => scorch_force_opaque(ptr, count, usize::from(swap)),
            }
        }
        true
    }

    // SAFETY: kernel must read 16 * channels elements of T and initialize
    // exactly 64 bytes per block. CPU support must have been checked.
    unsafe fn convert<T>(
        src: &[T],
        channels: usize,
        kernel: unsafe extern "C" fn(*const T, *mut u8, usize),
    ) -> Option<Vec<u8>> {
        let pixels = src.len() / channels;
        if pixels < 64 || !src.len().is_multiple_of(channels) {
            return None;
        }
        let len = pixels.checked_mul(4)?;
        if len > isize::MAX as usize {
            return None;
        }
        let mut out = Vec::with_capacity(len);
        // SAFETY: input and output are disjoint. A partial final group is
        // covered by the last 16 pixels, overlapping only identical writes.
        // No load or store crosses a slice boundary, even at a page edge.
        unsafe {
            kernel(src.as_ptr(), out.as_mut_ptr(), pixels / 16);
            if !pixels.is_multiple_of(16) {
                let last = src.as_ptr().add((pixels - 16) * channels);
                kernel(last, out.as_mut_ptr().add(len - 64), 1);
            }
            out.set_len(len);
        }
        Some(out)
    }

    pub(super) fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
        if !super::supported() {
            return None;
        }
        // SAFETY: the variant fixes both the component type and the number
        // of channels each assembly entry consumes per pixel.
        unsafe {
            match input {
                Decoded::L8(s) => convert(s, 1, scorch_expand_l8),
                Decoded::La8(s) => convert(s, 2, scorch_expand_la8),
                Decoded::Rgb8(s) => convert(s, 3, scorch_expand_rgb),
                Decoded::L16(s) => convert(s, 1, scorch_expand_l16),
                Decoded::La16(s) => convert(s, 2, scorch_expand_la16),
                Decoded::Rgb16(s) => convert(s, 3, scorch_expand_rgb16),
                Decoded::Rgba16(s) => convert(s, 4, scorch_expand_rgba16),
            }
        }
    }

    pub(super) fn duplicate(src: &[[u8; 32]], dst: &mut [[u8; 64]]) -> bool {
        if src.len() != dst.len() || !super::supported() {
            return false;
        }
        // SAFETY: typed slices guarantee 32 input and 64 disjoint output
        // bytes per iteration. Both routines check for zero before loading.
        unsafe {
            scorch_duplicate_rgba(src.as_ptr().cast(), dst.as_mut_ptr().cast(), src.len());
        }
        true
    }
}

/// Return false without modifying the slice if native conversion is unavailable.
pub fn transform(blocks: &mut [[u8; 32]], op: Transform) -> bool {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    return ffi::transform(blocks, op);
    #[cfg(not(any(ignite_native_neon, ignite_native_x86)))]
    {
        let _ = (blocks, op);
        false
    }
}

pub fn swap(blocks: &mut [[u8; 32]]) -> bool {
    transform(blocks, Transform::Swap)
}

/// Convert to straight RGBA8, or defer to the decoder.
pub fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    return ffi::expand(input);
    #[cfg(not(any(ignite_native_neon, ignite_native_x86)))]
    {
        let _ = input;
        None
    }
}

/// Expand each RGBA pixel to two neighbors, or leave the destination untouched.
pub fn duplicate(src: &[[u8; 32]], dst: &mut [[u8; 64]]) -> bool {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    return ffi::duplicate(src, dst);
    #[cfg(not(any(ignite_native_neon, ignite_native_x86)))]
    {
        let _ = (src, dst);
        false
    }
}

#[cfg(ignite_native_neon)]
pub(crate) fn premultiply(blocks: &mut [[u8; 32]]) -> Option<bool> {
    ffi::premultiply(blocks)
}
