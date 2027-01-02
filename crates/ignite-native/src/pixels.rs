// SPDX-License-Identifier: MPL-2.0
//! Bounded native conversions. Scaling takes dimensions, other kernels take block counts.
use crate::portable::geometry;
#[cfg(ignite_blood)]
use crate::portable::pixels as blood;

/// Assembly only. The scanner and guard-page tests use this as an ISA check.
pub fn supported() -> bool {
    crate::avx2_available() || crate::neon_available()
}

/// Pixel conversions are also available in portable Blood builds.
pub fn available() -> bool {
    supported() || cfg!(ignite_blood)
}

pub fn png_available() -> bool {
    crate::avx2_available() || cfg!(ignite_blood)
}

/// Tightly packed channels after the decoder has applied orientation.
#[derive(Clone, Copy)]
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
    OverBlack { swap: bool },
    Unmultiply { swap: bool, opaque: bool },
    Opaque { swap: bool },
}

#[cfg(any(ignite_native_neon, ignite_native_x86))]
#[allow(unsafe_code)]
mod ffi {
    use super::geometry;
    use super::{Decoded, Transform};

    unsafe extern "C" {
        fn scorch_svg_fill(dst: *mut u8, len: usize, rgba: u32);
        fn scorch_svg_opaque(src: *const u8, len: usize) -> i32;
        fn scorch_flip_rgba8(data: *mut u8, stride: usize, height: usize);
        fn scorch_append_rgba8(src: *const u8, dst: *mut u8, blocks: usize) -> i32;
        fn scorch_decode_rgba16(src: *const u16, dst: *mut u8, blocks: usize) -> i32;
        fn scorch_half_rgba(src: *const u8, dst: *mut u8, width: usize, height: usize);
        fn scorch_over_black(pixels: *mut u8, blocks: usize, swap: usize);
        fn scorch_scale2_rgba(src: *const u8, dst: *mut u8, width: usize, height: usize);
        fn scorch_decode_la8(src: *const u8, dst: *mut u8, blocks: usize) -> i32;
        fn scorch_decode_la16(src: *const u16, dst: *mut u8, blocks: usize) -> i32;
        fn scorch_copy_rect(
            src: *const u8,
            dst: *mut u8,
            row: usize,
            rows: usize,
            src_stride: usize,
            dst_stride: usize,
        );
        fn scorch_pack_rows(src: *const u8, dst: *mut u8, row: usize, rows: usize, stride: usize);
        fn scorch_unmultiply(pixels: *mut u8, blocks: usize, flags: usize);
        fn scorch_swap_rb(pixels: *mut u8, blocks: usize);
        fn scorch_duplicate_rgba(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_swap_premultiply(pixels: *mut u8, blocks: usize);
        fn scorch_force_opaque(pixels: *mut u8, blocks: usize, swap: usize);
        fn scorch_expand_l8(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_expand_la8(src: *const u8, dst: *mut u8, blocks: usize);
        fn scorch_expand_rgb(src: *const u8, dst: *mut u8, blocks: usize);
        #[cfg(ignite_native_x86)]
        fn scorch_png_row4(src: *const u8, dst: *mut u8, bytes: usize, prev: *const u8);
        #[cfg(ignite_native_x86)]
        fn scorch_png_index1(src: *const u8, dst: *mut u8, blocks: usize, lut: *const u32) -> u32;
        #[cfg(ignite_native_x86)]
        fn scorch_png_index2(src: *const u8, dst: *mut u8, blocks: usize, lut: *const u32) -> u32;
        #[cfg(ignite_native_x86)]
        fn scorch_png_index4(src: *const u8, dst: *mut u8, blocks: usize, lut: *const u32) -> u32;
        #[cfg(ignite_native_x86)]
        fn scorch_png_small(src: *const u8, dst: *mut u8, blocks: usize, lut: *const u32) -> u32;
        #[cfg(ignite_native_x86)]
        fn scorch_png_index8(src: *const u8, dst: *mut u8, blocks: usize, lut: *const u32) -> u32;
        fn scorch_rgb_in_place(base: *mut u8, pixels: usize);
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

    pub(super) fn svg_fill(len: usize, rgba: [u8; 4]) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        data.try_reserve_exact(len).ok()?;
        // SAFETY: the wrapper checks native support, length and alignment
        // to whole pixels. The leaf initializes every byte before set_len.
        unsafe {
            scorch_svg_fill(data.as_mut_ptr(), len, u32::from_le_bytes(rgba));
            data.set_len(len);
        }
        Some(data)
    }

    pub(super) fn svg_opaque(data: &[u8]) -> bool {
        // SAFETY: native support and the complete final vector are checked.
        unsafe { scorch_svg_opaque(data.as_ptr(), data.len()) != 0 }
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
                Transform::OverBlack { swap } => scorch_over_black(ptr, count, usize::from(swap)),
                Transform::Unmultiply { swap, opaque } => {
                    let flags = usize::from(swap) | (usize::from(opaque) << 1);
                    scorch_unmultiply(ptr, count, flags);
                }
                Transform::Opaque { swap } => scorch_force_opaque(ptr, count, usize::from(swap)),
            }
        }
        true
    }

