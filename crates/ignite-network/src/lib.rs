// SPDX-License-Identifier: MPL-2.0
//! Ignite Flow: bounded, priority-aware request admission.
//!
//! This policy does not open sockets or implement HTTP. The engine owns URL
//! canonicalization, partitioning, TLS, caching, redirects and cancellation.

use std::collections::HashMap;

#[cfg(ignite_blood)]
mod blood;
#[cfg(ignite_blood)]
pub use blood::{Gate, Scheduler};

#[cfg(not(ignite_blood))]
mod gate;
#[cfg(not(ignite_blood))]
pub use gate::Gate;

pub const USES_BLOOD: bool = cfg!(ignite_blood);

/// Opaque canonical keys supplied by the engine, never raw page input.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Scope {
    pub partition: String,
    pub origin: String,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RequestId(u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Priority {
    Critical = 0,
    High = 1,
    Normal = 2,
    Background = 3,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Success,
    /// An engine-classified backpressure event, not an arbitrary HTTP error.
    Congested,
    OtherFailure,
    /// The transport has confirmed that the request has stopped.
    Cancelled,
}

#[cfg(ignite_blood)]
pub use ignite_native::portable::policies::Config;

#[cfg(not(ignite_blood))]
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub max_in_flight: usize,
    pub max_queued: usize,
    pub min_per_scope: usize,
    pub initial_per_scope: usize,
    pub max_per_scope: usize,
    pub aging_ms: u64,
}

