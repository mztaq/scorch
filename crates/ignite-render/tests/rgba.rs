// SPDX-License-Identifier: MPL-2.0
use ignite_render::convert::{expand, transform, Decoded, Transform};
use ignite_render::premultiply_rgba8;

// Independent oracle using division instead of the kernel's high-word multiply.
fn oracle(bytes: &mut [u8]) -> bool {
    let mut opaque = true;
    for pixel in bytes.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        opaque &= alpha == 255;
        for c in &mut pixel[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    opaque
}

#[test]
fn rgb_decoder_reuses_its_allocation_without_padding_the_input() {
    use ignite_render::convert::{finish_rgb, rgb_buffer};
    let enabled = ignite_native::pixels::available() && !ignite_render::reference();
    let sizes = (64..=321)
        .chain(2047..=2065)
        .chain(65535..=65570)
        .chain([2_097_151, 2_097_152, 2_097_153]);
    for pixels in sizes {
        let Some(mut data) = rgb_buffer(pixels, 1) else {
            assert!(!enabled);
            continue;
        };
        assert!(enabled);
        let address = data.as_ptr();
        assert_eq!(data.len(), pixels as usize * 3);
        for (i, byte) in data.iter_mut().enumerate() {
            *byte = (i * 73 + i / 17) as u8;
        }
        let (triples, remainder) = data.as_chunks::<3>();
        assert!(remainder.is_empty());
        let mut expected = Vec::with_capacity(pixels as usize * 4);
        for &[r, g, b] in triples {
            expected.extend_from_slice(&[r, g, b, 255]);
        }
        assert!(finish_rgb(&mut data));
        assert_eq!(address, data.as_ptr());
        assert_eq!(data, expected);
    }
    for (w, h) in [(0, 1), (63, 1), (u32::MAX, u32::MAX)] {
        assert!(rgb_buffer(w, h).is_none());
    }
    for len in [0, 3, 192, 193] {
        let mut data = vec![7; len];
        assert!(!finish_rgb(&mut data));
        assert_eq!(data, vec![7; len]);
    }
    let mut malformed = Vec::with_capacity(256);
    malformed.resize(193, 5);
    assert!(!finish_rgb(&mut malformed));
    assert_eq!(malformed, vec![5; 193]);
}

#[test]
fn indexed_png_handles_padding_transparency_and_bad_indices() {
    use ignite_render::convert::{indexed_png, native_png_rows};

    for (depth, count) in [(1, 2), (2, 4), (4, 16), (8, 17), (8, 25), (8, 256)] {
        let rgb: Vec<u8> = (0..count * 3).map(|i| (i * 71 + 11) as u8).collect();
        let alpha: Vec<u8> = (0..count - 1).map(|i| (i * 13) as u8).collect();
        for width in 8usize..=75 {
            let stride = (width * depth).div_ceil(8);
            let mut input = vec![0; stride * 9];
            let mut expected = Vec::new();
            for y in 0..9 {
                for x in 0..width {
                    let index = (x * 13 + y * 7) % count;
                    let bit = x * depth;
                    input[y * stride + bit / 8] |= (index as u8) << (8 - depth - bit % 8);
                    expected.extend_from_slice(&rgb[3 * index..3 * index + 3]);
                    expected.push(alpha.get(index).copied().unwrap_or(255));
                }
            }
            let opaque = oracle(&mut expected);
            let actual = indexed_png(&input, width, depth, &rgb, &alpha);
            if native_png_rows() {
                assert_eq!(actual, Some((expected, opaque)));
            } else {
                assert!(actual.is_none());
            }
        }
    }
    for position in [0, 7, 8] {
        let mut input = [0; 9];
        input[position] = 17;
        assert!(indexed_png(&input, 9, 8, &[0; 51], &[]).is_none());
    }
    assert!(indexed_png(&[0; 8], 8, 8, &[0; 4], &[]).is_none());
    assert!(indexed_png(&[0; 8], 8, 8, &[0; 3], &[0, 255]).is_none());
    assert!(indexed_png(&[0; 8], 8, 3, &[0; 3], &[]).is_none());
    assert!(indexed_png(&[0; 7], 8, 8, &[0; 3], &[]).is_none());
    assert!(indexed_png(&[0; 7], usize::MAX, 8, &[0; 3], &[]).is_none());
    if native_png_rows() {
        let colors = [0, 1, 2, 3, 4, 5];
        let (_, opaque) = indexed_png(&[255], 8, 1, &colors, &[0]).unwrap();
        assert!(opaque);
    }
}

#[test]
fn png_filters_restore_rows_in_place() {
    use ignite_render::convert::{finish_png_rows, native_png_rows};

    fn predict(tag: u8, left: u8, top: u8, corner: u8) -> u8 {
        let (a, b, c) = (i32::from(left), i32::from(top), i32::from(corner));
        match tag {
            0 => 0,
            1 => left,
            2 => top,
            3 => ((a + b) / 2) as u8,
            4 => {
                let p = a + b - c;
                let (da, db, dc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                if da <= db && da <= dc {
                    left
                } else if db <= dc {
                    top
                } else {
                    corner
                }
            }
            _ => unreachable!(),
        }
    }

    for width in (1..=35).chain([63, 64, 65, 513]) {
        let stride = width * 4;
        for first in 0..5 {
            let mut rows = Vec::new();
            let mut expected: Vec<u8> = Vec::new();
            for y in 0..40 {
                let tag = ((first + y) % 5) as u8;
                rows.push(tag);
                for x in 0..stride {
                    let i = expected.len();
                    let left = if x >= 4 { expected[i - 4] } else { 0 };
                    let top = if y > 0 { expected[i - stride] } else { 0 };
                    let corner = if x >= 4 && y > 0 {
                        expected[i - stride - 4]
                    } else {
                        0
                    };
                    let value = if y % 3 == 1 {
                        top
                    } else {
                        (i * 73 + i / 11) as u8
                    };
                    rows.push(value.wrapping_sub(predict(tag, left, top, corner)));
                    expected.push(value);
                }
            }
            let original = rows.clone();
            let address = rows.as_ptr();
            assert_eq!(finish_png_rows(&mut rows, stride), native_png_rows());
            assert_eq!(rows.as_ptr(), address);
            if native_png_rows() {
                assert_eq!(rows, expected);
            } else {
                assert_eq!(rows, original);
            }
        }
    }
    for (mut input, stride) in [
        (vec![], 4),
        (vec![0; 4], 4),
        (vec![0; 6], 5),
        (vec![0; 5], usize::MAX),
        (vec![0; 1], 0),
        (vec![1, 2, 3, 4, 5, 9, 0, 0, 0, 0], 4),
    ] {
        let saved = input.clone();
        assert!(!finish_png_rows(&mut input, stride));
        assert_eq!(input, saved);
    }
}

#[test]
fn svg_fill_and_opacity_cover_every_boundary() {
    use ignite_render::convert::{solid_svg, svg_opaque};
    let enabled = ignite_native::pixels::available() && !ignite_render::reference();
    let color = [1, 119, 213, 255];
    for width in 1..=137u32 {
        let expected = color.repeat(width as usize * 3);
        let filled = solid_svg(width, 3, color);
        if !enabled || expected.len() < 32 {
            assert!(filled.is_none());
            assert!(!svg_opaque(&expected));
            continue;
        }
        let mut data = filled.unwrap();
        assert_eq!(data, expected);
        assert!(svg_opaque(&data));
        for i in (3..data.len()).step_by(4) {
            data[i] = 254;
            assert!(!svg_opaque(&data));
            data[i] = 255;
        }
    }
    assert!(!svg_opaque(&[255; 33]));
    assert!(solid_svg(u32::MAX, u32::MAX, color).is_none());
    assert!(solid_svg(0, 100, color).is_none());
    assert!(solid_svg(128, 128, [0; 4]).is_none());
}

#[test]
fn all_channel_and_alpha_pairs() {
    let mut input = Vec::new();
    for a in 0..=255u8 {
        for c in 0..=255u8 {
            input.extend([c, 255 - c, c.wrapping_mul(77), a]);
        }
    }
    let original = input.clone();
    let mut expected = input.clone();
    assert!(!oracle(&mut expected));
    assert!(!premultiply_rgba8(&mut input, oracle));
    assert_eq!(input, expected);
    for swap in [false, true] {
        let scalar = |bytes: &mut [u8]| {
            oracle(bytes);
            for p in bytes.as_chunks_mut::<4>().0 {
                if swap {
                    p.swap(0, 2);
                }
                p[3] = 255;
            }
        };
        let mut actual = original.clone();
        actual.extend([15, 25, 35, 110]);
        let mut target = actual.clone();
        scalar(&mut target);
        transform(&mut actual, Transform::OverBlack { swap }, scalar);
        assert_eq!(actual, target);
    }
    let mut fused = original;
    transform(&mut fused, Transform::SwapPremultiply, |tail| {
        oracle(tail);
        for pixel in tail.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    });
    for pixel in expected.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    assert_eq!(fused, expected);
}

#[test]
fn every_tail_and_offset_with_opaque_and_translucent_blocks() {
    for count in 0..=81 {
        for offset in 0..32 {
            for variant in 0..4 {
                let mut buf = vec![0xa5; offset + 4 * count + 32];
                let range = offset..offset + 4 * count;
                let pixels = buf[range.clone()].as_chunks_mut::<4>().0;
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    let a = match variant {
                        0 => 255,
                        1 if i == 0 => 0,
                        2 if i + 1 == count => 127,
                        3 => (i * 43) as u8,
                        _ => 255,
                    };
                    pixel.copy_from_slice(&[255, i as u8, 45, a]);
                }
                let mut expected = buf.clone();
                let opacity = oracle(&mut expected[range.clone()]);
                assert_eq!(premultiply_rgba8(&mut buf[range], oracle), opacity);
                assert_eq!(buf, expected);
            }
        }
    }
}

#[test]
fn dispatch_and_tail_contract() {
    let mut data = [127; 132];
    let mut seen = 0;
    let opaque = premultiply_rgba8(&mut data, |tail| {
        seen = tail.len();
        oracle(tail)
    });
    assert!(!opaque);
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    assert_eq!(
        seen,
        if cfg!(ignite_blood) {
            0
        } else if native {
            4
        } else {
            132
        }
    );
    assert_eq!(&data[128..], &[63, 63, 63, 127]);
    let mut invalid = [123; 129];
    premultiply_rgba8(&mut invalid, |all| {
        assert_eq!(all, &[123; 129]);
        false
    });
}

#[cfg(ignite_blood)]
#[test]
fn blood_handles_short_images_and_vector_tails() {
    use ignite_render::convert::swap_red_blue;
    for count in 0..=48 {
        let mut data = [27, 68, 241, 255].repeat(count);
        if count > 0 {
            data[count * 4 - 1] = 121;
        }
        let mut expected = data.clone();
        assert_eq!(
            premultiply_rgba8(&mut data, |_| panic!("unexpected scalar premultiply")),
            oracle(&mut expected)
        );
        assert_eq!(data, expected);
        swap_red_blue(&mut data, |_| panic!("unexpected scalar swap"));
        for pixel in expected.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        assert_eq!(data, expected);
    }
    let mut invalid = [101; 131];
    swap_red_blue(&mut invalid, |bytes| {
        assert_eq!(bytes, &[101; 131]);
        bytes[0] = 0;
    });
    assert_eq!(invalid[0], 0);
}

#[test]
fn rectangle_fallback_never_writes_partial_rows() {
    use ignite_render::convert::copy_rect;
    let src = [0; 256];
    let mut dst = [37; 256];
    for (row, rows, a, b) in [
        (31, 4, 32, 32),
        (129, 4, 129, 129),
        (32, 3, 32, 32),
        (32, 4, 31, 32),
        (32, 4, 32, 31),
        (64, 4, 64, 65),
        (64, 4, 65, 64),
        (32, usize::MAX, 32, 32),
        (32, 4, 32, usize::MAX),
    ] {
        assert!(!copy_rect(&src, &mut dst, row, rows, a, b));
        assert_eq!(dst, [37; 256]);
    }
}

#[test]
fn half_size_samples_odd_rows_and_columns() {
    use ignite_render::convert::half_rgba;
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for width in 1..100u32 {
        let w = width as usize;
        let input: Vec<_> = (0..w * 48 + 5).map(|n| (n * 47 + n / 31) as u8).collect();
        let src = &input[5..];
        let scaled = half_rgba(src, width, 3);
        if !native || width < 8 {
            assert!(scaled.is_none());
            continue;
        }
        for (i, px) in scaled.unwrap().as_chunks::<4>().0.iter().enumerate() {
            let offset = ((2 * (i / w) + 1) * 2 * w + 2 * (i % w) + 1) * 4;
            assert_eq!(px, &src[offset..offset + 4]);
        }
    }
    assert!(half_rgba(&[0; 127], 8, 1).is_none());
    assert!(half_rgba(&[], u32::MAX, u32::MAX).is_none());
}

#[test]
fn native_swap_and_double_are_byte_exact() {
    use ignite_render::convert::{double_rgba, swap_red_blue};
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for width in 1..100u32 {
        let len = (width * 4 * 3) as usize;
        let data: Vec<_> = (0..len + 17).map(|n| (n * 29) as u8).collect();
        let mut changed = data.clone();
        let mut expected = data.clone();
        let scalar = |bytes: &mut [u8]| {
            for pixel in bytes.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        };
        scalar(&mut expected[9..9 + len]);
        swap_red_blue(&mut changed[9..9 + len], scalar);
        assert_eq!(expected, changed);
        let src = &data[9..9 + len];
        let scaled = double_rgba(src, width, 3);
        if !native || width < 8 {
            assert!(scaled.is_none());
            continue;
        }
        let result = scaled.unwrap();
        for (index, pixel) in result.as_chunks::<4>().0.iter().enumerate() {
            let w = width as usize;
            let source = (index / (4 * w) * w + index % (2 * w) / 2) * 4;
            assert_eq!(pixel, &src[source..source + 4]);
        }
    }
    assert!(double_rgba(&[0; 31], 8, 1).is_none());
    assert!(double_rgba(&[], u32::MAX, u32::MAX).is_none());
    assert!(!ignite_native::pixels::duplicate(&[[0; 32]], &mut []));
}

#[test]
fn rgb_expansion_matches_every_channel_and_tail() {
    let expand_rgb = |src: &[u8]| expand(Decoded::Rgb8(src));
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    let data: Vec<_> = (0..200_000).map(|i| (i * 73) as u8).collect();
    for offset in 0..32 {
        for count in (0..=300).chain([2047, 2048, 2049, 65535, 65536, 65552]) {
            let rgb = &data[offset..offset + count * 3];
            let output = expand_rgb(rgb);
            if !native || count == 0 || (count < 64 && !cfg!(ignite_blood)) {
                assert!(output.is_none());
                continue;
            }
            let mut expected = Vec::new();
            for pixel in rgb.as_chunks::<3>().0 {
                expected.extend_from_slice(pixel);
                expected.push(255);
            }
            assert_eq!(output.unwrap(), expected);
        }
    }
    assert!(expand_rgb(&data[..193]).is_none());
    assert!(expand_rgb(&data[..194]).is_none());
}

#[test]
fn canvas_transforms_preserve_guard_bytes_and_tails() {
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    let data: Vec<_> = (0..640).map(|i| (i * 73) as u8).collect();
    for op in [
        Transform::Opaque { swap: false },
        Transform::Opaque { swap: true },
        Transform::SwapPremultiply,
    ] {
        let scalar = |bytes: &mut [u8]| {
            if matches!(op, Transform::SwapPremultiply) {
                oracle(bytes);
            }
            for pixel in bytes.as_chunks_mut::<4>().0 {
                if !matches!(op, Transform::Opaque { swap: false }) {
                    pixel.swap(0, 2);
                }
                if matches!(op, Transform::Opaque { .. }) {
                    pixel[3] = 255;
                }
            }
        };
        for offset in 0..32 {
            for len in (0..=512).step_by(4) {
                let range = offset..offset + len;
                let mut expected = data.clone();
                let mut actual = data.clone();
                scalar(&mut expected[range.clone()]);
                transform(&mut actual[range], op, |tail| {
                    let dispatched = native && len >= 128;
                    assert_eq!(tail.len(), if dispatched { len % 32 } else { len });
                    scalar(tail);
                });
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn all_sixteen_bit_values_and_decoded_layouts() {
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    let words: Vec<_> = (0..=u16::MAX).map(|i| i.wrapping_mul(523)).collect();
    let narrow = |&x: &u16| ((u32::from(x) + 128) / 257) as u8;
    let bytes: Vec<_> = words.iter().map(narrow).collect();
    for n in (1..=80).chain([words.len() / 4]) {
        let check = |source, channels| {
            let output = expand(source);
            if !native || (n < 64 && !cfg!(ignite_blood)) {
                assert!(output.is_none());
                return;
            }
            let output = output.unwrap();
            assert_eq!(output.len(), n * 4);
            for (i, pixel) in output.as_chunks::<4>().0.iter().enumerate() {
                let j = i * channels;
                let x = bytes[j];
                let expected = match channels {
                    1 => [x, x, x, 255],
                    2 => [x, x, x, bytes[j + 1]],
                    3 => [x, bytes[j + 1], bytes[j + 2], 255],
                    _ => [x, bytes[j + 1], bytes[j + 2], bytes[j + 3]],
                };
                assert_eq!(pixel, &expected);
            }
        };
        check(Decoded::L8(&bytes[..n]), 1);
        check(Decoded::La8(&bytes[..n * 2]), 2);
        check(Decoded::L16(&words[..n]), 1);
        check(Decoded::La16(&words[..n * 2]), 2);
        check(Decoded::Rgb16(&words[..n * 3]), 3);
        check(Decoded::Rgba16(&words[..n * 4]), 4);
    }
    assert!(expand(Decoded::La8(&bytes[..129])).is_none());
    assert!(expand(Decoded::La16(&words[..129])).is_none());
    assert!(expand(Decoded::Rgb16(&words[..193])).is_none());
    assert!(expand(Decoded::Rgba16(&words[..259])).is_none());
}

#[test]
fn fused_luma_matches_expansion_then_scalar_premultiply() {
    use ignite_render::convert::decode_luma;
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    let mut la = Vec::new();
    let mut words = Vec::new();
    let mut expected = Vec::new();
    for alpha in 0..=255u8 {
        for value in 0..=255u8 {
            la.extend([value, alpha]);
            words.extend([u16::from(value) * 257, u16::from(alpha) * 257]);
            expected.extend([value, value, value, alpha]);
        }
    }
    assert!(!oracle(&mut expected));
    for input in [Decoded::La8(&la), Decoded::La16(&words)] {
        let result = decode_luma(input);
        assert_eq!(result.is_some(), native);
        if let Some((rgba, opaque)) = result {
            assert!(!opaque);
            assert_eq!(rgba, expected);
        }
    }
    assert!(decode_luma(Decoded::La8(&la[..129])).is_none());
    assert!(decode_luma(Decoded::La16(&words[..127])).is_none());
    assert!(decode_luma(Decoded::Rgb8(&la)).is_none());
}

#[test]
fn fused_luma_rounding_and_unaligned_tails() {
    use ignite_render::convert::decode_luma;
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for n in 64..96 {
        for offset in 0..16 {
            for transparent in [Some(0), Some(n - 1), None] {
                let mut data = vec![0u16; offset];
                let mut expected = Vec::new();
                for i in 0..n {
                    let v = (i * 7919 + offset) as u16;
                    let a = if transparent == Some(i) { 65406 } else { 65407 };
                    data.extend([v, a]);
                    let gray = ((u32::from(v) + 128) / 257) as u8;
                    expected.extend([gray, gray, gray, ((u32::from(a) + 128) / 257) as u8]);
                }
                let la: Vec<_> = data
                    .iter()
                    .map(|&v| ((u32::from(v) + 128) / 257) as u8)
                    .collect();
                let opaque = oracle(&mut expected);
                assert_eq!(opaque, transparent.is_none());
                for input in [Decoded::La8(&la[offset..]), Decoded::La16(&data[offset..])] {
                    let result = decode_luma(input);
                    assert_eq!(result.is_some(), native);
                    if let Some((pixels, flag)) = result {
                        assert_eq!(pixels, expected);
                        assert_eq!(flag, opaque);
                    }
                }
            }
        }
    }
}

#[test]
fn rgba_decode_and_append_match_two_pass_conversion() {
    use ignite_render::convert::{append_rgba8, decode_rgba16};
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for n in 32..=80 {
        for alpha in [0, 65406, 65407, 65535] {
            let mut words = vec![0u16; 3];
            for i in 0..n {
                let v = (i * 7907) as u16;
                words.extend([v, !v, v.rotate_left(3), alpha]);
            }
            let src: Vec<_> = words[3..]
                .iter()
                .map(|&v| ((u32::from(v) + 128) / 257) as u8)
                .collect();
            let mut expected = src.clone();
            let opaque = oracle(&mut expected);
            let result = decode_rgba16(&words[3..]);
            assert_eq!(result.is_some(), native);
            if let Some((out, flag)) = result {
                assert_eq!(out, expected);
                assert_eq!(flag, opaque);
            }
            let mut dst = vec![91; 19];
            assert_eq!(append_rgba8(&src, &mut dst), native.then_some(opaque));
            assert_eq!(&dst[..19], &[91; 19]);
            if native {
                assert_eq!(&dst[19..], expected);
            } else {
                assert_eq!(dst.len(), 19);
            }
        }
    }
    let mut dst = vec![1, 2, 3];
    assert_eq!(append_rgba8(&[0; 129], &mut dst), None);
    assert_eq!(dst, [1, 2, 3]);
    assert!(decode_rgba16(&[0; 127]).is_none());
}

#[test]
fn vertical_readback_preserves_middle_row_and_guards() {
    use ignite_render::convert::flip_rgba8;
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for width in 8..=65 {
        for height in 2..=9 {
            let len = width * height * 4;
            let mut data: Vec<_> = (0..len + 7).map(|i| (i * 73) as u8).collect();
            let mut expected = data.clone();
            if native {
                let rows = data[3..3 + len].chunks_exact(width * 4).rev();
                for (a, b) in expected[3..3 + len].chunks_exact_mut(width * 4).zip(rows) {
                    a.copy_from_slice(b);
                }
            }
            let ok = flip_rgba8(&mut data[3..3 + len], width as u32, height as u32);
            assert_eq!(ok, native);
            assert_eq!(data, expected);
        }
    }
    assert!(!flip_rgba8(&mut [0; 64], u32::MAX, u32::MAX));
    assert!(!flip_rgba8(&mut [0; 60], 8, 2));
}

#[test]
fn unpremultiply_all_channel_alpha_pairs_and_tails() {
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    for swap in [false, true] {
        for opaque in [false, true] {
            let scalar = |bytes: &mut [u8]| {
                for p in bytes.as_chunks_mut::<4>().0 {
                    let a = u32::from(p[3]);
                    for c in &mut p[..3] {
                        let scaled = u32::from(*c) * 255 + a / 2;
                        if let Some(value) = scaled.checked_div(a) {
                            *c = value as u8;
                        }
                    }
                    if swap {
                        p.swap(0, 2);
                    }
                    if opaque {
                        p[3] = 255;
                    }
                }
            };
            let mut data = vec![91; 3];
            for a in 0..=u8::MAX {
                for c in 0..=u8::MAX {
                    data.extend([c, !c, c.rotate_left(3), a]);
                }
            }
            data.extend([19; 29]);
            let end = data.len() - 1;
            let mut expected = data.clone();
            scalar(&mut expected[3..end]);
            let op = Transform::Unmultiply { swap, opaque };
            transform(&mut data[3..end], op, |tail| {
                if native {
                    assert_eq!(tail.len(), 28);
                }
                scalar(tail);
            });
            assert_eq!(data, expected);
        }
    }
}

#[test]
fn packed_rows_validate_layout_and_preserve_edges() {
    use ignite_render::convert::pack_rows;
    let native = ignite_native::pixels::available() && !ignite_render::reference();
    let source: Vec<_> = (0..4096).map(|i| (i * 37) as u8).collect();
    for width in 32..=256 {
        let stride = width + 23;
        let pixels = &source[3..3 + stride * 6 + width];
        let output = pack_rows(pixels, width, 7, stride);
        assert_eq!(output.is_some(), native);
        if let Some(bytes) = output {
            for (i, row) in bytes.chunks_exact(width).enumerate() {
                assert_eq!(row, &pixels[i * stride..][..width]);
            }
            assert_eq!(bytes.len(), width * 7);
        }
        assert!(pack_rows(&pixels[1..], width, 7, stride).is_none());
    }
    assert!(pack_rows(&source, 32, 4, 31).is_none());
    assert!(pack_rows(&source, 128, usize::MAX, 256).is_none());
    assert!(pack_rows(&source, 128, 4, usize::MAX).is_none());
}

#[cfg(ignite_blood)]
#[test]
fn container_routes_and_vector_coverage_reach_blood() {
    use ignite_render::convert::{png_route, svg_coverage, Png};
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x08\0\0\0\x08\x08\x06\0\0\0....\0\0\0\0IDAT....\0\0\0\0IEND....".to_vec();
    // Probe only. These placeholder CRCs must never substitute for decoder validation.
    assert!(matches!(png_route(&png), Ok(Png::Rgba(264))));
    png[25] = 2;
    assert!(matches!(png_route(&png), Ok(Png::Rgb)));
    png[25] = 3;
    assert!(matches!(png_route(&png), Ok(Png::Indexed)));
    png[28] = 1;
    assert!(matches!(png_route(&png), Err("png.interlaced")));
    assert!(matches!(png_route(&png[..24]), Err("png.format")));
    let mut path = [1., 32., 16., 0., 0., 32., 0., 32., 16., 0., 16.];
    assert!(svg_coverage(path, 203, 7));
    path[7] = 31.5;
    assert!(!svg_coverage(path, 203, 7));
}

#[cfg(ignite_blood)]
#[test]
fn blood_decodes_single_pixels_without_a_vector_block() {
    use ignite_native::pixels::{append_rgba8, decode_luma, decode_rgba16};
    let (la, opaque) = decode_luma(Decoded::La8(&[255, 128])).unwrap();
    assert_eq!(la, [128, 128, 128, 128]);
    assert!(!opaque);
    let (rgba, opaque) = decode_rgba16(&[65535, 0, 257, 65535]).unwrap();
    assert_eq!(rgba, [255, 0, 1, 255]);
    assert!(opaque);
    let mut data = vec![99];
    assert_eq!(append_rgba8(&[255, 0, 0, 64], &mut data), Some(false));
    assert_eq!(data, [99, 64, 0, 0, 64]);
    for bad in [&[][..], &[255, 0, 0]] {
        assert_eq!(append_rgba8(bad, &mut data), None);
        assert_eq!(data, [99, 64, 0, 0, 64]);
    }
}
