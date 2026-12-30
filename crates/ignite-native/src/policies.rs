// SPDX-License-Identifier: MPL-2.0
//! Safe host bindings to the request exports in the generated ignite.h.
use super::call;
use std::sync::Mutex;

#[repr(C)]
struct Metadata {
    parser: bool,
    preload: bool,
    prefetch: bool,
}
#[repr(C)]
struct CacheKey {
    partitioned: bool,
    has_site: bool,
}
#[repr(C)]
struct Body {
    length: u64,
    known: bool,
    encoded: bool,
}

// Matches ignite_flow_Limits on the supported 64-bit hosts.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub max_in_flight: usize,
    pub max_queued: usize,
    pub min_per_scope: usize,
    pub initial_per_scope: usize,
    pub max_per_scope: usize,
    pub aging_ms: u64,
}

const _: () = assert!(size_of::<Config>() == 48);
impl Config {
    pub fn profile(legacy: bool) -> Self {
        call(|| unsafe { ignite_flow_profile(legacy) })
    }
}
impl Default for Config {
    fn default() -> Self {
        Self::profile(true)
    }
}

unsafe extern "C" {
    fn ignite_flow_profile(legacy: bool) -> Config;
    fn ignite_flow_new(
        active: u64,
        queued: u64,
        minimum: u64,
        initial: u64,
        maximum: u64,
        age: u64,
    ) -> u64;
    fn ignite_flow_free(h: u64) -> u64;
    fn ignite_flow_submit(
        h: u64,
        p: *const u8,
        n: usize,
        o: *const u8,
        m: usize,
        priority: u64,
        now: u64,
        direct: u64,
        id: *mut u64,
    ) -> u64;
    fn ignite_flow_dispatch(h: u64, now: u64, id: *mut u64) -> u64;
    fn ignite_flow_counts(h: u64, queued: *mut u64, active: *mut u64) -> u64;
    fn ignite_flow_limit(
        h: u64,
        p: *const u8,
        n: usize,
        o: *const u8,
        m: usize,
        limit: *mut u64,
    ) -> u64;
    fn ignite_flow_finish(h: u64, id: u64, event: u64) -> u64;
    fn ignite_guard_new(block: *const u8, n: usize, allow: *const u8, m: usize) -> u64;
    fn ignite_guard_free(h: u64) -> bool;
    fn ignite_guard_blocks(h: u64, site: *const u8, n: usize, target: *const u8, m: usize) -> bool;
    fn ignite_recall_new(private: bool) -> u64;
    fn ignite_recall_free(h: u64) -> bool;
    fn ignite_recall_predict(
        h: u64,
        key: u64,
        url: *const u8,
        n: usize,
        hinted: bool,
        now: u64,
    ) -> bool;
    fn ignite_priority(node: u64, meta: *const Metadata) -> u64;
    fn ignite_cache_store(key: *const CacheKey) -> bool;
    fn ignite_cache_url_disk(partitioned: bool) -> bool;
    fn ignite_memory_budget(private: bool, variants: *mut u64, max_body: *mut u64) -> u64;
    fn ignite_memory_admits(max_body: u64, body: *const Body) -> bool;
    fn ignite_memory_victim(flags: *const u8, n: usize) -> u64;
}

