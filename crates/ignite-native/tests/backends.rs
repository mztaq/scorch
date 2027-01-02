// SPDX-License-Identifier: MPL-2.0
use ignite_native::{count_byte, count_with, selected_backend, Backend};

fn compare(data: &[u8], needle: u8) {
    let expected = data.iter().filter(|&&byte| byte == needle).count();
    #[cfg(ignite_blood)]
    assert_eq!(
        ignite_native::portable::reference_count(data, needle),
        expected
    );
    assert_eq!(count_byte(data, needle), expected);
    for backend in [
        Backend::Rust,
        Backend::Blood,
        Backend::Assembly,
        Backend::Avx2,
        Backend::Avx512,
        Backend::Neon,
    ] {
        assert_eq!(
            count_with(backend, data, needle),
            backend.available().then_some(expected)
        );
    }
}

#[test]
fn boundaries_and_all_needles() {
    let mut state = 0x1234_5678u32;
    let data: Vec<u8> = (0..8192)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    for length in [0, 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 257, 4097] {
        for offset in 0..32 {
            for needle in 0..=255 {
                compare(&data[offset..offset + length], needle);
            }
        }
    }
}

#[test]
fn repeated_values_and_lane_boundaries() {
    for needle in 0..=255u8 {
        compare(&[needle; 257], needle);
        compare(&[needle.wrapping_add(1); 257], needle);
        compare(&[needle, needle.wrapping_add(1)].repeat(33), needle);
    }
}

#[test]
fn selected_backend_is_available() {
    assert!(selected_backend().available());
    if std::env::var_os("IGNITE_EXPECT_ASM").is_some() {
        if cfg!(target_arch = "aarch64") {
            assert_eq!(selected_backend(), Backend::Neon);
        } else {
            assert!(matches!(
                selected_backend(),
                Backend::Assembly | Backend::Avx2
            ));
        }
        assert!(ignite_native::prefix_is_native());
    }
    if std::env::var_os("IGNITE_EXPECT_BLOOD").is_some() {
        assert_eq!(selected_backend(), Backend::Blood);
    }
}

#[test]
fn length_policy_uses_supported_backends() {
    use ignite_native::{avx2_available, count_backend_for_len};
    for size in [0, 16, 63, 64, 65, 4096] {
        assert!(count_backend_for_len(size).available());
    }
    if avx2_available() {
        assert_eq!(count_backend_for_len(63), Backend::Assembly);
        assert_eq!(count_backend_for_len(64), Backend::Avx2);
    } else {
        assert_ne!(selected_backend(), Backend::Avx2);
    }
}

#[test]
fn avx2_bulk_counts_and_prefix_masks() {
    use ignite_native::{avx2_available, prefix_asm, prefix_avx2, prefix_rust};
    use ignite_native::{avx512_available, neon_available, prefix_avx512, prefix_neon};
    let a: Vec<u8> = (0..513).map(|i| (i % 251) as u8).collect();
    for size in [
        0, 1, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257, 513,
    ] {
        let data = &a[..size];
        let mut b = data.to_vec();
        assert_eq!(prefix_avx2(data, &b), avx2_available().then_some(size));
        assert_eq!(prefix_avx512(data, &b), avx512_available().then_some(size));
        assert_eq!(prefix_neon(data, &b), neon_available().then_some(size));
        for i in 0..size {
            b[i] ^= 1;
            #[cfg(ignite_blood)]
            assert_eq!(ignite_native::portable::reference_prefix(data, &b), i);
            assert_eq!(prefix_rust(data, &b), i);
            assert_eq!(prefix_avx2(data, &b), avx2_available().then_some(i));
            assert_eq!(prefix_avx512(data, &b), avx512_available().then_some(i));
            assert_eq!(prefix_neon(data, &b), neon_available().then_some(i));
            if let Some(n) = prefix_asm(data, &b) {
                assert_eq!(n, i);
            }
            b[i] ^= 1;
        }
        compare(&vec![255; size], 255);
        compare(&vec![0; size], 255);
    }
}

#[test]
fn avx512_large_count_policy() {
    use ignite_native::{avx512_available, count_backend_for_len, prefix_avx512};
    assert_eq!(Backend::Avx512.available(), avx512_available());
    assert_ne!(selected_backend(), Backend::Avx512);
    assert_ne!(count_backend_for_len(4095), Backend::Avx512);
    for size in [4096, 4097, 1_048_576] {
        let expected = if avx512_available() {
            Backend::Avx512
        } else {
            selected_backend()
        };
        assert_eq!(count_backend_for_len(size), expected);
    }
    assert_eq!(
        prefix_avx512(&[0; 129], &[0; 65]),
        avx512_available().then_some(65)
    );
}

