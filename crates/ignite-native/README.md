# Ignite Native

Original handwritten x86-64 assembly and AArch64 Advanced SIMD kernels, accessed through a bounded Rust slice API. No external Cargo dependencies. See the Blood backend below for the portable runtime.

| Native target | Byte counting | Prefix | UTF-16 length |
| --- | --- | --- | --- |
| Linux x86-64 GNU | SSE2, AVX2, AVX-512 | AVX2, SSE2 | AVX2 |
| Windows x86-64 MSVC | SSE2, AVX2, AVX-512 | AVX2, SSE2 | AVX2 |
| Intel macOS | SSE2, AVX2, AVX-512 if supported | AVX2, SSE2 | AVX2 |
| Apple Silicon macOS | NEON | NEON | NEON |
| Linux ARM64 GNU and supported cross-builds | Blood | Blood | Blood |

## Standalone Blood library

Use the Blood 0.0.28 SDK with Clang 16 or newer. From the repository root
on Linux x86-64, build the library and test the Blood workspace directly.

```sh
cd crates
blood run --offline --release bindings.main -- --standalone x86_64-unknown-linux-gnu "$PWD/../target/standalone" static
blood test --offline --release
```

This produces `libignite_blood.a` and `ignite.h`. It runs without Cargo,
rustc, the Servo overlay or the desktop shell. Choose a separate output
directory for each target and linkage. Use `shared` for a Linux x64 shared
library, Windows x64 DLL or Intel Mac dylib. See the [target list](platforms.txt).
The headers expose the portable Ignite runtime. The desktop browser itself
requires Servo. Use the desktop bundle for Cargo, which needs its generated
Rust bindings and shell assets.

## Servo adapters

Cargo builds require the SDK on supported native static targets or a matching
`SCORCH_BLOOD_BUNDLE`. Disabling default features selects portable Blood.
Unsupported targets and requests to disable Blood fail at build time.

Ignite Core enables native-asm by default. It also selects integer assembly for the 256-bin histogram. Disable Ignite Core default features for the portable policy. Linux and macOS require an assembler driver (cc) and ar. Windows requires clang and llvm-lib. Set LLVM_PATH or override IGNITE_CC and IGNITE_AR. No whole-program AVX compiler flags. SSE2 is baseline on x86-64; AVX2 and AVX-512 require runtime CPU and OS checks. Apple Silicon uses its baseline NEON instruction set with feature detection. The scan kernels are stackless, use caller-saved registers and bound each read to the slice; the Windows x64 path uses the Microsoft ABI and only volatile vector registers, while Mach-O exports underscore-prefixed symbols.

```sh
cargo test -p ignite-native
cargo test -p ignite-native --all-features --release
cargo run -p ignite-native --all-features --release --example compare
```

The provisional x86 count policy uses SSE2 below 64 bytes, AVX2 for longer buffers, and AVX-512 for 4096 bytes or more if supported (AVX-512F, AVX-512BW and POPCNT). AVX2 or NEON handles prefix comparisons from 64 bytes, with baseline assembly or the selected portable fallback. Prefix comparisons are not constant-time. AVX-512 prefix and UTF-16 kernels remain explicit-only. NEON uses bounded 16-byte vector loads and a four-vector 64-byte count block. Thresholds are not universal tuning; benchmark on each machine.

The pinned Servo desktop overlay calls Ignite for the UTF-16 length of valid UTF-8 strings. Blood counts short strings. Assembly dispatch starts at 64 bytes. It uses AVX2 plus POPCNT on supported x86 hosts and NEON on Apple Silicon, with Blood handling the remaining supported targets. The safe FFI wrapper accepts only valid Rust strings for this operation. The Servo fetch adapter selects Flow at build time. The overlay preserves the pinned dependency lockfile and adds only a local dependency.

Pull requests test portable Blood and native assembly on Linux, Windows and Intel macOS. Linux also assembles the Apple Silicon kernels into ARM64 Mach-O objects. This checks assembly syntax and object format only.

To run the tests on Apple Silicon, open **Actions → Ignite native dispatch → Run workflow** and select the branch. Choose `apple-silicon` for macOS 26 or `apple-silicon-15` for macOS 15. The `all` option runs the standard platforms plus macOS 26.

The experimental Servo desktop workflow runs a quick Linux integration check on relevant PRs and production Unicode checks during full platform builds. Guard pages detect accesses across page boundaries, not all possible memory-safety bugs. The same-process comparison reports available backends with seven rotated samples; unavailable instruction sets are skipped. Apple Silicon and Windows results must be verified on their native runners. Neither local kernel timings nor CI builds establish a browser-level speedup.