    // SAFETY: the chosen leaf must consume exactly CHANNELS values per
    // pixel, write four bytes per pixel and support the current CPU.
    unsafe fn run<T, const CHANNELS: usize, const BLOCK: usize>(
        src: &[T],
        dst: &mut Vec<u8>,
        multiply: bool,
        kernel: impl Fn(*const T, *mut u8, usize) -> bool,
    ) -> Option<bool> {
        let len = geometry::expand(src.len(), CHANNELS, multiply);
        if len == 0 {
            return None;
        }
        let end = dst.len().checked_add(len)?;
        dst.try_reserve(len).ok()?;
        let pixels = len / 4;
        debug_assert_eq!(pixels * CHANNELS, src.len());
        debug_assert!(pixels >= BLOCK && len.is_multiple_of(4));
        // SAFETY: the plan accepts only complete pixels, at least one
        // vector. The last vector ends at the final pixel and rewrites
        // only identical output. Never read from the uninitialized suffix.
        unsafe {
            let out = dst.as_mut_ptr().add(dst.len());
            let mut opaque = kernel(src.as_ptr(), out, pixels / BLOCK);
            if !pixels.is_multiple_of(BLOCK) {
                let last = pixels - BLOCK;
                opaque &= kernel(src.as_ptr().add(last * CHANNELS), out.add(last * 4), 1);
            }
            dst.set_len(end);
            Some(opaque)
        }
    }

    unsafe fn convert<T, const CHANNELS: usize>(
        src: &[T],
        kernel: unsafe extern "C" fn(*const T, *mut u8, usize),
    ) -> Option<Vec<u8>> {
        let mut dst = Vec::new();
        // SAFETY: all straight expansion leaves process 16 pixels.
        unsafe {
            run::<_, CHANNELS, 16>(src, &mut dst, false, |s, d, n| {
                kernel(s, d, n);
                true
            })?;
        }
        Some(dst)
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn png_rows(data: &mut [u8], stride: usize) {
        let base = data.as_mut_ptr();
        for y in 0..data.len() / (stride + 1) {
            // SAFETY: the checked slice holds exactly height tagged rows.
            // Each output starts y+1 bytes below its source pixels. The
            // kernel reads forward before storing, even for overlapping
            // rows. The previous row is complete and disjoint from dst.
            unsafe {
                let dst = base.add(y * stride);
                let prev = if y == 0 {
                    std::ptr::null()
                } else {
                    dst.sub(stride).cast_const()
                };
                scorch_png_row4(base.add(y * (stride + 1)), dst, stride, prev);
            }
        }
    }

    #[cfg(ignite_native_x86)]
    pub(super) fn indexed_png(
        input: &[u8],
        width: usize,
        depth: usize,
        palette: &[u32],
    ) -> Option<Vec<u8>> {
        type Expand = unsafe extern "C" fn(*const u8, *mut u8, usize, *const u32) -> u32;
        let expand: Expand = match depth {
            1 => scorch_png_index1,
            2 => scorch_png_index2,
            4 => scorch_png_index4,
            8 if palette.len() <= crate::decisions::SMALL_PALETTE => scorch_png_small,
            8 => scorch_png_index8,
            _ => return None,
        };
        #[cfg(ignite_blood)]
        let len = super::blood::indexed_size(input.len(), width, depth, palette.len()) as usize;
        #[cfg(not(ignite_blood))]
        let len = {
            if width < 8 || palette.is_empty() || palette.len() > 1 << depth {
                return None;
            }
            let stride = width.checked_mul(depth)?.div_ceil(8);
            if !input.len().is_multiple_of(stride) {
                return None;
            }
            let bytes = width.checked_mul(4)?.checked_mul(input.len() / stride)?;
            if bytes > 32 * 1024 * 1024 {
                return None;
            }
            bytes
        };
        if len == 0 {
            return None;
        }
        let mut out = vec![0; len];
        #[cfg(ignite_blood)]
        let width = super::blood::spans(input, width, depth, palette, &mut out) as usize;
        if width < 8 {
            return None;
        }
        let stride = width.checked_mul(depth)?.div_ceil(8);
        let row = width.checked_mul(4)?;
        let mut table = [0u32; 256];
        table[..palette.len()].copy_from_slice(palette);
        let blocks = width / 8;

        for (src, dst) in input.chunks_exact(stride).zip(out.chunks_exact_mut(row)) {
            // SAFETY: AVX2 checked by the caller. Each group reads depth
            // bytes and writes 32. Indices are zero-extended bytes into a
            // fully initialized 256-entry table, including on bad inputs.
            let max = unsafe { expand(src.as_ptr(), dst.as_mut_ptr(), blocks, table.as_ptr()) };
            if max as usize >= palette.len() {
                return None;
            }
            // Blood already filled the partial groups in one call per image.
            #[cfg(not(ignite_blood))]
            for x in blocks * 8..width {
                let mask = u8::MAX >> (8 - depth);
                let bit = x * depth;
                let shift = 8 - depth - bit % 8;
                let index = (src[bit / 8] >> shift) & mask;
                let color = palette.get(usize::from(index))?;
                dst[x * 4..x * 4 + 4].copy_from_slice(&color.to_le_bytes());
            }
        }
        Some(out)
    }

    pub(super) fn rgb_in_place(data: &mut Vec<u8>, len: usize) -> bool {
        let pixels = len / 4;
        // SAFETY: dispatch checked the ISA. Only the first 3*n bytes are read.
        // The backwards kernel initializes all 4*n bytes in this allocation.
        unsafe {
            scorch_rgb_in_place(data.as_mut_ptr(), pixels);
            data.set_len(pixels * 4);
        }
        true
    }

    pub(super) fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
        // SAFETY: the variant fixes both the component type and the number
        // of channels each assembly entry consumes per pixel.
        unsafe {
            match input {
                Decoded::L8(s) => convert::<_, 1>(s, scorch_expand_l8),
                Decoded::La8(s) => convert::<_, 2>(s, scorch_expand_la8),
                Decoded::Rgb8(s) => convert::<_, 3>(s, scorch_expand_rgb),
                Decoded::L16(s) => convert::<_, 1>(s, scorch_expand_l16),
                Decoded::La16(s) => convert::<_, 2>(s, scorch_expand_la16),
                Decoded::Rgb16(s) => convert::<_, 3>(s, scorch_expand_rgb16),
                Decoded::Rgba16(s) => convert::<_, 4>(s, scorch_expand_rgba16),
            }
        }
    }

