# Scorch desktop integration

The overlay connects the [Scorch desktop](../docs/desktop.md) to a pinned
Servo revision. Blood and assembly handle the Ignite runtime. Servo
provides WebViews, page layout, JavaScript execution and rendering.
See [Ignite Flow](../docs/ignite-flow.md) for the optional network adapter.

## Reproduce

Install the [Blood SDK or a matching desktop bundle](../docs/desktop.md), Rust, uv, Python, Git and the upstream platform prerequisites described at https://book.servo.org/building/building.html.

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

On Windows use PowerShell and .\\mach in place of ./mach. Install LLVM (clang and llvm-lib) and put its bin directory on PATH, or set LLVM_PATH to the LLVM installation directory.

## CI build policy

Rust CI tests the workspace, portable and accelerated dispatch, image
conversions and guard pages. The standalone Blood job checks generated
tables, runs seeded tests and builds the Linux library.

The Servo Flow job checks the pinned network and image adapters. The
desktop job tests Unicode integration on Linux for relevant pull requests.
Changes to the desktop UI or downloader trigger a full Linux build.
The `full-browser-ci` label requests the standard platform matrix.

Full builds run after relevant merges to main. Use **Experimental Servo
desktop → Run workflow** to build and package a selected platform,
including Apple Silicon. The full Linux job exercises the desktop against
a local HTTP fixture.

GitHub Actions restores public Cargo registry downloads and git dependency objects using the pinned toolchain/lockfile and runner platform. Mozilla sccache caches eligible Rust compiler outputs with content-based keys; linking and non-cacheable crates still build normally. Cache setup is best-effort, and server I/O failures fall back to local compilation. The first run fills the cache; later hit rates and timings determine actual savings. Full builds must still be verified on all release targets before publishing.

Use the Experimental Servo desktop Actions workflow to build and download packages. This expensive build is separate from the lightweight Rust workspace CI. Do not publish these packages as production browser releases. Check navigation, JavaScript, TLS errors, tabs and rendering on each desktop OS before claiming the baseline is functional. Verify upstream third-party license distribution and sandbox limitations before any public release.
