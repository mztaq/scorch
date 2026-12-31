// SPDX-License-Identifier: MPL-2.0
//! Index fixed Blood decisions on every host, even without a native SDK.
include!("decisions.in");

#[inline]
pub fn profile(legacy: bool) -> (usize, usize, usize, usize, usize, u64) {
    PROFILES[legacy as usize]
}

#[inline]
pub fn priority(node: u64, parser: bool, preload: bool, prefetch: bool) -> u64 {
    let flags = parser as usize | ((preload as usize) << 1) | ((prefetch as usize) << 2);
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
