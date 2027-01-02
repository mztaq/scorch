# Scorch architecture

Scorch is an experimental independent browser targeting Servo, with a custom Ignite scheduling layer. The pinned Servo desktop prototype builds on three platforms; the pinned overlay integrates paint, HTTP policy, caching and tab texture lifetime changes. See [runtime controls](ignite-runtime.md).

- `scorch-ui` supplies the desktop shell and connects its controls to Servo.
- `scorch-overlay` applies the local integration to the pinned Servo checkout.
- `ignite-network`: Ignite Flow: bounded request-admission policy and experimental Servo HTTP adapter (see [Ignite Flow](ignite-flow.md)).
- `ignite-graph`: Ignite Graph: resource dependencies.
- `ignite-core`: Ignite Core: AVX-512/AVX2/SSE2 assembly-first byte counting, assembly histograms and AVX2/SSE2 prefix comparison on supported targets; optional CPU reservation for WebRender.
- `ignite-native` links the Blood runtime and architecture-specific assembly to Servo. See [Ignite Native](../crates/ignite-native/README.md).
- `ignite-predict`: Ignite Recall: local predictions.
- `ignite-memory`: Tab and memory budgets.
- `ignite-cache`: Ignite Cache: partitioned caching.
- `ignite-render`: Rendering coordination.
- `scorch-shields`: Ignite Guard: ad and tracker filtering.

## Integration
Pin an audited Servo revision and preserve upstream license notices. Integrate scheduling through engine hooks; do not bypass browser security or HTTP cache rules. Prefer HTTP/2 and HTTP/3 multiplexing where supported, bounded HTTP/1.1 pooling, cancellation and backpressure. Never duplicate requests solely to increase concurrency. Predictions are local, optional and partitioned by site; never speculatively send unsafe requests. Preserve origin isolation, TLS verification, sandboxing and extension permissions. VPN requires a trusted endpoint and explicit consent.

Blood packs the [desktop shell](../crates/scorch-ui/desktop) into a document
for an isolated Servo WebView. HTML defines the toolbar and panel containers.
CSS sets the layout, typography, themes and responsive sizing. The shell scripts
handle input, update the document and pass commands to the host. A separate
content script applies page options such as media volume. It has no settings
or filesystem interface. Node test scripts stay outside the shipped shell.

Blood supplies portable implementations. Rust connects Servo to Blood and
the assembly kernels. Disabling assembly still requires the Blood runtime.

Flow is default-off and admits only selected GET render resources with known engine-provided partition keys at the real HTTP network fetch boundary. The Render adapter preserves frame acknowledgements and repaint triggers. Frame aggregation uses an inline entry and a map for additional painters.
