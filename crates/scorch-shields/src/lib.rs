// SPDX-License-Identifier: MPL-2.0
//! Ignite Guard: local, label-boundary matching of canonical DNS names.
//! Only the engine decides which requests are eligible third-party subresources.

use ignite_native::decisions::GUARD_STARTER as STARTER;

#[derive(Debug)]
pub struct Guard {
    rules: ignite_native::portable::policies::Rules,
}

impl Guard {
    pub fn new(blocked: &str, exceptions: &str) -> Self {
        Self {
            rules: ignite_native::portable::policies::Rules::new(blocked, exceptions),
        }
    }

    pub fn configured() -> Option<&'static Self> {
        static POLICY: std::sync::OnceLock<Option<Guard>> = std::sync::OnceLock::new();
        POLICY
            .get_or_init(|| {
                std::env::var_os("SCORCH_EXPERIMENTAL_GUARD")
                    .is_some_and(|v| v == "1")
                    .then(|| {
                        let extra = std::env::var("SCORCH_GUARD_BLOCK").unwrap_or_default();
                        let allow = std::env::var("SCORCH_GUARD_ALLOW_SITES").unwrap_or_default();
                        Self::new(&format!("{STARTER},{extra}"), &allow)
                    })
            })
            .as_ref()
    }

    /// Inputs are ASCII, normalized by Servo. Exceptions refer to the top site.
    pub fn blocks(&self, site: &str, target: &str) -> bool {
        self.rules.blocks(site, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_rules_are_stable_across_request_threads() {
        let rules = Guard::new("ads.test", "news.test");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..128 {
                        assert!(rules.blocks("shop.test", "cdn.ads.test"));
                        assert!(!rules.blocks("news.test", "cdn.ads.test"));
                    }
                });
            }
        });
    }

    #[test]
    fn suffixes_are_label_bounded_and_exceptions_are_local() {
        let guard = Guard::new(" Ads.TEST.,invalid,*.test,https://bad.test", "news.test");
        assert!(guard.blocks("shop.test", "a.ads.test."));
        assert!(guard.blocks("shop.test", "ads.test"));
        assert!(!guard.blocks("news.test", "a.ads.test"));
        assert!(!guard.blocks("shop.test", "notads.test"));
        assert!(!guard.blocks("shop.test", "ads.test.example"));
        assert!(!guard.blocks("shop.test", "bad.test"));
        assert!(!guard.blocks("ads.test", "ads.test"));
    }
}
