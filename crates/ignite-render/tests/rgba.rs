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
    let avx2 = ignite_native::avx2_available() && !ignite_render::reference();
    assert_eq!(seen, if avx2 { 4 } else { 132 });
    assert_eq!(&data[128..], &[63, 63, 63, 127]);
    let mut invalid = [123; 129];
    premultiply_rgba8(&mut invalid, |all| {
        assert_eq!(all, &[123; 129]);
        false
    });
}