    pub(super) fn decode_luma(input: Decoded<'_>) -> Option<(Vec<u8>, bool)> {
        let mut out = Vec::new();
        // SAFETY: dispatch verified the ISA. Both leaves consume two
        // components per pixel and produce sixteen pixels per block.
        let opaque = unsafe {
            match input {
                Decoded::La8(s) => {
                    run::<_, 2, 16>(s, &mut out, true, |s, d, n| scorch_decode_la8(s, d, n) != 0)
                }
                Decoded::La16(s) => run::<_, 2, 16>(s, &mut out, true, |s, d, n| {
                    scorch_decode_la16(s, d, n) != 0
                }),
                _ => None,
            }?
        };
        Some((out, opaque))
    }

    pub(super) fn copy_rect(
        src: &[u8],
        dst: &mut [u8],
        row: usize,
        rows: usize,
        src_stride: usize,
        dst_stride: usize,
    ) -> bool {
        // SAFETY: both strided ranges fit, the slices are disjoint and each
        // row is covered by one to four vectors wholly inside the rectangle.
        unsafe {
            scorch_copy_rect(
                src.as_ptr(),
                dst.as_mut_ptr(),
                row,
                rows,
                src_stride,
                dst_stride,
            );
        }
        true
    }

    pub(super) fn pack(
        src: &[u8],
        row: usize,
        rows: usize,
        stride: usize,
        len: usize,
    ) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        out.try_reserve_exact(len).ok()?;
        // SAFETY: every source row fits, and the disjoint output is written
        // completely. Overlapping tail stores repeat the same source bytes.
        unsafe {
            scorch_pack_rows(src.as_ptr(), out.as_mut_ptr(), row, rows, stride);
            out.set_len(len);
        }
        Some(out)
    }

    pub(super) fn flip(bytes: &mut [u8], stride: usize, height: usize) {
        // SAFETY: the caller verified a complete, tightly packed image.
        unsafe { scorch_flip_rgba8(bytes.as_mut_ptr(), stride, height) }
    }

    pub(super) fn append_rgba8(src: &[u8], dst: &mut Vec<u8>) -> Option<bool> {
        // SAFETY: the leaf handles eight RGBA8 pixels per block.
        unsafe { run::<_, 4, 8>(src, dst, true, |s, d, n| scorch_append_rgba8(s, d, n) != 0) }
    }

    pub(super) fn decode_rgba16(src: &[u16]) -> Option<(Vec<u8>, bool)> {
        let mut out = Vec::new();
        // SAFETY: the leaf consumes eight RGBA16 pixels per block.
        let opaque = unsafe {
            run::<_, 4, 8>(src, &mut out, true, |s, d, n| {
                scorch_decode_rgba16(s, d, n) != 0
            })?
        };
        Some((out, opaque))
    }

    pub(super) fn scale(
        src: &[u8],
        width: usize,
        height: usize,
        len: usize,
        half: bool,
    ) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        out.try_reserve_exact(len).ok()?;
        // SAFETY: the scale plan verified the exact source extent and
        // destination size, including the final eight-pixel vector.
        unsafe {
            let kernel = if half {
                scorch_half_rgba
            } else {
                scorch_scale2_rgba
            };
            kernel(src.as_ptr(), out.as_mut_ptr(), width, height);
            out.set_len(len);
        }
        Some(out)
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

