// SPDX-License-Identifier: MPL-2.0
//! Per-tab resource flags, applied only to HTTP(S) subresource GETs.
#[derive(Clone, Copy, Default)]
pub struct Filter(u8);

impl Filter {
    pub fn new(ads: bool, trackers: bool, saver: bool) -> Self {
        Self(u8::from(ads) | u8::from(trackers) << 1 | u8::from(saver) << 2)
    }
    pub fn enabled(self) -> bool {
        self.0 != 0
    }
    pub fn blocks(self, top: &str, host: &str, path: &str) -> bool {
        ignite_native::portable::desktop_block(top, host, path, self.0)
    }
}
