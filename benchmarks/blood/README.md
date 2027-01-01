# Blood, Rust and Scorch AVX2

Use this standalone Linux x86-64 experiment to decide which kernels deserve
further testing. The desktop requires Blood. The benchmark library is separate
from the desktop runtime.

## Reproduce

Use a Haswell-compatible CPU with AVX2, Clang 16 or newer, Rust 1.101.0
and [Blood 0.0.28](https://github.com/anomalyco/blood/releases/tag/v0.0.28)
on PATH. Keep the Blood release directory together with its standard library.
From the repository root run

```sh
bash benchmarks/blood/run.sh samples.csv
```

The CSV path is optional. The workflow verifies the compiler archive, writes
the timing table to the job summary and archives all samples with the CPU,
tool versions and commit. Performance differences never determine CI success.

## What the timings cover

- [Blood](comparison.blood) prepares fixtures, validates all three backends,
  calibrates batches, rotates the order and writes the CSV and median table.
  The [Rust host](run.rs) embeds the shell files and supplies the Rust baseline,
  clock and common timed loop. All three backends run in one process with a
  statically linked Blood library. Each timed call includes the corresponding
  wrapper. Rust and Blood
  target Haswell at optimisation level 3. The Rust search loops follow the
  fallback in [scan.rs](../../crates/ignite-native/src/scan.rs).
- Tag searches look for the next opening angle bracket. Token searches stop
  on HTML whitespace or a closing angle bracket. The shell cases use the
  project HTML starting one byte after its first opening bracket. Synthetic
  cases use repeated x bytes with the delimiter absent or in the last byte.
  Bytes describes the available input, including any unexamined suffix.
- ASCII checks use the desktop stylesheet and a copy with a non-ASCII
  comment appended. The pixel tests exchange red and blue channels in
  whole 32-byte blocks. Blood uses explicit SIMD and Rust uses safe
  chunk operations with compiler vectorisation enabled.
- Preflight compares offsets, flags, pixel output and guard bytes against
  Rust. It covers all byte values at several offsets, unaligned slices and
  vector boundaries. A mismatch or detected Blood trap fails the run.
- Each backend warms up and doubles its batch size to target at least 3 ms
  per sample. Even batch sizes restore the original pixels. Fifteen rounds
  rotate the starting backend and reuse the same allocation. Input creation,
  validation, compiler startup and file reads stay outside the timed loops.
- A ratio above one favours Blood over AVX2. Small differences on a shared
  host warrant retesting. These measurements exclude network, layout,
  compositing and browser startup.

## First measurements with the earlier shared library

Linux x86-64, AMD EPYC 7763 VM, one logical CPU via taskset, Clang 19.1.7,
Rust 1.101.0 and Blood 0.0.28. The assembly and shell inputs came from
Scorch 2421ec2. Each entry is the median of three run medians, in nanoseconds
per call. Ratios divide the two aggregated times.

| Operation / fixture | Bytes | Rust | AVX2 | Blood | AVX2 time / Blood time |
|---|---:|---:|---:|---:|---:|
| tag / shell next tag | 1037 | 12.25 | 3.72 | 32.33 | 0.12 |
| token / shell first token | 1037 | 15.17 | 4.70 | 47.11 | 0.10 |
| tag / absent | 4097 | 1996.86 | 57.59 | 82.10 | 0.70 |
| tag / late | 4097 | 2148.66 | 60.04 | 89.86 | 0.67 |
| token / late | 65 | 77.23 | 5.56 | 38.34 | 0.15 |
| token / late | 513 | 522.17 | 27.03 | 61.55 | 0.44 |
| token / late | 4097 | 4414.02 | 211.08 | 133.33 | 1.58 |
| ascii / shell CSS | 16631 | 323.34 | 205.15 | 213.34 | 0.96 |
| ascii / non-ASCII tail | 16642 | 303.46 | 200.34 | 232.85 | 0.86 |
| swap / 64x64 | 16384 | 2950.89 | 234.82 | 246.80 | 0.95 |
| swap / 1920x1080 | 8294400 | 1460053.00 | 310995.81 | 311117.31 | 1.00 |

Blood won the long token case in all three runs (1.39 to 1.65 times).
AVX2 won both short shell searches in every run. The full-frame pixel
times were close in two runs and varied considerably in the third.
Keep the existing dispatch until a representative page trace shows enough
long tokens to justify a change.