/// Restore and compact complete tagged RGBA8 PNG rows. Reject invalid
/// layouts and unknown filter tags before modifying any byte.
pub fn png_rows_rgba8(data: &mut Vec<u8>, stride: usize) -> bool {
    #[cfg(ignite_blood)]
    if !crate::avx2_available() {
        return blood::png_rows(data, stride);
    }
    #[cfg(ignite_native_x86)]
    {
        if !crate::avx2_available() {
            return false;
        }
        #[cfg(ignite_blood)]
        let rows = blood::checked_rows(data, stride) as usize;
        #[cfg(not(ignite_blood))]
        let rows = {
            if stride == 0 || !stride.is_multiple_of(4) {
                return false;
            }
            let row = stride + 1;
            if !data.len().is_multiple_of(row) || data.chunks_exact(row).any(|line| line[0] > 4) {
                return false;
            }
            data.len() / row
        };
        if rows == 0 {
            return false;
        }
        ffi::png_rows(data, stride);
        data.truncate(rows * stride);
        true
    }
    #[cfg(not(ignite_native_x86))]
    {
        let _ = (data, stride);
        false
    }
}

/// Expand MSB-first packed rows using a premultiplied little-endian RGBA table.
pub fn indexed_png(input: &[u8], width: usize, depth: usize, palette: &[u32]) -> Option<Vec<u8>> {
    #[cfg(ignite_blood)]
    if !crate::avx2_available() {
        return blood::indexed(input, width, depth, palette);
    }
    #[cfg(ignite_native_x86)]
    if crate::avx2_available() {
        return ffi::indexed_png(input, width, depth, palette);
    }
    #[cfg(not(ignite_native_x86))]
    let _ = (input, width, depth, palette);
    None
}

// A decoder that returns None has written no bytes. Retry in Blood, whose
// validation accepts complete images below the assembly size threshold.
macro_rules! decode {
    ($kernel:ident($($arg:ident),+), $portable:expr $(,)?) => {{
        #[cfg(any(ignite_native_neon, ignite_native_x86))]
        if supported() {
            if let Some(result) = ffi::$kernel($($arg),+) {
                return Some(result);
            }
        }
        #[cfg(ignite_blood)]
        { $portable }
        #[cfg(not(ignite_blood))]
        {
            let _ = ($($arg),+);
            None
        }
    }};
}

// Route each operation once. If a native kernel rejects its input, keep
// its result. Only select Blood when the host lacks the instruction set.
// With both backends disabled, false / None asks the decoder to handle it.
macro_rules! dispatch {
    ($kernel:ident($($arg:ident),+), $portable:expr $(,)?) => {{
        #[cfg(any(ignite_native_neon, ignite_native_x86))]
        if supported() {
            return ffi::$kernel($($arg),+);
        }
        #[cfg(ignite_blood)]
        { $portable }
        #[cfg(not(ignite_blood))]
        {
            let _ = ($($arg),+);
            Default::default()
        }
    }};
}

/// Expand a packed RGB prefix into spare capacity. False leaves it untouched.
pub fn rgb_in_place(data: &mut Vec<u8>) -> bool {
    let len = geometry::rgb(data.len(), data.capacity());
    if len == 0 {
        return false;
    }
    dispatch!(rgb_in_place(data, len), blood::rgb_in_place(data, len))
}

