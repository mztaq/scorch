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
        #[cfg(ignite_blood)]
        return ignite_native::portable::desktop_block(top, host, path, self.0);
        #[cfg(not(ignite_blood))]
        self.original(top, host, path)
    }
    #[cfg(any(not(ignite_blood), test))]
    pub(crate) fn original(self, top: &str, host: &str, path: &str) -> bool {
        let host = host.trim_end_matches('.');
        let third_party = |domains: &[&str]| {
            domains
                .iter()
                .any(|d| matches_domain(host, d) && !matches_domain(top, d))
        };
        let ad = self.0 & 1 != 0
            && third_party(&["doubleclick.net", "googlesyndication.com", "adnxs.com"]);
        let tracker =
            self.0 & 2 != 0 && third_party(&["google-analytics.com", "connect.facebook.net"]);
        let media = self.0 & 4 != 0
            && path.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "mp4" | "webm" | "m4v" | "mov"
                )
            });
        ad || tracker || media
    }
}

pub fn matches_domain(host: &str, rule: &str) -> bool {
    host == rule
        || host
            .strip_suffix(rule)
            .is_some_and(|prefix| prefix.ends_with('.'))
}
