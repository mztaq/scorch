# Ignite Flow: request admission v1 (experimental)

The overlay in `engine/ignite_flow.rs` connects `crates/ignite-network` to Servo's HTTP fetch path. Set `SCORCH_EXPERIMENTAL_FLOW=1` before launching to enable request scheduling. Leave it unset to keep Servo's default admission behavior.

## Behavior

- Bounded pending requests and global in-flight work.
- Independent per-network-partition, per-origin request budgets.
- Four priorities, FIFO ties, monotonic-time aging, and dispatch past saturated scopes.
- Additive increase after a window of successful completions and multiplicative decrease on explicitly classified congestion.
- No duplicate requests, automatic retries, transport cancellation, DNS, sockets, TLS, or protocol changes.
- Idle scope state is reclaimed immediately; adaptation therefore applies only to overlapping work in a busy scope. Queue selection is a bounded linear scan, a straightforward baseline for future profiling.

The limits are admitted requests, NOT connection counts or HTTP/2/3 stream limits. This is a policy experiment, not TCP congestion control. The first Linux desktop A/B measured slower loading with the legacy 4–6 request scope window. The Servo adapter now starts at 16 and grows to 24 per scope, keeping the global limit of 32 and queue limit of 1024. Congestion still halves the scope limit without revoking live permits. This is a tuning hypothesis, not a validated performance gain; the generic scheduler defaults and transport caps remain unchanged.

## Engine contract

Servo adapters must supply canonical network isolation and origin keys (including scheme/host/port), and engine-derived resource priorities. It must retain full request ownership, enforce existing origin, redirect, HTTP cache, credentials, TLS and protocol rules, report congestion only when supported by transport/server signals, respect Retry-After, and release permits exactly once when transport work actually ends. A queue-full result is backpressure, not a reason to drop a request. Do not apply a second independent connection pool. Evaluate HTTP/2 and HTTP/3 multiplexing separately. In particular the current model does not enforce an aggregate per-origin budget across separate partitions; the existing transport cap must remain authoritative. No speculative unsafe requests.

## Blood workspace

The standalone Flow model and request scheduler build with Blood 0.0.28 and Clang.
They do not require Cargo, Servo or a network connection after SDK installation.
Run these commands from the repository root.

```sh
cd crates
blood check --offline
blood lint
blood test --offline --release
blood test --offline --release --seeds 64 -k "each generated request"
blood run --offline --release flow_model.main
blood build ignite --offline --release --emit staticlib --emit-header /tmp/ignite.h -o /tmp/libignite.a
```

The model queues 24 normal and four critical requests at time zero. Four slots
process one batch every 10 ms. With equal priorities, critical requests finish
at 70 ms. With priorities enabled they finish at 10 ms. Both runs finish all
work at 70 ms. These are fixed inputs and model results, not website timings.

### Host integration

