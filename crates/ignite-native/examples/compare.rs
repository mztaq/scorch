// SPDX-License-Identifier: MPL-2.0
use ignite_native::{count_with, prefix_avx2, prefix_avx512, prefix_cpp, prefix_rust, Backend};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    println!("AVX-512 available: {}", ignite_native::avx512_available());
    for size in [16, 64, 4096, 1_048_576] {
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let expected = data.iter().filter(|&&byte| byte == 10).count();
        let iterations = (16_777_216 / size).max(128);
        let mut samples: [Vec<f64>; 5] = std::array::from_fn(|_| Vec::new());
        let backends = [
            Backend::Rust,
            Backend::C,
            Backend::Assembly,
            Backend::Avx2,
            Backend::Avx512,
        ];
        for trial in 0..7 {
            for offset in 0..backends.len() {
                let i = (trial + offset) % backends.len();
                let backend = backends[i];
                if !backend.available() {
                    continue;
                }
                assert_eq!(count_with(backend, &data, 10), Some(expected));
                let start = Instant::now();
                for _ in 0..iterations {
                    let result = black_box(count_with(backend, black_box(&data), black_box(10)));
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
                "{backend:?} bytes={size} median_ns={:.2} samples={sample:?}",
                sample[sample.len() / 2]
            );
        }
    }
    compare_prefix();
}

type PrefixFn = fn(&[u8], &[u8]) -> Option<usize>;

fn compare_prefix() {
    let implementations: [(&str, PrefixFn); 4] = [
        ("Rust", |a, b| Some(prefix_rust(a, b))),
        ("Cpp", prefix_cpp),
        ("Avx2", prefix_avx2),
        ("Avx512", prefix_avx512),
    ];
    for size in [64, 4096, 1_048_576] {
        let a: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        for mismatch in [0, size / 2, size] {
            let mut b = a.clone();
            if mismatch < size {
                b[mismatch] ^= 1;
            }
            let iterations = (8_388_608 / size).max(32);
            let mut samples = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            for trial in 0..7 {
                for offset in 0..implementations.len() {
                    let i = (trial + offset) % implementations.len();
                    let (_, call) = implementations[i];
                    let Some(value) = call(&a, &b) else {
                        continue;
                    };
                    assert_eq!(value, mismatch);
                    let start = Instant::now();
                    for _ in 0..iterations {
                        let value = black_box(call(black_box(&a), black_box(&b)));
                        assert_eq!(value, Some(mismatch));
                    }
                    samples[i].push(start.elapsed().as_nanos() as f64 / iterations as f64);
                }
            }
            for ((name, _), sample) in implementations.iter().zip(&mut samples) {
                if sample.is_empty() {
                    continue;
                }
                sample.sort_by(f64::total_cmp);
                println!(
                    "prefix {name} bytes={size} mismatch={mismatch} median_ns={:.2} samples={sample:?}",
                    sample[sample.len() / 2]
                );
            }
        }
    }
}

#[test]
fn utf16_lengths_match_standard_library() {
    use ignite_native::{utf16_len_accelerated, utf16_len_with};
    for seed in ["a", "é", "漢", "𐐷", "aé漢😀\0\n", "বাংলা", "العربية"] {
        for n in 0..=257 {
            let text = seed.repeat(n);
            let expected = text.encode_utf16().count();
            assert_eq!(utf16_len_with(Backend::Rust, &text), Some(expected));
            for backend in [Backend::Avx2, Backend::Avx512] {
                if let Some(actual) = utf16_len_with(backend, &text) {
                    assert_eq!(actual, expected);
                }
            }
            if let Some(actual) = utf16_len_accelerated(&text) {
                assert_eq!(actual, expected);
            }
        }
    }
    assert_eq!(utf16_len_accelerated("short"), None);
}
