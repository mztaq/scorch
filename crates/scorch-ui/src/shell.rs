// SPDX-License-Identifier: MPL-2.0
//! Lend the packed assets and a caller-owned URL buffer to Blood.
const BEFORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/before.txt"));
const AFTER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/after.txt"));

pub fn window_url(handle: u64) -> Option<String> {
    ignite_native::portable::read_text(BEFORE.len() + AFTER.len() + 4096, |out| {
        crate::launcher::shell(handle, BEFORE, AFTER, out)
    })
}

pub fn shell_url(settings: &str) -> Option<String> {
    ignite_native::portable::read_text(BEFORE.len() + AFTER.len() + 4096, |out| {
        ignite_native::portable::build_shell_url(BEFORE, AFTER, settings.as_bytes(), out)
    })
}
