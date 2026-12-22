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
        assert!(matches!(
            selected_backend(),
            Backend::Assembly | Backend::Avx2
        ));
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
    use ignite_native::{avx512_available, prefix_avx512};
    let a: Vec<u8> = (0..513).map(|i| (i % 251) as u8).collect();
    for size in [
        0, 1, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257, 513,
    ] {
        let data = &a[..size];
        let mut b = data.to_vec();
        assert_eq!(prefix_avx2(data, &b), avx2_available().then_some(size));
        assert_eq!(prefix_avx512(data, &b), avx512_available().then_some(size));
        for i in 0..size {
            b[i] ^= 1;
            assert_eq!(prefix_rust(data, &b), i);
            assert_eq!(prefix_avx2(data, &b), avx2_available().then_some(i));
            assert_eq!(prefix_avx512(data, &b), avx512_available().then_some(i));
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
fn avx512_remains_experimental() {
    use ignite_native::{avx512_available, count_backend_for_len, prefix_avx512};
    assert_eq!(Backend::Avx512.available(), avx512_available());
    assert_ne!(selected_backend(), Backend::Avx512);
    assert_ne!(count_backend_for_len(1_048_576), Backend::Avx512);
    assert_eq!(
        prefix_avx512(&[0; 129], &[0; 65]),
        avx512_available().then_some(65)
    );
}

fn compare_utf16() {
    use ignite_native::utf16_len_with;
    for (name, seed) in [("ascii", "abcdef"), ("mixed", "aé漢😀")] {
        for repeats in [64, 4096, 65_536] {
            let text = seed.repeat(repeats);
            let expected = text.encode_utf16().count();
            let backends = [Backend::Rust, Backend::Avx2, Backend::Avx512];
            let mut samples = [Vec::new(), Vec::new(), Vec::new()];
            let iterations = (8_388_608 / text.len()).max(32);
            for trial in 0..7 {
                for offset in 0..backends.len() {
                    let i = (trial + offset) % backends.len();
                    let backend = backends[i];
                    let Some(result) = utf16_len_with(backend, &text) else {
                        continue;
                    };
                    assert_eq!(result, expected);
                    let start = Instant::now();
                    for _ in 0..iterations {
                        let result = black_box(utf16_len_with(backend, black_box(&text)));
                        assert_eq!(result, Some(expected));
                    }
                    samples[i].push(start.elapsed().as_nanos() as f64 / iterations as f64);
                }
            }
            for (backend, sample) in backends.into_iter().zip(&mut samples) {
                if sample.is_empty() {
                    continue;
                }
                sample.sort_by(f64::total_cmp);
                println!(
                    "utf16 {backend:?} {name} bytes={} median_ns={:.2}",
                    text.len(),
                    sample[sample.len() / 2]
                );
            }
        }
    }
}
