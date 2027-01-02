// SPDX-License-Identifier: MPL-2.0
//! Bounded scans shared by the document loader and animated textures.

#[cfg(any(ignite_native_neon, ignite_native_x86))]
#[allow(unsafe_code)]
mod ffi {
    unsafe extern "C" {
        fn scorch_glyph_run(src: *const u32, dst: *mut u32, len: usize, origin: u64) -> u64;
        fn scorch_html_end(data: *const u8, len: usize) -> usize;
        fn scorch_find_in_slice(data: *const u8, len: usize, needle: u8) -> usize;
        fn scorch_ascii_slice(data: *const u8, len: usize) -> i32;
        fn scorch_strip_edges(a: *const u8, b: *const u8, stride: usize, rows: usize) -> u64;
        fn scorch_changed_span(a: *const u8, b: *const u8, len: usize) -> u64;
    }

    pub(super) fn glyphs(
        words: &[u32],
        slots: &mut [std::mem::MaybeUninit<[u32; 3]>],
        origin: u64,
    ) -> u64 {
        assert!(slots.len() >= words.len());
        // SAFETY: each input word has three exclusive output words. The
        // caller checks SIMD support. Neither leaf accesses padding.
        unsafe {
            scorch_glyph_run(
                words.as_ptr(),
                slots.as_mut_ptr().cast(),
                words.len(),
                origin,
            )
        }
    }

    pub(super) fn html_end(data: &[u8]) -> usize {
        // SAFETY: the caller checks CPU support and supplies at least 32 bytes.
        unsafe { scorch_html_end(data.as_ptr(), data.len()) }
    }

    pub(super) fn find(data: &[u8], needle: u8) -> usize {
        // SAFETY: the caller checks CPU support and supplies at least 16 bytes.
        unsafe { scorch_find_in_slice(data.as_ptr(), data.len(), needle) }
    }

    pub(super) fn ascii(data: &[u8]) -> Option<&str> {
        // SAFETY: caller checks CPU support and supplies at least 128 bytes.
        if unsafe { scorch_ascii_slice(data.as_ptr(), data.len()) != 0 } {
            // SAFETY: every byte in the immutable slice has its high bit clear.
            return Some(unsafe { std::str::from_utf8_unchecked(data) });
        }
        None
    }

    pub(super) fn edges(a: &[u8], b: &[u8], stride: usize) -> u64 {
        // SAFETY: matching whole rows of at least 32 bytes. The caller
        // checks CPU support and the leaf clamps each load to one row.
        unsafe { scorch_strip_edges(a.as_ptr(), b.as_ptr(), stride, a.len() / stride) }
    }

    pub(super) fn span(a: &[u8], b: &[u8]) -> u64 {
        assert_eq!(a.len(), b.len());
        // SAFETY: caller checks CPU and length. Both slices cover the entire row.
        unsafe { scorch_changed_span(a.as_ptr(), b.as_ptr(), a.len()) }
    }
}

/// Decode simple glyphs into triples of index, X bits and Y bits. On success
/// every corresponding slot is initialized. Discard all writes on failure.
/// Returns the next pen X and largest advance, both in app units.
pub fn glyph_run(
    words: &[u32],
    slots: &mut [std::mem::MaybeUninit<[u32; 3]>],
    x: i32,
    y: f32,
) -> Option<(i32, i32)> {
    // Even 16384 maximum advances stay within Servo's saturating Au range.
    if !(1..=16384).contains(&words.len())
        || x.unsigned_abs() > 1 << 29
        || slots.len() < words.len()
    {
        return None;
    }
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if words.len() >= 32 && crate::pixels::supported() {
        let origin = (u64::from(y.to_bits()) << 32) | u64::from(x as u32);
        let run = ffi::glyphs(words, slots, origin);
        return (run != u64::MAX).then_some((run as i32, (run >> 32) as i32));
    }
    #[cfg(ignite_blood)]
    return crate::portable::glyphs(words, slots, x, y);
    #[cfg(not(ignite_blood))]
    {
        let _ = y;
        None
    }
}

/// Locate an HTML delimiter without reading past a network buffer.
pub fn find(data: &[u8], needle: u8) -> Option<usize> {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if data.len() >= crate::decisions::FIND_MIN && crate::pixels::supported() {
        let n = ffi::find(data, needle);
        return (n < data.len()).then_some(n);
    }
    crate::portable::find(data, needle)
}

/// First HTML space character or '>'. Slash and '=' belong to unquoted values.
pub fn html_end(data: &[u8]) -> Option<usize> {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if data.len() >= crate::decisions::HTML_MIN && crate::pixels::supported() {
        let n = ffi::html_end(data);
        return (n < data.len()).then_some(n);
    }
    crate::portable::html_end(data)
}

/// Leave encoding declarations, BOMs and non-ASCII sheets to Stylo.
/// The loader separately checks the transport encoding.
pub fn ascii_css(data: &[u8]) -> Option<&str> {
    #[cfg(ignite_blood)]
    if data.len() < 128 || !crate::pixels::supported() {
        return crate::portable::ascii_css(data);
    }
    if !crate::portable::css_candidate(data) {
        return None;
    }
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if crate::pixels::supported() {
        return ffi::ascii(data);
    }
    None
}

