// SPDX-License-Identifier: MPL-2.0
//! Index fixed Blood decisions on every host, even without a native SDK.
use crate::Backend;

const PORTABLE: Backend = if cfg!(ignite_blood) {
    Backend::Blood
} else {
    Backend::Rust
};

pub(super) struct Kernels {
    pub count: [Backend; 3],
    pub prefix: [Backend; 2],
    pub text: Backend,
}

include!("decisions.in");

// Prefix comparison needs only one optional feature per architecture.
// Use that target's plan directly, so tiny slices skip the host cache.
// The FFI gate rejects unavailable instructions before the call.
#[cfg(ignite_native_x86)]
pub(super) const PREFIX: [Backend; 2] = KERNELS[3].prefix;
#[cfg(ignite_native_neon)]
pub(super) const PREFIX: [Backend; 2] = KERNELS[1].prefix;
#[cfg(not(any(ignite_native_x86, ignite_native_neon)))]
pub(super) const PREFIX: [Backend; 2] = KERNELS[0].prefix;

// Generated policy must respect the fixed widths of the assembly kernels.
const _: () = assert!(VECTOR_MIN <= BULK_MIN);
#[cfg(any(ignite_native_x86, ignite_native_neon))]
const _: () = assert!(FIND_MIN >= 16 && HTML_MIN >= 32);
#[cfg(all(not(ignite_blood), any(ignite_native_x86, ignite_native_neon)))]
const _: () = assert!(ROW_MIN >= 32 && MIN_ROWS >= 1);
#[cfg(ignite_native_x86)]
const _: () = assert!(SMALL_PALETTE <= 24);

// Blood supplies fixed choices. Only the host knows which vector state
// the OS enables. Cache the host row to avoid policy calls across the ABI.
#[inline]
pub(super) fn kernels() -> &'static Kernels {
    #[cfg(ignite_native_x86)]
    {
        static HOST: std::sync::OnceLock<&Kernels> = std::sync::OnceLock::new();
        HOST.get_or_init(|| {
            let bits = usize::from(crate::avx2_available())
                | (usize::from(std::is_x86_feature_detected!("popcnt")) << 1)
                | (usize::from(
                    std::is_x86_feature_detected!("avx512f")
                        && std::is_x86_feature_detected!("avx512bw"),
                ) << 2);
            &KERNELS[2 + bits]
        })
    }
    #[cfg(not(ignite_native_x86))]
    {
        &KERNELS[usize::from(crate::neon_available())]
    }
}

#[inline]
pub fn profile(legacy: bool) -> (usize, usize, usize, usize, usize, u64) {
    PROFILES[legacy as usize]
}

#[inline]
fn metadata(parser: bool, preload: bool, prefetch: bool) -> usize {
    parser as usize | ((preload as usize) << 1) | ((prefetch as usize) << 2)
}

#[inline]
pub fn recall(node: u64, parser: bool, preload: bool, prefetch: bool) -> Option<(u8, u8, bool)> {
    HINTS.get(node as usize)?[metadata(parser, preload, prefetch)]
}

#[inline]
pub fn priority(node: u64, parser: bool, preload: bool, prefetch: bool) -> u64 {
    let flags = metadata(parser, preload, prefetch);
    PRIORITY
        .get(node as usize)
        .map_or(3, |row| u64::from(row[flags]))
}
#[inline]
pub fn allow_store(partitioned: bool, has_site: bool) -> bool {
    STORE[partitioned as usize][has_site as usize]
}
#[inline]
pub fn url_disk(partitioned: bool) -> bool {
    URL_DISK[partitioned as usize]
}
#[inline]
pub fn budget(private: bool) -> (usize, usize, u64) {
    BUDGET[private as usize]
}

/// Servo supplies metadata only. Keep partition keys and URLs in the host.
pub struct Fetch {
    pub get: bool,
    pub body: bool,
    pub keep_alive: bool,
    pub synchronous: bool,
    pub internal: bool,
    pub navigation: bool,
    pub socket: bool,
    pub web: bool,
}

impl Fetch {
    #[inline]
    fn plan(&self) -> u8 {
        let bits = self.get as u8
            | (self.body as u8) << 1
            | (self.keep_alive as u8) << 2
            | (self.synchronous as u8) << 3
            | (self.internal as u8) << 4
            | (self.navigation as u8) << 5
            | (self.socket as u8) << 6
            | (self.web as u8) << 7;
        FETCH[usize::from(bits)]
    }

    #[inline]
    pub fn flow(&self) -> bool {
        self.plan() & FLOW != 0
    }

    #[inline]
    pub fn guard(&self) -> bool {
        self.plan() & GUARD != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fetch_plan_matches_the_original_servo_adapters() {
        for bits in 0u8..=255 {
            let q = Fetch {
                get: bits & 1 != 0,
                body: bits & 2 != 0,
                keep_alive: bits & 4 != 0,
                synchronous: bits & 8 != 0,
                internal: bits & 16 != 0,
                navigation: bits & 32 != 0,
                socket: bits & 64 != 0,
                web: bits & 128 != 0,
            };
            let eligible = q.get && !q.body && !q.navigation && !q.socket && q.web;
            assert_eq!(q.flow(), eligible && !q.keep_alive && !q.synchronous);
            assert_eq!(q.guard(), eligible && !q.internal);
        }
    }
}
