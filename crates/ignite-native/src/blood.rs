// SPDX-License-Identifier: MPL-2.0
//! Boundary to the static library built from blood/. The generated ABI is
//! in OUT_DIR/ignite.h. All enabled targets are 64-bit little-endian.
#![allow(unsafe_code)]

#[path = "policies.rs"]
pub mod policies;

unsafe extern "C" {
    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn blood_last_trap_code() -> i32;
    fn ignite_find(p: *const u8, n: usize, needle: u8) -> u64;
    fn ignite_html_end(p: *const u8, n: usize) -> u64;
    fn ignite_css_candidate(p: *const u8, n: usize) -> u64;
    fn ignite_utf16(p: *const u8, n: usize) -> u64;
    fn ignite_prefix(a: *const u8, n: usize, b: *const u8, m: usize) -> u64;
    fn ignite_count(p: *const u8, n: usize, needle: u8) -> u64;
    #[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
    fn ignite_histogram(p: *const u8, n: usize, bins: *mut u64, count: usize);
    fn ignite_workers(limit: u64, cpus: u64) -> u64;
    fn ignite_delay(phase: u64, period: u64) -> u64;
    fn ignite_palette(
        rgb: *const u8,
        n: usize,
        alpha: *const u8,
        m: usize,
        out: *mut u8,
        size: usize,
    ) -> u64;
    fn ignite_edges(
        a: *const u8,
        n: usize,
        b: *const u8,
        m: usize,
        stride: u64,
        left: *mut u64,
    ) -> u64;
}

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
    let i = call(|| unsafe { ignite_find(data.as_ptr(), data.len(), needle) }) as usize;
    (i < data.len()).then_some(i)
}

pub(crate) fn html_end(data: &[u8]) -> Option<usize> {
    let i = call(|| unsafe { ignite_html_end(data.as_ptr(), data.len()) }) as usize;
    (i < data.len()).then_some(i)
}

pub(crate) fn css_candidate(data: &[u8]) -> bool {
    call(|| unsafe { ignite_css_candidate(data.as_ptr(), data.len()) }) != 0
}

pub(crate) fn utf16(text: &str) -> usize {
    call(|| unsafe { ignite_utf16(text.as_ptr(), text.len()) }) as usize
}

pub(crate) fn prefix(a: &[u8], b: &[u8]) -> usize {
    call(|| unsafe { ignite_prefix(a.as_ptr(), a.len(), b.as_ptr(), b.len()) }) as usize
}

pub(crate) fn count(data: &[u8], needle: u8) -> usize {
    call(|| unsafe { ignite_count(data.as_ptr(), data.len(), needle) }) as usize
}

#[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
pub(crate) fn histogram(data: &[u8]) -> [usize; 256] {
    let mut bins = [0usize; 256];
    // usize and u64 have identical size and alignment on this target.
    call(|| unsafe {
        ignite_histogram(
            data.as_ptr(),
            data.len(),
            bins.as_mut_ptr().cast(),
            bins.len(),
        )
    });
    bins
}

pub(crate) fn edges(a: &[u8], b: &[u8], stride: usize) -> Option<(usize, usize)> {
    if a.is_empty() {
        return None;
    }
    let mut left = 0;
    let right = call(|| unsafe {
        ignite_edges(
            a.as_ptr(),
            a.len(),
            b.as_ptr(),
            b.len(),
            stride as u64,
            &mut left,
        )
    }) as usize;
    (right != 0).then_some((left as usize, right))
}

pub fn render_workers(limit: usize, cpus: usize) -> usize {
    call(|| unsafe { ignite_workers(limit as u64, cpus as u64) }) as usize
}

pub fn frame_delay(phase: u64, period: u64) -> u64 {
    call(|| unsafe { ignite_delay(phase, period) })
}

pub fn prepare_palette(rgb: &[u8], alpha: &[u8], palette: &mut [u32]) -> bool {
    // This target is little endian. Blood writes one RGBA quartet per u32.
    call(|| unsafe {
        ignite_palette(
            rgb.as_ptr(),
            rgb.len(),
            alpha.as_ptr(),
            alpha.len(),
            palette.as_mut_ptr().cast(),
            std::mem::size_of_val(palette),
        )
    }) != 0
}