## Blood backend

Desktop package builds set `SCORCH_BLOOD=1` at build time. This compiles
[Ignite](blood) into a static library on Linux and Apple Silicon. Windows x64
and Intel macOS load a shared library built from the same Blood package. Existing CPU dispatch still chooses handwritten assembly first.
Rust connects Servo's WebViews to the generated bindings. The desktop
requires either the SDK or a [tested bundle](../../docs/desktop.md#building-without-the-blood-sdk). The assembly download helper is independent.

- The [Blood build tool](bindings/build.blood) checks the SDK version and
  platform matrix, runs the compiler, generates bindings and packages the
  desktop shell. It writes completion markers only after checking the outputs.
  Cargo still links the library and invokes the native assembler and archiver.
- Native builds use [x86-64](src/storage_x86_64.S) or [AArch64](src/storage_aarch64.S)
  assembly to acquire, reuse and release packet, frame, event and transfer
  scratch storage. Growth discards previous bytes only after allocation succeeds.
  Rust borrows the initialized slices and requests release on drop. Servo keeps
  ownership of its own WebViews, strings and decoded image vectors.
- [Scalar Blood references](blood/reference.blood) check byte counts, common
  prefixes and UTF-16 lengths. `SCORCH_BENCH_RENDER=reference`
  uses scalar Blood for complete RGBA transforms. Malformed slices follow
  Servo's original error path. The scalar text benchmark uses Blood for all sizes.
- [Platform definitions](bindings/platforms.blood) generate the bundle ABI,
  library names, CPU defaults and assembly inputs for each supported target.
  Cargo reads the checked-in [matrix](platforms.txt) even without an SDK.
  The packager verifies it before writing a bundle. After editing the
  definitions, run `blood run --offline bindings.main -- --platforms ignite-native/platforms.txt`
  from the `crates` directory.
- [Resource planning](blood/priority.blood) propagates priority through the
  dependency graph at generation time. The 64 rows in the generated tables
  cover eight node types and every combination of parser, preload and
  prefetch flags. Prefetches skip Recall.
- The [window registry](blood/scene.blood) owns tab revisions, page policies
  and pending updates. Each handle belongs to the thread that created it.
  [Pointer routing](blood/window.blood) and painting share the same visible
  panes. One call plans the entire frame, including clipping and scaling.
  The host draws the returned rows after the Blood call completes.
- [Shell commands](blood/commands.blood) define actions, required IDs and link
  eligibility. Blood generates Rust action variants and event tags alongside the
  slice bindings. The [binding generator](bindings/launcher.blood) verifies
  the three SDK runtime hooks before emitting the Rust per-thread registration
  guard and trap checks. Older bundles require a rebuild.
- [Settings](blood/settings.blood) handles bounded reads and atomic saves.
  Private windows bypass both operations. The Ignite package declares the
  filesystem capability for settings, helper lookup and download job records.
- [Transfer status](blood/transfer.blood) reads the destination from the open
  ticket, checks its type and length, and turns helper output into UI snapshots.
  [Launcher policy](blood/launcher.blood) resolves platform helpers, checks
  destinations and defines the native picker options. [Jobs](blood/jobs.blood)
  scans the regular job directory, owns the per-window list, checks duplicates,
  manages recovery and sends a single JSON array for each UI update.
  [Process](blood/process.blood) starts the assembly helper and reads its output
  on a Blood thread. [Session](blood/session.blood) manages temporary directories
  and Incognito processes. Blood runs the [Linux](blood/dialog.blood),
  [Windows](blood/dialog_windows.blood) and [macOS](blood/dialog_macos.blood)
  save and resume panels. The assembly helper
  validates checkpoints and transfers file data.
- [Fetch eligibility](blood/priority.blood) produces a shared decision table
  for scheduling and request filtering. Servo keeps its partition and URL
  types. The table holds only request flags. Keepalive and synchronous loads
  bypass scheduling while remaining eligible for filtering.
- [Desktop filtering](blood/desktop.blood) checks ad and tracker host
  boundaries and data saver media extensions for eligible requests. The
  host skips disabled filters and clones the request URL only on a block.
- [Shell assets](../scorch-ui/assets) embeds and URL-encodes fonts, CSS and
  scripts at build time. [Shell](blood/shell.blood) uses the same encoder at
  runtime to insert script-safe window settings into the final data URL.
  The generated assets contain no user settings.
- [Dispatch](blood/dispatch.blood) selects count, prefix and UTF-16 kernels
  for each combination of CPU features. The binding generator writes the
  choices and image limits to `src/decisions.in`. Rust detects features on
  the running host and checks them before calling assembly. To regenerate
  the table, run `blood run --offline bindings.main -- --tables ignite-native/src/decisions.in`
  from the `crates` directory.
- Blood checks CSS encoding declarations and validates short ASCII sheets
  and sheets on portable builds. Servo decodes non-ASCII input. Blood also handles PNG
  palette premultiplication, render worker limits and frame delay calculation.
- Portable HTML scans check 16 lanes for the five space characters and
  the closing angle bracket. UTF-16 counting classifies 32 UTF-8 bytes
  per block. Both kernels finish partial blocks without reading padding.
- Blood handles one to 31 simple glyphs and expands complete images below
  assembly thresholds. It rejects partial pixels before modifying output.
  With no supported assembly implementation, Blood positions simple glyphs
  and calculates animated frame bounds in one call per comparison. Complex
  runs still fall back to Servo.
- Blood tracks up to eight transitions per animated texture. It checks
  frame ranges and reuses rectangles for forward or reverse transitions.
  The host owns the storage and dispatches a comparison on a miss. The
  newest transition lives inline. Longer loops use a seven-entry ring.
- It handles HTML byte and token searches, changed row bounds, common prefixes,
  byte counts, histograms and UTF-16 lengths when the associated assembly
  routine is unavailable or the input is below its dispatch threshold.
- The integrated PNG decoder asks Blood to select the format and bound
  the filtered allocation before inflation. Blood walks at most 4,096
  RGBA chunk headers. The pinned decoder still checks the stream and CRCs.
  Assembly tests cover the row and palette kernels. For SVG, Blood checks
  exact corner coverage and f32 scaling before the solid-fill shortcut.
- Blood plans image sizes, strides and buffer capacity before both assembly
  and portable conversions. Blood also processes short RGBA images and the final one to seven
  pixels after assembly, including opacity detection.
- Blood handles portable image expansion and alpha conversion, packed
  palette indices, tagged RGBA8 PNG scanlines, SVG fills, strided copies,
  vertical flips and exact 2× resampling. These operations prefer the
  existing assembly path where one is available. The PNG kernels have
  AVX2 and Blood implementations. Blood validates filter tags before
  in-place restoration. For AVX2 indexed expansion, it joins rows with
  no padding, keeps padded rows separate and writes partial groups.
  Assembly processes the complete eight-pixel groups.
  The Blood indexed decoder combines
  palette preparation, index expansion and opacity detection. Unused
  transparent entries do not trigger blending. Blood checks RGB output
  capacity before the host reserves space.
- Without a matching assembly kernel, Blood premultiplies eight RGBA8
  pixels per block with two 128-bit vectors. Opaque blocks skip the store.
  Fully transparent blocks skip the color conversion. Frame append,
  channel swaps, opaque output and solid fills use four-pixel vectors.
  Opacity scans compare eight pixels per block. Unassociation and partial
  groups retain scalar rounding.
- The adapter borrows Rust slices synchronously. Each thread registers once
  with Blood, checks the trap status after each export and unregisters at exit.
  The SDK writes `ignite.h` in Cargo's output directory. The [Blood
  binding generator](bindings) reads that header and writes `ignite.rs`
  beside it. Generated wrappers pair each slice pointer with its length
  and check scalar output types. The generator accepts the pinned SDK's declaration format
  and rejects unsupported types. Keep the SDK and generator in sync.

