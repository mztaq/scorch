// SPDX-License-Identifier: MPL-2.0
use ignite_native::{count_byte, count_with, selected_backend, Backend};

fn compare(data: &[u8], needle: u8) {
    let expected = data.iter().filter(|&&byte| byte == needle).count();
    assert_eq!(count_byte(data, needle), expected);
    for backend in [Backend::Rust, Backend::C, Backend::Assembly, Backend::Avx2] {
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
        assert!(matches!(selected_backend(), Backend::Assembly | Backend::Avx2));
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
