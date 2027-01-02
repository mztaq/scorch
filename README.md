# Scorch

An experimental browser built with Servo, Blood and handwritten assembly. Our goal is to improve real-world page loading, responsiveness, privacy and efficiency using a pinned Servo engine foundation.

## Ignite

| Module | Purpose |
| --- | --- |
| Flow | Adaptive networking and bounded connection scheduling |
| Graph | Dependency-aware resource prioritisation |
| Core | CPU and GPU workload coordination |
| Recall | Optional local prediction of resource priority |
| Cache | Partitioned resource caching |
| Memory | Tab and memory management |
| Render | Rendering coordination |
| Guard | Ad and tracker blocking |

## Development status

Scorch builds an experimental Servo desktop prototype. Ignite Render batches frame notifications and avoids temporary repaint lists and cursor hit-test copies. Core has a native Unicode text hook and an optional WebRender worker budget. Flow, Graph, Recall, Guard, HTTP memory limits and site-partitioned caching are opt-in. See [runtime controls and limitations](docs/ignite-runtime.md). Launch without a URL for the [experimental Scorch desktop](docs/desktop.md). UI profiles share site data. Experimental packages are not production releases. No overall browser performance advantage has been established.

## Development

Desktop packages require the [Blood backend](crates/ignite-native/README.md#blood-backend) for Ignite. Linux and Apple Silicon use static libraries. Windows x64 and Intel macOS use experimental shared libraries. Assembly still handles supported kernels. Blood manages tab visibility, focus and pointer routing. Rust connects these decisions to Servo. [Build without the Blood SDK](docs/desktop.md#building-without-the-blood-sdk) using the tested platform artifacts.

Servo's fetch adapter uses [Blood request policies](docs/ignite-flow.md#host-integration)
for admission, resource priority, loading hints, domain matching and cache
retention. The runtime feature switches still apply. The [standalone library](crates/ignite-native/README.md#standalone-blood-library)
and Flow model build with Blood 0.0.28 and Clang alone. On Linux x64, CI
publishes the library and header as `scorch-standalone-Linux-X64`.

To test the Servo adapters, install the SDK or configure a matching desktop
bundle. Run the following with stable Rust, rustfmt and Clippy.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

CI checks Windows, Linux and macOS. See [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [benchmarks](benchmarks/README.md).

## License

MPL-2.0. See [LICENSE](LICENSE). Third-party components retain their own licenses.
