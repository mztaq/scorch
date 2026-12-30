// SPDX-License-Identifier: MPL-2.0
//! Blood owns admission, IDs, timing and windows. Only the payloads needed
//! to return Servo's original Dispatch stay here while requests are queued.
use super::*;
use ignite_native::portable::policies::{Flow, Rejected};

#[derive(Debug)]
pub struct Scheduler {
    flow: Flow,
    payloads: HashMap<RequestId, Dispatch>,
}

impl Scheduler {
    pub fn new(c: Config) -> Result<Self, ConfigError> {
        let flow = Flow::new(c).ok_or(ConfigError::InvalidLimits)?;
        Ok(Self {
            flow,
            payloads: HashMap::new(),
        })
    }

    pub fn try_admit(&mut self, scope: Scope) -> Result<RequestId, Scope> {
        self.flow
            .submit(&scope.partition, &scope.origin, 0, 0, true)
            .map(RequestId)
            .map_err(|_| scope)
    }

    pub fn enqueue(
        &mut self,
        scope: Scope,
        priority: Priority,
        now_ms: u64,
    ) -> Result<RequestId, EnqueueError> {
        let id = RequestId(
            self.flow
                .submit(
                    &scope.partition,
                    &scope.origin,
                    priority as u64,
                    now_ms,
                    false,
                )
                .map_err(|error| match error {
                    Rejected::Full => EnqueueError::QueueFull,
                    Rejected::IdExhausted => EnqueueError::IdExhausted,
                })?,
        );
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
        let id = RequestId(self.flow.dispatch(now_ms)?);
        Some(
            self.payloads
                .remove(&id)
                .expect("Blood returned an unknown request"),
        )
    }
    pub fn cancel_queued(&mut self, id: RequestId) -> bool {
        if !self.flow.finish(id.0, 4) {
            return false;
        }
        self.payloads
            .remove(&id)
            .expect("Blood cancelled an unknown request");
        true
    }
    pub fn complete(&mut self, id: RequestId, outcome: Outcome) -> bool {
        let event = match outcome {
            Outcome::Success => 0,
            Outcome::Congested => 1,
            Outcome::OtherFailure => 2,
            Outcome::Cancelled => 3,
        };
        self.flow.finish(id.0, event)
    }
    pub fn queued(&self) -> usize {
        self.payloads.len()
    }
    pub fn in_flight(&self) -> usize {
        self.flow.counts().1
    }
    pub fn scope_limit(&self, scope: &Scope) -> Option<usize> {
        self.flow.limit(&scope.partition, &scope.origin)
    }
}
