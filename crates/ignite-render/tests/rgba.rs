// SPDX-License-Identifier: MPL-2.0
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
fn all_channel_and_alpha_pairs() {
    let mut input = Vec::new();
    for a in 0..=255u8 {
        for c in 0..=255u8 {
            input.extend([c, 255 - c, c.wrapping_mul(77), a]);
        }
    }
    let mut expected = input.clone();
    assert!(!oracle(&mut expected));
    assert!(!premultiply_rgba8(&mut input, oracle));
    assert_eq!(input, expected);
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
    let native = ignite_native::pixels::supported() && !ignite_render::reference();
    assert_eq!(seen, if native { 4 } else { 132 });
    assert_eq!(&data[128..], &[63, 63, 63, 127]);
    let mut invalid = [123; 129];
    premultiply_rgba8(&mut invalid, |all| {
        assert_eq!(all, &[123; 129]);
        false
    });
}

#[test]
fn native_swap_and_double_are_byte_exact() {
    use ignite_render::convert::{double_rgba, swap_red_blue};
    let native = ignite_native::pixels::supported() && !ignite_render::reference();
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
    use ignite_render::convert::expand_rgb;
    let native = ignite_native::pixels::supported() && !ignite_render::reference();
    let data: Vec<_> = (0..1024).map(|i| (i * 73) as u8).collect();
    for offset in 0..32 {
        for count in 0..=300 {
            let rgb = &data[offset..offset + count * 3];
            let output = expand_rgb(rgb);
            if !native || count < 64 {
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
