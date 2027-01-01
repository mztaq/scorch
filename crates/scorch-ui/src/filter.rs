// SPDX-License-Identifier: MPL-2.0
//! Per-tab resource flags, applied only to HTTP(S) subresource GETs.
#[derive(Clone, Copy, Default)]
pub struct Filter(u8);

impl Filter {
    pub fn from_flags(flags: u8) -> Self {
        Self(flags)
    }
    pub fn enabled(self) -> bool {
        self.0 != 0
    }
    pub fn resource(
        self,
        main: bool,
        method: &str,
        scheme: &str,
        top: &str,
        host: &str,
        path: &str,
    ) -> bool {
        ignite_native::portable::resource(main, method, scheme, top, host, path, self.0)
    }
    pub fn blocks(self, top: &str, host: &str, path: &str) -> bool {
        ignite_native::portable::desktop_block(top, host, path, self.0)
    }
}
