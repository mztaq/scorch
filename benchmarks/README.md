# Headless benchmarks

This suite establishes a correctness-checked stock Servo baseline and a controlled A/B comparison of the integrated Ignite text path. No GUI or personal laptop is required.

- Blood 0.0.28 serves the HTTP fixtures on IPv4 loopback. Eight connection slots use readiness events and independent five-second timeouts. The server preloads the fixed files in benchmarks/fixtures and builds the bitmap before reporting its port.
- HTML/CSS/JavaScript: a local page with 256 DOM nodes, 16 SVG resources, layout/style checks, a deterministic integer workload and ASCII/mixed Unicode DOM text length workloads.
- A separate Rust workspace drives WebDriver, builds test images, compares screenshots and writes JSON, Markdown and offline HTML reports. Its tests also use Node.js for the page workload when available.
- GitHub Actions: PRs run fixture and report unit tests. Relevant merges or manual runs build the pinned, unmodified Servo production configuration on Ubuntu, run seven paired trials and upload measurements and logs. Full Linux desktop runs also execute the same-binary A/B test.

Each pair launches a new browser process with a temporary configuration directory, then repeats navigation in the same session. These labels describe the setup, not proof of cold/warm HTTP cache hits. Navigation command wall time includes WebDriver overhead; page-side DOM/layout/compute and optional Navigation Timing are separate. A successful sample verifies DOM count, computed style, layout, decoded images, numerical output and independently calculated UTF-16 checksums. The p95 uses nearest rank and is coarse for seven samples. Missing Navigation Timing is omitted, not fabricated. Failed trials fail CI and preserve partial results.

## Local run (Linux)

