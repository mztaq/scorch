// SPDX-License-Identifier: MPL-2.0
//! Safe host bindings to the request exports in the generated ignite.h.
#![deny(unsafe_code)]
use super::ffi::*;
use std::sync::Mutex;

pub use super::ffi::Config;
const _: () = assert!(size_of::<Config>() == 48);
impl Config {
    pub fn profile(legacy: bool) -> Self {
        ignite_flow_profile(legacy)
    }
}
impl Default for Config {
    fn default() -> Self {
        Self::profile(true)
    }
}

// Generated wrappers register the thread and check the trap record. Blood
// owns each shared box until Drop. Even read-only access needs serialization
// because a busy handle is rejected by the Blood runtime.
#[derive(Debug)]
pub struct Flow(Mutex<u64>);

#[derive(Debug)]
pub enum Rejected {
    Full,
    IdExhausted,
}

fn found(status: u64) -> bool {
    match status {
        1 => true,
        2 => false,
        _ => panic!("invalid Blood Flow status {status}"),
    }
}

impl Flow {
    pub fn new(c: Config) -> Option<Self> {
        let h = ignite_flow_new(
            c.max_in_flight as u64,
            c.max_queued as u64,
            c.min_per_scope as u64,
            c.initial_per_scope as u64,
            c.max_per_scope as u64,
            c.aging_ms,
        );
        (h != 0).then(|| Self(Mutex::new(h)))
    }
    pub fn submit(
        &mut self,
        p: &str,
        o: &str,
        priority: u64,
        now: u64,
        direct: bool,
    ) -> Result<u64, Rejected> {
        let h = *self.0.get_mut().unwrap();
        let mut id = 0;
        match ignite_flow_submit(
            h,
            p.as_bytes(),
            o.as_bytes(),
            priority,
            now,
            direct.into(),
            &mut id,
        ) {
            1 => Ok(id),
            2 => Err(Rejected::Full),
            3 => Err(Rejected::IdExhausted),
            status => panic!("invalid Blood submission status {status}"),
        }
    }
    pub fn dispatch(&mut self, now: u64) -> Option<u64> {
        let h = *self.0.get_mut().unwrap();
        let mut id = 0;
        found(ignite_flow_dispatch(h, now, &mut id)).then_some(id)
    }
    pub fn finish(&mut self, id: u64, event: u64) -> bool {
        let h = *self.0.get_mut().unwrap();
        found(ignite_flow_finish(h, id, event))
    }
    pub fn counts(&self) -> (usize, usize) {
        let h = self.0.lock().unwrap();
        let (mut queued, mut active) = (0, 0);
        assert_eq!(ignite_flow_counts(*h, &mut queued, &mut active), 1);
        (queued as usize, active as usize)
    }
    pub fn limit(&self, p: &str, o: &str) -> Option<usize> {
        let h = self.0.lock().unwrap();
        let mut value = 0;
        found(ignite_flow_limit(
            *h,
            p.as_bytes(),
            o.as_bytes(),
            &mut value,
        ))
        .then_some(value as usize)
    }
    pub fn poll(&mut self, now: u64, id: Option<u64>) -> (bool, bool) {
        let h = *self.0.get_mut().unwrap();
        let status = ignite_gate_poll(h, now, id.unwrap_or(u64::MAX));
        assert!(matches!(status, 1 | 3 | 5 | 7));
        (status & 2 != 0, status & 4 != 0)
    }
    pub fn release(&mut self, id: u64, event: u64, now: u64) -> bool {
        let h = *self.0.get_mut().unwrap();
        found(ignite_gate_release(h, id, event, now))
    }
}
impl Drop for Flow {
    fn drop(&mut self) {
        let h = *self.0.get_mut().unwrap_or_else(|e| e.into_inner());
        ignite_flow_free(h);
    }
}

#[derive(Debug)]
pub struct Rules(Mutex<u64>);
impl Rules {
    pub fn new(block: &str, allow: &str) -> Self {
        let h = ignite_guard_new(block.as_bytes(), allow.as_bytes());
        assert_ne!(h, 0, "Blood Guard initialization failed");
        Self(Mutex::new(h))
    }
    pub fn blocks(&self, site: &str, target: &str) -> bool {
        let h = self.0.lock().unwrap();
        ignite_guard_blocks(*h, site.as_bytes(), target.as_bytes())
    }
}
impl Drop for Rules {
    fn drop(&mut self) {
        let h = *self.0.get_mut().unwrap_or_else(|e| e.into_inner());
        ignite_guard_free(h);
    }
}

pub struct Hints(u64);
impl Default for Hints {
    fn default() -> Self {
        // Servo creates Recall only for public contexts.
        let h = ignite_recall_new(false);
        assert_ne!(h, 0, "Blood Recall initialization failed");
        Self(h)
    }
}
impl Hints {
    pub fn predict(&mut self, key: u64, url: &str, hinted: bool, now: u64) -> bool {
        ignite_recall_predict(self.0, key, url.as_bytes(), hinted, now)
    }
}
impl Drop for Hints {
    fn drop(&mut self) {
        ignite_recall_free(self.0);
    }
}

// Blood evaluates these fixed policies while generating the host bindings.
// Only these finite inputs are indexed. No browsing data is cached here.
#[inline]
pub fn priority(node: u64, parser: bool, preload: bool, prefetch: bool) -> u64 {
    let flags = parser as usize | ((preload as usize) << 1) | ((prefetch as usize) << 2);
    PRIORITY
        .get(node as usize)
        .map_or(3, |row| u64::from(row[flags]))
}
#[inline]
pub fn allow_store(partitioned: bool, has_site: bool) -> bool {
    STORE[partitioned as usize][has_site as usize]
}
#[inline]
pub fn url_disk(partitioned: bool) -> bool {
    URL_DISK[partitioned as usize]
}
#[inline]
pub fn budget(private: bool) -> (usize, usize, u64) {
    BUDGET[private as usize]
}
pub fn admits(max_body: u64, length: Option<u64>, encoded: bool) -> bool {
    let body = Body {
        length: length.unwrap_or_default(),
        known: length.is_some(),
        encoded,
    };
    ignite_memory_admits(max_body, &body)
}
pub fn victim(flags: &[u8]) -> Option<usize> {
    let i = ignite_memory_victim(flags) as usize;
    (i < flags.len()).then_some(i)
}
