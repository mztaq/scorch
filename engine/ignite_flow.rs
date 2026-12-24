// SPDX-License-Identifier: MPL-2.0
//! Experimental Servo HTTP request-admission adapter.
//! The transport, fetch security checks and cache remain entirely owned by Servo.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use http::Method;
use ignite_network::{Config, EnqueueError, Outcome, Priority, RequestId, Scheduler, Scope};
use net_traits::pub_domains::Site;
use net_traits::request::{Destination, Request, RequestMode};
use parking_lot::Mutex;
use tokio::sync::Notify;

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("SCORCH_EXPERIMENTAL_FLOW").is_some_and(|v| v == "1")
    })
}

/// Only schedule ordinary, finite render resources with known engine-provided
/// partition keys. Never invent a key or change the actual fetch semantics.
pub fn classify(request: &Request) -> Option<(Scope, Priority)> {
    if request.method != Method::GET ||
        request.body.is_some() ||
        request.keep_alive ||
        request.synchronous ||
        matches!(request.mode, RequestMode::WebSocket { .. } | RequestMode::Navigate)
    {
        return None;
    }
    let priority = match request.destination {
        Destination::Style => Priority::Critical,
        Destination::Script | Destination::Font => Priority::High,
        Destination::Image => Priority::Normal,
        _ => return None,
    };
    let Site::Tuple { scheme, host } = request.client.as_ref()?.network_partition_key.as_ref()? else {
        return None;
    };
    let url = request.current_url();
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some((
        Scope {
            partition: format!("{scheme}://{host}"),
            origin: url.origin().ascii_serialization().to_string(),
        },
        crate::ignite_runtime::priority(request, priority),
    ))
}

struct State {
    scheduler: Scheduler,
    ready: HashSet<RequestId>,
}

/// One gate per HttpState, keeping normal and private browsing separate.
pub struct FlowGate {
    state: Mutex<State>,
    changed: Notify,
    epoch: Instant,
    recall: Option<Box<Mutex<ignite_predict::Recall>>>,
}

impl Default for FlowGate {
    fn default() -> Self {
        // A four-request starting window serialized the delayed image
        // fixture. Give uncongested origins a larger, still bounded window.
        // Keep the global cap and let real congestion reduce the window.
        // Legacy is available only for same-binary benchmark comparisons.
        let benchmark = enabled() &&
            std::env::var_os("SCORCH_BENCH_FLOW").is_some_and(|v| v == "1");
        let legacy = benchmark &&
            std::env::var_os("SCORCH_BENCH_FLOW_PROFILE").is_some_and(|v| v == "legacy");
        let profile = if legacy { "legacy" } else { "tuned" };
        if benchmark {
            eprintln!("Scorch Flow benchmark: profile={profile}");
        }
        Self::with_config(Self::profile_config(legacy))
    }
}

impl FlowGate {
    /// Private contexts and test defaults never allocate a predictor.
    pub fn public() -> Self {
        let mut gate = Self::default();
        if enabled() && ["SCORCH_EXPERIMENTAL_GRAPH", "SCORCH_EXPERIMENTAL_RECALL"]
            .iter().all(|name| std::env::var_os(name).is_some_and(|v| v == "1"))
        {
            gate.recall = Some(Box::default());
        }
        gate
    }

    pub fn clear_recall(&self) {
        if let Some(history) = &self.recall {
            *history.lock() = Default::default();
        }
    }

    pub fn classify_for_load(&self, request: &Request) -> Option<(Scope, Priority)> {
        use net_traits::request::{Initiator, ParserMetadata};
        let (scope, mut priority) = classify(request)?;
        if let Some(history) = &self.recall {
            let url = request.current_url();
            if request.initiator == Initiator::Prefetch || !url.username().is_empty() ||
                url.password().is_some() || request.headers.contains_key(http::header::AUTHORIZATION)
            {
                return Some((scope, priority));
            }
            let (kind, boost, hinted) = match request.destination {
                Destination::Image => (0, Priority::High, request.preload_id.is_some()),
                Destination::Font => (1, Priority::Critical, request.preload_id.is_some()),
                Destination::Script => (2, Priority::Critical,
                    request.parser_metadata == ParserMetadata::ParserInserted),
                _ => return Some((scope, priority)),
            };
            if history.lock().predict(&scope, kind, url.as_str(), hinted, self.now_ms()) {
                priority = boost;
            }
        }
        Some((scope, priority))
    }