/// Produce an opaque RGBA surface without zero filling or a second pass.
pub fn solid_svg(width: u32, height: u32, rgba: [u8; 4]) -> Option<Vec<u8>> {
    let len = geometry::svg(width, height, rgba[3]);
    if len == 0 {
        return None;
    }
    dispatch!(svg_fill(len, rgba), blood::fill(len, rgba))
}

/// A conservative WebRender hint. Unknown or malformed data keeps blending.
pub fn svg_opaque(data: &[u8]) -> bool {
    if data.len() < 32 || !data.len().is_multiple_of(4) {
        return false;
    }
    dispatch!(svg_opaque(data), blood::opaque(data))
}

/// Return false without modifying the slice if native conversion is unavailable.
pub fn transform(blocks: &mut [[u8; 32]], op: Transform) -> bool {
    dispatch!(
        transform(blocks, op),
        blood::transform(blocks.as_flattened_mut(), Some(op)).is_some()
    )
}

pub fn swap(blocks: &mut [[u8; 32]]) -> bool {
    transform(blocks, Transform::Swap)
}

/// Convert to straight RGBA8, or defer to the decoder.
pub fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
    decode!(
        expand(input),
        blood::expand(input, false).map(|(out, _)| out)
    )
}

/// Expand each RGBA pixel to two neighbors, or leave the destination untouched.
pub fn duplicate(src: &[[u8; 32]], dst: &mut [[u8; 64]]) -> bool {
    dispatch!(
        duplicate(src, dst),
        blood::duplicate(src.as_flattened(), dst.as_flattened_mut())
    )
}

#[cfg(ignite_native_neon)]
pub(crate) fn premultiply(blocks: &mut [[u8; 32]]) -> Option<bool> {
    ffi::premultiply(blocks)
}

/// Expand and premultiply LA8/LA16, returning the opacity of the entire image.
pub fn decode_luma(input: Decoded<'_>) -> Option<(Vec<u8>, bool)> {
    decode!(
        decode_luma(input),
        match input {
            Decoded::La8(_) | Decoded::La16(_) => blood::expand(input, true),
            _ => None,
        }
    )
}

/// Nearest reduction from twice the supplied output width and height.
pub fn half_rgba(src: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    scale(src, width, height, true)
}

/// Nearest-neighbor expansion of a complete tightly packed RGBA8 image.
pub fn scale2(src: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    scale(src, width, height, false)
}

fn scale(src: &[u8], width: usize, height: usize, half: bool) -> Option<Vec<u8>> {
    let len = geometry::scale(src.len(), width, height, half);
    if len == 0 {
        return None;
    }
    dispatch!(
        scale(src, width, height, len, half),
        blood::scale(src, width, len, half)
    )
}

/// Append premultiplied pixels. On fallback the destination is unchanged.
pub fn append_rgba8(src: &[u8], dst: &mut Vec<u8>) -> Option<bool> {
    decode!(append_rgba8(src, dst), blood::append(src, dst))
}

/// Round to RGBA8 before applying alpha, matching the two-pass conversion.
pub fn decode_rgba16(src: &[u16]) -> Option<(Vec<u8>, bool)> {
    decode!(
        decode_rgba16(src),
        blood::expand(Decoded::Rgba16(src), true)
    )
}

/// Copy a short rectangle between independently padded surfaces.
/// The slices start at the first pixel. On fallback nothing is written.
pub fn copy_rect(
    src: &[u8],
    dst: &mut [u8],
    row: usize,
    rows: usize,
    src_stride: usize,
    dst_stride: usize,
) -> bool {
    if !geometry::copy(src.len(), dst.len(), row, rows, src_stride, dst_stride) {
        return false;
    }
    dispatch!(
        copy_rect(src, dst, row, rows, src_stride, dst_stride),
        blood::copy(src, dst, row, rows, src_stride, dst_stride)
    )
}

/// Pack a rectangle starting at the first source byte. Sizes are in bytes.
pub fn pack_rows(src: &[u8], row: usize, rows: usize, stride: usize) -> Option<Vec<u8>> {
    let len = geometry::pack(src.len(), row, rows, stride);
    if len == 0 {
        return None;
    }
    dispatch!(
        pack(src, row, rows, stride, len),
        blood::pack(src, row, rows, stride, len)
    )
}

/// Swap complete RGBA rows without overlapping a previously swapped tail.
pub fn flip_rgba8(bytes: &mut [u8], width: u32, height: u32) -> bool {
    let stride = geometry::flip(bytes.len(), width, height);
    if stride == 0 {
        return false;
    }
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if supported() {
        ffi::flip(bytes, stride, height as usize);
        return true;
    }
    #[cfg(ignite_blood)]
    return blood::flip(bytes, stride);
    #[cfg(not(ignite_blood))]
    false
}
