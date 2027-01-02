// SPDX-License-Identifier: MPL-2.0
//! Recall remembers explicit loading hints, never response data or URLs.
//! A match only changes priority for a request the browser already selected.
use std::hash::{BuildHasher, Hash, RandomState};

#[cfg(test)]
const LIFETIME_MS: u64 = 120_000;

pub struct Recall {
    keys: RandomState,
    hints: ignite_native::portable::policies::Hints,
}

impl Default for Recall {
    fn default() -> Self {
        Self {
            keys: RandomState::new(),
            hints: Default::default(),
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
        self.hints
            .predict(self.keys.hash_one((scope, kind, url)), url, hinted, now_ms)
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
