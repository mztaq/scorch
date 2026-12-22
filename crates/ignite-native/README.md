# Ignite Native

An opt-in Rust-callable library for the original C and directly authored x86-64 SSE2 assembly byte-counting kernels in `benchmarks/native`. The C and assembly are source implementations, not compiler-generated assembly or third-party kernels. C++ remains a comparison experiment. No external Cargo dependencies.

Default: safe Rust word-at-a-time counting, with no native compiler required. On native Linux x86-64 GNU builds, `native-c` enables the C backend and `native-asm` enables both C and SSE2, selecting SSE2. On other targets and cross-builds, both features fall back to Rust. The native functions are callable through a bounded, read-only slice API. The crate narrowly permits unsafe FFI in a single module; the rest of the workspace retains its unsafe-code prohibition.

```sh
cargo test -p ignite-native
cargo test -p ignite-native --features native-c --release
cargo test -p ignite-native --all-features --release
cargo run -p ignite-native --all-features --release --example compare
```

The same-process comparison includes optimized Rust (rather than the earlier simple scalar reference), C and assembly, validates counts, uses seven rotated trials and includes call overhead. No backend wins are assumed; no browser or real-world performance claims. Guard-page tests exercise both ends of a read-only mapped page, including all byte values and lengths 0 through 257. They catch accesses crossing these page boundaries, not all possible memory-safety bugs. Native C/C++ sanitizer tests remain in the original experiment workflow.

No Servo, HTTP parser or Ignite Flow integration is enabled. First profile real workloads, then review the FFI boundary and select appropriate backend and length thresholds based on measurements. Do not substitute this primitive for a validated parser. Native code is not automatically safer or faster than Rust.
