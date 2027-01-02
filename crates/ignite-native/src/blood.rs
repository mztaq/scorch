// SPDX-License-Identifier: MPL-2.0
//! Boundary to the native library built from blood/. The generated ABI is
//! in OUT_DIR/ignite.h. All enabled targets are 64-bit little-endian.
#![allow(unsafe_code)]

#[path = "blood_pixels.rs"]
pub(crate) mod pixels;
pub use pixels::{
    decode_indexed, reference_transform, rgb_capacity, transform as transform_pixels,
};
#[path = "policies.rs"]
pub mod policies;

#[path = "storage.rs"]
mod storage;
pub type ByteBuffer = storage::Buffer<u8>;
pub type WordBuffer = storage::Buffer<u64>;
use WordBuffer as Words;

#[path = "packet.rs"]
mod packet;
#[path = "window.rs"]
mod window;
pub(crate) use ffi::{ignite_count as count, ignite_prefix as prefix, ignite_utf16 as utf16};
pub use ffi::{
    ignite_delay as frame_delay, ignite_desktop_block as desktop_block,
    ignite_desktop_clear as allow_clear, ignite_desktop_domain as matches_domain,
    ignite_desktop_resize as resize_edge, ignite_desktop_resource as resource,
    ignite_png_probe as png_probe, ignite_reference_count as reference_count,
    ignite_reference_prefix as reference_prefix, ignite_reference_utf16 as reference_utf16,
    ignite_shell_url as build_shell_url, ignite_svg_coverage as svg_coverage,
    ignite_workers as render_workers, launcher, DesktopAction, HostAction, Reply, Transfer,
    TransferEvent, WindowEvent, MAX_ACTIVE, MAX_RESTORED, MAX_URL, POLICY, PROBE_FORMAT,
    PROBE_INDEXED, PROBE_INTERLACED, PROBE_LIMIT, PROBE_RGB, RELOAD, SETTINGS_LIMIT, TOGGLE,
    VISIBLE_TAB,
};
pub use packet::{read_text, Packet, Tab};
pub use window::{Navigation, Window};

pub(crate) mod geometry {
    #[cfg(any(ignite_native_x86, ignite_native_neon))]
    pub(crate) use super::ffi::ignite_expand_size as expand;
    pub(crate) use super::ffi::{
        ignite_copy_plan as copy, ignite_flip_stride as flip, ignite_pack_size as pack,
        ignite_rgb_size as rgb, ignite_scale_size as scale, ignite_svg_size as svg,
    };
}

mod ffi {
    include!(concat!(env!("OUT_DIR"), "/ignite.rs"));
}
use ffi::*;

// SAFETY for all slice calls below: pointers and lengths come from live
// borrows for a synchronous call. Exports keep no references. Output slices
// are exclusively borrowed, separate from both read-only inputs.
pub(crate) fn find(data: &[u8], needle: u8) -> Option<usize> {
    let i = ignite_find(data, needle) as usize;
    (i < data.len()).then_some(i)
}

pub(crate) fn html_end(data: &[u8]) -> Option<usize> {
    let i = ignite_html_end(data) as usize;
    (i < data.len()).then_some(i)
}

pub(crate) fn css_candidate(data: &[u8]) -> bool {
    ignite_css_candidate(data) != 0
}

pub(crate) fn ascii_css(data: &[u8]) -> Option<&str> {
    // SAFETY: ignite_css_ascii checks every byte for the high bit.
    ignite_css_ascii(data).then(|| unsafe { std::str::from_utf8_unchecked(data) })
}

pub(crate) fn glyphs(
    words: &[u32],
    slots: &mut [std::mem::MaybeUninit<[u32; 3]>],
    x: i32,
    y: f32,
) -> Option<(i32, i32)> {
    let dst = slots.get_mut(..words.len())?;
    dst.fill(std::mem::MaybeUninit::new([0; 3]));
    // SAFETY: every element is initialized above and [u32; 3] is contiguous.
    let output =
        unsafe { std::slice::from_raw_parts_mut(dst.as_mut_ptr().cast::<u32>(), dst.len() * 3) };
    let run = ignite_glyphs(words, output, x, y.to_bits());
    (run != u64::MAX).then_some((run as i32, (run >> 32) as i32))
}

#[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
pub(crate) fn histogram(data: &[u8]) -> [usize; 256] {
    let mut bins = [0u64; 256];
    ignite_histogram(data, &mut bins);
    bins.map(|n| n as usize)
}

pub(crate) fn rgba_bounds(old: &[u8], new: &[u8], stride: usize) -> Option<[usize; 4]> {
    let mut rect = [0; 4];
    ignite_damage(old, new, stride, &mut rect).then(|| rect.map(|v| v as usize))
}

pub(crate) fn edges(a: &[u8], b: &[u8], stride: usize) -> Option<(usize, usize)> {
    if a.is_empty() {
        return None;
    }
    let mut left = 0;
    let right = ignite_edges(a, b, stride, &mut left) as usize;
    (right != 0).then_some((left as usize, right))
}

pub fn prepare_palette(rgb: &[u8], alpha: &[u8], palette: &mut [u32]) -> bool {
    ignite_palette(rgb, alpha, palette) != 0
}

/// Per-texture storage. Blood owns lookup, validation, eviction and updates.
/// The renderer resets this on layout changes or backing allocation replacement.
#[derive(Default)]
pub struct FrameTrack {
    state: [u32; 8],
    history: Vec<[u32; 6]>,
}

impl FrameTrack {
    /// Number of additional cached transitions beyond the inline pair.
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// None requests a full upload. An empty rectangle means nothing changed.
    pub fn advance(
        &mut self,
        bytes: &[u8],
        width: i32,
        height: i32,
        offset: i32,
    ) -> Option<[u32; 4]> {
        let mut out = [0; 4];
        let action = ignite_frame_probe(
            &mut self.state,
            self.history.as_flattened(),
            bytes.len(),
            width,
            height,
            offset,
            &mut out,
        );
        match action {
            0 => {
                *self = Self::default();
                return None;
            }
            1 => return None,
            2 => return Some(out),
            3 => {}
            4 => self.history.push([0; 6]),
            _ => unreachable!("unknown frame action"),
        }
        let [prev, next, len, stride] = out.map(|v| v as usize);
        let rect =
            crate::scan::rgba_bounds(&bytes[prev..prev + len], &bytes[next..next + len], stride)
                .unwrap_or_default()
                .map(|v| v as u32);
        ignite_frame_record(
            &mut self.state,
            self.history.as_flattened_mut(),
            next as u32,
            &rect,
        );
        Some(rect)
    }
}
