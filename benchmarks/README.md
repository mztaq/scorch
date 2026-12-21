# Headless benchmarks

This suite establishes a correctness-checked stock Servo baseline before Ignite is integrated. No GUI or personal laptop is required.

- Rust: deterministic HTTP fixture on loopback, bounded server concurrency and unit tests. No additional Cargo dependencies.
- HTML/CSS/JavaScript: a local page with 256 DOM nodes, 16 SVG resources, layout/style checks and a deterministic integer workload.
- Python: standard-library WebDriver orchestration and JSON reporting.
- GitHub Actions: builds the pinned, unmodified Servo production configuration on Ubuntu, runs seven paired trials and uploads measurements and logs.

Each pair launches a new browser process with a temporary configuration directory, then repeats navigation in the same session. These labels describe the setup, not proof of cold/warm HTTP cache hits. Navigation command wall time includes WebDriver overhead; page-side DOM/layout/compute and optional Navigation Timing are separate. A successful sample verifies DOM count, computed style, layout, decoded images and numerical output. The p95 uses nearest rank and is coarse for seven samples. Missing Navigation Timing is omitted, not fabricated. Failed trials fail CI and preserve partial results.

## Local run (Linux)

Build the pinned upstream Servo checkout without applying the Scorch overlay. Run from Scorch's repository:

```sh
rustc --edition=2021 --test benchmarks/fixture_server.rs -o /tmp/fixture-tests
/tmp/fixture-tests
python -m unittest discover -s benchmarks -p 'test_*.py'
rustc --edition=2021 -O benchmarks/fixture_server.rs -o /tmp/scorch-fixture
xvfb-run -a python benchmarks/run.py --binary upstream-servo/target/production/servoshell --cwd upstream-servo --fixture /tmp/scorch-fixture --revision "$(cat engine/servo-revision.txt)" --runs 7 --output benchmark-results
```

Use the Headless Servo benchmarks workflow for CI. Hosted runner noise, software rendering and HTTP/1.1 loopback fixtures limit generalization. Do not compare this report with different hardware, build profiles, rendering modes or fixture revisions. This is not a network throughput, GPU, memory, Speedometer or cross-browser benchmark yet. Add request-level cache telemetry, latency/bandwidth fixtures, controlled A/B builds and external standardized workloads before claiming improvements.

## Language policy

Rust remains the default for Ignite, networking and benchmark infrastructure. C/C++, SIMD intrinsics and handwritten assembly are reserved for isolated hot paths with profiling evidence, portability fallbacks and correctness tests; none are warranted in this harness. WGSL/GLSL are for GPU-specific work, not artificial language-count additions. JavaScript is used to exercise the browser runtime.