#[cfg(not(ignite_blood))]
impl Config {
    pub fn profile(legacy: bool) -> Self {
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
}

#[cfg(not(ignite_blood))]
impl Default for Config {
    fn default() -> Self {
        Self {
            max_in_flight: 32,
            max_queued: 1024,
            min_per_scope: 1,
            initial_per_scope: 4,
            max_per_scope: 6,
            aging_ms: 500,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    InvalidLimits,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnqueueError {
    QueueFull,
    IdExhausted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dispatch {
    pub id: RequestId,
    pub scope: Scope,
    pub priority: Priority,
}

#[cfg(not(ignite_blood))]
#[derive(Debug)]
struct Pending {
    request: Dispatch,
    enqueued_ms: u64,
}

#[cfg(not(ignite_blood))]
#[derive(Debug)]
struct ScopeState {
    limit: usize,
    queued: usize,
    active: usize,
    successes: usize,
}

#[cfg(not(ignite_blood))]
#[derive(Debug)]
pub struct Scheduler {
    config: Config,
    next_id: u64,
    pending: Vec<Pending>,
    active: HashMap<RequestId, Scope>,
    scopes: HashMap<Scope, ScopeState>,
}

#[cfg(not(ignite_blood))]
impl Scheduler {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        if config.max_in_flight == 0
            || config.max_queued == 0
            || config.min_per_scope == 0
            || config.min_per_scope > config.initial_per_scope
            || config.initial_per_scope > config.max_per_scope
            || config.max_per_scope > config.max_in_flight
            || config.aging_ms == 0
        {
            return Err(ConfigError::InvalidLimits);
        }
        Ok(Self {
            config,
            next_id: 0,
            pending: Vec::new(),
            active: HashMap::new(),
            scopes: HashMap::new(),
        })
    }

    /// Times must share a monotonic millisecond clock owned by the caller.
    /// A full queue is explicit backpressure; the caller retains ownership.
    pub fn enqueue(
        &mut self,
        scope: Scope,
        priority: Priority,
        now_ms: u64,
    ) -> Result<RequestId, EnqueueError> {
        if self.pending.len() >= self.config.max_queued {
            return Err(EnqueueError::QueueFull);
        }
        let id = RequestId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(EnqueueError::IdExhausted)?;
        let initial = self.config.initial_per_scope;
        let state = self.scopes.entry(scope.clone()).or_insert(ScopeState {
            limit: initial,
            queued: 0,
            active: 0,
            successes: 0,
        });
        state.queued += 1;
        self.pending.push(Pending {
            request: Dispatch {
                id,
                scope,
                priority,
            },
            enqueued_ms: now_ms,
        });
        Ok(id)
    }

    /// Grant only when no older work is waiting. On failure the caller keeps
    /// the original scope and must use ordinary priority and aging rules.
    pub fn try_admit(&mut self, scope: Scope) -> Result<RequestId, Scope> {
        if !self.pending.is_empty() || self.active.len() >= self.config.max_in_flight {
            return Err(scope);
        }
        let Some(next) = self.next_id.checked_add(1) else {
            return Err(scope);
        };
        // Reuse both strings on hits. Cloning before entry() allocated
        // another partition and origin for every parallel request.
        let state = if let Some(state) = self.scopes.get_mut(&scope) {
            state
        } else {
            self.scopes.entry(scope.clone()).or_insert(ScopeState {
                limit: self.config.initial_per_scope,
                queued: 0,
                active: 0,
                successes: 0,
            })
        };
        if state.active >= state.limit {
            return Err(scope);
        }
        let id = RequestId(self.next_id);
        self.next_id = next;
        state.active += 1;
        self.active.insert(id, scope);
        Ok(id)
    }

    /// Select the oldest request at the best effective priority whose scope
    /// has capacity. Blocked scopes do not stall independent requests.
    pub fn dispatch(&mut self, now_ms: u64) -> Option<Dispatch> {
        if self.active.len() >= self.config.max_in_flight {
            return None;
        }
        let index = self
            .pending
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let state = &self.scopes[&item.request.scope];
                state.active < state.limit
            })
            .min_by_key(|(_, item)| {
                let age = now_ms.saturating_sub(item.enqueued_ms) / self.config.aging_ms;
                let rank = (item.request.priority as u64).saturating_sub(age);
                (rank, item.request.id.0)
            })
            .map(|(index, _)| index)?;
        let request = self.pending.swap_remove(index).request;
        let state = self
            .scopes
            .get_mut(&request.scope)
            .expect("queued scope exists");
        state.queued -= 1;
        state.active += 1;
        self.active.insert(request.id, request.scope.clone());
        Some(request)
    }

    /// Cancel a queued request. Active work must be stopped by the transport
    /// and acknowledged through complete; never release its permit early.
    pub fn cancel_queued(&mut self, id: RequestId) -> bool {
        let Some(index) = self.pending.iter().position(|p| p.request.id == id) else {
            return false;
        };
        let scope = self.pending.swap_remove(index).request.scope;
        self.scopes
            .get_mut(&scope)
            .expect("queued scope exists")
            .queued -= 1;
        self.remove_idle(&scope);
        true
    }

    /// Apply additive increase / multiplicative decrease to the request limit.
    /// A lowered limit never revokes active permits. There are no auto-retries.
    pub fn complete(&mut self, id: RequestId, outcome: Outcome) -> bool {
        let Some(scope) = self.active.remove(&id) else {
            return false;
        };
        let state = self.scopes.get_mut(&scope).expect("active scope exists");
        state.active -= 1;
        match outcome {
            Outcome::Success => {
                state.successes = state.successes.saturating_add(1);
                if state.successes >= state.limit {
                    state.limit = state.limit.saturating_add(1).min(self.config.max_per_scope);
                    state.successes = 0;
                }
            }
            Outcome::Congested => {
                state.limit = (state.limit / 2).max(self.config.min_per_scope);
                state.successes = 0;
            }
            Outcome::OtherFailure => state.successes = 0,
            Outcome::Cancelled => {}
        }
        self.remove_idle(&scope);
        true
    }

    fn remove_idle(&mut self, scope: &Scope) {
        if self
            .scopes
            .get(scope)
            .is_some_and(|s| s.active == 0 && s.queued == 0)
        {
            self.scopes.remove(scope);
        }
    }

    pub fn queued(&self) -> usize {
        self.pending.len()
    }

    pub fn in_flight(&self) -> usize {
        self.active.len()
    }

    pub fn scope_limit(&self, scope: &Scope) -> Option<usize> {
        self.scopes.get(scope).map(|state| state.limit)
    }
}
