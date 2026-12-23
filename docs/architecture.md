# Scorch architecture

Scorch is an experimental independent browser targeting Servo, with a custom Ignite scheduling layer. The pinned Servo desktop prototype builds on three platforms; the pinned overlay integrates paint, HTTP policy, caching and tab texture lifetime changes. See [runtime controls](ignite-runtime.md).

- `scorch-core`: Browser lifecycle and shared state.
- `scorch-ui`: Native browser interface.
- `scorch-engine`: Servo integration boundary.
- `ignite-network`: Ignite Flow: bounded request-admission policy and experimental Servo HTTP adapter (see [Ignite Flow](ignite-flow.md)).
- `ignite-graph`: Ignite Graph: resource dependencies.
- `ignite-core`: Ignite Core: AVX-512/AVX2/SSE2 assembly-first byte counting, C histograms and AVX2/C++ prefix comparison on supported targets; optional CPU reservation for WebRender.
- `ignite-native`: Optional C and handwritten assembly byte-counting backends with a safe Rust API; see [Ignite Native](../crates/ignite-native/README.md).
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

Rust is primary. C, C++, assembly and WGSL/GLSL are candidates only after profiling and review; JavaScript/TypeScript are planned for extension tooling. Ignite Core enables native kernels by default on supported native Linux, Windows and macOS targets, with portable fallback elsewhere and an explicit feature opt-out. Ignite Native isolates optional FFI in one module; other workspace crates retain the unsafe-code prohibition. The pinned Servo overlay wires Ignite Native into `servo-base` UTF-16 length calculation for valid UTF-8 text, preserving original behavior for unsupported CPUs and small strings. Flow is default-off and admits only selected GET render resources with known engine-provided partition keys at the real HTTP network fetch boundary. The Render adapter preserves frame acknowledgements and repaint triggers. Frame aggregation uses an inline entry and a map for additional painters.