For native Linux GNU (x86-64 or ARM64) or Apple Silicon builds, put the extracted
[Blood 0.0.28 SDK](https://github.com/anomalyco/blood/releases/tag/v0.0.28)
directory on PATH with Clang 16 or later. Keep its standard library beside
the compiler. Use the same environment for the desktop build.

```sh
export SCORCH_BLOOD=1
cargo test --release -p ignite-native -p ignite-core -p ignite-render
cargo test --release --no-default-features -p ignite-native -p ignite-core -p ignite-render
```

The second command exercises the Blood implementations without assembly.
The build rejects the wrong SDK or an unsupported target. The desktop workflow stages the SDK notices under resources/blood.


### Shared libraries on x64

Blood 0.0.28 supports shared libraries on Windows x64 and Intel macOS.
Run the commands below from the repository root with the pinned SDK.
Rebuild the bundle after changing Blood sources, bindings or UI assets.
The build checks the target triple and ABI. Use a separate directory for each
library type. Cargo rejects a bundle containing both static and shared versions.

- On Windows, run `bash scripts/blood_shared.sh x86_64-pc-windows-msvc out/blood`
  in Git Bash with the native Windows SDK, Clang and the MSVC build tools.
  Set `SCORCH_BLOOD_BUNDLE` to the absolute Windows path to `out/blood`,
  add it to PATH for tests and copy `ignite_blood.dll` beside the packaged executable.
- For Intel macOS, run `bash scripts/blood_shared.sh x86_64-apple-darwin out/blood`
  on Apple Silicon. Transfer that directory to the Intel host. Set
  `SCORCH_BLOOD_BUNDLE` to its absolute path. The desktop workflow sets the
  install name before linking and verifies the packaged app loads its own copy.
- For a local check on Linux x64, run
  `bash scripts/blood_shared.sh x86_64-unknown-linux-gnu out/blood`,
  set `SCORCH_BLOOD_BUNDLE` to the absolute output path and add it to
  `LD_LIBRARY_PATH`.

A bundle path alone selects Blood for the subsequent Cargo build. Use
`bash scripts/blood_shared.sh x86_64-unknown-linux-gnu out/static static`
for a Linux x64 archive. The two ARM64 targets use static archives by default.
Each bundle includes matching bindings and the prepacked desktop shell.
Unset `SCORCH_BLOOD_BUNDLE` and set `SCORCH_BLOOD=1` to compile from source.

### Request policies

With `SCORCH_BLOOD=1`, the [Servo adapter](../../docs/ignite-flow.md#host-integration)
calls the Blood scheduler, static page priority templates, one-use loading hints,
domain matching, cache eligibility and memory retention decisions through
[the host bindings](src/policies.rs). The same setting selects the policy
implementations in all six crates. Existing assembly paths are unchanged.

The binding generator evaluates the Blood rules for 64 priority combinations,
four cache eligibility cases, URL-only disk access, two retention budgets
and the two Flow profiles. All builds use these decisions, including
hosts without an SDK. Regenerate the snapshot from the repository root with
`(cd crates && blood run --offline bindings.main -- --tables ignite-native/src/decisions.in)`.
Desktop CI compares the snapshot against fresh Blood output.
These constant tables avoid a runtime crossing on each lookup. They contain
no request data. Guard indexes accepted domain lengths in four words per
list and probes only whole-label suffixes. Recall scans for query and
fragment delimiters together.

The Blood scheduler assigns IDs, enforces limits, ages requests and handles
completion and cancellation. The browser uses a Blood reservation flag
per active request. Each wake reserves a batch and claims at most one grant
for its caller. The standalone scheduler returns the original priority and
scope directly from the winning queue. A short output buffer leaves the
request pending for a retry with a larger buffer. Generated policy wrappers pair names with slice lengths, preserve
64-bit handles and clocks, and check scalar output types. The host owns
the locks and handle lifetimes. A shared rule set serializes access to its
Blood handle. Recall and Flow state belong to the corresponding HTTP context.

The caller supplies canonical keys and domain names, handles redirects and
keeps transport, site identity and authentication checks. Guard takes explicit
block and exception lists. Recall takes a host-keyed fingerprint of partition,
origin, kind and URL. Only pass eligible public, unauthenticated requests.
A private context receives no Recall handle. Keep Flow and Recall handles separate across
browsing contexts. Recall stores fingerprints and timestamps only.

### Scheduling and image measurements

Each partition and origin pair has four priority queues. With monotonic
arrival times, the first pending request in each queue has aged at least
as much as any later request in that queue. Flow inspects those heads
across eligible origins and breaks ties by request ID. A backwards arrival
timestamp switches only the affected queue to a full scan until it has
at most one member. Cancelled and dispatched entries return their slots
to a shared pool bounded by the configured queue limit. Direct admission
still waits behind any queued request.

Run the measurements from the repository root with the pinned SDK on PATH.

```sh
(cd crates && blood run --offline --release flow_bench.main)
SCORCH_BLOOD=1 cargo run --release -p ignite-render --no-default-features --example rgba
```

The first command prints nanoseconds per submitted request and a dispatch
order checksum. It times the scheduler, including admission, completion,
and cancellation where applicable. Each run starts with an empty scheduler.
Compare checksums before comparing times. The second command disables
handwritten assembly to isolate portable conversion. It checks pixel bytes
and opacity against the scalar decoder and times the conversion of 1080p
buffers. Neither measurement includes page loading or network transfer.
