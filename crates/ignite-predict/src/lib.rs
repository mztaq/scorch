// SPDX-License-Identifier: MPL-2.0
//! Recall remembers explicit loading hints, never response data or URLs.
//! A match only changes priority for a request the browser already selected.
use std::hash::{BuildHasher, Hash, RandomState};

#[cfg(not(ignite_blood))]
const SLOTS: usize = 128;
#[cfg(any(not(ignite_blood), test))]
const LIFETIME_MS: u64 = 120_000;

pub struct Recall {
    keys: RandomState,
    #[cfg(ignite_blood)]
    hints: ignite_native::portable::policies::Hints,
    #[cfg(not(ignite_blood))]
    hints: [Option<(u64, u64)>; SLOTS],
}

impl Default for Recall {
    fn default() -> Self {
        Self {
            keys: RandomState::new(),
            #[cfg(ignite_blood)]
            hints: Default::default(),
            #[cfg(not(ignite_blood))]
            hints: [None; SLOTS],
        }
    }
}

impl Recall {
    /// Direct-mapped, one-use hints. Collisions evict rather than grow memory.
    /// Include the engine partition, resource origin, kind and URL in the key.
    pub fn predict(
        &mut self,
        scope: &impl Hash,
        kind: u8,
        url: &str,
        hinted: bool,
        now_ms: u64,
    ) -> bool {
        // Bound host hashing even for rejected inputs.
        if url.len() > 2048 {
            return false;
        }
        #[cfg(ignite_blood)]
        {
            self.hints
                .predict(self.keys.hash_one((scope, kind, url)), url, hinted, now_ms)
        }
        #[cfg(not(ignite_blood))]
        {
            if !url.starts_with("https://") || url.contains(['?', '#']) {
                return false;
            }
            let key = self.keys.hash_one((scope, kind, url));
            let slot = &mut self.hints[key as usize % SLOTS];
            if hinted {
                *slot = Some((key, now_ms));
            } else if let Some((stored, time)) = *slot {
                if stored == key {
                    *slot = None;
                    return now_ms >= time && now_ms - time <= LIFETIME_MS;
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_use_within_partition_and_lifetime() {
        let mut history = Recall::default();
        let url = "https://cdn.test/font";
        assert!(!history.predict(&1, 1, url, true, 10));
        assert!(!history.predict(&2, 1, url, false, 20));
        assert!(!history.predict(&1, 2, url, false, 20));
        assert!(history.predict(&1, 1, url, false, 20));
        assert!(!history.predict(&1, 1, url, false, 21));
        history.predict(&1, 1, url, true, 30);
        assert!(!history.predict(&1, 1, url, false, LIFETIME_MS + 31));
    }

    #[test]
    fn ignores_queries_fragments_and_plain_http() {
        let mut history = Recall::default();
        for url in ["http://a.test/", "https://a.test/?q", "https://a.test/#x"] {
            history.predict(&1, 0, url, true, 0);
            assert!(!history.predict(&1, 0, url, false, 1));
        }
    }
}
