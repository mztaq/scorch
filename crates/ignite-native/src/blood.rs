// SPDX-License-Identifier: MPL-2.0
//! Boundary to the native library built from blood/. The generated ABI is
//! in OUT_DIR/ignite.h. All enabled targets are 64-bit little-endian.
#![allow(unsafe_code)]

#[path = "blood_pixels.rs"]
pub(crate) mod pixels;
pub use pixels::{decode_indexed, rgb_capacity};
#[path = "policies.rs"]
pub mod policies;

#[path = "window.rs"]
mod window;
pub use ffi::{
    DesktopAction, Transfer, TransferEvent, WindowEvent, MAX_ACTIVE, MAX_RESTORED, MAX_URL, RELOAD,
    SETTINGS_LIMIT, TOGGLE, VISIBLE_TAB,
};
pub use window::Window;

mod ffi {
    include!(concat!(env!("OUT_DIR"), "/ignite.rs"));
}
use ffi::*;

struct Registration;
impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: exactly once on the thread that entered the runtime.
        unsafe { blood_thread_leave() }
    }
}

thread_local! {
    static THREAD: Registration = {
        // SAFETY: no exports run until this thread has registered.
        assert_eq!(unsafe { blood_thread_enter() }, 0, "Blood thread registration failed");
        Registration
    };
}

#[inline]
fn call<T>(f: impl FnOnce() -> T) -> T {
    THREAD.with(|_| {
        let value = f();
        // SAFETY: read the thread-local trap before another export resets it.
        // A trap's zero sentinel must never be interpreted as a valid result.
        assert_eq!(unsafe { blood_last_trap_code() }, 0, "Ignite Blood trap");
        value
    })
}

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

pub(crate) fn utf16(text: &str) -> usize {
    ignite_utf16(text.as_bytes()) as usize
}

pub(crate) fn prefix(a: &[u8], b: &[u8]) -> usize {
    ignite_prefix(a, b) as usize
}

pub(crate) fn count(data: &[u8], needle: u8) -> usize {
    ignite_count(data, needle) as usize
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

pub fn render_workers(limit: usize, cpus: usize) -> usize {
    ignite_workers(limit, cpus) as usize
}

pub fn frame_delay(phase: u64, period: u64) -> u64 {
    ignite_delay(phase, period)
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

pub fn desktop_block(top: &str, host: &str, path: &str, flags: u8) -> bool {
    ignite_desktop_block(top.as_bytes(), host.as_bytes(), path.as_bytes(), flags)
}

pub fn matches_domain(host: &str, rule: &str) -> bool {
    ignite_desktop_domain(host.as_bytes(), rule.as_bytes())
}
