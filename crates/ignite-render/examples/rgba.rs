// SPDX-License-Identifier: MPL-2.0
//! Paired in-place RGBA8 timings. Copy the original outside each timed call.
use std::hint::black_box;
use std::time::Instant;

// Same branches and fixed-point rounding as pinned Servo's image decoder.
fn scalar(buf: &mut [u8]) -> bool {
    assert!(buf.len().is_multiple_of(4));
    let mut opaque = true;
    for pixel in buf.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        match alpha {
            255 => continue,
            0 => *pixel = [0; 4],
            _ => {
                for c in &mut pixel[..3] {
                    let n = u32::from(*c) * u32::from(alpha) + 128;
                    *c = ((n + (n >> 8)) >> 8) as u8;
                }
            }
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
    if !ignite_native::avx2_available() || ignite_render::reference() {
        println!("Scalar fallback active. No AVX2 comparison.");
        return;
    }
    for kind in ["opaque", "transparent", "mixed", "sparse"] {
        let mut src = vec![0; 1920 * 1080 * 4];
        for (i, pixel) in src.chunks_exact_mut(4).enumerate() {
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
            }
        }
        ratios.sort_by(f64::total_cmp);
        let median = (ratios[5] + ratios[6]) * 0.5;
        println!("RGBA8 {kind} 1080p, 12 paired trials, median scalar/AVX2: {median:.3}x");
    }
}
