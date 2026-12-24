# Native kernel experiments

First handwritten Scorch-owned C, C++ and x86-64 assembly. These files implement the same byte-counting primitive, relevant to delimiter scans in networking and text processing. This is NOT an HTTP parser and is not wired into the browser. It is an exploratory microbenchmark, not evidence that byte counting is a current Servo bottleneck.

- Rust: safe reference using iterator counting.
- C: portable scalar source suitable for compiler auto-vectorization.
- C++: standard library algorithm in a separate compilation unit.
- Assembly: handwritten System V x86-64 SSE2 with unaligned vector loads, bounded tail handling, and no extra CPU feature requirement.
- Rust runner: an independent 256-bin histogram checks every result. The runner generates boundary and unaligned inputs, shuffles implementations and writes JSON.

Run on Linux or macOS with C/C++ compilers and stable Rust:

```sh
cargo run --quiet --manifest-path benchmarks/native/Cargo.toml -- --output native-results/timings.json
```

On Linux, C/C++ sanitizer verification is available:

```sh
cargo run --quiet --manifest-path benchmarks/native/Cargo.toml -- --verify-only --sanitize --output native-results/sanitizers.json
```

This standalone Rust benchmark builds assembly only on x86-64 Linux. For Windows, Intel macOS and Apple Silicon, use the Ignite Native Cargo comparison in crates/ignite-native/README.md and the native-dispatch workflow. Those use the same handwritten C/C++ and x86-64 kernels, plus the dedicated AArch64 NEON kernels and a bounded Rust FFI wrapper. The standalone experiment itself is separate from the browser. Sanitizers instrument C/C++, not handwritten assembly; passing these tests does not prove assembly memory safety. The Servo overlay uses the separate UTF-16 length primitive, not the byte-counting experiment, and preserves its upstream fallback.

The runner is a separate Cargo workspace. Its dependencies are used only by this experiment.
The seeded generator changed during migration. Sizes, offsets, needles, sample counts and report fields are unchanged, but generated input bytes and trial order differ from earlier reports.

Measurements exclude process startup, input generation and compilation. Repeated scans of 4 KiB and 1 MiB mostly measure hot buffers; seven samples per implementation on each runner, compiler optimization level 3, no LTO, no CPU-specific compiler flags. Compare within the same run only. Compiler optimizations, CPU frequency, virtualization, cache state and timing/check overhead matter. C/C++ and assembly are not assumed faster than Rust. No performance thresholds or browser-speed claims.

The AVX2 UTF-16 kernel skips all-ASCII prefix vectors before entering the original Unicode loop on the first high-bit byte. Guard pages cover both all-ASCII and the transition to a final supplementary character. The Rust comparison example measures the pinned Servo scalar byte-counting algorithm and the standard library separately, with 4 KiB/64 KiB text cases and a minimum 20 ms aggregate measurement per trial.
