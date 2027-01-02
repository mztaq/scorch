// SPDX-License-Identifier: MPL-2.0
use ignite_network::{Config, EnqueueError, Outcome, Priority, Scheduler, Scope};

fn scope(partition: &str, origin: &str) -> Scope {
    Scope {
        partition: partition.into(),
        origin: origin.into(),
    }
}

fn scheduler() -> Scheduler {
    Scheduler::new(Config {
        max_in_flight: 4,
        max_queued: 16,
        min_per_scope: 1,
        initial_per_scope: 2,
        max_per_scope: 4,
        aging_ms: 100,
    })
    .unwrap()
}

#[test]
fn rejects_invalid_configuration() {
    assert!(Scheduler::new(Config {
        aging_ms: 0,
        ..Config::default()
    })
    .is_err());
    assert!(Scheduler::new(Config {
        initial_per_scope: 0,
        ..Config::default()
    })
    .is_err());
}

#[test]
fn critical_priority_and_fifo_ties() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let low = s.enqueue(a.clone(), Priority::Background, 0).unwrap();
    let high = s.enqueue(a.clone(), Priority::Critical, 1).unwrap();
    let next = s.enqueue(a, Priority::Critical, 2).unwrap();
    assert_eq!(s.dispatch(2).unwrap().id, high);
    assert_eq!(s.dispatch(2).unwrap().id, next);
    assert!(s.dispatch(2).is_none());
    assert!(s.complete(high, Outcome::Success));
    assert_eq!(s.dispatch(2).unwrap().id, low);
}

#[test]
fn aging_prevents_starvation() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let low = s.enqueue(a.clone(), Priority::Background, 0).unwrap();
    s.enqueue(a, Priority::Critical, 301).unwrap();
    assert_eq!(s.dispatch(301).unwrap().id, low);
}

#[test]
fn blocked_scopes_do_not_block_others_and_partitions_are_independent() {
    let mut s = scheduler();
    let a = scope("site-a", "cdn");
    let b = scope("site-b", "cdn");
    for _ in 0..3 {
        s.enqueue(a.clone(), Priority::Critical, 0).unwrap();
    }
    for _ in 0..3 {
        s.enqueue(b.clone(), Priority::Normal, 0).unwrap();
    }
    assert_eq!(s.dispatch(0).unwrap().scope, a);
    assert_eq!(s.dispatch(0).unwrap().scope, a);
    assert_eq!(s.dispatch(0).unwrap().scope, b);
    assert_eq!(s.dispatch(0).unwrap().scope, b);
    assert_eq!(s.in_flight(), 4);
    assert_eq!(s.queued(), 2);
    assert!(s.dispatch(0).is_none());
}

#[test]
fn congestion_reduces_limit_without_revoking_other_active_work() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let ids: Vec<_> = (0..5)
        .map(|_| s.enqueue(a.clone(), Priority::Normal, 0).unwrap())
        .collect();
    s.dispatch(0).unwrap();
    s.dispatch(0).unwrap();
    assert!(s.complete(ids[0], Outcome::Congested));
    assert_eq!(s.scope_limit(&a), Some(1));
    assert_eq!(s.in_flight(), 1);
    assert!(s.dispatch(0).is_none());
    assert!(s.complete(ids[1], Outcome::Success));
    assert_eq!(s.scope_limit(&a), Some(2));
    assert!(s.dispatch(0).is_some());
    assert!(s.dispatch(0).is_some());
}

#[test]
fn successful_completions_increase_limit_with_ceiling() {
    let mut s = scheduler();
    let a = scope("site", "a");
    for _ in 0..12 {
        s.enqueue(a.clone(), Priority::Normal, 0).unwrap();
    }
    for _ in 0..10 {
        let d = s.dispatch(0).unwrap();
        assert!(s.complete(d.id, Outcome::Success));
    }
    assert_eq!(s.scope_limit(&a), Some(4));
}

#[test]
fn queue_backpressure_and_cancellation() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let ids: Vec<_> = (0..16)
        .map(|_| s.enqueue(a.clone(), Priority::Normal, 0).unwrap())
        .collect();
    assert_eq!(
        s.enqueue(a.clone(), Priority::Normal, 0),
        Err(EnqueueError::QueueFull)
    );
    assert!(s.cancel_queued(ids[15]));
    assert!(!s.cancel_queued(ids[15]));
    let active = s.dispatch(0).unwrap().id;
    assert!(!s.cancel_queued(active));
    assert_eq!(s.in_flight(), 1);
    assert!(s.complete(active, Outcome::Cancelled));
    assert!(!s.complete(active, Outcome::Success));
    assert_eq!(s.in_flight(), 0);
}

#[test]
fn idle_scopes_are_reclaimed_and_ids_not_reused() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let first = s.enqueue(a.clone(), Priority::Normal, 0).unwrap();
    assert!(s.cancel_queued(first));
    assert_eq!(s.scope_limit(&a), None);
    let second = s.enqueue(a.clone(), Priority::Normal, 1).unwrap();
    assert_ne!(first, second);
    assert_eq!(s.dispatch(1).unwrap().id, second);
    assert!(s.complete(second, Outcome::Success));
    assert_eq!(s.scope_limit(&a), None);
}

