// SPDX-License-Identifier: MPL-2.0
//! Fast paths for the exact pixel layouts used by Servo.
use ignite_native::pixels;
pub use ignite_native::pixels::{Decoded, Transform};

// Preserve the reference renderer for comparisons. All other calls
// dispatch through the same Blood and assembly adapter.
#[inline]
fn optimized<T>(kernel: impl FnOnce() -> Option<T>) -> Option<T> {
    if crate::reference() {
        None
    } else {
        kernel()
    }
}

/// Input is fill opacity, natural dimensions, then four (x,y) pairs.
pub fn svg_coverage(path: [f32; 11], width: u32, height: u32) -> bool {
    #[cfg(ignite_blood)]
    return ignite_native::portable::svg_coverage(&path.map(f32::to_bits), width, height);
    #[cfg(not(ignite_blood))]
    {
        let [opacity, w, h, ax, ay, bx, by, cx, cy, dx, dy] = path;
        let exact = |edge: f32, extent: u32| {
            let x = extent as f32;
            (1.0..=5000.).contains(&edge)
                && (1..=5000).contains(&extent)
                && edge.fract() == 0.
                && (x / edge) * edge == x
        };
        opacity == 1.
            && exact(w, width)
            && exact(h, height)
            && [ax, ay, bx, by, cx, cy, dx, dy] == [0., 0., w, 0., w, h, 0., h]
    }
}

/// Only for a parsed, fully covered solid SVG with no compositing effects.
pub fn solid_svg(width: u32, height: u32, rgba: [u8; 4]) -> Option<Vec<u8>> {
    optimized(|| pixels::solid_svg(width, height, rgba))
}

pub fn svg_opaque(data: &[u8]) -> bool {
    !crate::reference() && pixels::svg_opaque(data)
}

/// Check before allocating the filtered surface. The reference build
/// always uses the standard image decoder.
pub fn native_png_rows() -> bool {
    !crate::reference() && pixels::png_available()
}

/// The integrated decoder requires Blood for container admission. Standalone
/// assembly experiments still exercise the raw row and palette kernels.
pub fn native_png_decoder() -> bool {
    cfg!(ignite_blood) && native_png_rows()
}

pub enum Png {
    Rgba(usize),
    Rgb,
    Indexed,
}

pub use ignite_native::decisions::PNG_LIMIT;

pub fn png_route(input: &[u8]) -> Result<Png, &'static str> {
    #[cfg(ignite_blood)]
    {
        use ignite_native::portable as blood;
        match blood::png_probe(input) {
            blood::PROBE_RGB => Ok(Png::Rgb),
            blood::PROBE_INDEXED => Ok(Png::Indexed),
            blood::PROBE_FORMAT => Err("png.format"),
            blood::PROBE_LIMIT => Err("png.limit"),
            blood::PROBE_INTERLACED => Err("png.interlaced"),

            n @ 256.. => Ok(Png::Rgba(n as usize)),
            _ => Err("png.fallback"),
        }
    }
    #[cfg(not(ignite_blood))]
    {
        let _ = input;
        Err("png.fallback")
    }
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
    if !native_png_rows() {
        return None;
    }
    #[cfg(ignite_blood)]
    if !ignite_native::avx2_available() {
        return ignite_native::portable::decode_indexed(input, width, depth, rgb, alpha);
    }
    let (colors, rest) = rgb.as_chunks::<3>();
    if !rest.is_empty() || colors.len() > 256 {
        return None;
    }
    if alpha.len() > colors.len() {
        return None;
    }
    let mut palette = [0u32; 256];
    let all_opaque =
        ignite_native::portable::prepare_palette(rgb, alpha, &mut palette[..colors.len()]);
    let bytes = pixels::indexed_png(input, width, depth, &palette[..colors.len()])?;
    let opaque = all_opaque || pixels::svg_opaque(&bytes);
    Some((bytes, opaque))
}

/// Decode into the RGB prefix of the final surface. The decoder expects
/// initialized bytes, but the last quarter needs no initial clear.
pub fn rgb_buffer(width: u32, height: u32) -> Option<Vec<u8>> {
    if crate::reference() || !pixels::available() {
        return None;
    }
    #[cfg(ignite_blood)]
    let capacity = ignite_native::portable::rgb_capacity(width, height)?;
    #[cfg(not(ignite_blood))]
    let capacity = {
        let count = (width as usize).checked_mul(height as usize)?;
        if !(64..=4096 * 4096).contains(&count) {
            return None;
        }
        count * 4
    };
    let mut data = Vec::new();
    data.try_reserve_exact(capacity).ok()?;
    data.resize(capacity / 4 * 3, 0);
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
    if !bytes.len().is_multiple_of(4) {
        return scalar(bytes);
    }
    if crate::reference() {
        #[cfg(ignite_blood)]
        {
            ignite_native::portable::reference_transform(bytes, Some(op))
                .expect("complete RGBA pixels");
            return;
        }
        #[cfg(not(ignite_blood))]
        return scalar(bytes);
    }
    let finish = |rest: &mut [u8]| {
        crate::finish_pixels(rest, Some(op), |data| {
            scalar(data);
            true
        });
    };
    if bytes.len() >= 128 && pixels::supported() {
        let (blocks, tail) = bytes.as_chunks_mut::<32>();
        if pixels::transform(blocks, op) {
            return finish(tail);
        }
    }
    finish(bytes);
}

/// The image decoder consumes premultiplied pixels and an opacity flag.
/// Other callers of expand still get straight RGBA8.
pub fn decode_luma(input: Decoded<'_>) -> Option<(Vec<u8>, bool)> {
    optimized(|| pixels::decode_luma(input))
}

/// Select the bottom-right pixel of each 2x2 cell, matching image::resize.
pub fn half_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    optimized(|| pixels::half_rgba(src, width as usize, height as usize))
}

/// Produce both rows directly, without a zero fill or a second row copy.
pub fn double_rgba(src: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    optimized(|| pixels::scale2(src, width as usize, height as usize))
}

/// Decode straight RGBA16 into premultiplied RGBA8 and report opacity.
pub fn decode_rgba16(src: &[u16]) -> Option<(Vec<u8>, bool)> {
    optimized(|| pixels::decode_rgba16(src))
}

/// Fuse animated frame conversion with the copy into the shared raster.
pub fn append_rgba8(src: &[u8], dst: &mut Vec<u8>) -> Option<bool> {
    optimized(|| pixels::append_rgba8(src, dst))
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
    optimized(|| pixels::pack_rows(src, row, rows, stride))
}
