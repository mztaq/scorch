# Native kernel experiments

First handwritten Scorch-owned C, C++ and x86-64 assembly. These files implement the same byte-counting primitive, relevant to delimiter scans in networking and text processing. This is NOT an HTTP parser and is not wired into the browser. It is an exploratory microbenchmark, not evidence that byte counting is a current Servo bottleneck.

- Rust: safe reference using iterator counting.
- C: portable scalar source suitable for compiler auto-vectorization.
- C++: standard library algorithm in a separate compilation unit.
- Assembly: handwritten System V x86-64 SSE2 with unaligned vector loads, bounded tail handling, and no extra CPU feature requirement.
- Python: independent bytes.count correctness oracle, boundary and unaligned input tests, randomized order timing trials, JSON reporting.

Run on Linux or macOS with C/C++ compilers, Python 3.9+ and Rust:

```sh
python3 benchmarks/native/run.py --output native-results/timings.json
```

On Linux, C/C++ sanitizer verification is available:

```sh
python3 benchmarks/native/run.py --verify-only --sanitize --output native-results/sanitizers.json
```

Assembly is built only on x86-64 Linux. macOS tests the portable Rust/C/C++ variants. Windows builds of this experimental suite and AArch64 assembly are not yet provided. Rust's workspace continues to forbid unsafe code; the native experiments are separate executables, not FFI or linked browser dependencies. Sanitizers instrument C/C++, not handwritten assembly; passing these tests does not prove assembly memory safety. Do not enable it in Servo or Ignite without profile evidence, differential and guard-page tests, code review, platform dispatch and a safe fallback.

Measurements exclude process startup, input generation and compilation. Repeated scans of 4 KiB and 1 MiB mostly measure hot buffers; seven samples per implementation on each runner, compiler optimization level 3, no LTO, no CPU-specific compiler flags. Compare within the same run only. Compiler optimizations, CPU frequency, virtualization, cache state and timing/check overhead matter. C/C++ and assembly are not assumed faster than Rust. No performance thresholds or browser-speed claims.
