// SPDX-License-Identifier: MPL-2.0
//! Exercise native and portable kernels against inaccessible pages on both sides.
#![cfg(any(
    all(
        target_arch = "x86_64",
        any(target_os = "linux", target_os = "macos", windows)
    ),
    all(target_arch = "aarch64", target_os = "macos")
))]

use ignite_native as native;
#[cfg(feature = "native-asm")]
use ignite_native::Backend;
use region::Protection;

#[cfg(feature = "native-asm")]
type Expand = unsafe extern "C" fn(*const u8, *mut u8, usize);
#[cfg(feature = "native-asm")]
unsafe extern "C" {
    fn scorch_svg_fill(dst: *mut u8, len: usize, rgba: u32);
    fn scorch_half_rgba(src: *const u8, dst: *mut u8, width: usize, height: usize);
    fn scorch_scale2_rgba(src: *const u8, dst: *mut u8, width: usize, height: usize);
    fn scorch_decode_la8(src: *const u8, dst: *mut u8, blocks: usize) -> i32;
    fn scorch_decode_la16(src: *const u16, dst: *mut u8, blocks: usize) -> i32;
    fn scorch_find_in_slice(data: *const u8, len: usize, needle: u8) -> usize;
    fn scorch_ascii_slice(data: *const u8, len: usize) -> i32;
    fn scorch_swap_premultiply(data: *mut u8, blocks: usize);
    fn scorch_append_rgba8(src: *const u8, dst: *mut u8, blocks: usize) -> i32;
    fn scorch_over_black(data: *mut u8, blocks: usize, swap: usize);
    fn scorch_force_opaque(data: *mut u8, blocks: usize, swap: usize);
    #[cfg_attr(target_arch = "x86_64", link_name = "scorch_premultiply_avx2")]
    #[cfg_attr(target_arch = "aarch64", link_name = "scorch_premultiply_neon")]
    fn premultiply(data: *mut u8, blocks: usize) -> i32;
    fn scorch_expand_rgb(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_rgb_in_place(data: *mut u8, pixels: usize);
    fn scorch_expand_l8(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_expand_la8(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_expand_l16(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_expand_la16(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_expand_rgb16(src: *const u8, dst: *mut u8, blocks: usize);
    fn scorch_expand_rgba16(src: *const u8, dst: *mut u8, blocks: usize);
    #[cfg(target_arch = "x86_64")]
    fn scorch_utf16_avx2(src: *const u8, len: usize) -> usize;
    #[cfg(target_arch = "x86_64")]
    fn scorch_utf16_avx512(src: *const u8, len: usize) -> usize;
    #[cfg(target_arch = "aarch64")]
    fn scorch_utf16_neon(src: *const u8, len: usize) -> usize;
}

fn guarded(fill: impl FnOnce(&mut [u8]), check: impl FnOnce(&[u8])) {
    let n = region::page::size();
    let mut map = region::alloc(n * 3, Protection::NONE).unwrap();
    // SAFETY: only the middle page of this private mapping is accessible.
    // The mutable borrow ends before the page becomes read-only.
    unsafe {
        let p = map.as_mut_ptr::<u8>().add(n);
        region::protect(p, n, Protection::READ_WRITE).unwrap();
        std::ptr::write_bytes(p, 0, n);
        fill(std::slice::from_raw_parts_mut(p, n));
        region::protect(p, n, Protection::READ).unwrap();
        check(std::slice::from_raw_parts(p, n));
    }
}

#[cfg(feature = "native-asm")]
fn check_units(data: &[u8], expected: usize) {
    // SAFETY: these leaves count byte classes even for partial UTF-8.
    // Never construct an invalid Rust str. All loads stay inside data.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        {
            if native::avx2_available() && std::is_x86_feature_detected!("popcnt") {
                assert_eq!(scorch_utf16_avx2(data.as_ptr(), data.len()), expected);
            }
            if native::avx512_available() {
                assert_eq!(scorch_utf16_avx512(data.as_ptr(), data.len()), expected);
            }
        }
        #[cfg(target_arch = "aarch64")]
        assert_eq!(scorch_utf16_neon(data.as_ptr(), data.len()), expected);
    }
}

#[cfg(feature = "native-asm")]
fn prefix(a: &[u8], b: &[u8], n: usize) {
    assert_eq!(native::prefix_asm(a, b), Some(n));
    assert_eq!(
        native::prefix_avx2(a, b),
        native::avx2_available().then_some(n)
    );
    assert_eq!(
        native::prefix_avx512(a, b),
        native::avx512_available().then_some(n)
    );
    assert_eq!(
        native::prefix_neon(a, b),
        native::neon_available().then_some(n)
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn readonly_inputs() {
    assert!(native::prefix_is_native());
    let kinds = [
        Backend::BloodScalar,
        Backend::Blood,
        Backend::Assembly,
        Backend::Avx2,
        Backend::Avx512,
        Backend::Neon,
    ];
    guarded(
        |page| {
            for (i, b) in page.iter_mut().enumerate() {
                *b = (i % 251) as u8;
            }
        },
        |page| {
            for n in 0..=257 {
                for data in [&page[..n], &page[page.len() - n..]] {
                    let units = data
                        .iter()
                        .map(|b| match *b {
                            128..=191 => 0,
                            240..=255 => 2,
                            _ => 1,
                        })
                        .sum();
                    check_units(data, units);
                    let bins = native::histogram(data);
                    for needle in 0..=255 {
                        let expected = data.iter().filter(|&&b| b == needle).count();
                        assert_eq!(bins[needle as usize], expected);
                        for kind in kinds {
                            assert_eq!(
                                native::count_with(kind, data, needle),
                                kind.available().then_some(expected)
                            );
                        }
                    }
                    let mut copy = data.to_vec();
                    prefix(data, &copy, n);
                    prefix(&copy, data, n);
                    if n != 0 {
                        copy[n - 1] ^= 1;
                        prefix(data, &copy, n - 1);
                        prefix(&copy, data, n - 1);
                    }
                }
            }
        },
    );
    for emoji in [false, true] {
        guarded(
            |page| {
                page.fill(b'a');
                let n = page.len();
                if emoji {
                    page[n - 4..].copy_from_slice("😀".as_bytes());
                }
            },
            |page| {
                for n in 0..=257 {
                    check_units(&page[..n], n);
                    if !emoji || n >= 4 {
                        check_units(&page[page.len() - n..], if emoji { n - 2 } else { n });
                    }
                }
            },
        );
    }
    println!(
        "132096 count cases per available backend, histogram, prefix and UTF-16 boundaries passed"
    );
}

#[test]
fn glyph_runs_end_at_guard_and_match_scalar_positions() {
    use std::mem::MaybeUninit;
    if !native::pixels::available() {
        return;
    }
    guarded(
        |page| {
            for len in 32..=160 {
                // SAFETY: page alignment is at least four and the final
                // 16 * len bytes fit in the writable page. Disjoint ranges.
                let (src, dst) = unsafe {
                    let end = page.as_mut_ptr().add(page.len());
                    let input = end.sub(4 * len).cast::<u32>();
                    let output = end.sub(16 * len).cast::<MaybeUninit<[u32; 3]>>();
                    (
                        std::slice::from_raw_parts_mut(input, len),
                        std::slice::from_raw_parts_mut(output, len),
                    )
                };
                for (i, entry) in src.iter_mut().enumerate() {
                    *entry = 0x80000000 | (i as u32).wrapping_mul(0x47f1a103);
                }
                src[len - 1] = u32::MAX;
                let y = -17.25f32;
                for x in [-(1 << 29), -61, 0, 1 << 29] {
                    let result = native::scan::glyph_run(src, dst, x, y).unwrap();
                    let mut pen = x;
                    for (&entry, slot) in src.iter().zip(dst.iter()) {
                        let expected = [entry & 65535, (pen as f32 / 60.0).to_bits(), y.to_bits()];
                        // SAFETY: the successful run initialized the full slice.
                        assert_eq!(unsafe { slot.assume_init() }, expected);
                        pen += ((entry >> 16) & 16383) as i32;
                    }
                    assert_eq!(result, (pen, 16383));
                }
                for i in 0..len {
                    src[i] ^= 1 << 31;
                    assert!(native::scan::glyph_run(src, dst, 0, y).is_none());
                    src[i] ^= 1 << 31;
                }
                assert!(native::scan::glyph_run(src, dst, i32::MAX, y).is_none());
                assert!(native::scan::glyph_run(src, &mut dst[1..], 0, y).is_none());
            }
        },
        |_| {},
    );
}

#[test]
fn compact_texture_strips_match_exact_byte_edges() {
    if !native::pixels::available() {
        return;
    }
    guarded(
        |page| {
            for stride in 32..=129 {
                for rows in [1, 2, 7, 15] {
                    let n = stride * rows;
                    let (head, b) = page.split_at_mut(page.len() - n);
                    let a = &mut head[..n];
                    a.fill(0x55);
                    b.fill(0x55);
                    assert_eq!(native::scan::strip_edges(a, b, stride), None);
                    for x in 0..stride {
                        let y = (x * 17 + 3) % stride;
                        a[x] ^= 128;
                        let single = Some((x, x + 1));
                        assert_eq!(native::scan::strip_edges(a, b, stride), single);
                        b[n - stride + y] ^= 1;
                        let pair = Some((x.min(y), x.max(y) + 1));
                        assert_eq!(native::scan::strip_edges(b, a, stride), pair);
                        a[x] ^= 128;
                        b[n - stride + y] ^= 1;
                    }
                }
            }
        },
        |_| {},
    );
}

#[test]
fn document_scans_and_animation() {
    if !native::pixels::available() {
        return;
    }
    guarded(
        |page| {
            for n in 16..=511 {
                let (left, b) = page.split_at_mut(page.len() - n);
                let a = &mut left[..n];
                a.fill(32);
                b.fill(32);
                assert_eq!(native::scan::changed_span(a, b), None);
                for data in [&mut *a, &mut *b] {
                    data.fill(b'x');
                    assert_eq!(native::scan::html_end(data), None);
                    data[n - 1] = b'>';
                    assert_eq!(native::scan::html_end(data), Some(n - 1));
                    data[0] = 12;
                    assert_eq!(native::scan::html_end(data), Some(0));
                    data.fill(32);
                }
                assert_eq!(
                    native::scan::ascii_css(b).is_some(),
                    n >= 128 || native::Backend::Blood.available()
                );
                #[cfg(feature = "native-asm")]
                if native::pixels::supported() {
                    // SAFETY: CPU checked above. Search needs 16 bytes, ASCII 32.
                    unsafe {
                        assert_eq!(scorch_find_in_slice(a.as_ptr(), n, b'<'), n);
                        assert_eq!(scorch_find_in_slice(b.as_ptr(), n, b'<'), n);
                        if n >= 32 {
                            assert_ne!(scorch_ascii_slice(a.as_ptr(), n), 0);
                            assert_ne!(scorch_ascii_slice(b.as_ptr(), n), 0);
                        }
                    }
                }
                for i in 0..n {
                    b[i] = 128;
                    assert_eq!(native::scan::ascii_css(b), None);
                    assert_eq!(native::scan::changed_span(a, b), Some((i, i + 1)));
                    assert_eq!(native::scan::changed_span(b, a), Some((i, i + 1)));
                    #[cfg(feature = "native-asm")]
                    if native::pixels::supported() {
                        // SAFETY: same bounds as above, including all partial tails.
                        unsafe {
                            assert_eq!(scorch_find_in_slice(b.as_ptr(), n, 128), i);
                            if n >= 32 {
                                assert_eq!(scorch_ascii_slice(b.as_ptr(), n), 0);
                            }
                        }
                    }
                    b[i] = 32;
                }
                b[0] = 1;
                b[n - 1] = 1;
                assert_eq!(native::scan::changed_span(a, b), Some((0, n)));
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn append_stops_at_both_frame_boundaries() {
    if !native::pixels::supported() {
        return;
    }
    guarded(
        |page| {
            for blocks in 0..=page.len() / 64 {
                let len = blocks * 32;
                for reverse in [false, true] {
                    let (left, right) = page.split_at_mut(page.len() - len);
                    let (src, dst) = if reverse {
                        (right, &mut left[..len])
                    } else {
                        (&mut left[..len], right)
                    };
                    for (i, byte) in src.iter_mut().enumerate() {
                        *byte = if i % 4 == 3 { 255 } else { i as u8 };
                    }
                    let last = (len / 4).checked_sub(1);
                    for boundary in [None, Some(0), Some(31), Some(32), last] {
                        let alpha = boundary.filter(|&i| i < len / 4).map(|i| i * 4 + 3);
                        if let Some(index) = alpha {
                            src[index] = 127;
                        }
                        dst.fill(42);
                        let from = src.as_ptr();
                        let to = dst.as_mut_ptr();
                        // SAFETY: disjoint slices of exactly blocks * 32 bytes.
                        let opaque = unsafe { scorch_append_rgba8(from, to, blocks) };
                        assert_eq!(opaque != 0, alpha.is_none());
                        for (input, output) in src.chunks_exact(4).zip(dst.chunks_exact(4)) {
                            assert_eq!(output[3], input[3]);
                            for c in 0..3 {
                                let product = u16::from(input[c]) * u16::from(input[3]);
                                assert_eq!(output[c], ((product + 127) / 255) as u8);
                            }
                        }
                        if let Some(index) = alpha {
                            src[index] = 255;
                        }
                    }
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn conversion_boundaries() {
    if !native::pixels::supported() {
        return;
    }
    let layouts: [(usize, Expand); 7] = [
        (3, scorch_expand_rgb),
        (1, scorch_expand_l8),
        (2, scorch_expand_la8),
        (2, scorch_expand_l16),
        (4, scorch_expand_la16),
        (6, scorch_expand_rgb16),
        (8, scorch_expand_rgba16),
    ];
    guarded(
        |page| {
            let size = page.len();
            for stride in [1, 2, 3, 4, 6, 8, 0] {
                let step = if stride == 0 { 32 } else { 16 * stride };
                for blocks in 0..=size / (step + 64) {
                    for reverse in [true, false] {
                        page.fill(0xcc);
                        let (src, dst) = if reverse {
                            let (l, r) = page.split_at_mut(size - blocks * step);
                            (r, &mut l[..blocks * 64])
                        } else {
                            let (l, r) = page.split_at_mut(size - blocks * 64);
                            (&mut l[..blocks * step], r)
                        };
                        for (i, b) in src.iter_mut().enumerate() {
                            *b = match stride {
                                0 => i as u8,
                                3 => (i * 37) as u8,
                                _ => 255,
                            };
                        }
                        if stride == 0 {
                            let (src, _) = src.as_chunks_mut::<32>();
                            assert!(native::pixels::swap(src));
                            assert!(native::pixels::duplicate(src, dst.as_chunks_mut::<64>().0));
                        } else {
                            for &(_, expand) in layouts.iter().filter(|(s, _)| *s == stride) {
                                dst.fill(0xcc);
                                // SAFETY: checked CPU and separate exact-size src and dst.
                                unsafe { expand(src.as_ptr(), dst.as_mut_ptr(), blocks) };
                                for (i, &value) in dst.iter().enumerate() {
                                    let expected = if stride == 3 && i % 4 != 3 {
                                        ((i / 4 * 3 + i % 4) * 37) as u8
                                    } else {
                                        255
                                    };
                                    assert_eq!(value, expected);
                                }
                            }
                            continue;
                        }
                        for (i, &v) in dst.iter().enumerate() {
                            let c = [2, 1, 0, 3][i % 4];
                            assert_eq!(v, (i / 8 * 4 + c) as u8);
                        }
                    }
                }
            }
            for blocks in 0..=size / 32 {
                let n = blocks * 32;
                for start in [0, size - n] {
                    page.fill(127);
                    let data = &mut page[start..start + n];
                    let op = native::pixels::Transform::Unmultiply {
                        swap: true,
                        opaque: true,
                    };
                    assert!(native::pixels::transform(data.as_chunks_mut::<32>().0, op));
                    assert!(data.iter().all(|&x| x == 255));
                    assert!(page[..start].iter().all(|&x| x == 127));
                    assert!(page[start + n..].iter().all(|&x| x == 127));
                    page.fill(255);
                    let data = &mut page[start..start + n];
                    for (i, p) in data.chunks_exact_mut(4).enumerate() {
                        p[0] = 0;
                        p[3] = if i % 2 == 0 { 255 } else { 127 };
                    }
                    // SAFETY: CPU checked above and data is exactly blocks * 32 bytes.
                    unsafe {
                        scorch_swap_premultiply(data.as_mut_ptr(), blocks);
                        for (i, p) in data.chunks_exact(4).enumerate() {
                            let a = if i % 2 == 0 { 255 } else { 127 };
                            assert_eq!(p, [a, a, 0, a]);
                        }
                        scorch_over_black(data.as_mut_ptr(), blocks, 1);
                        for (i, p) in data.chunks_exact(4).enumerate() {
                            let v = if i % 2 == 0 { 255 } else { 63 };
                            assert_eq!(p, [0, v, v, 255]);
                        }
                        for (i, p) in data.chunks_exact_mut(4).enumerate() {
                            let a = if i % 2 == 0 { 255 } else { 127 };
                            p.copy_from_slice(&[a, a, 0, a]);
                        }
                        scorch_force_opaque(data.as_mut_ptr(), blocks, 1);
                        scorch_force_opaque(data.as_mut_ptr(), blocks, 0);
                        for (i, p) in data.chunks_exact(4).enumerate() {
                            let a = if i % 2 == 0 { 255 } else { 127 };
                            assert_eq!(p, [0, a, a, 255]);
                        }
                        data.fill(255);
                        assert_eq!(premultiply(data.as_mut_ptr(), blocks), 1);
                        if n != 0 {
                            data[n - 1] = 128;
                            assert_eq!(premultiply(data.as_mut_ptr(), blocks), 0);
                        }
                    }
                    for (i, &b) in page.iter().enumerate() {
                        assert_eq!(
                            b,
                            if n > 0 && (start + n - 4..start + n).contains(&i) {
                                128
                            } else {
                                255
                            }
                        );
                    }
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn fused_decode_and_scale_at_both_page_edges() {
    if !native::pixels::supported() {
        return;
    }
    guarded(
        |page| {
            let (left, right) = page.split_at_mut(page.len() / 2);
            for reverse in [false, true] {
                for blocks in 0..=left.len() / 64 {
                    for step in [32, 64] {
                        let (src, dst) = if reverse {
                            let end = right.len() - blocks * step;
                            (&mut right[end..], &mut left[..blocks * 64])
                        } else {
                            let end = right.len() - blocks * 64;
                            (&mut left[..blocks * step], &mut right[end..])
                        };
                        for value in [0, 255] {
                            src.fill(value);
                            dst.fill(123);
                            // SAFETY: exact disjoint spans, u16 input aligned by page
                            // and 64-byte steps. The CPU was checked above.
                            let flag = unsafe {
                                if step == 32 {
                                    scorch_decode_la8(src.as_ptr(), dst.as_mut_ptr(), blocks)
                                } else {
                                    scorch_decode_la16(
                                        src.as_ptr().cast(),
                                        dst.as_mut_ptr(),
                                        blocks,
                                    )
                                }
                            };
                            assert_eq!(flag != 0, blocks == 0 || value == 255);
                            assert!(dst.iter().all(|&v| v == value));
                        }
                    }
                }
                for width in 8..=39 {
                    let n = width * 3 * 4;
                    let (src, dst) = if reverse {
                        let end = right.len() - n;
                        (&mut right[end..], &mut left[..n * 4])
                    } else {
                        let end = right.len() - n * 4;
                        (&mut left[..n], &mut right[end..])
                    };
                    for (i, b) in src.iter_mut().enumerate() {
                        *b = i as u8;
                    }
                    dst.fill(123);
                    // SAFETY: exactly three input rows and six doubled output rows.
                    unsafe { scorch_scale2_rgba(src.as_ptr(), dst.as_mut_ptr(), width, 3) };
                    for (i, &v) in dst.iter().enumerate() {
                        let pixel = i / (16 * width) * width + i / 8 % width;
                        assert_eq!(v, src[pixel * 4 + i % 4]);
                    }
                    let expected = src.to_vec();
                    src.fill(0);
                    // SAFETY: reversing the buffers halves both doubled dimensions.
                    unsafe { scorch_half_rgba(dst.as_ptr(), src.as_mut_ptr(), width, 3) };
                    assert_eq!(src, expected.as_slice());
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn rgb_expands_backwards_at_guard_pages() {
    if !native::pixels::supported() {
        return;
    }
    guarded(
        |page| {
            for n in 64..=513 {
                for start in [0, page.len() - n * 4, n % 32] {
                    page.fill(37);
                    let data = &mut page[start..start + n * 4];
                    for (i, byte) in data[..n * 3].iter_mut().enumerate() {
                        *byte = (i * 73 + i / 17) as u8;
                    }
                    let src = data[..n * 3].to_vec();
                    // SAFETY: supported CPU, initialized triples and 4*n writable bytes.
                    unsafe { scorch_rgb_in_place(data.as_mut_ptr(), n) };
                    for (p, q) in src.chunks_exact(3).zip(data.chunks_exact(4)) {
                        assert_eq!(q, [p[0], p[1], p[2], 255]);
                    }
                    assert!(page[..start].iter().all(|&b| b == 37));
                    assert!(page[start + n * 4..].iter().all(|&b| b == 37));
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn svg_surface_boundaries() {
    if !native::pixels::supported() {
        return;
    }
    guarded(
        |page| {
            let color = [53, 79, 137, 255];
            for len in (32..=1024).step_by(4) {
                for start in [0, page.len() - len] {
                    page.fill(37);
                    let data = &mut page[start..start + len];
                    // SAFETY: AVX2 or NEON, whole pixels and at least one vector.
                    unsafe { scorch_svg_fill(data.as_mut_ptr(), len, u32::from_le_bytes(color)) };
                    assert!(data.chunks_exact(4).all(|px| px == color));
                    assert!(native::pixels::svg_opaque(data));
                    for i in [3, len / 8 * 4 + 3, len - 1] {
                        data[i] = 127;
                        assert!(!native::pixels::svg_opaque(data));
                        data[i] = 255;
                    }
                    assert!(page[..start].iter().all(|&x| x == 37));
                    assert!(page[start + len..].iter().all(|&x| x == 37));
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn padded_rectangles_stop_at_each_page_boundary() {
    use native::pixels::{copy_rect, supported};
    if !supported() {
        return;
    }
    guarded(
        |page| {
            let (left, right) = page.split_at_mut(page.len() / 2);
            for row in 32..=128 {
                let a = row + 11;
                let b = row + 7;
                for reverse in [false, true] {
                    let (src, dst) = if reverse {
                        let start = right.len() - 6 * a - row;
                        (&mut right[start..], &mut left[..6 * b + row])
                    } else {
                        let start = right.len() - 6 * b - row;
                        (&mut left[..6 * a + row], &mut right[start..])
                    };
                    for (i, byte) in src.iter_mut().enumerate() {
                        *byte = (i * 73) as u8;
                    }
                    dst.fill(37);
                    let mut expected = dst.to_vec();
                    for y in 0..7 {
                        expected[y * b..][..row].copy_from_slice(&src[y * a..][..row]);
                    }
                    assert!(copy_rect(src, dst, row, 7, a, b));
                    assert_eq!(dst, expected.as_slice());
                }
            }
        },
        |_| {},
    );
}

#[cfg(feature = "native-asm")]
#[test]
fn frame_and_readback_edges() {
    if !native::pixels::supported() {
        return;
    }
    guarded(
        |page| {
            let size = page.len();
            for width in 11..=71 {
                let stride = width * 4;
                let len = stride * 6;
                for start in [0, size - len] {
                    let frame = &mut page[start..start + len];
                    frame.fill(0);
                    frame[len - 1] = 255;
                    assert!(native::pixels::flip_rgba8(frame, width as u32, 6));
                    assert_eq!(frame[stride - 1], 255);
                    let zeros = vec![0; len];
                    let bounds = native::scan::strip_edges(frame, &zeros, stride);
                    assert_eq!(bounds, Some((stride - 1, stride)));
                    let mut out = Vec::new();
                    assert_eq!(native::pixels::append_rgba8(frame, &mut out), Some(false));
                    assert_eq!(out.as_slice(), &*frame);
                    // SAFETY: page base and length are aligned, all bits
                    // are valid u16, and no mutation occurs during the read.
                    let (_, words, _) = unsafe { frame.align_to::<u16>() };
                    let (_, opaque) = native::pixels::decode_rgba16(words).unwrap();
                    assert!(!opaque);
                }
            }
        },
        |_| {},
    );
}

#[test]
fn portable_text_and_frame_tails() {
    if !native::Backend::Blood.available() {
        return;
    }
    guarded(
        |page| {
            for n in 1..=512 {
                let (head, b) = page.split_at_mut(page.len() - n);
                let a = &mut head[..n];
                a.fill(b'a');
                b.fill(b'a');
                if n >= 4 {
                    b[n - 4..].copy_from_slice("🙂".as_bytes());
                }
                let text = std::str::from_utf8(b).unwrap();
                assert_eq!(
                    native::utf16_len_with(native::Backend::Blood, text),
                    Some(text.encode_utf16().count())
                );
                if n % 4 == 0 {
                    assert_eq!(
                        native::scan::rgba_bounds(a, b, 4),
                        Some([0, n / 4 - 1, 1, n / 4])
                    );
                }
            }
        },
        |_| {},
    );
}

#[test]
fn frame_copy_and_opacity_stop_at_page_edges() {
    if !native::pixels::available() {
        return;
    }
    guarded(
        |page| {
            for n in (128..=512).step_by(4) {
                for start in [0, page.len() - n] {
                    let src = &mut page[start..start + n];
                    src.fill(255);
                    assert!(native::pixels::svg_opaque(src));
                    for a in [0, 127, 255] {
                        src[n - 1] = a;
                        let mut dst = vec![31; 3];
                        assert_eq!(native::pixels::append_rgba8(src, &mut dst), Some(a == 255));
                        assert_eq!(native::pixels::svg_opaque(src), a == 255);
                        assert_eq!(dst.len(), n + 3);
                        assert_eq!(&dst[..3], &[31; 3]);
                        assert!(dst[3..n - 1].iter().all(|&v| v == 255));
                        assert_eq!(&dst[n - 1..], &[a; 4]);
                    }
                }
            }
        },
        |_| {},
    );
}
