# Scorch

An experimental independent Rust browser powered by Ignite. Our goal is to improve real-world page loading, responsiveness, privacy and efficiency using a pinned Servo engine foundation.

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

Scorch builds an experimental Servo desktop prototype. Ignite Core has a native Unicode text hook; Ignite Flow has an experimental, default-off HTTP admission adapter. The custom UI and remaining Ignite modules are not implemented. Experimental packages are not production releases. No overall browser performance advantage has been established.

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
