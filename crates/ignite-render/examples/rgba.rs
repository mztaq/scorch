// SPDX-License-Identifier: MPL-2.0
//! Paired in-place RGBA8 timings. Copy the original outside each timed call.
use std::hint::black_box;
use std::time::Instant;

// Same branches and fixed-point rounding as pinned Servo's image decoder.
#[inline(always)]
fn multiply(c: u8, a: u8) -> u8 {
    let n = u32::from(c) * u32::from(a) + 128;
    ((n + (n >> 8)) >> 8) as u8
}

fn scalar(buf: &mut [u8]) -> bool {
    assert!(buf.len().is_multiple_of(4));
    let mut opaque = true;
    for pixel in buf.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        match a {
            255 => continue,
            0 => *pixel = [0; 4],
            _ => *pixel = [multiply(r, a), multiply(g, a), multiply(b, a), a],
        }
        opaque = false;
    }
    opaque
}

fn measure(src: &[u8], work: &mut [u8], native: bool) -> (bool, f64) {
    work.copy_from_slice(src);
    let start = Instant::now();
    let opaque = if native {
        ignite_render::premultiply_rgba8(black_box(&mut *work), scalar)
    } else {
        scalar(black_box(&mut *work))
    };
    black_box(&*work);
    (black_box(opaque), start.elapsed().as_secs_f64())
}

fn main() {
    if !ignite_native::pixels::available() || ignite_render::reference() {
        println!("Scalar fallback active. No SIMD comparison.");
        return;
    }
    let backend = if ignite_native::neon_available() {
        "NEON"
    } else if ignite_native::avx2_available() {
        "AVX2"
    } else {
        "Blood"
    };
    for kind in ["opaque", "transparent", "mixed", "sparse"] {
        let mut src = vec![0; 1920 * 1080 * 4];
        for (i, pixel) in src.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let a = match kind {
                "opaque" => 255,
                "transparent" => 0,
                "sparse" if i % 61 != 0 => 255,
                _ => (i * 173) as u8,
            };
            pixel.copy_from_slice(&[i as u8, (i >> 5) as u8, 219, a]);
        }
        let mut a = src.clone();
        let mut b = src.clone();
        let mut ratios = Vec::new();
        let mut scalar_ms = Vec::new();
        let mut native_ms = Vec::new();
        for trial in 0..13 {
            let (reference, optimized) = if trial % 2 == 0 {
                (measure(&src, &mut a, false), measure(&src, &mut b, true))
            } else {
                let fast = measure(&src, &mut b, true);
                (measure(&src, &mut a, false), fast)
            };
            assert_eq!(reference.0, optimized.0);
            assert_eq!(a, b);
            if trial != 0 {
                ratios.push(reference.1 / optimized.1);
                scalar_ms.push(reference.1 * 1000.0);
                native_ms.push(optimized.1 * 1000.0);
            }
        }
        let speedup = median(&mut ratios);
        let reference = median(&mut scalar_ms);
        let simd = median(&mut native_ms);
        println!(
            "RGBA8 {kind} 1080p: Rust {reference:.3} ms, {backend} {simd:.3} ms, {speedup:.3}x"
        );
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    (values[mid - 1] + values[mid]) * 0.5
}
