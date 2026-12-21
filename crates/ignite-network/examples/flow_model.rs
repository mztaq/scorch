// SPDX-License-Identifier: MPL-2.0
//! Deterministic admission-policy model, not a browser or network benchmark.
use ignite_network::{Config, Outcome, Priority, Scheduler, Scope};
use std::collections::HashSet;

fn simulate(prioritized: bool) -> (u64, u64, u64) {
    let mut scheduler = Scheduler::new(Config {
        max_in_flight: 4,
        max_queued: 32,
        min_per_scope: 4,
        initial_per_scope: 4,
        max_per_scope: 4,
        aging_ms: 1000,
    })
    .unwrap();
    let scope = Scope {
        partition: "fixture".into(),
        origin: "http://loopback".into(),
    };
    let mut critical = HashSet::new();
    for i in 0..28 {
        let priority = if prioritized && i >= 24 {
            Priority::Critical
        } else {
            Priority::Normal
        };
        let id = scheduler.enqueue(scope.clone(), priority, 0).unwrap();
        if i >= 24 {
            critical.insert(id);
        }
    }
    let mut now = 0;
    let mut completion_times = Vec::new();
    while scheduler.queued() > 0 {
        let mut batch = Vec::new();
        while let Some(request) = scheduler.dispatch(now) {
            batch.push(request.id);
        }
        assert!(!batch.is_empty());
        now += 10;
        for id in batch {
            assert!(scheduler.complete(id, Outcome::Success));
            if critical.contains(&id) {
                completion_times.push(now);
            }
        }
    }
    assert_eq!(completion_times.len(), 4);
    assert_eq!(scheduler.in_flight(), 0);
    (
        completion_times[0],
        *completion_times.last().unwrap(),
        now,
    )
}

fn main() {
    let fifo = simulate(false);
    let flow = simulate(true);
    assert_eq!(fifo, (70, 70, 70));
    assert_eq!(flow, (10, 10, 70));
    println!(
        "{{\"model\":\"fixed-10ms-service\",\"fifo_first_critical_ms\":{},\"fifo_last_critical_ms\":{},\"fifo_all_ms\":{},\"flow_first_critical_ms\":{},\"flow_last_critical_ms\":{},\"flow_all_ms\":{}}}",
        fifo.0, fifo.1, fifo.2, flow.0, flow.1, flow.2
    );
}