Build the pinned upstream Servo checkout without applying the Scorch overlay. Install the [Blood 0.0.28 SDK](https://github.com/anomalyco/blood/releases/tag/v0.0.28) with its bundled standard library on PATH. Start the harness from the Scorch repository root so the fixture finds its input files.

```sh
(cd benchmarks/fixture && blood lint && blood test --offline --release)
cargo +stable test --locked --manifest-path benchmarks/Cargo.toml
cargo +stable build --release --locked --manifest-path benchmarks/Cargo.toml
(cd benchmarks/fixture && blood build fixture.main --offline --release -o /tmp/scorch-fixture)
xvfb-run -a benchmarks/target/release/run --binary upstream-servo/target/production/servoshell --cwd upstream-servo --fixture /tmp/scorch-fixture --revision "$(cat engine/servo-revision.txt)" --runs 7 --output benchmark-results
```

Use the Headless Servo benchmarks workflow for CI. Hosted runner noise, software rendering and HTTP/1.1 loopback fixtures limit generalization. Do not compare this report with different hardware, build profiles, rendering modes or fixture revisions. This is not a network throughput, GPU, memory, Speedometer or cross-browser benchmark yet. Add request-level cache telemetry, latency/bandwidth fixtures and external standardized workloads before claiming wider improvements.

## Same-binary Ignite A/B (Linux)

Apply the Scorch overlay to the pinned checkout and build the production profile. Compile the fixture as above, then run:

```sh
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a benchmarks/target/release/run \
  --binary upstream-servo/target/production/servoshell \
  --cwd upstream-servo --fixture /tmp/scorch-fixture \
  --revision "$(cat engine/servo-revision.txt)" --runs 7 \
  --compare-text-backends --output scorch-text-ab-results
```

Each paired trial launches separate processes from the **same executable**. The per-process environment selects the scalar Blood UTF-16 length calculation (`BloodScalar`) or the detected native kernel. The harness alternates run order, verifies the backend from process logs and rejects accidental scalar/scalar comparisons. The previous workload repeatedly read a pure WebIDL getter on one unchanged node and yielded zero resolved pairs. The new workload explicitly calls the actual CharacterData.length accessor on eight detached nodes with varying lengths around each ASCII/mixed Unicode 4 KiB and 64 KiB case. Each group of eight reads visits every node, with an independently verified checksum. One continuous timing interval grows to at least 100 ms or a 16,777,216-read ceiling. Raw duration and read count remain in the report, and resolved results are normalized to ns/read.

Before timing, separate scalar and native proof processes log power-of-two call milestones for the base UTF-8 lengths. The harness requires a milestone consistent with at least half the expected base-length calls across both navigations; this detects a hoisted/bypassed getter loop without putting atomic counters in timed trials. No text content is logged. Shorter samples at the ceiling remain unresolved, and CI fails after saving the report if any text comparison has fewer than five resolved pairs. The schema is now v4. Do not compare previous fixture timings against this changed workload. The Linux desktop workflow uploads proof logs, timings and partial results.

This is a browser-executed microbenchmark of the specific DOM hot path, not a whole-browser speed estimate. Navigation timings are available as context but are not automatically interpreted as speedups. The text backend switch is a benchmark diagnostic, not a public web API. The stock baseline still runs separately; don't compare its wall times across different hosted machines. GPU profiling, broader real-page workloads and memory allocation profiling remain future work.

## Same-binary Ignite Flow A/B (Linux)

Use the same executable and fixture command above with `--compare-flow --output scorch-flow-ab-results` in place of the text switch. The Flow fixture bypasses the text microbenchmark, sends four image requests through redirects and delays the response bodies of all 16 images by 40 ms. Image responses are not cached in this fixture. The harness rotates stock admission, the legacy 4–6 request Flow window and the tuned 16–24 request window in the same executable. It verifies decoded images, the selected Flow profile and admission markers in process logs, and records paired image-ready/navigation latency ratios plus admission counts and total/p95/maximum queue waits. Ratios above 1 indicate higher latency than the named baseline. Admission counts/waits cover both navigations per process. The switch is mutually exclusive with text A/B. These are controlled loopback measurements, not representative Internet speeds.

## Language policy

Rust handles WebDriver and report generation. The fixture uses JavaScript inside the browser for DOM, layout and animation APIs. Building upstream Servo from source still requires its Python-based mach tools. Running these benchmarks with existing browser packages does not require Python or Pillow.

## Render and public-site checks

See [Ignite runtime validation](../docs/ignite-runtime.md) for the frame-batch microbenchmark, same-binary screenshot and frame interval comparison, and opt-in live-site smoke runs. Flow comparison requires at least five resolved paired image and navigation timings per state and comparison. Optional Navigation Timing load events remain informational.

## Stock Servo and Scorch on one Linux runner

The **Browser comparison** workflow packages upstream Servo, the Scorch
baseline and the current Scorch build. For pull requests, both Scorch
revisions use their pinned Blood SDK and the baseline is the PR base commit.
Manual runs retain the older PR 24 control, which predates Blood. Each
Scorch build uses its own pinned Servo checkout and overlay. The job checks
for the Blood archive before packaging enabled builds and includes SDK
notices. The package cache key covers runner, source, SDK setup and revision.
Measurements run serially on one machine with software GL.

Each site starts with an extra round in disposable profiles to warm shared runner
caches. The manifest records this round under `warmups` with trial number -1.
Warm-up values never enter the timing distributions. The job then runs 20
measured rounds on a deterministic colour atlas. Each configuration visits
the page in a fresh process and disposable profile, then repeats in the same session
with a different document URL and unchanged asset URLs. The fixture server counts image
GETs. A reduction indicates fewer requests reaching the server. It does not identify
which cache served a resource. The job checks each image, layout, first paint, first
contentful paint (FCP), and exact decoded pixels across all fixture screenshots.
Missing samples or invalid fixture results fail the job.

| Configuration | What it tests | Control |
| --- | --- | --- |
| servo | Unmodified upstream binary | Baseline |
| default | Normal Scorch renderer and text backend | servo |
| reference | Scorch with original paint paths | Used to isolate individual changes |
| flow | Reference plus Flow | reference |
| graph | Reference plus Flow and Graph | flow |
| cache | Reference plus partitioned HTTP keys | reference |
| immediate | Default with immediate uploads | default |
| combined | Default plus Flow, Graph and Cache | default and servo |
| baseline | Previous Scorch with default policies | default |
| baseCombined | Previous Scorch with Flow, Graph and Cache | combined |

Compare default with reference to isolate Render. Graph ranks resources during Flow
admission. A standalone Graph toggle would leave it idle. Combined keeps optional
pacing and animated texture experiments off. Benchmark logs prove which painter ran,
Flow admissions, Graph classification and creation of partitioned keys. Logging adds
some overhead and shows use of a path, without proving any cache hit or queue win.

On same-repository PRs and manual runs the workflow also contacts servo.org and
www.w3.org for 12 rounds of servo, default, immediate, combined, baseline
and baseCombined. Forks run the fixture only.
Every visit starts a new process. Live visits have no repeat navigation. Each mode
occupies each position equally often across the rotated orders. Failed loads, missing documents, blank frames,
unexpected origins or absent policy evidence are recorded separately. Timing pairs
exclude changes in viewport, title or image count, added broken images and text
length differences over 5%. Dynamic screenshot differences are listed for review.
If an entire site fails in each of the first two rounds, the runner skips the rest
of that site. Remote errors produce a warning and never count as a passing pair.

### Read the report

Open the run summary, or open `Scorch-comparison.html` from the `browser-measurements`
artifact for a phone-friendly view with embedded screenshots. Raw JSON records
per-visit results, missing visits, errors and per-metric pair counts. The PNGs cover
each sampled viewport. Profiles and raw browser logs stay out of the artifact.

- Startup measures process launch through WebDriver readiness, polled every 5 ms.
- Navigation measures WebDriver command time. Paint and FCP use browser timing entries.
  Missing APIs or values never fall back to the navigation time.
- CPU is the main process user plus system time during navigation, across all threads.
  RSS samples the same process after navigation. Child processes and GPU memory are
  excluded. CPU time on several cores may exceed elapsed time.
- Each metric compares candidate/control in the same round. The median of ratios
  differs from a ratio of medians. Zero and unresolved times do not enter ratios.
  At least five usable pairs are needed for an advisory regression warning. The
  median ratio must reach 1.10, at least 80% of pairs must be slower or larger,
  and the median difference must reach 5 ms, 20 ms for CPU or 5 MiB for RSS.
  These are investigation thresholds, not statistical significance tests.
  Review raw samples before changing defaults.

### Reproduce

On Linux with stable Rust and the Servo runtime dependencies, extract each
archive in a separate directory. From the Scorch checkout run the following.
Append `--live` only for the public-site comparisons.

```sh
cargo +stable build --release --locked --manifest-path benchmarks/Cargo.toml --bin browser_compare
(cd benchmarks/fixture && blood build fixture.main --offline --release -o /tmp/scorch-fixture)
xvfb-run -a benchmarks/target/release/browser_compare \
    --servo stock/servo/servoshell --scorch patched/servo/servoshell \
    --fixture /tmp/scorch-fixture --output results
```
