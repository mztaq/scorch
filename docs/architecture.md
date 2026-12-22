# Scorch architecture

Scorch is an experimental independent browser targeting Servo, with a custom Ignite scheduling layer. The pinned Servo desktop prototype builds on three platforms; Ignite components are developed separately until engine integration is verified.

- `scorch-core`: Browser lifecycle and shared state.
- `scorch-ui`: Native browser interface.
- `scorch-engine`: Servo integration boundary.
- `ignite-network`: Ignite Flow: standalone bounded request-admission policy (see [Ignite Flow](ignite-flow.md)); Servo wiring pending.
- `ignite-graph`: Ignite Graph: resource dependencies.
- `ignite-core`: Ignite Core: CPU/GPU scheduling.
- `ignite-predict`: Ignite Recall: local predictions.
- `ignite-memory`: Tab and memory budgets.
- `ignite-cache`: Ignite Cache: partitioned caching.
- `ignite-render`: Rendering coordination.
- `scorch-shields`: Ignite Guard: ad and tracker filtering.
- `scorch-extensions`: WebExtensions compatibility.
- `scorch-vpn`: Optional WireGuard integration.
- `scorch-storage`: Local persistent storage.

## Integration
Pin an audited Servo revision and preserve upstream license notices. Integrate scheduling through engine hooks; do not bypass browser security or HTTP cache rules. Prefer HTTP/2 and HTTP/3 multiplexing where supported, bounded HTTP/1.1 pooling, cancellation and backpressure. Never duplicate requests solely to increase concurrency. Predictions are local, optional and partitioned by site; never speculatively send unsafe requests. Preserve origin isolation, TLS verification, sandboxing and extension permissions. VPN requires a trusted endpoint and explicit consent.

Rust is primary. C, C++, assembly and WGSL/GLSL are candidates only after profiling and review; JavaScript/TypeScript are planned for extension tooling. No unsafe native code is enabled in the Scorch workspace.
