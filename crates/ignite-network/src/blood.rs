// SPDX-License-Identifier: MPL-2.0
//! Blood owns queued scopes. The browser gate returns IDs and the standalone
//! adapter materializes an owned Dispatch only when a request starts.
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
}

impl Scheduler {
    pub fn new(c: Config) -> Result<Self, ConfigError> {
        Ok(Self {
            gate: Gate::new(c)?,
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
        self.gate.enqueue(&scope, priority, now_ms)
    }

    pub fn dispatch(&mut self, now_ms: u64) -> Option<Dispatch> {
        use Priority::*;
        let (id, rank, partition, origin) = self.gate.0.take(now_ms)?;
        Some(Dispatch {
            id: RequestId(id),
            scope: Scope { partition, origin },
            priority: [Critical, High, Normal, Background][rank],
        })
    }

    pub fn cancel_queued(&mut self, id: RequestId) -> bool {
        self.gate.0.finish(id.0, 4)
    }

    pub fn complete(&mut self, id: RequestId, outcome: Outcome) -> bool {
        self.gate.0.finish(id.0, event(outcome))
    }
    pub fn queued(&self) -> usize {
        self.gate.0.counts().0
    }
    pub fn in_flight(&self) -> usize {
        self.gate.0.counts().1
    }
    pub fn scope_limit(&self, scope: &Scope) -> Option<usize> {
        self.gate.0.limit(&scope.partition, &scope.origin)
    }
}
