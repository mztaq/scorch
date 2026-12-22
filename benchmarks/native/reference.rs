// SPDX-License-Identifier: MPL-2.0
use std::hint::black_box;
use std::io::{self, Read};
use std::time::Instant;

fn count(data: &[u8], needle: u8) -> usize {
    data.iter().filter(|&&byte| byte == needle).count()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("usage: reference NEEDLE OFFSET ITERATIONS".into());
    }
    let needle: u8 = args[1].parse()?;
    let offset: usize = args[2].parse()?;
    let iterations: u64 = args[3].parse()?;
    if !(1..=10_000).contains(&iterations) {
        return Err("invalid iterations".into());
    }
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;
    let data = bytes.get(offset..).ok_or("invalid offset")?;
    let expected = count(data, needle);
    let mut result = 0;
    let start = Instant::now();
    for _ in 0..iterations {
        result = black_box(count(black_box(data), black_box(needle)));
        assert_eq!(result, expected);
    }
    println!(
        "{{\"count\":{},\"elapsed_ns\":{}}}",
        result,
        start.elapsed().as_nanos()
    );
    Ok(())
}
