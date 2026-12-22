// SPDX-License-Identifier: MPL-2.0
use ignite_native::{count_with, Backend};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    for size in [16, 64, 4096, 1_048_576] {
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let expected = data.iter().filter(|&&byte| byte == 10).count();
        let iterations = (16_777_216 / size).max(128);
        let mut samples = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let backends = [Backend::Rust, Backend::C, Backend::Assembly, Backend::Avx2];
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
}
