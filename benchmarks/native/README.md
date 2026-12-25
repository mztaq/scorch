# Native kernel experiments

This standalone Rust workspace links the same Ignite Native assembly as the application. It compares the Rust byte counter with available SSE2, AVX2, AVX-512 and NEON implementations. Each implementation must match an independent 256-bin histogram for 196 seeded inputs, including short and unaligned slices.

```sh
cargo test --release --locked --manifest-path benchmarks/native/Cargo.toml
cargo run --release --locked --manifest-path benchmarks/native/Cargo.toml -- --verify-only --output native-results/checks.json
cargo run --release --locked --manifest-path benchmarks/native/Cargo.toml -- --output native-results/timings.json
```

The timing run shuffles implementations over seven trials on 4 KiB and 1 MiB hot buffers. Measurements include Rust dispatch and verification of each return value. Compare results within one run. These timings do not establish a browser speedup.

Guard pages bound scans, UTF-16 length, prefix comparison, histograms and pixel transforms on supported native hosts. Linux also runs the Rust harness under AddressSanitizer. The sanitizer does not instrument handwritten assembly. Guard pages catch boundary violations but do not prove memory safety. See the [platform table](../../crates/ignite-native/README.md) for assembler requirements.
