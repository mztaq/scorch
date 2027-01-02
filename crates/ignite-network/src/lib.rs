// SPDX-License-Identifier: MPL-2.0
//! Ignite Flow: bounded, priority-aware request admission.
//!
//! This policy does not open sockets or implement HTTP. The engine owns URL
//! canonicalization, partitioning, TLS, caching, redirects and cancellation.

mod blood;
pub use blood::{Gate, Scheduler};

pub const USES_BLOOD: bool = true;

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

pub use ignite_native::portable::policies::Config;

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
