// SPDX-License-Identifier: MPL-2.0
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Waker};
use std::time::Duration;

use ignite_network::{Config, Outcome, Priority, Scope};
use net::ignite_flow::FlowGate;
use tokio::time::timeout;

// Poll exactly once without enabling extra futures crate features.
fn assert_pending<F: Future>(future: Pin<&mut F>) {
    let mut context = Context::from_waker(Waker::noop());
    assert!(future.poll(&mut context).is_pending());
}

fn scope(origin: &str) -> Scope {
    Scope {
        partition: "https://top.example".into(),
        origin: origin.into(),
    }
}

fn gate(max_in_flight: usize, max_queued: usize) -> Arc<FlowGate> {
    Arc::new(FlowGate::with_config(Config {
        max_in_flight,
        max_queued,
        min_per_scope: 1,
        initial_per_scope: 1,
        max_per_scope: 1,
        aging_ms: 500,
    }))
}

#[tokio::test]
async fn ignite_flow_tuned_window_and_congestion() {
    assert_eq!(FlowGate::profile_config(true).initial_per_scope, 4);
    let config = FlowGate::profile_config(false);
    assert_eq!(config.initial_per_scope, 16);
    assert_eq!(config.max_per_scope, 24);
    assert_eq!(config.max_in_flight, 32);
    let gate = Arc::new(FlowGate::with_config(config));
    let mut held = Vec::new();
    for _ in 0..16 {
        held.push(timeout(Duration::from_secs(1),
            gate.acquire(scope("https://a.example"), Priority::Normal))
            .await.unwrap().unwrap());
    }
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Critical));
    assert_pending(queued.as_mut());
    assert_eq!(gate.counts(), (16, 1));
    // Congestion halves the window to 8; live permits are not revoked.
    held.pop().unwrap().finish(Outcome::Congested);
    for _ in 0..7 {
        held.pop().unwrap().finish(Outcome::Cancelled);
    }
    assert_eq!(gate.counts(), (8, 1));
    assert_pending(queued.as_mut());
    held.pop().unwrap().finish(Outcome::Cancelled);
    let next = timeout(Duration::from_secs(1), queued).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (8, 0));
    drop(next);
    drop(held);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_waiter_cancellation_and_capacity() {
    let gate = gate(1, 1);
    let held = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(queued.as_mut());
    assert_eq!(gate.counts(), (1, 1));
    let mut full = Box::pin(gate.acquire(scope("https://a.example"), Priority::High));
    assert_pending(full.as_mut());
    assert_eq!(gate.counts(), (1, 1));
    drop(queued);
    assert_eq!(gate.counts(), (1, 0));
    assert_pending(full.as_mut());
    held.finish(Outcome::Success);
    let next = timeout(Duration::from_secs(1), full).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (1, 0));
    drop(next);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_unclaimed_grant_is_released() {
    let gate = gate(1, 2);
    let held = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut queued = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(queued.as_mut());
    drop(held);
    assert_eq!(gate.counts(), (1, 0));
    // The scheduler reserved a grant, but the request future never claimed it.
    drop(queued);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_redirect_rekeys_and_old_body_retains_its_permit() {
    let gate = gate(2, 3);
    let old = gate.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut same = Box::pin(gate.acquire(scope("https://a.example"), Priority::Normal));
    assert_pending(same.as_mut());
    let redirect = timeout(
        Duration::from_secs(1),
        gate.acquire(scope("https://b.example"), Priority::Normal),
    ).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (2, 1));
    old.finish(Outcome::Success);
    let next = timeout(Duration::from_secs(1), same).await.unwrap().unwrap();
    assert_eq!(gate.counts(), (2, 0));
    drop(redirect);
    drop(next);
    assert_eq!(gate.counts(), (0, 0));
}

#[tokio::test]
async fn ignite_flow_priority_and_independent_state() {
    let public = gate(1, 3);
    let private = gate(1, 3);
    let held = public.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    let mut background = Box::pin(public.acquire(scope("https://a.example"), Priority::Background));
    let mut critical = Box::pin(public.acquire(scope("https://a.example"), Priority::Critical));
    assert_pending(background.as_mut());
    assert_pending(critical.as_mut());
    let isolated = private.acquire(scope("https://a.example"), Priority::Normal).await.unwrap();
    held.finish(Outcome::Success);
    assert_pending(background.as_mut());
    let high = timeout(Duration::from_secs(1), critical).await.unwrap().unwrap();
    high.finish(Outcome::Success);
    let low = timeout(Duration::from_secs(1), background).await.unwrap().unwrap();
    drop(low);
    drop(isolated);
    assert_eq!(public.counts(), (0, 0));
    assert_eq!(private.counts(), (0, 0));
}
