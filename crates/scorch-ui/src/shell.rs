// SPDX-License-Identifier: MPL-2.0
//! Lend the packed assets and a caller-owned URL buffer to Blood.
const BEFORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/before.txt"));
const AFTER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/after.txt"));

pub fn window_url(handle: u64) -> Option<String> {
    build_url(|out| crate::launcher::shell(handle, BEFORE, AFTER, out) as usize)
}

pub fn shell_url(settings: &str) -> Option<String> {
    build_url(|out| {
        ignite_native::portable::build_shell_url(BEFORE, AFTER, settings.as_bytes(), out) as usize
    })
}

fn build_url(build: impl Fn(&mut [u8]) -> usize) -> Option<String> {
    let mut buf = vec![0; BEFORE.len() + AFTER.len() + 4096];
    let n = build(&mut buf);
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if build(&mut buf) != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok()
}
