// SPDX-License-Identifier: MPL-2.0
//! Bound retention without suspending tabs or evicting in-flight responses.

#[derive(Clone, Copy)]
pub struct Budget {
    pub entries: usize,
    pub variants: usize,
    pub max_body: u64,
}

impl Budget {
    pub fn for_cache(private: bool) -> Self {
        Self {
            entries: if private { 256 } else { 1024 },
            variants: 8,
            max_body: if private { 2 << 20 } else { 8 << 20 },
        }
    }

    /// A retention policy for declared lengths. Unknown or compressed bodies
    /// are deliberately excluded because their decoded size is not bounded.
    pub fn admits(self, length: Option<u64>, encoded: bool) -> bool {
        !encoded && length.is_some_and(|n| n <= self.max_body)
    }

    /// Return the oldest completed variant, never an entry with waiting readers.
    pub fn victim(self, mut complete: impl Iterator<Item = bool>) -> Option<usize> {
        complete.position(|done| done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_retention_preserves_pending_readers() {
        let public = Budget::for_cache(false);
        let private = Budget::for_cache(true);
        assert!(private.entries < public.entries);
        assert!(public.admits(Some(public.max_body), false));
        assert!(!private.admits(Some(public.max_body), false));
        assert!(!private.admits(Some(u64::MAX), false));
        assert!(!public.admits(None, false));
        assert!(!public.admits(Some(0), true));
        assert_eq!(public.victim([false, true, true].into_iter()), Some(1));
        assert_eq!(public.victim([false, false].into_iter()), None);
    }
}
