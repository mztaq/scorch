// SPDX-License-Identifier: MPL-2.0
use ignite_native::{
    count_with, prefix_asm, prefix_avx2, prefix_avx512, prefix_neon, prefix_rust, Backend,
};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    println!("AVX-512 available: {}", ignite_native::avx512_available());
    println!("NEON available: {}", ignite_native::neon_available());
    for size in [16, 64, 4096, 1_048_576] {
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        #[cfg(ignite_blood)]
        let expected = ignite_native::portable::reference_count(&data, 10);
        #[cfg(not(ignite_blood))]
        let expected = data.iter().filter(|&&byte| byte == 10).count();
        let iterations = (16_777_216 / size).max(128);
        let mut samples: [Vec<f64>; 6] = std::array::from_fn(|_| Vec::new());
        let backends = [
            Backend::Rust,
            Backend::Blood,
            Backend::Assembly,
            Backend::Avx2,
            Backend::Avx512,
            Backend::Neon,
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
    compare_utf16();
}

type PrefixFn = fn(&[u8], &[u8]) -> Option<usize>;

fn compare_prefix() {
    let implementations: [(&str, PrefixFn); 5] = [
        ("Rust", |a, b| Some(prefix_rust(a, b))),
        ("Assembly", prefix_asm),
        ("Avx2", prefix_avx2),
        ("Avx512", prefix_avx512),
        ("Neon", prefix_neon),
    ];
    for size in [64, 4096, 1_048_576] {
        let a: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        for mismatch in [0, size / 2, size] {
            let mut b = a.clone();
            if mismatch < size {
                b[mismatch] ^= 1;
            }
            #[cfg(ignite_blood)]
            let expected = ignite_native::portable::reference_prefix(&a, &b);
            #[cfg(not(ignite_blood))]
            let expected = mismatch;
            assert_eq!(expected, mismatch);
            let iterations = (8_388_608 / size).max(32);
            let mut samples: [Vec<f64>; 5] = std::array::from_fn(|_| Vec::new());
            for trial in 0..7 {
                for offset in 0..implementations.len() {
                    let i = (trial + offset) % implementations.len();
                    let (_, call) = implementations[i];
                    let Some(value) = call(&a, &b) else {
                        continue;
                    };
                    assert_eq!(value, expected);
                    let start = Instant::now();
                    for _ in 0..iterations {
                        let value = black_box(call(black_box(&a), black_box(&b)));
                        assert_eq!(value, Some(expected));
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

// Mirror the pinned Servo scalar byte-counting algorithm, in addition to
// the standard library reference. Do not conflate the two baselines.
#[inline(never)]
#[cfg(not(ignite_blood))]
fn servo_scalar_utf16(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            0x80..=0xbf => 0,
            0xf0..=0xff => 2,
            _ => 1,
        })
        .sum::<u32>() as usize
}

fn compare_utf16() {
    use ignite_native::utf16_len_with;
    type TextFn = fn(&str) -> Option<usize>;
    let implementations: [(&str, TextFn); 5] = [
        #[cfg(ignite_blood)]
        ("BloodScalar", |s| {
            Some(ignite_native::portable::reference_utf16(s))
        }),
        #[cfg(not(ignite_blood))]
        ("ServoScalar", |s| Some(servo_scalar_utf16(s))),
        ("Rust", |s| utf16_len_with(Backend::Rust, s)),
        ("Avx2", |s| utf16_len_with(Backend::Avx2, s)),
        ("Avx512", |s| utf16_len_with(Backend::Avx512, s)),
        ("Neon", |s| utf16_len_with(Backend::Neon, s)),
    ];
    let cases = [
        ("ascii4k", "abcd".repeat(1024)),
        ("mixed4k", "aé漢😀".repeat(409)),
        ("ascii64k", "abcd".repeat(16384)),
        ("mixed64k", "aé漢😀".repeat(6553)),
        ("ascii-prefix64k", format!("{}😀", "a".repeat(65532))),
    ];
    for (name, text) in cases {
        let expected = text.encode_utf16().count();
        let mut samples: [Vec<f64>; 5] = std::array::from_fn(|_| Vec::new());
        let batch = (8_388_608 / text.len()).max(32);
        for trial in 0..7 {
            for offset in 0..implementations.len() {
                let i = (trial + offset) % implementations.len();
                let (_, call) = implementations[i];
                let Some(result) = call(&text) else {
                    continue;
                };
                assert_eq!(result, expected);
                let start = Instant::now();
                let mut iterations = 0;
                loop {
                    for _ in 0..batch {
                        let result = black_box(call(black_box(&text)));
                        assert_eq!(result, Some(expected));
                    }
                    iterations += batch;
                    if start.elapsed().as_millis() >= 20 {
                        break;
                    }
                }
                samples[i].push(start.elapsed().as_nanos() as f64 / iterations as f64);
            }
        }
        for ((backend, _), sample) in implementations.iter().zip(&mut samples) {
            if sample.is_empty() {
                continue;
            }
            sample.sort_by(f64::total_cmp);
            println!(
                "utf16 {backend} {name} bytes={} median_ns={:.2} samples={sample:?}",
                text.len(),
                sample[sample.len() / 2]
            );
        }
    }
}
