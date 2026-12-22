# Ignite Native

An opt-in Rust-callable library for the original C and directly authored x86-64 SSE2 and AVX2 assembly byte-counting kernels in `benchmarks/native`. The C and assembly are source implementations, not compiler-generated assembly or third-party kernels. The original C histogram and C++ prefix comparison are also exposed. No external Cargo dependencies.

Standalone Ignite Native defaults to safe Rust word-at-a-time counting, with no native compiler required. Ignite Core enables its native feature by default: assembly for byte counting, C for histograms, and AVX2 for longer common prefixes with C++ fallback. The native-cpp feature adds the bounded C++ prefix routine. Disable Ignite Core default features for the portable policy. On native Linux x86-64 GNU builds, `native-c` enables the C backend and `native-asm` enables C, SSE2 and AVX2, selecting AVX2 only when runtime CPU and OS detection succeeds. On other targets and cross-builds, both features fall back to Rust. The native functions are callable through a bounded, read-only slice API. The crate narrowly permits unsafe FFI in a single module; the rest of the workspace retains its unsafe-code prohibition.

```sh
cargo test -p ignite-native
cargo test -p ignite-native --features native-c --release
cargo test -p ignite-native --all-features --release
cargo run -p ignite-native --all-features --release --example compare
```

The same-process comparison includes optimized Rust (rather than the earlier simple scalar reference), C, SSE2 and AVX2, validates counts, uses seven rotated trials and includes call overhead. No backend wins are assumed; no browser or real-world performance claims. Guard-page tests exercise both ends of a read-only mapped page, including all byte values and lengths 0 through 257. They catch accesses crossing these page boundaries, not all possible memory-safety bugs. Native C/C++ sanitizer tests remain in the original experiment workflow.

Ignite Core now consumes these primitives. No Servo, HTTP parser or Ignite Flow integration is enabled. C histogram throughput is not benchmarked yet; prefix comparisons now have a dedicated same-process benchmark for early, middle and absent mismatches. First profile real workloads, then review the FFI boundary and select appropriate backend and length thresholds based on measurements. Do not substitute this primitive for a validated parser. Native code is not automatically safer or faster than Rust.

AVX2 uses 256-bit vectors and a four-vector 128-byte bulk loop. It combines bounded byte-lane counts before reducing, avoiding redundant per-vector reductions. Prefix scans compare two vectors per full matching iteration and explicitly set flags when inverting the mismatch mask. The prefix routine identifies the first differing byte using vector masks. Both kernels check remaining length before every vector load, use scalar tails and clear upper vector state before returning. Prefix comparison is not constant-time. The provisional 64-byte dispatch threshold is subject to measurement. AVX2 guard tests run only when the host supports AVX2; unsupported hosts retain SSE2. Windows, macOS and other targets still use Rust fallback. No AVX2 benchmark result or browser improvement is asserted before CI.

## Experimental AVX-512

Two handwritten AVX-512 kernels are explicitly selectable through `Backend::Avx512` and `prefix_avx512`. CPU and OS detection requires AVX-512F, AVX-512BW and POPCNT. The count uses 64-byte comparison masks and two scalar accumulators; prefix scans locate the first differing byte from a mask. Guard pages and differential tests exercise available kernels. Benchmarks report availability and compare AVX-512 with existing implementations. AVX2 remains the default because the widest vector width is not necessarily the fastest, particularly across CPU generations and mixed workloads. An unsupported runner skips AVX-512 execution and cannot establish its correctness or performance.