#[test]
fn immediate_admission_respects_caps_queue_and_congestion() {
    let mut s = scheduler();
    let a = scope("site", "a");
    let b = scope("site", "b");
    let first = s.try_admit(a.clone()).unwrap();
    let second = s.try_admit(a.clone()).unwrap();
    assert_eq!(s.try_admit(a.clone()), Err(a.clone()));
    let waiting = s.enqueue(a.clone(), Priority::High, 0).unwrap();
    assert_eq!(s.try_admit(b.clone()), Err(b.clone()));
    assert!(s.complete(first, Outcome::Congested));
    assert!(s.dispatch(1).is_none());
    assert!(s.complete(second, Outcome::Success));
    assert_eq!(s.dispatch(2).unwrap().id, waiting);
    assert!(s.complete(waiting, Outcome::Success));
    assert!(!s.complete(waiting, Outcome::Cancelled));
    for i in 0..4 {
        s.try_admit(scope("site", &i.to_string())).unwrap();
    }
    assert_eq!(s.try_admit(b.clone()), Err(b));
    assert_eq!(s.in_flight(), 4);
    assert_eq!(s.queued(), 0);
}

#[test]
fn permits_and_payloads_survive_worker_handoffs() {
    let a = scope("site", "https://cdn.test:443");
    let mut s = scheduler();
    let held = s.try_admit(a.clone()).unwrap();
    let first = s.enqueue(a.clone(), Priority::Background, 10).unwrap();
    let next = s.enqueue(a.clone(), Priority::Critical, 11).unwrap();
    let mut s = std::thread::spawn(move || {
        let d = s.dispatch(12).unwrap();
        assert_eq!(d.id, next);
        assert_eq!(d.priority, Priority::Critical);
        assert_eq!(d.scope, scope("site", "https://cdn.test:443"));
        assert!(s.complete(held, Outcome::Congested));
        assert!(s.dispatch(13).is_none());
        assert!(s.complete(next, Outcome::Cancelled));
        s
    })
    .join()
    .unwrap();
    let d = s.dispatch(14).unwrap();
    assert_eq!(d.id, first);
    assert_eq!(d.scope, a);
    assert_eq!(d.priority, Priority::Background);
    assert!(s.complete(first, Outcome::OtherFailure));
    assert_eq!(s.scope_limit(&a), None);
    assert_eq!((s.queued(), s.in_flight()), (0, 0));
}

#[test]
fn browser_profile_preserves_global_limits_and_age() {
    let c = Config::profile(false);
    assert_eq!((c.initial_per_scope, c.max_per_scope), (16, 24));
    assert_eq!((c.max_in_flight, c.max_queued), (32, 1024));
    assert_eq!((c.min_per_scope, c.aging_ms), (1, 500));
    let legacy = Config::profile(true);
    assert_eq!((legacy.initial_per_scope, legacy.max_per_scope), (4, 6));
}

#[test]
fn browser_gate_tracks_unclaimed_grants_across_workers() {
    use ignite_network::Gate;
    let mut gate = Gate::new(Config {
        max_in_flight: 1,
        max_queued: 2,
        initial_per_scope: 1,
        max_per_scope: 1,
        ..Config::default()
    })
    .unwrap();
    let site = scope("a", "cdn");
    let active = gate.try_admit(site.clone()).unwrap();
    let low = gate.enqueue(&site, Priority::Normal, 1).unwrap();
    let high = gate.enqueue(&site, Priority::Critical, 2).unwrap();
    assert_eq!(
        gate.enqueue(&site, Priority::High, 3),
        Err(EnqueueError::QueueFull)
    );
    assert!(!gate.release(active, None, 4));
    assert!(gate.release(active, Some(Outcome::Success), 5));
    assert_eq!(gate.counts(), (1, 1));
    let mut gate = std::thread::spawn(move || {
        assert_eq!(gate.poll(6, Some(low)), (false, false));
        assert!(!gate.release(high, Some(Outcome::Congested), 7));
        assert!(gate.release(high, None, 8));
        assert_eq!(gate.counts(), (1, 0));
        gate
    })
    .join()
    .unwrap();
    assert_eq!(gate.poll(9, Some(low)), (false, true));
    assert_eq!(gate.poll(10, Some(low)), (false, false));
    assert!(!gate.release(low, None, 11));
    assert!(gate.release(low, Some(Outcome::Success), 12));
    assert_eq!(gate.counts(), (0, 0));
}

#[test]
fn dispatch_preserves_empty_and_long_keys_without_delimiters() {
    let mut s = scheduler();
    for key in [
        scope("", ""),
        scope("a\0b", "c"),
        scope("a", "b\0c"),
        scope(&"ঢ".repeat(400), &"é".repeat(250)),
    ] {
        let id = s.enqueue(key.clone(), Priority::Background, 1).unwrap();
        let d = s.dispatch(999).unwrap();
        assert_eq!((d.id, d.scope, d.priority), (id, key, Priority::Background));
        assert_eq!((s.queued(), s.in_flight()), (0, 1));
        assert!(s.complete(id, Outcome::Success));
    }
}
