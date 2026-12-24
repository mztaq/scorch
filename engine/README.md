# Experimental Servo desktop baseline

The first desktop milestone builds the official Servo 0.9.0 source at the immutable revision in servo-revision.txt. The overlay changes the window title, Windows metadata and desktop/Windows icons, preserving upstream source headers, license and packaging. The underlying winit/egui navigation and WebRender/SpiderMonkey integration come from upstream servoshell. This is not yet Scorch's custom native UI, and the package and executable names may still refer to Servo. macOS bundle branding is not yet changed. The overlay also wires Ignite into Servo's UTF-16 string-length calculation, using AVX2 on supported x86-64 hosts and NEON on Apple Silicon, with the original upstream fallback. The overlay also installs the default-off Ignite Flow HTTP admission adapter; see [Ignite Flow](../docs/ignite-flow.md). No integrated whole-browser speedup has been established.

## Reproduce

Install Rust, uv, Python, Git and the upstream platform prerequisites described at https://book.servo.org/building/building.html.

From the Scorch root:

```sh
git clone https://github.com/servo/servo.git upstream-servo
git -C upstream-servo checkout --detach d3c09dcb1e33f1106af961a2bb2e9db953b1edf8
cargo run --quiet -p scorch-overlay -- upstream-servo
cd upstream-servo
./mach bootstrap --yes --skip-lints --skip-nextest
./mach build --locked --profile production
./mach package --profile production
```

The Rust tool checks the pinned Git revision, resolves local crate paths and applies
`engine/servo.patch` in one Git operation. A second run recognizes the installed
patch and refreshes the four Ignite sources and two icons if needed. Use a fresh
checkout when changing the patch or the pinned revision. Servo's upstream
`mach` build system still uses Python.

On Windows use PowerShell and .\\mach in place of ./mach. Install LLVM (clang, clang++ and llvm-lib) and put its bin directory on PATH, or set LLVM_PATH to the LLVM installation directory.

## CI build policy

Ordinary relevant pull requests run the native Rust/C/C++/assembly checks on Linux, Windows and Intel macOS, plus the pinned Servo base Unicode integration test on Linux. The latter compiles only the relevant crate and its dependencies using the optimized release profile, rather than building and packaging the full browser.

Full production desktop builds run after relevant merges to main or on demand via **Experimental Servo desktop → Run workflow**. Select standard (Linux, Windows, Intel macOS), a single platform, Apple Silicon or all. For full checks before merging, create or apply the `full-browser-ci` PR label: it requests the standard production desktop matrix on that PR. Remove the label before the next routine edit. Apple Silicon is an explicit manual option in both the native dispatch and desktop workflows because its hosted jobs have repeatedly been cancelled without running; it remains unverified, not a passing check.

The production Linux build runs the integrated text and Flow A/B benchmarks. A separate path-filtered Servo Flow integration workflow compiles the actual net crate and runs adapter tests on Linux. The separate stock Servo baseline runs after relevant merges or on demand, while its fixture/reporting tests remain automatic on PRs.

GitHub Actions restores public Cargo registry downloads and git dependency objects using the pinned toolchain/lockfile and runner platform. Mozilla sccache caches eligible Rust compiler outputs with content-based keys; linking and non-cacheable crates still build normally. Cache setup is best-effort, and server I/O failures fall back to local compilation. The first run fills the cache; later hit rates and timings determine actual savings. Full builds must still be verified on all release targets before publishing.

Use the Experimental Servo desktop Actions workflow to build and download packages. This expensive build is separate from the lightweight Rust workspace CI. Do not publish these packages as production browser releases. Check navigation, JavaScript, TLS errors, tabs and rendering on each desktop OS before claiming the baseline is functional. Verify upstream third-party license distribution and sandbox limitations before any public release.

## Next milestones

- Complete and verify the desktop builds; document the actual artifact paths and platform issues.
- Move the maintained shell changes into a dedicated Scorch-owned interface with a clear upstream update strategy.
- Add a deterministic local fixture suite and record an unmodified Servo baseline.
- Integrate bounded Ignite Flow and Graph through engine-level hooks; preserve cache rules, origin isolation, TLS and server backpressure.
- Implement memory, rendering and privacy features incrementally with reproducible measurements.
