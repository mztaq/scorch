# Scorch

An experimental independent Rust browser powered by Ignite. Our goal is to improve real-world page loading, responsiveness, privacy and efficiency using Servo as the planned engine foundation.

## Ignite

| Module | Purpose |
| --- | --- |
| Flow | Adaptive networking and bounded connection scheduling |
| Graph | Dependency-aware resource prioritisation |
| Core | CPU and GPU workload coordination |
| Recall | Optional local predictive loading |
| Cache | Partitioned resource caching |
| Memory | Tab and memory management |
| Render | Rendering coordination |
| Guard | Ad and tracker blocking |

## Development status

This is an early Rust workspace scaffold, not a usable browser. Servo integration, Ignite algorithms, native UI, extension compatibility and VPN support are planned. No performance advantage has been measured.

## Development

Install stable Rust with rustfmt and Clippy. Run:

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
