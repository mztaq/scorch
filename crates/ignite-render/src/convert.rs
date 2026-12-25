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

/// The image decoder consumes premultiplied pixels and an opacity flag.
/// Other callers of expand still get straight RGBA8.
pub fn decode_luma(input: Decoded<'_>) -> Option<(Vec<u8>, bool)> {
    if crate::reference() {
        return None;
    }
    pixels::decode_luma(input)
}

/// Produce both rows directly, without a zero fill or a second row copy.
pub fn double_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    pixels::scale2(src, width as usize, height as usize)
}
