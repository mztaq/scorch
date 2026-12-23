// SPDX-License-Identifier: MPL-2.0
//! Compare equal work. Timings are diagnostic, never a correctness threshold.
use ignite_render::FrameBatch;
use std::collections::HashMap;
use std::hint::black_box;
use std::time::Instant;

fn measure(mut f: impl FnMut() -> usize) -> u128 {
    let start = Instant::now();
    for _ in 0..50_000 {
        black_box(f());
    }
    start.elapsed().as_nanos()
}

fn main() {
    for (painters, events) in [(1, 1), (1, 16), (2, 16), (8, 32)] {
        let inputs: Vec<_> = (0..events).map(|i| (i % painters, i % 3 == 1)).collect();
        let baseline = || {
            let mut map = HashMap::new();
            for &(key, flag) in black_box(&inputs) {
                *map.entry(key).or_insert(false) |= flag;
            }
            map.iter().filter(|(_, v)| **v).count()
        };
        let optimized = || {
            let mut batch = FrameBatch::default();
            for &(key, flag) in black_box(&inputs) {
                batch.record(key, flag);
            }
            batch.iter().filter(|(_, v)| **v).count()
        };
        assert_eq!(baseline(), optimized());
        for trial in 0..5 {
            let (old, new) = if trial % 2 == 0 {
                (measure(baseline), measure(optimized))
            } else {
                let new = measure(optimized);
                (measure(baseline), new)
            };
            println!(
                "painters={painters} events={events} trial={trial} map_ns={old} batch_ns={new}"
            );
        }
    }
}