/// Half-open byte range in one immutable row. Equal rows return None.
pub fn changed_span(a: &[u8], b: &[u8]) -> Option<(usize, usize)> {
    assert_eq!(a.len(), b.len());
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if (32..=u32::MAX as usize).contains(&a.len()) && crate::pixels::supported() {
        let packed = ffi::span(a, b);
        return (packed != 0).then_some((packed as u32 as usize, (packed >> 32) as usize));
    }
    crate::portable::edges(a, b, a.len())
}

/// Half-open horizontal byte bounds over all changed rows of two strips.
pub fn strip_edges(a: &[u8], b: &[u8], stride: usize) -> Option<(usize, usize)> {
    assert_eq!(a.len(), b.len());
    assert!(stride != 0 && a.len().is_multiple_of(stride));
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if (32..=u32::MAX as usize).contains(&stride) && crate::pixels::supported() {
        let packed = ffi::edges(a, b, stride);
        return (packed != 0).then_some((packed as u32 as usize, (packed >> 32) as usize));
    }
    crate::portable::edges(a, b, stride)
}

/// Exact pixel bounds for two tightly packed RGBA frames, up to one megapixel.
/// Returns None for identical frames. The right and bottom edges are exclusive.
pub fn rgba_bounds(old: &[u8], new: &[u8], stride: usize) -> Option<[usize; 4]> {
    assert!(old.len() == new.len() && old.len() <= 4 * 1_048_576);
    assert!(stride > 0 && stride.is_multiple_of(4) && old.len().is_multiple_of(stride));
    #[cfg(ignite_blood)]
    if !crate::pixels::supported() {
        return crate::portable::rgba_bounds(old, new, stride);
    }
    // One bounded scan skips equal rows above and below a changed patch.
    // The exclusive end might be exactly on a row boundary.
    let (start, end) = changed_span(old, new)?;
    let top = start / stride;
    let bottom = end.div_ceil(stride);
    let mut left = start % stride;
    let mut right = end - (bottom - 1) * stride;
    if bottom > top + 1 && (left >= 4 || right <= stride - 4) {
        let rows = top * stride..bottom * stride;
        (left, right) = strip_edges(&old[rows.clone()], &new[rows], stride)
            .expect("the outer scan found a change");
    }
    let left = left / 4;
    let right = right.div_ceil(4);
    Some([left, top, right, bottom])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_bounds_match_independent_columns() {
        for stride in 1..=161 {
            let old = vec![0; stride * 9];
            let mut new = old.clone();
            assert_eq!(strip_edges(&old, &new, stride), None);
            for x in 0..stride {
                let y = stride - x - 1;
                new[stride / 2] = 1;
                new[stride * 4 + x] = 2;
                new[stride * 8 + y] = 3;
                let expected = Some((x.min(y), x.max(y) + 1));
                assert_eq!(strip_edges(&old, &new, stride), expected);
                new.fill(0);
            }
        }
    }

    #[test]
    fn every_boundary_and_both_edges() {
        let a = [b' '; 576];
        for offset in 0..32 {
            for n in 0..=260 {
                let row = &a[offset..offset + n];
                assert_eq!(find(row, b'<'), None);
                assert_eq!(changed_span(row, row), None);
                let mut b = a;
                if n > 0 {
                    let i = (offset * 13 + 7) % n;
                    let j = n - i - 1;
                    b[offset + i] = b'<';
                    b[offset + j] = b'>';
                    let other = &b[offset..offset + n];
                    assert_eq!(find(other, b'>'), Some(j));
                    assert_eq!(changed_span(row, other), Some((i.min(j), i.max(j) + 1)));
                }
            }
        }
    }

    #[test]
    fn multiple_matches_preserve_address_order_and_partial_groups() {
        for n in [159, 160, 161, 255, 256, 287, 288, 289, 1025] {
            let mut data = vec![b'a'; n];
            for i in 0..n {
                data[i] = b'<';
                data[n - 1] = b'<';
                assert_eq!(find(&data, b'<'), Some(i));
                data[i] = b'a';
                data[n - 1] = b'a';
            }
            assert_eq!(find(&data, b'<'), None);
        }
    }

    #[test]
    fn html_delimiters_are_exact_at_every_lane() {
        for len in [15, 31, 32, 33, 63, 64, 65, 127, 129] {
            let mut data = vec![b'a'; len];
            for i in 0..len {
                for byte in 0..=u8::MAX {
                    data[i] = byte;
                    let stop = matches!(byte, 9 | 10 | 12 | 13 | 32 | 62);
                    assert_eq!(html_end(&data), stop.then_some(i));
                }
                data[i] = b'a';
            }
        }
    }

    #[test]
    fn css_never_borrows_non_ascii_or_encoding_declarations() {
        let mut data = [b'a'; 319];
        if crate::pixels::available() {
            assert_eq!(ascii_css(&data), std::str::from_utf8(&data).ok());
        }
        for i in 0..data.len() {
            data[i] = 0x80;
            assert_eq!(ascii_css(&data), None);
            data[i] = b'a';
        }
        data[..8].copy_from_slice(b"@media  ");
        assert_eq!(ascii_css(&data).is_some(), crate::pixels::available());
        data[..8].copy_from_slice(b"@ChArSeT");
        assert_eq!(ascii_css(&data), None);
        data[..8].copy_from_slice(b"@charset");
        assert_eq!(ascii_css(&data), None);
    }
}
