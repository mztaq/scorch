# Headless benchmarks

This suite establishes a correctness-checked stock Servo baseline and a controlled A/B comparison of the integrated Ignite text path. No GUI or personal laptop is required.

- Rust: deterministic HTTP fixture on loopback, bounded server concurrency and unit tests. No additional Cargo dependencies.
- HTML/CSS/JavaScript: a local page with 256 DOM nodes, 16 SVG resources, layout/style checks, a deterministic integer workload and ASCII/mixed Unicode DOM text length workloads.
- Python: standard-library WebDriver orchestration and JSON reporting.
- GitHub Actions: PRs run fixture and report unit tests. Relevant merges or manual runs build the pinned, unmodified Servo production configuration on Ubuntu, run seven paired trials and upload measurements and logs. Full Linux desktop runs also execute the same-binary A/B test.

Each pair launches a new browser process with a temporary configuration directory, then repeats navigation in the same session. These labels describe the setup, not proof of cold/warm HTTP cache hits. Navigation command wall time includes WebDriver overhead; page-side DOM/layout/compute and optional Navigation Timing are separate. A successful sample verifies DOM count, computed style, layout, decoded images, numerical output and independently calculated UTF-16 checksums. The p95 uses nearest rank and is coarse for seven samples. Missing Navigation Timing is omitted, not fabricated. Failed trials fail CI and preserve partial results.

## Local run (Linux)

Build the pinned upstream Servo checkout without applying the Scorch overlay. Run from Scorch's repository:

```sh
rustc --edition=2021 --test benchmarks/fixture_server.rs -o /tmp/fixture-tests
/tmp/fixture-tests
python -m unittest discover -s benchmarks -p 'test_*.py'
rustc --edition=2021 -O benchmarks/fixture_server.rs -o /tmp/scorch-fixture
xvfb-run -a python benchmarks/run.py --binary upstream-servo/target/production/servoshell --cwd upstream-servo --fixture /tmp/scorch-fixture --revision "$(cat engine/servo-revision.txt)" --runs 7 --output benchmark-results
```

Use the Headless Servo benchmarks workflow for CI. Hosted runner noise, software rendering and HTTP/1.1 loopback fixtures limit generalization. Do not compare this report with different hardware, build profiles, rendering modes or fixture revisions. This is not a network throughput, GPU, memory, Speedometer or cross-browser benchmark yet. Add request-level cache telemetry, latency/bandwidth fixtures and external standardized workloads before claiming wider improvements.

## Same-binary Ignite A/B (Linux)

Apply the Scorch overlay to the pinned checkout and build the production profile. Compile the fixture as above, then run:

```sh
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a python benchmarks/run.py \
  --binary upstream-servo/target/production/servoshell \
  --cwd upstream-servo --fixture /tmp/scorch-fixture \
  --revision "$(cat engine/servo-revision.txt)" --runs 7 \
  --compare-text-backends --output scorch-text-ab-results
```

Each paired trial launches separate processes from the **same executable**. The per-process environment selects the upstream scalar UTF-16 length calculation or the detected native kernel; the harness alternates run order, verifies the backend from process logs and rejects accidental scalar/scalar comparisons. The browser exercises the actual CharacterData.length DOM getter on detached ASCII and mixed Unicode text nodes around 4 KiB and 64 KiB. Every read is included in a checksum. Each case increases reads until at least 25 ms of aggregate measured time or a 1,048,576-read ceiling. Raw duration and read count remain in the report, and resolved results are normalized to ns/read. Shorter samples at the ceiling remain marked unresolved. Speed ratios require at least five resolved within-trial pairs. The schema is now v3; do not compare old raw-ms results to the new per-read results. The existing Linux desktop workflow uploads these results with the build.

This is a browser-executed microbenchmark of the specific DOM hot path, not a whole-browser speed estimate. Navigation timings are available as context but are not automatically interpreted as speedups. The text backend switch is a benchmark diagnostic, not a public web API. The stock baseline still runs separately; don't compare its wall times across different hosted machines. GPU profiling, broader real-page workloads and memory allocation profiling remain future work.

## Same-binary Ignite Flow A/B (Linux)

Use the same executable and fixture command above with `--compare-flow --output scorch-flow-ab-results` in place of the text switch. The Flow fixture bypasses the text microbenchmark, sends four image requests through redirects and delays the response bodies of all 16 images by 40 ms. Image responses are not cached in this fixture. The harness alternates stock admission and experimental Flow, verifies decoded images and the Flow marker in process logs, and records image-ready and navigation times, admission counts and total queue wait. Admission counts/waits cover both navigations per process. The switch is mutually exclusive with text A/B. These are controlled loopback measurements, not representative Internet speeds.

## Language policy

Rust remains the default for Ignite, networking and benchmark infrastructure. C/C++, SIMD intrinsics and handwritten assembly are reserved for isolated hot paths with profiling evidence, portability fallbacks and correctness tests; none are warranted in this harness. WGSL/GLSL are for GPU-specific work, not artificial language-count additions. JavaScript is used to exercise the browser runtime.
