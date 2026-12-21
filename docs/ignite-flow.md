# Ignite Flow: request admission v0

Implemented in `crates/ignite-network` as a standalone, dependency-free Rust policy. This is not yet in Servo's fetch path.

## Behavior

- Bounded pending requests and global in-flight work.
- Independent per-network-partition, per-origin request budgets.
- Four priorities, FIFO ties, monotonic-time aging, and dispatch past saturated scopes.
- Additive increase after a window of successful completions and multiplicative decrease on explicitly classified congestion.
- No duplicate requests, automatic retries, transport cancellation, DNS, sockets, TLS, or protocol changes.
- Idle scope state is reclaimed immediately; adaptation therefore applies only to overlapping work in a busy scope. Queue selection is a bounded linear scan, a straightforward baseline for future profiling.

The limits are admitted requests, NOT connection counts or HTTP/2/3 stream limits. This is a policy experiment, not TCP congestion control. Defaults are initial hypotheses, not tuned production values.

## Engine contract

A future Servo adapter must supply canonical network isolation and origin keys (including scheme/host/port), and engine-derived resource priorities. It must retain full request ownership, enforce existing origin, redirect, HTTP cache, credentials, TLS and protocol rules, report congestion only when supported by transport/server signals, respect Retry-After, and release permits exactly once when transport work actually ends. A queue-full result is backpressure, not a reason to drop a request. Do not apply a second independent connection pool. Evaluate HTTP/2 and HTTP/3 multiplexing separately. In particular the current model does not enforce an aggregate per-origin budget across separate partitions; the existing transport cap must remain authoritative. No speculative unsafe requests.

## Verify

```sh
cargo test -p ignite-network
cargo run -p ignite-network --release --example flow_model
```

The model submits 24 background and four critical requests at time zero, four concurrent slots, and fixed 10 ms service. FIFO uses identical limits with uniform priority. The assertions compare critical completion and total makespan. These synthetic times show scheduling behavior only; they are not measured latency or speed gains on real websites.

## Next

Inspect Servo's actual fetch lifecycle, add a feature-gated adapter with a stock-policy fallback and cancellation/redirect tests, then compare on the same runner with request-level telemetry and realistic fixtures. Profile before adding C/C++, SIMD, assembly or GPU code. No unsafe code or external dependencies were needed here.