    pub fn profile_config(legacy: bool) -> Config {
        if legacy {
            Config::default()
        } else {
            Config {
                initial_per_scope: 16,
                max_per_scope: 24,
                ..Config::default()
            }
        }
    }

    pub fn with_config(config: Config) -> Self {
        Self {
            state: Mutex::new(State {
                scheduler: Scheduler::new(config).expect("valid Flow configuration"),
                ready: HashSet::new(),
            }),
            changed: Notify::new(),
            epoch: Instant::now(),
            recall: None,
        }
    }

    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    fn pump(&self, state: &mut State) -> bool {
        let mut changed = false;
        while state.scheduler.queued() != 0 {
            let Some(dispatch) = state.scheduler.dispatch(self.now_ms()) else { break };
            state.ready.insert(dispatch.id);
            changed = true;
        }
        changed
    }

    /// Wait for admission without blocking the async runtime. A full scheduler
    /// queue means backpressure; the caller's existing fetch future waits for
    /// space instead of dropping or starting an extra network request.
    pub async fn acquire(self: &Arc<Self>, scope: Scope, priority: Priority) -> Option<Permit> {
        static BENCHMARK: OnceLock<bool> = OnceLock::new();
        let started = BENCHMARK.get_or_init(|| {
            std::env::var_os("SCORCH_BENCH_FLOW").is_some_and(|v| v == "1")
        }).then(Instant::now);
        let direct = self.state.lock().scheduler.try_admit(scope);
        let scope = match direct {
            Ok(id) => return Some(self.permit(id, started)),
            Err(scope) => scope,
        };
        let mut registration = Registration {
            gate: self.clone(),
            id: None,
        };
        loop {
            // Register before examining state to avoid a lost notification.
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let granted = {
                let mut state = self.state.lock();
                if registration.id.is_none() {
                    match state.scheduler.enqueue(scope.clone(), priority, self.now_ms()) {
                        Ok(id) => registration.id = Some(id),
                        Err(EnqueueError::QueueFull) => {},
                        // Exhaustion cannot be reached in a practical browser
                        // session. Preserve upstream behavior rather than panic.
                        Err(EnqueueError::IdExhausted) => return None,
                    }
                }
                if self.pump(&mut state) {
                    self.changed.notify_waiters();
                }
                registration.id.is_some_and(|id| state.ready.remove(&id))
            };
            if granted {
                return Some(self.permit(registration.id.take().expect("granted request"), started));
            }
            notified.await;
        }
    }

    fn permit(self: &Arc<Self>, id: RequestId, started: Option<Instant>) -> Permit {
        if let Some(started) = started {
            eprintln!("Scorch Flow benchmark: admitted wait_us={}", started.elapsed().as_micros());
        }
        Permit { gate: self.clone(), id: Some(id) }
    }

    fn release(&self, id: RequestId, outcome: Outcome, waiting: bool) {
        let mut state = self.state.lock();
        if waiting && state.scheduler.cancel_queued(id) {
            // The pending request never started.
        } else {
            state.ready.remove(&id);
            state.scheduler.complete(id, outcome);
        }
        self.pump(&mut state);
        self.changed.notify_waiters();
    }

    /// Counts for integration tests; no origin or URL data is exposed.
    pub fn counts(&self) -> (usize, usize) {
        let state = self.state.lock();
        (state.scheduler.in_flight(), state.scheduler.queued())
    }
}

/// If a queued future is cancelled, remove its pending entry or reclaim its
/// reserved but unclaimed grant. Never release a live transport's permit here.
struct Registration {
    gate: Arc<FlowGate>,
    id: Option<RequestId>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.gate.release(id, Outcome::Cancelled, true);
        }
    }
}

/// Owned by the request until headers/body ownership transfers to the spawned
/// response body task. Early returns and dropped tasks release it exactly once.
pub struct Permit {
    gate: Arc<FlowGate>,
    id: Option<RequestId>,
}

impl Permit {
    pub fn finish(mut self, outcome: Outcome) {
        if let Some(id) = self.id.take() {
            self.gate.release(id, outcome, false);
        }
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.gate.release(id, Outcome::OtherFailure, false);
        }
    }
}
