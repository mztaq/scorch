// SPDX-License-Identifier: MPL-2.0
//! Bounded scans shared by the document loader and animated textures.

#[cfg(any(ignite_native_neon, ignite_native_x86))]
#[allow(unsafe_code)]
mod ffi {
    unsafe extern "C" {
        fn scorch_find_byte(data: *const u8, blocks: usize, needle: u8) -> usize;
        fn scorch_ascii(data: *const u8, blocks: usize) -> i32;
        fn scorch_changed_span(a: *const u8, b: *const u8, len: usize) -> u64;
    }

    pub(super) fn find(blocks: &[[u8; 32]], needle: u8) -> usize {
        // SAFETY: the caller checks the CPU. Each block has 32 readable bytes.
        unsafe { scorch_find_byte(blocks.as_ptr().cast(), blocks.len(), needle) }
    }

    pub(super) fn ascii(data: &[u8]) -> Option<&str> {
        let (blocks, tail) = data.as_chunks::<32>();
        // SAFETY: the caller checks the CPU. Only whole blocks reach assembly.
        let valid = unsafe { scorch_ascii(blocks.as_ptr().cast(), blocks.len()) != 0 };
        if valid && tail.is_ascii() {
            // SAFETY: every byte in the immutable slice has its high bit clear.
            return Some(unsafe { std::str::from_utf8_unchecked(data) });
        }
        None
    }

    pub(super) fn span(a: &[u8], b: &[u8]) -> u64 {
        assert_eq!(a.len(), b.len());
        // SAFETY: caller checks CPU and length. Both slices cover the entire row.
        unsafe { scorch_changed_span(a.as_ptr(), b.as_ptr(), a.len()) }
    }
}

/// Locate an HTML delimiter without reading past a network buffer.
pub fn find(data: &[u8], needle: u8) -> Option<usize> {
    #[cfg(any(ignite_native_neon, ignite_native_x86))]
    if data.len() >= 64 && crate::pixels::supported() {
        let (blocks, tail) = data.as_chunks::<32>();
        let n = ffi::find(blocks, needle);
        if n < blocks.len() * 32 {
            return Some(n);
        }
        return tail.iter().position(|&b| b == needle).map(|i| n + i);
    }
    data.iter().position(|&b| b == needle)
}

/// Only unlabelled, plain ASCII CSS with a UTF-8 environment is eligible.
/// Leave @charset, BOMs, short sheets and other encodings to Stylo.
pub fn ascii_css(data: &[u8]) -> Option<&str> {
    if data.len() < 128 || data.starts_with(b"@") {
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
    let first = a.iter().zip(b).position(|(x, y)| x != y)?;
    let last = a.iter().zip(b).rposition(|(x, y)| x != y)?;
    Some((first, last + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn css_never_borrows_non_ascii_or_encoding_declarations() {
        let mut data = [b'a'; 319];
        if crate::pixels::supported() {
            assert_eq!(ascii_css(&data), std::str::from_utf8(&data).ok());
        }
        for i in 0..data.len() {
            data[i] = 0x80;
            assert_eq!(ascii_css(&data), None);
            data[i] = b'a';
        }
        data[..8].copy_from_slice(b"@charset");
        assert_eq!(ascii_css(&data), None);
    }
}
