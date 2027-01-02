// SPDX-License-Identifier: MPL-2.0
//! Host storage and slice bindings for the portable image kernels.
#![deny(unsafe_code)]
use super::{ffi::*, geometry};
use crate::pixels::{Decoded, Transform};

fn buffer(n: usize) -> Option<Vec<u8>> {
    if n == 0 {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(n).ok()?;
    bytes.resize(n, 0);
    Some(bytes)
}

fn opacity(status: u64) -> Option<bool> {
    match status {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

type Expand<T> = fn(&[T], usize, bool, &mut [u8]) -> u64;

fn convert<T>(
    src: &[T],
    channels: usize,
    multiply: bool,
    kernel: Expand<T>,
) -> Option<(Vec<u8>, bool)> {
    let mut out = buffer(geometry::expand(src.len(), channels, multiply))?;
    let status = kernel(src, channels, multiply, &mut out);
    Some((out, opacity(status)?))
}

pub(crate) fn expand(input: Decoded<'_>, multiply: bool) -> Option<(Vec<u8>, bool)> {
    match input {
        Decoded::La8(s) => convert(s, 2, multiply, ignite_expand8),
        Decoded::La16(s) => convert(s, 2, multiply, ignite_expand16),
        Decoded::Rgba16(s) => convert(s, 4, multiply, ignite_expand16),
        Decoded::L8(s) if !multiply => convert(s, 1, false, ignite_expand8),
        Decoded::Rgb8(s) if !multiply => convert(s, 3, false, ignite_expand8),
        Decoded::L16(s) if !multiply => convert(s, 1, false, ignite_expand16),
        Decoded::Rgb16(s) if !multiply => convert(s, 3, false, ignite_expand16),
        _ => None,
    }
}

pub(crate) fn append(src: &[u8], dst: &mut Vec<u8>) -> Option<bool> {
    if geometry::expand(src.len(), 4, true) == 0 {
        return None;
    }
    let base = dst.len();
    let end = base.checked_add(src.len())?;
    dst.try_reserve(src.len()).ok()?;
    dst.resize(end, 0);
    let result = opacity(ignite_expand8(src, 4, true, &mut dst[base..]));
    if result.is_none() {
        dst.truncate(base);
    }
    result
}

pub(crate) fn rgb_in_place(data: &mut Vec<u8>, len: usize) -> bool {
    data.resize(len, 0);
    ignite_rgb_in_place(data)
}

/// Transform complete RGBA pixels, including short rows and assembly tails.
/// None for the operation requests premultiplication with opacity detection.
/// A partial pixel rejects the entire slice before any writes.
pub fn transform(data: &mut [u8], op: Option<Transform>) -> Option<bool> {
    let (mode, flags) = mode_flags(op);
    opacity(ignite_transform(data, mode, flags))
}

/// Independent scalar implementation for renderer comparisons.
pub fn reference_transform(data: &mut [u8], op: Option<Transform>) -> Option<bool> {
    let (mode, flags) = mode_flags(op);
    opacity(ignite_reference_transform(data, mode, flags))
}

fn mode_flags(op: Option<Transform>) -> (u8, u8) {
    match op {
        None => (1, 0),
        Some(Transform::Swap) => (0, 1),
        Some(Transform::SwapPremultiply) => (1, 1),
        Some(Transform::Opaque { swap }) => (0, 2 | u8::from(swap)),
        Some(Transform::OverBlack { swap }) => (1, 2 | u8::from(swap)),
        Some(Transform::Unmultiply { swap, opaque }) => {
            (2, u8::from(swap) | (u8::from(opaque) << 1))
        }
    }
}

pub(crate) fn fill(len: usize, rgba: [u8; 4]) -> Option<Vec<u8>> {
    let mut data = buffer(len)?;
    ignite_fill(&mut data, u32::from_le_bytes(rgba)).then_some(data)
}

pub(crate) fn opaque(data: &[u8]) -> bool {
    ignite_opaque(data)
}

pub(crate) fn flip(data: &mut [u8], stride: usize) -> bool {
    ignite_flip_rows(data, stride)
}

pub(crate) fn copy(
    src: &[u8],
    dst: &mut [u8],
    row: usize,
    rows: usize,
    ss: usize,
    ds: usize,
) -> bool {
    ignite_copy_rect(src, dst, row, rows, ss, ds)
}

pub(crate) fn pack(
    src: &[u8],
    row: usize,
    rows: usize,
    stride: usize,
    len: usize,
) -> Option<Vec<u8>> {
    let mut out = buffer(len)?;
    copy(src, &mut out, row, rows, stride, row).then_some(out)
}

pub(crate) fn scale(src: &[u8], width: usize, len: usize, half: bool) -> Option<Vec<u8>> {
    let mut out = buffer(len)?;
    let kernel = if half { ignite_half } else { ignite_double };
    kernel(src, &mut out, width).then_some(out)
}

pub(crate) fn duplicate(src: &[u8], dst: &mut [u8]) -> bool {
    ignite_duplicate(src, dst)
}

#[cfg(ignite_native_x86)]
pub(crate) use super::ffi::{
    ignite_png_rows as checked_rows, ignite_png_size as indexed_size, ignite_png_spans as spans,
};

pub(crate) fn png_rows(data: &mut Vec<u8>, stride: usize) -> bool {
    let n = ignite_png_restore(data, stride);
    if n == 0 {
        return false;
    }
    data.truncate(n as usize);
    true
}

pub(crate) fn indexed(src: &[u8], width: usize, depth: usize, palette: &[u32]) -> Option<Vec<u8>> {
    let mut out = buffer(ignite_png_size(src.len(), width, depth, palette.len()) as usize)?;
    ignite_png_indexed(src, width, depth, palette, &mut out).then_some(out)
}

pub fn decode_indexed(
    input: &[u8],
    width: usize,
    depth: usize,
    rgb: &[u8],
    alpha: &[u8],
) -> Option<(Vec<u8>, bool)> {
    let mut out =
        buffer(ignite_png_plan(input.len(), width, depth, rgb.len(), alpha.len()) as usize)?;
    let opaque = opacity(ignite_png_decode(input, width, depth, rgb, alpha, &mut out))?;
    Some((out, opaque))
}

pub fn rgb_capacity(width: u32, height: u32) -> Option<usize> {
    let n = ignite_rgb_buffer(width, height) as usize;
    (n != 0).then_some(n)
}
