// SPDX-License-Identifier: MPL-2.0
//! Fast paths for the exact pixel layouts used by Servo.
use ignite_native::pixels;
pub use ignite_native::pixels::{Decoded, Transform};

/// Called after orientation and before Servo constructs its static raster.
pub fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    let rgb = matches!(input, Decoded::Rgb8(_));
    let rgba = pixels::expand(input)?;
    if !rgb {
        return Some(rgba);
    }
    static PROOF: std::sync::Once = std::sync::Once::new();
    PROOF.call_once(|| {
        if std::env::var_os("SCORCH_VERIFY_RGB").is_some_and(|v| v == "1") {
            eprintln!("Scorch Render: native RGB expansion");
        }
    });
    Some(rgba)
}

pub fn swap_red_blue(bytes: &mut [u8], scalar: impl FnOnce(&mut [u8])) {
    transform(bytes, Transform::Swap, scalar)
}

pub fn transform(bytes: &mut [u8], op: Transform, scalar: impl FnOnce(&mut [u8])) {
    if bytes.len() >= 128 && bytes.len().is_multiple_of(4) && !crate::reference() {
        let (blocks, rest) = bytes.as_chunks_mut::<32>();
        if pixels::transform(blocks, op) {
            scalar(rest);
            return;
        }
    }
    scalar(bytes);
}

/// Exact nearest-neighbor doubling. A row expansion followed by one copy
/// avoids the generic resizer's intermediate floating-point image.
pub fn double_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if width < 8 || height == 0 || !pixels::supported() || crate::reference() {
        return None;
    }
    let row = (width as usize).checked_mul(4)?;
    let len = row.checked_mul(height as usize)?;
    if len != src.len() || len > 64 * 1024 * 1024 {
        return None;
    }
    let mut out = vec![0; len * 4];
    for (input, pair) in src.chunks_exact(row).zip(out.chunks_exact_mut(row * 4)) {
        let (first, second) = pair.split_at_mut(row * 2);
        let (blocks, tail) = input.as_chunks::<32>();
        let (dest, rest) = first.as_chunks_mut::<64>();
        if !pixels::duplicate(blocks, dest) {
            return None;
        }
        let tail = tail.as_chunks::<4>().0;
        let rest = rest.as_chunks_mut::<8>().0;
        for (pixel, twice) in tail.iter().zip(rest) {
            twice[..4].copy_from_slice(pixel);
            twice[4..].copy_from_slice(pixel);
        }
        second.copy_from_slice(first);
    }
    Some(out)
}