// SAFETY throughout: call registers the thread and checks the trap record.
// Pointers are synchronous borrows. Outputs are disjoint live locals. Blood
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
        let h = call(|| unsafe {
            ignite_flow_new(
                c.max_in_flight as u64,
                c.max_queued as u64,
                c.min_per_scope as u64,
                c.initial_per_scope as u64,
                c.max_per_scope as u64,
                c.aging_ms,
            )
        });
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
        match call(|| unsafe {
            ignite_flow_submit(
                h,
                p.as_ptr(),
                p.len(),
                o.as_ptr(),
                o.len(),
                priority,
                now,
                direct.into(),
                &mut id,
            )
        }) {
            1 => Ok(id),
            2 => Err(Rejected::Full),
            3 => Err(Rejected::IdExhausted),
            status => panic!("invalid Blood submission status {status}"),
        }
    }
    pub fn dispatch(&mut self, now: u64) -> Option<u64> {
        let h = *self.0.get_mut().unwrap();
        let mut id = 0;
        found(call(|| unsafe { ignite_flow_dispatch(h, now, &mut id) })).then_some(id)
    }
    pub fn finish(&mut self, id: u64, event: u64) -> bool {
        let h = *self.0.get_mut().unwrap();
        found(call(|| unsafe { ignite_flow_finish(h, id, event) }))
    }
    pub fn counts(&self) -> (usize, usize) {
        let h = self.0.lock().unwrap();
        let (mut queued, mut active) = (0, 0);
        assert_eq!(
            call(|| unsafe { ignite_flow_counts(*h, &mut queued, &mut active) }),
            1
        );
        (queued as usize, active as usize)
    }
    pub fn limit(&self, p: &str, o: &str) -> Option<usize> {
        let h = self.0.lock().unwrap();
        let mut value = 0;
        found(call(|| unsafe {
            ignite_flow_limit(*h, p.as_ptr(), p.len(), o.as_ptr(), o.len(), &mut value)
        }))
        .then_some(value as usize)
    }
}
impl Drop for Flow {
    fn drop(&mut self) {
        let h = *self.0.get_mut().unwrap_or_else(|e| e.into_inner());
        call(|| unsafe { ignite_flow_free(h) });
    }
}

#[derive(Debug)]
pub struct Rules(Mutex<u64>);
impl Rules {
    pub fn new(block: &str, allow: &str) -> Self {
        let h = call(|| unsafe {
            ignite_guard_new(block.as_ptr(), block.len(), allow.as_ptr(), allow.len())
        });
        assert_ne!(h, 0, "Blood Guard initialization failed");
        Self(Mutex::new(h))
    }
    pub fn blocks(&self, site: &str, target: &str) -> bool {
        let h = self.0.lock().unwrap();
        call(|| unsafe {
            ignite_guard_blocks(*h, site.as_ptr(), site.len(), target.as_ptr(), target.len())
        })
    }
}
impl Drop for Rules {
    fn drop(&mut self) {
        let h = *self.0.get_mut().unwrap_or_else(|e| e.into_inner());
        call(|| unsafe { ignite_guard_free(h) });
    }
}

pub struct Hints(u64);
impl Default for Hints {
    fn default() -> Self {
        // Servo creates Recall only for public contexts.
        let h = call(|| unsafe { ignite_recall_new(false) });
        assert_ne!(h, 0, "Blood Recall initialization failed");
        Self(h)
    }
}
impl Hints {
    pub fn predict(&mut self, key: u64, url: &str, hinted: bool, now: u64) -> bool {
        call(|| unsafe { ignite_recall_predict(self.0, key, url.as_ptr(), url.len(), hinted, now) })
    }
}
impl Drop for Hints {
    fn drop(&mut self) {
        call(|| unsafe { ignite_recall_free(self.0) });
    }
}

pub fn priority(node: u64, parser: bool, preload: bool, prefetch: bool) -> u64 {
    call(|| unsafe {
        ignite_priority(
            node,
            &Metadata {
                parser,
                preload,
                prefetch,
            },
        )
    })
}
pub fn allow_store(partitioned: bool, has_site: bool) -> bool {
    call(|| unsafe {
        ignite_cache_store(&CacheKey {
            partitioned,
            has_site,
        })
    })
}
pub fn url_disk(partitioned: bool) -> bool {
    call(|| unsafe { ignite_cache_url_disk(partitioned) })
}
pub fn budget(private: bool) -> (usize, usize, u64) {
    let (mut variants, mut max_body) = (0, 0);
    let entries = call(|| unsafe { ignite_memory_budget(private, &mut variants, &mut max_body) });
    (entries as usize, variants as usize, max_body)
}
pub fn admits(max_body: u64, length: Option<u64>, encoded: bool) -> bool {
    let body = Body {
        length: length.unwrap_or_default(),
        known: length.is_some(),
        encoded,
    };
    call(|| unsafe { ignite_memory_admits(max_body, &body) })
}
pub fn victim(flags: &[u8]) -> Option<usize> {
    let i = call(|| unsafe { ignite_memory_victim(flags.as_ptr(), flags.len()) }) as usize;
    (i < flags.len()).then_some(i)
}
