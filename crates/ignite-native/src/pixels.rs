// SPDX-License-Identifier: MPL-2.0
//! Bounded native conversions. All counts passed to assembly are in blocks.
pub fn supported() -> bool {
    crate::avx2_available() || crate::neon_available()
}

#[cfg(any(ignite_native_neon, ignite_native_x86))]
#[allow(unsafe_code)]
mod ffi {
    unsafe extern "C" {
        fn scorch_swap_rb(pixels: *mut u8, blocks: usize);
        fn scorch_duplicate_rgba(src: *const u8, dst: *mut u8, blocks: usize);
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

    pub(super) fn swap(blocks: &mut [[u8; 32]]) -> bool {
        if !super::supported() {
            return false;
        }
        // SAFETY: one unaligned load and store per complete, exclusive block.
        unsafe { scorch_swap_rb(blocks.as_mut_ptr().cast(), blocks.len()) };
        true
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
pub fn swap(blocks: &mut [[u8; 32]]) -> bool {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    return ffi::swap(blocks);
    #[cfg(not(any(ignite_native_neon, ignite_native_x86)))]
    {
        let _ = blocks;
        false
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