Desktop builds route Flow, Graph, Recall, Guard, Cache and Memory through
Blood. Set `SCORCH_BLOOD=1` with the pinned SDK or point
`SCORCH_BLOOD_BUNDLE` at a [matching artifact](desktop.md#building-without-the-blood-sdk).
Run standalone tests with `(cd crates && blood test --release --offline)`.
The [runtime switches](ignite-runtime.md) are independent of the build setting.
Servo still owns HTTP, security checks, partition identities, asynchronous
waiters, cancellation acknowledgements and the request payloads. Assembly
downloads run separately.

The async gate in Blood reserves all eligible requests in one call. Each
running entry records whether its waiter has claimed the slot. The browser
does not need a second Rust map of dispatch payloads or a set of ready IDs.
An accepted release immediately reserves available capacity for waiting
requests. Tokio handles notification and each future still owns its permit.
The standalone scheduler reads the partition and origin from the selected
Blood queue. It returns the original priority even when aging promoted the
request. Rust builds the owned dispatch result after selection. Cancellation
and queue counts use the same Blood state as dispatch.

Test the Servo adapters with and without assembly from the repository root with the
[SDK installed](../crates/ignite-native/README.md#blood-backend).

```sh
SCORCH_BLOOD=1 cargo test --release --workspace
cargo test --release --workspace --no-default-features
```

The Servo Flow workflow builds the real network crate with Blood enabled and
checks admission and release through the linked scheduler. It exercises request windows,
cancellation, independent partitions, HTTP/2, metadata, cache and Guard.

For direct library callers, use one scheduler per context and serialize access to its handle.
Register each calling thread with `blood_thread_enter`, check
`blood_last_trap_code` after every call and call `blood_thread_leave` on exit.

- `ignite_flow_new` returns a nonzero handle for valid limits. Release it once
  with `ignite_flow_free` after the last request finishes.
- `ignite_flow_submit` takes separate UTF-8 partition and origin keys. Pass
  priorities 0 through 3 from critical to background. Direct admission never
  queues requests. Keep each request in the host under the returned ID.
- `ignite_flow_dispatch` returns the next eligible ID. A queued cancellation
  uses `ignite_flow_finish` event 4. For active requests use events 0 through
  3 for success, congestion, other failure and confirmed cancellation.
- For the async browser gate, use `ignite_gate_poll` and `ignite_gate_release`
  instead of dispatch and finish. Keep these two interfaces on separate
  scheduler handles. Pass a monotonic time in milliseconds for each call.
  Poll accepts a waiting ID or `u64::MAX` for no claimant. Zero is an error.
  The result has bit 0 set on success, bit 1 when other waiters should wake
  and bit 2 when the calling waiter owns the grant. Claim only once.
- Gate release accepts events 0 through 3 for claimed permits. Event 4
  withdraws a pending or reserved waiter and leaves claimed permits alone.
  Wake waiters on a successful release, including a queued withdrawal.
- Except for the poll bit flags, operations return 1 on success, 2 for unavailable capacity or no match,
  3 for exhausted IDs and 0 for invalid input or an unavailable handle.
  Only read output parameters on success. ID zero is valid.

## Adapter scope and lifecycle

- Only HTTP(S) GET style, script, font and image requests without request bodies, synchronous mode, keepalive or navigation/WebSocket mode are eligible. Missing or opaque engine partition keys use the original Servo path.
- Each public/private HttpState owns its own gate. The scheduler uses the engine-provided top-level site and canonical target origin, not a guessed partition key. No new connection pool is created.
- Cache selection stays with Servo. Admission occurs at the actual HTTP network fetch, before the transport obtains headers. Each redirect re-enters the hook with the redirected origin.
- Async waiters are notified on capacity changes. A full queue waits for space rather than dropping requests or bypassing the gate. A cancelled queued or reserved-but-unclaimed request is removed automatically; a live request retains its permit until the response body task completes or is dropped. Existing Servo cancellation and transport semantics remain authoritative.
- Successful response-body consumption increases the overlapping scope limit; HTTP 429/503 with Retry-After is classified as congestion. Flow never adds retries or changes the header, TLS, CORS, authentication or cache behavior.
- Diagnostic admission wait times and selected profile log only when SCORCH_BENCH_FLOW=1; no URLs, request IDs or partition values appear in those logs. In this diagnostic mode only, SCORCH_BENCH_FLOW_PROFILE=legacy restores the old window for a same-binary three-way comparison.

## Validation and remaining work

The Servo Flow integration workflow compiles the actual pinned net crate and runs adapter tests for queue saturation, dropped waiting futures, unclaimed grants, redirect scope changes, priority, independent public/private states and tuned-window congestion behavior. Full Linux desktop CI compares disabled, legacy and tuned admission against delayed, redirected loopback image responses and verifies that the experiment admitted real requests.

This is not production-ready. Long-lived response bodies, aborts during stalled transport reads, HTTP/2 multiplexing, missing partition keys, cross-partition timing effects, real-site compatibility and throughput need broader testing. Existing transport caps remain authoritative. Do not enable Flow by default or claim an overall improvement without those results.


The integration suite now holds a real Hyper HTTP/2 stream open while another partition completes over the same in-memory connection. It checks permit cleanup on cancellation. This does not test TLS negotiation or prove that a stalled Servo body task will be aborted. [See the validation commands](ignite-runtime.md).
