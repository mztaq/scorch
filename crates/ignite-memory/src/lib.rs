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
        #[cfg(ignite_blood)]
        {
            let (entries, variants, max_body) = ignite_native::portable::policies::budget(private);
            Self {
                entries,
                variants,
                max_body,
            }
        }
        #[cfg(not(ignite_blood))]
        Self {
            entries: if private { 256 } else { 1024 },
            variants: 8,
            max_body: if private { 2 << 20 } else { 8 << 20 },
        }
    }

    /// A retention policy for declared lengths. Unknown or compressed bodies
    /// are deliberately excluded because their decoded size is not bounded.
    pub fn admits(self, length: Option<u64>, encoded: bool) -> bool {
        #[cfg(ignite_blood)]
        {
            ignite_native::portable::policies::admits(self.max_body, length, encoded)
        }
        #[cfg(not(ignite_blood))]
        {
            !encoded && length.is_some_and(|n| n <= self.max_body)
        }
    }

    /// Return the oldest completed variant, never an entry with waiting readers.
    pub fn victim(self, mut complete: impl Iterator<Item = bool>) -> Option<usize> {
        #[cfg(ignite_blood)]
        {
            // The browser has eight variants. Keep longer public iterators bounded too.
            let mut flags = [0; 8];
            let mut base = 0;
            loop {
                let mut len = 0;
                for done in complete.by_ref().take(flags.len()) {
                    flags[len] = u8::from(done);
                    len += 1;
                    // Avoid inspecting later resources after finding a completed one.
                    if done {
                        break;
                    }
                }
                if let Some(i) = ignite_native::portable::policies::victim(&flags[..len]) {
                    return Some(base + i);
                }
                if len < flags.len() {
                    return None;
                }
                base += len;
            }
        }
        #[cfg(not(ignite_blood))]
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
        assert_eq!(public.victim((0..19).map(|i| i == 17)), Some(17));
        assert_eq!(public.victim(std::iter::empty()), None);
        let mut statuses = [false, true, false].into_iter();
        assert_eq!(public.victim(&mut statuses), Some(1));
        assert_eq!(statuses.next(), Some(false));
        assert_eq!(public.victim([false; 16].into_iter()), None);
    }
}
