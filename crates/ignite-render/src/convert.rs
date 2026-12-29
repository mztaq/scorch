// SPDX-License-Identifier: MPL-2.0
//! Fast paths for the exact pixel layouts used by Servo.
use ignite_native::pixels;
pub use ignite_native::pixels::{Decoded, Transform};

/// Only for a parsed, fully covered solid SVG with no compositing effects.
pub fn solid_svg(width: u32, height: u32, rgba: [u8; 4]) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    pixels::solid_svg(width, height, rgba)
}

pub fn svg_opaque(data: &[u8]) -> bool {
    !crate::reference() && pixels::svg_opaque(data)
}

/// Check before allocating the filtered surface. The reference build
/// always uses the standard image decoder.
pub fn native_png_rows() -> bool {
    !crate::reference() && ignite_native::avx2_available()
}

pub fn finish_png_rows(data: &mut Vec<u8>, stride: usize) -> bool {
    native_png_rows() && pixels::png_rows_rgba8(data, stride)
}

/// Convert each palette entry once instead of multiplying every pixel.
pub fn indexed_png(
    input: &[u8],
    width: usize,
    depth: usize,
    rgb: &[u8],
    alpha: &[u8],
) -> Option<(Vec<u8>, bool)> {
    let (colors, rest) = rgb.as_chunks::<3>();
    if !native_png_rows() || !rest.is_empty() || colors.len() > 256 {
        return None;
    }
    if alpha.len() > colors.len() {
        return None;
    }
    let mut palette = [0u32; 256];
    for (i, &[r, g, b]) in colors.iter().enumerate() {
        let a = alpha.get(i).copied().unwrap_or(255);
        let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
        palette[i] = u32::from_le_bytes([scale(r), scale(g), scale(b), a]);
    }
    let bytes = pixels::indexed_png(input, width, depth, &palette[..colors.len()])?;
    let opaque = alpha.iter().all(|&a| a == 255) || pixels::svg_opaque(&bytes);
    Some((bytes, opaque))
}

/// Decode into the RGB prefix of the final surface. The decoder expects
/// initialized bytes, but the last quarter needs no initial clear.
pub fn rgb_buffer(width: u32, height: u32) -> Option<Vec<u8>> {
    let count = (width as usize).checked_mul(height as usize)?;
    if !(64..=4096 * 4096).contains(&count) || crate::reference() || !pixels::supported() {
        return None;
    }
    let mut data = Vec::new();
    data.try_reserve_exact(count * 4).ok()?;
    data.resize(count * 3, 0);
    Some(data)
}

pub fn finish_rgb(data: &mut Vec<u8>) -> bool {
    if crate::reference() || !pixels::rgb_in_place(data) {
        return false;
    }
    rgb_proof();
    true
}

/// Called after orientation and before Servo constructs its static raster.
pub fn expand(input: Decoded<'_>) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    let rgb = matches!(input, Decoded::Rgb8(_));
    let rgba = pixels::expand(input)?;
    if rgb {
        rgb_proof();
    }
    Some(rgba)
}

fn rgb_proof() {
    static PROOF: std::sync::Once = std::sync::Once::new();
    PROOF.call_once(|| {
        if std::env::var_os("SCORCH_VERIFY_RGB").is_some_and(|v| v == "1") {
            eprintln!("Scorch Render: native RGB expansion");
        }
    });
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

/// Select the bottom-right pixel of each 2x2 cell, matching image::resize.
pub fn half_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    pixels::half_rgba(src, width as usize, height as usize)
}

/// Produce both rows directly, without a zero fill or a second row copy.
pub fn double_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    pixels::scale2(src, width as usize, height as usize)
}

/// Decode straight RGBA16 into premultiplied RGBA8 and report opacity.
pub fn decode_rgba16(src: &[u16]) -> Option<(Vec<u8>, bool)> {
    if crate::reference() {
        return None;
    }
    pixels::decode_rgba16(src)
}

/// Fuse animated frame conversion with the copy into the shared raster.
pub fn append_rgba8(src: &[u8], dst: &mut Vec<u8>) -> Option<bool> {
    if crate::reference() {
        return None;
    }
    pixels::append_rgba8(src, dst)
}

/// Flip tightly packed readback rows when native dispatch is enabled.
pub fn flip_rgba8(bytes: &mut [u8], width: u32, height: u32) -> bool {
    !crate::reference() && pixels::flip_rgba8(bytes, width, height)
}

/// Copy into an existing destination without a temporary packed buffer.
pub fn copy_rect(
    src: &[u8],
    dst: &mut [u8],
    row: usize,
    rows: usize,
    src_stride: usize,
    dst_stride: usize,
) -> bool {
    !crate::reference() && pixels::copy_rect(src, dst, row, rows, src_stride, dst_stride)
}

/// Borrowed full-width rows stay in Servo. Copy only small strided crops.
pub fn pack_rows(src: &[u8], row: usize, rows: usize, stride: usize) -> Option<Vec<u8>> {
    if crate::reference() {
        return None;
    }
    pixels::pack_rows(src, row, rows, stride)
}
