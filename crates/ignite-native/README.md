# Ignite Native

Original handwritten C, C++, x86-64 assembly and AArch64 Advanced SIMD kernels, accessed through a bounded Rust slice API. No external Cargo dependencies or compiler-generated assembly.

| Native target | Byte counting | Prefix | UTF-16 length |
| --- | --- | --- | --- |
| Linux x86-64 GNU | SSE2, AVX2, AVX-512 | AVX2, C++ | AVX2 |
| Windows x86-64 MSVC | SSE2, AVX2, AVX-512 | AVX2, C++ | AVX2 |
| Intel macOS | SSE2, AVX2, AVX-512 if supported | AVX2, C++ | AVX2 |
| Apple Silicon macOS | NEON | NEON, C++ | NEON |
| Other targets / cross-builds | Rust | Rust | Upstream/Rust |

Standalone Ignite Native defaults to Rust. Ignite Core enables native-asm and native-cpp by default. The native-c feature enables the original C count and histogram; native-cpp adds the original C++ prefix. Disable Ignite Core default features for the portable policy. Native x86-64 GNU and macOS builds require a C/C++ compiler and ar; Windows MSVC builds require clang, clang++ and llvm-lib (the installed LLVM directory can be specified via LLVM_PATH; IGNITE_CC, IGNITE_CXX and IGNITE_AR override the respective Windows tools). No whole-program AVX compiler flags. SSE2 is baseline on x86-64; AVX2 and AVX-512 require runtime CPU and OS checks. Apple Silicon uses its baseline NEON instruction set with feature detection. All kernels are stackless, use caller-saved registers and bound each read to the slice; the Windows x64 path uses the Microsoft ABI and only volatile vector registers, while Mach-O exports underscore-prefixed symbols.

```sh
cargo test -p ignite-native
cargo test -p ignite-native --features native-c --release
cargo test -p ignite-native --all-features --release
cargo run -p ignite-native --all-features --release --example compare
```

The provisional x86 count policy uses SSE2 below 64 bytes, AVX2 for longer buffers, and AVX-512 for 4096 bytes or more if supported (AVX-512F, AVX-512BW and POPCNT). AVX2 or NEON handles prefix comparisons from 64 bytes, with C++ or Rust fallback. Prefix comparisons are not constant-time. AVX-512 prefix and UTF-16 kernels remain explicit-only. NEON uses bounded 16-byte vector loads and a four-vector 64-byte count block. Thresholds are not universal tuning; benchmark on each machine.

The pinned Servo desktop overlay calls Ignite for the UTF-16 length of valid UTF-8 strings from 64 bytes. It uses AVX2 plus POPCNT on supported x86 hosts and NEON on Apple Silicon, falling back to the original upstream implementation otherwise. The safe FFI wrapper accepts only valid Rust strings for this operation. HTTP parser and Ignite Flow wiring remain pending. The overlay preserves the pinned dependency lockfile and adds only a local dependency.

Automatic CI tests Rust fallback, C, C++, and native assembly on Linux, Windows and Intel macOS, including read-only guard pages and independent differential tests. Apple Silicon has the same native test suite available through manual workflow dispatch, because its hosted runner jobs repeatedly cancel before executing. The experimental Servo desktop workflow runs a quick Linux integration check on relevant PRs and production Unicode checks during full platform builds. Guard pages detect accesses across page boundaries, not all possible memory-safety bugs. The same-process comparison reports available backends with seven rotated samples; unavailable instruction sets are skipped. Apple Silicon and Windows results must be verified on their native runners. Neither local kernel timings nor CI builds establish a browser-level speedup.
