// SPDX-License-Identifier: MPL-2.0
//! The browser gate needs only IDs. The standalone scheduler additionally
//! returns the original Rust-owned Dispatch to callers that request it.
use super::*;
use ignite_native::portable::policies::{Flow, Rejected};

fn event(outcome: Outcome) -> u64 {
    match outcome {
        Outcome::Success => 0,
        Outcome::Congested => 1,
        Outcome::OtherFailure => 2,
        Outcome::Cancelled => 3,
    }
}

/// One scheduler per browser context. Waiters retain their own fetch futures.
#[derive(Debug)]
pub struct Gate(Flow);

impl Gate {
    pub fn new(c: Config) -> Result<Self, ConfigError> {
        Flow::new(c).map(Self).ok_or(ConfigError::InvalidLimits)
    }

    pub fn try_admit(&mut self, scope: Scope) -> Result<RequestId, Scope> {
        self.0
            .submit(&scope.partition, &scope.origin, 0, 0, true)
            .map(RequestId)
            .map_err(|_| scope)
    }

    pub fn enqueue(
        &mut self,
        scope: &Scope,
        priority: Priority,
        now: u64,
    ) -> Result<RequestId, EnqueueError> {
        self.0
            .submit(&scope.partition, &scope.origin, priority as u64, now, false)
            .map(RequestId)
            .map_err(|error| match error {
                Rejected::Full => EnqueueError::QueueFull,
                Rejected::IdExhausted => EnqueueError::IdExhausted,
            })
    }

    /// Returns (wake other waiters, claimed by this waiter).
    pub fn poll(&mut self, now: u64, id: Option<RequestId>) -> (bool, bool) {
        self.0.poll(now, id.map(|v| v.0))
    }

    /// None withdraws a waiter. Only an actual permit reports an outcome.
    pub fn release(&mut self, id: RequestId, outcome: Option<Outcome>, now: u64) -> bool {
        self.0.release(id.0, outcome.map_or(4, event), now)
    }

    /// Active (including reservations), then queued.
    pub fn counts(&self) -> (usize, usize) {
        let (queued, active) = self.0.counts();
        (active, queued)
    }
}

#[derive(Debug)]
pub struct Scheduler {
    gate: Gate,
    payloads: HashMap<RequestId, Dispatch>,
}

impl Scheduler {
    pub fn new(c: Config) -> Result<Self, ConfigError> {
        Ok(Self {
            gate: Gate::new(c)?,
            payloads: HashMap::new(),
        })
    }

    pub fn try_admit(&mut self, scope: Scope) -> Result<RequestId, Scope> {
        self.gate.try_admit(scope)
    }

    pub fn enqueue(
        &mut self,
        scope: Scope,
        priority: Priority,
        now_ms: u64,
    ) -> Result<RequestId, EnqueueError> {
        let id = self.gate.enqueue(&scope, priority, now_ms)?;
        self.payloads.insert(
            id,
            Dispatch {
                id,
                scope,
                priority,
            },
        );
        Ok(id)
    }

    pub fn dispatch(&mut self, now_ms: u64) -> Option<Dispatch> {
        let id = RequestId(self.gate.0.dispatch(now_ms)?);
        Some(
            self.payloads
                .remove(&id)
                .expect("Blood returned an unknown request"),
        )
    }
    pub fn cancel_queued(&mut self, id: RequestId) -> bool {
        if !self.gate.0.finish(id.0, 4) {
            return false;
        }
        self.payloads
            .remove(&id)
            .expect("Blood cancelled an unknown request");
        true
    }
    pub fn complete(&mut self, id: RequestId, outcome: Outcome) -> bool {
        self.gate.0.finish(id.0, event(outcome))
    }
    pub fn queued(&self) -> usize {
        self.payloads.len()
    }
    pub fn in_flight(&self) -> usize {
        self.gate.0.counts().1
    }
    pub fn scope_limit(&self, scope: &Scope) -> Option<usize> {
        self.gate.0.limit(&scope.partition, &scope.origin)
    }
}
