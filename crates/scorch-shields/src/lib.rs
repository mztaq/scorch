// SPDX-License-Identifier: MPL-2.0
//! Ignite Guard: local, label-boundary matching of canonical DNS names.
//! Only the engine decides which requests are eligible third-party subresources.

#[cfg(not(ignite_blood))]
use std::collections::HashSet;

const STARTER: &str = "doubleclick.net,googlesyndication.com,google-analytics.com,adnxs.com";

#[derive(Debug)]
pub struct Guard {
    #[cfg(ignite_blood)]
    rules: ignite_native::portable::policies::Rules,
    #[cfg(not(ignite_blood))]
    blocked: HashSet<String>,
    #[cfg(not(ignite_blood))]
    exceptions: HashSet<String>,
}

#[cfg(not(ignite_blood))]
fn domains(list: &str) -> HashSet<String> {
    list.split(',')
        .map(|s| s.trim().trim_end_matches('.').to_ascii_lowercase())
        .filter(|s| {
            s.len() <= 253
                && s.contains('.')
                && s.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        })
        .collect()
}

impl Guard {
    pub fn new(blocked: &str, exceptions: &str) -> Self {
        #[cfg(ignite_blood)]
        {
            Self {
                rules: ignite_native::portable::policies::Rules::new(blocked, exceptions),
            }
        }
        #[cfg(not(ignite_blood))]
        Self {
            blocked: domains(blocked),
            exceptions: domains(exceptions),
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
        #[cfg(ignite_blood)]
        {
            self.rules.blocks(site, target)
        }
        #[cfg(not(ignite_blood))]
        {
            let site = site.trim_end_matches('.');
            let mut host = target.trim_end_matches('.');
            if self.exceptions.contains(site) || host == site {
                return false;
            }
            loop {
                if self.blocked.contains(host) {
                    return true;
                }
                match host.split_once('.') {
                    Some((_, suffix)) => host = suffix,
                    None => return false,
                }
            }
        }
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
