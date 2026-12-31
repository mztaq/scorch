// SPDX-License-Identifier: MPL-2.0
//! Async admission fallback for builds without Blood.
use super::*;
use std::collections::HashSet;

#[derive(Debug)]
pub struct Gate {
    scheduler: Scheduler,
    reserved: HashSet<RequestId>,
}

impl Gate {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        Ok(Self {
            scheduler: Scheduler::new(config)?,
            reserved: HashSet::new(),
        })
    }

    pub fn try_admit(&mut self, scope: Scope) -> Result<RequestId, Scope> {
        self.scheduler.try_admit(scope)
    }

    pub fn enqueue(
        &mut self,
        scope: &Scope,
        priority: Priority,
        now: u64,
    ) -> Result<RequestId, EnqueueError> {
        self.scheduler.enqueue(scope.clone(), priority, now)
    }

    fn reserve(&mut self, now: u64) -> bool {
        let mut changed = false;
        while let Some(dispatch) = self.scheduler.dispatch(now) {
            self.reserved.insert(dispatch.id);
            changed = true;
        }
        changed
    }

    pub fn poll(&mut self, now: u64, id: Option<RequestId>) -> (bool, bool) {
        let changed = self.reserve(now);
        (changed, id.is_some_and(|id| self.reserved.remove(&id)))
    }

    pub fn release(&mut self, id: RequestId, outcome: Option<Outcome>, now: u64) -> bool {
        let released = match outcome {
            Some(event) => !self.reserved.contains(&id) && self.scheduler.complete(id, event),
            None if self.reserved.remove(&id) => self.scheduler.complete(id, Outcome::Cancelled),
            None => self.scheduler.cancel_queued(id),
        };
        if released {
            self.reserve(now);
        }
        released
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.scheduler.in_flight(), self.scheduler.queued())
    }
}
