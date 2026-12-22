// SPDX-License-Identifier: MPL-2.0
use ignite_native::{count_byte, count_with, selected_backend, Backend};

fn compare(data: &[u8], needle: u8) {
    let expected = data.iter().filter(|&&byte| byte == needle).count();
    assert_eq!(count_byte(data, needle), expected);
    for backend in [
        Backend::Rust,
        Backend::C,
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
    }
    if std::env::var_os("IGNITE_EXPECT_CPP").is_some() {
        assert!(ignite_native::prefix_is_native());
    }
    if std::env::var_os("IGNITE_EXPECT_C").is_some() {
        assert_eq!(selected_backend(), Backend::C);
    }
    if std::env::var_os("IGNITE_EXPECT_RUST").is_some() {
        assert_eq!(selected_backend(), Backend::Rust);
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
    use ignite_native::{avx2_available, prefix_avx2, prefix_cpp, prefix_rust};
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
            assert_eq!(prefix_rust(data, &b), i);
            assert_eq!(prefix_avx2(data, &b), avx2_available().then_some(i));
            assert_eq!(prefix_avx512(data, &b), avx512_available().then_some(i));
            assert_eq!(prefix_neon(data, &b), neon_available().then_some(i));
            if let Some(n) = prefix_cpp(data, &b) {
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
            assert_eq!(utf16_len_with(Backend::Rust, &text), Some(expected));
            for backend in [Backend::Avx2, Backend::Avx512, Backend::Neon] {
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
    assert_eq!(utf16_len_accelerated("short"), None);
}