#[test]
fn utf16_lengths_match_standard_library() {
    use ignite_native::{utf16_len_accelerated, utf16_len_with};
    for seed in ["a", "é", "漢", "𐐷", "aé漢😀\0\n", "বাংলা", "العربية"] {
        for n in 0..=257 {
            let text = seed.repeat(n);
            let expected = text.encode_utf16().count();
            #[cfg(ignite_blood)]
            assert_eq!(ignite_native::portable::reference_utf16(&text), expected);
            assert_eq!(utf16_len_with(Backend::Rust, &text), Some(expected));
            for backend in [
                Backend::Avx2,
                Backend::Avx512,
                Backend::Neon,
                Backend::Blood,
            ] {
                if let Some(actual) = utf16_len_with(backend, &text) {
                    assert_eq!(actual, expected);
                }
            }
            assert_eq!(
                utf16_len_with(Backend::Neon, &text),
                Backend::Neon.available().then_some(expected)
            );
            if let Some(actual) = utf16_len_accelerated(&text) {
                assert_eq!(actual, expected);
            }
        }
    }
    for text in ["", "short", "é界😀"] {
        let blood = cfg!(ignite_blood)
            && std::env::var_os("SCORCH_BENCH_TEXT_BACKEND").as_deref()
                != Some(std::ffi::OsStr::new("scalar"));
        assert_eq!(
            utf16_len_accelerated(text),
            blood.then(|| text.encode_utf16().count())
        );
    }
}

#[test]
fn portable_palette_matches_each_alpha_and_channel() {
    use ignite_native::portable::prepare_palette;
    let rgb: Vec<_> = (0..=255u8)
        .flat_map(|c| [c, 255 - c, c.rotate_left(3)])
        .collect();
    let mut palette = [0u32; 256];
    for a in 0..=255u8 {
        assert_eq!(prepare_palette(&rgb, &[a; 256], &mut palette), a == 255);
        for (pixel, color) in palette.iter().zip(rgb.as_chunks::<3>().0) {
            let scale = |n: u8| ((u32::from(n) * u32::from(a) + 127) / 255) as u8;
            assert_eq!(
                pixel.to_le_bytes(),
                [scale(color[0]), scale(color[1]), scale(color[2]), a]
            );
        }
    }
    assert!(!prepare_palette(&rgb, &[0], &mut palette));
    assert_eq!(palette[0], 0);
    assert_eq!(palette[1].to_le_bytes(), [1, 254, 8, 255]);
}

#[cfg(ignite_blood)]
#[test]
fn blood_dispatch_and_thread_lifetime() {
    use ignite_native::{histogram_backend, portable, utf16_len_with};
    assert!(Backend::Blood.available());
    if !cfg!(any(ignite_native_x86, ignite_native_neon)) {
        assert_eq!(selected_backend(), Backend::Blood);
        assert_eq!(histogram_backend(), Backend::Blood);
    }
    std::thread::scope(|scope| {
        for lane in 0..16 {
            scope.spawn(move || {
                let text = "a🙂漢".repeat(64 + lane);
                for _ in 0..100 {
                    assert_eq!(
                        utf16_len_with(Backend::Blood, &text),
                        Some(text.encode_utf16().count())
                    );
                    assert_eq!(
                        count_with(Backend::Blood, text.as_bytes(), b'a'),
                        Some(64 + lane)
                    );
                    assert_eq!(
                        portable::render_workers(usize::MAX, lane),
                        lane.saturating_sub(1).max(1)
                    );
                    assert_eq!(portable::frame_delay(u64::MAX - 1, u64::MAX), u64::MAX / 4);
                }
            });
        }
    });
}

#[cfg(ignite_blood)]
#[test]
fn short_text_uses_blood_and_preserves_complex_fallbacks() {
    use ignite_native::scan::{ascii_css, glyph_run};
    use std::mem::MaybeUninit;
    let mut slots = [MaybeUninit::uninit(); 31];
    let words = [0x8001_0042; 31];
    for n in 1..=31 {
        assert_eq!(
            glyph_run(&words[..n], &mut slots, -60, 0.0),
            Some((n as i32 - 60, 1))
        );
    }
    assert_eq!(glyph_run(&[0], &mut slots, 0, 0.0), None);
    assert_eq!(glyph_run(&[], &mut slots, 0, 0.0), None);
    assert_eq!(ascii_css(b"a{}"), Some("a{}"));
    assert_eq!(ascii_css(b"@ChArSeT"), None);
    assert_eq!(ascii_css(&[0xef, 0xbb, 0xbf]), None);
}
