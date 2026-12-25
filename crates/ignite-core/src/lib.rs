// SPDX-License-Identifier: MPL-2.0
//! Ignite Core byte-processing primitives. WebRender worker budgeting.

pub use ignite_native::Backend;

/// Default byte-count implementation: handwritten AVX-512, AVX2, SSE2 or NEON on supported native
/// builds, with portable Rust on unsupported platforms or feature opt-out.
pub fn count_byte(data: &[u8], needle: u8) -> usize {
    ignite_native::count_byte(data, needle)
}

/// Preferred non-size-specific backend; use count_backend_for_len for exact dispatch.
pub fn count_backend() -> Backend {
    ignite_native::selected_backend()
}

pub fn count_backend_for_len(size: usize) -> Backend {
    ignite_native::count_backend_for_len(size)
}

/// Assembly histogram on supported native builds.
pub fn histogram(data: &[u8]) -> [usize; 256] {
    ignite_native::histogram(data)
}

pub const fn histogram_backend() -> Backend {
    ignite_native::histogram_backend()
}

/// AVX2 or NEON common-prefix comparison for larger buffers, with baseline assembly or Rust fallback.
pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    ignite_native::common_prefix(a, b)
}

pub const fn prefix_is_native() -> bool {
    ignite_native::prefix_is_native()
}

/// Leave one logical CPU for script, input and compositing when possible.
/// Never increase Servo's selected worker count or request Rayon's automatic mode.
pub fn render_workers(servo_limit: usize, logical_cpus: usize) -> usize {
    servo_limit.min(logical_cpus.saturating_sub(1)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_worker_caps_on_small_and_large_hosts() {
        assert_eq!(render_workers(0, 0), 1);
        assert_eq!(render_workers(1, 1), 1);
        assert_eq!(render_workers(2, 2), 1);
        assert_eq!(render_workers(4, 4), 3);
        assert_eq!(render_workers(4, 16), 4);
    }
}
