# Ignite runtime experiments

The overlay is pinned to the Servo revision in `engine/servo-revision.txt`.
Set environment variables before starting a fresh process. The runtime reads
policy flags once. Use a disposable profile when comparing experimental modes.

## Document loading

The HTML encoding prescan searches for tag delimiters in short blocks, then
skips 128 bytes at a time with AVX2 or Apple Silicon NEON. Servo handles comments, attributes and encoding
selection. Unlabelled ASCII stylesheets of at least 128 bytes go directly to
Stylo's string parser after a high-bit check. A leading `@charset` in
any ASCII case, a non-ASCII byte or a transport charset label keeps the
original decoder. When assembly is unavailable, Blood builds check CSS
bytes and scan HTML delimiters in portable vector blocks. Other builds
retain the original decoder.

The speculative HTML scanner defers lazy images, empty sources and images
with a nonempty srcset to normal image selection. CSS and image length hints
reserve at most 256 KiB and 1 MiB respectively. Buffers still grow with data.
Image cache construction no longer starts the global worker pool. Decoding
and SVG tasks acquire that pool on demand. Completed and pending image lookups
reuse one URL, origin and CORS key. SVG cache hits avoid copying the source tree.

## Paint and tabs

- Render handles a single painter inline and uses a hash map for additional painters.
  The original per-message pending count, union of damage flags, no-damage screenshot
  callbacks and shutdown checks are preserved. Repaint IDs append to one vector.
  Cursor refresh reads only the frontmost hit. Input dispatch still sees the entire list.
- Closing a tab queues removal of its favicon texture at the next GUI update.
  Repeated favicon changes are combined. Active tab lookup avoids cloning every WebView.
  No tab is discarded or suspended.
- `SCORCH_EXPERIMENTAL_CORE=1` caps WebRender's CPU pool at the lower of Servo's
  limit and available parallelism minus one, with a minimum of one. This does not
  reserve a particular CPU, change GPU shaders or override the OS scheduler.

## HTTP policies (off by default)

- `SCORCH_EXPERIMENTAL_FLOW=1` enables [Flow](ignite-flow.md).
  When the queue is empty, a request with capacity takes a normal permit
  directly. If any request is waiting, the scheduler keeps its original
  priority, aging and FIFO ordering. Both paths share congestion limits,
  cancellation handling and response-body lifetime.
  With Flow on, `SCORCH_EXPERIMENTAL_GRAPH=1` propagates priority through a
  small dependency graph from paint to layout, styles and parser work.
  Parser-inserted scripts are treated as potentially blocking, preloads get at
  least high priority and prefetches remain background. Servo does not supply
  a complete per-page dependency tree here. Parser insertion is a heuristic.
  Both templates are built at compile time. Explicitly preloaded fonts join
  stylesheets at critical priority.
- `SCORCH_EXPERIMENTAL_RECALL=1` also requires Flow and Graph. In normal browsing,
  Recall gives one later request the priority of a previously preloaded image
  or font, or a parser-inserted script. It keeps up to 128 keyed fingerprints
  in memory with two minutes of eligibility. Fingerprints include the
  partition, origin, resource kind and URL. Cache clearing resets the table.
  Private contexts, prefetch requests, non-HTTPS URLs, queries, fragments,
  URL credentials and explicit Authorization headers bypass it. Recall only
  ranks eligible requests at network admission. It starts no speculative
  connections and stores no history on disk.
- `SCORCH_EXPERIMENTAL_GUARD=1` filters third-party HTTP(S) GET scripts, styles,
  fonts and images before HTTP cache lookup, including redirect targets. The
  starter list contains four ad/analytics domains. Add comma-separated ASCII
  domains via `SCORCH_GUARD_BLOCK`. Exempt top-level registrable domains via
  `SCORCH_GUARD_ALLOW_SITES`. Matching respects DNS label boundaries. Internal,
  same-site, navigation and unknown-site requests pass through. This is a
  limited domain filter, without cosmetic rules or full filter-list syntax.
- `SCORCH_EXPERIMENTAL_CACHE=1` adds Servo's network partition to in-memory
  HTTP keys, including related URL invalidation. Missing partitions cannot
  populate the cache. Public and private states stay separate. Servo controls
  Vary, authorization, freshness, revalidation and response cacheability.
- `SCORCH_EXPERIMENTAL_MEMORY=1` reduces the memory cache entry target to at
  most 1024 public and 256 private keys. Limit each key to eight variants and
  avoid retaining responses with unknown lengths, encoded bodies or declared
  lengths over 8 MiB public / 2 MiB private. A replacement only evicts completed
  variants. Pinned responses and live requests can exceed the targets. These
  are retention limits, not an RSS guarantee.
- Either Memory or Cache disables the URL-only HTTP disk store for that process.
  Existing disk entries are untouched. These flags do not partition every other
  storage mechanism in Servo. The performance cost of reduced reuse needs testing.

## Validation

`cargo run --release -p ignite-render --example frame_batch` compares notification
batching with Servo's original map for one, two and eight painters. Times cover
50,000 batches per sample. They do not measure browser FPS.

Ignite Render uses AVX2 on supported x86-64 Linux, Intel macOS and Windows
hosts and NEON on Apple Silicon for RGBA8 premultiplication. With
`SCORCH_BLOOD=1`, Blood handles full blocks when assembly is unavailable.
Servo calls this path
while decoding static and animated images. It skips stores for opaque blocks,
preserves alpha, and returns the same whole-image opacity flag. Servo handles
buffers under 32 pixels, trailing pixels and unsupported targets in Rust.
Set `SCORCH_BENCH_RENDER=reference` to force the original decoder and painter.

Run `cargo run --release -p ignite-render --example rgba` to compare 12 pairs
per alpha pattern on 1080p buffers. A scalar/SIMD ratio above one favors SIMD.
The comparison checks pixel bytes and opacity on every trial. It excludes
buffer setup, image decompression, GPU uploads and display timing.

The same dispatch handles red/blue swaps and exact 2× nearest-neighbor
doubling. Each input row produces two output rows directly. Canvas conversion combines swapping with premultiplication or
forcing opaque alpha in a single pass. Unmultiplication and combinations
that must premultiply before discarding alpha retain Servo's scalar code.

After orientation, the static decoder converts L8, LA8, RGB8, L16, LA16
and RGB16 images of at least 64 pixels to RGBA8 in blocks of 16 pixels.
RGBA16 uses eight-pixel blocks for images of at least 32 pixels.
A partial tail reuses the final block and overwrites only identical output. The 16-bit paths round each channel
with the equivalent of `(x + 128) / 257`. LA8, LA16 and RGBA16 combine conversion,
premultiplication and opacity detection in one pass. RGBA8 retains the original buffer.
Blood builds also support these layouts without native assembly. For PNG data,
Blood reconstructs tagged RGBA8 rows and expands packed 1-, 2-, 4- and
8-bit indices when AVX2 is unavailable. The portable decoder checks
opacity while expanding visible indices, excluding row padding and
unused palette entries. Servo still owns container validation and
decompression. Invalid filter tags leave all rows untouched.
Small images, other formats, unsupported builds and reference mode keep
Servo's conversion. The Linux test compares eight PNG layouts against the
original conversion and checks native RGB8, LA8, LA16, RGBA16
and animated RGBA8 on AVX2 runners.

Tightly packed RGBA readback images at least eight pixels wide use AVX2
or NEON to swap rows in place, with a portable Blood fallback. Odd heights leave the middle row untouched.

The painter keeps one pending scroll result inline. It replays offsets once
after installing both display lists when a scale change rebuilds the root.
Hidden and zero-area views skip scroll replay. Showing or resizing a view
rebuilds the root display list. WebRender retains control of element clipping
and transforms, including pinch zoom.

While premultiplying RGBA8 buffers in place of at least 4 MiB on a multi-worker Rayon pool,
two disjoint, vector-aligned ranges run the native alpha pass in parallel.
Compressed streams and animated frames retain their original decode order.
The first animation frame supplies the output allocation. Subsequent frames
of at least 32 pixels use a fused premultiply and append into the final
raster on supported CPUs. Other frames use the original two steps.

- Animated texture reuse is enabled by default. Set
  `SCORCH_EXPERIMENTAL_DAMAGE=0` to disable it. AVX2 or NEON finds the first and last
  changed bytes across the frame. Only rows between those bounds need
  inspection. The horizontal scan skips the interior of the rectangle
  already covered by earlier rows. Blood handles short rows when enabled.
  Without AVX2 or NEON, a Blood build computes the whole pixel rectangle
  in one call. Builds without either backend use Rust. The renderer compares successive offsets in an immutable
  animated RGBA8/BGRA8 allocation. WebRender keeps the existing texture. It
  receives a bounding rectangle for partial changes and no upload for
  identical frames. Empty image transactions are omitted unless canvas work
  is pending. A single cached transition supports two-frame loops.
  Blood builds keep up to seven older transitions in a ring per texture.
  Reverse playback reuses the same rectangle. Replacing the backing
  allocation or changing its layout invalidates the whole history.
  Changes in layout, unsupported strides, large frames (over 1,048,576 pixels)
  and external updates retain full uploads. The framebuffer is still cleared
  in full because Servo passes a buffer age of zero.
- `SCORCH_EXPERIMENTAL_PACING=1` optionally aligns software animation callbacks to the
  driver's frame period. The pinned Servo revision uses integer milliseconds
  (1000 / 120 rounds down to 8 ms). If the next deadline is less than a
  quarter period away, the timer waits a quarter period and realigns on the
  following tick. Hardware refresh and non-animation timers are unchanged.

The full Linux job uses the Rust render runner in `benchmarks/src/bin/render.rs`. Each of five rounds uses four fresh browser profiles. The
`reference` and `optimized` controls disable partial updates and use the
same stock timer. The `paced` and `damage` profiles each enable one experiment on the
optimized painter. Logs must confirm the timer used in every trial. Compare
each experiment against `optimized`. Earlier reports through PR #13 enabled
both experiments in `optimized`, so their ratios measure different configurations.

Each trial decodes a translucent 127 by 83 PNG before timing and
checks the selected RGBA8 backend in the logs. Each animates 192 elements over 90 measured animation frame
intervals after warmup, checks final geometry and compares decoded screenshot
pixels. Logs must identify the selected path via `SCORCH_BENCH_RENDER`.
Then the browser scrolls 3,600 CSS pixels through 200 image rows. The test
checks each scroll offset, compares final screenshots and records callback
intervals, slow frames, and Linux main-process RSS and high water mark in KiB.
The first round also checks both states of an animated GIF and a return to
the initial state. Only the `damage` log must confirm a 16×16 dirty rectangle
inside the 128×128 image. The test measures requested update area. GPU transfer
bandwidth is unmeasured. A timing ratio below one means shorter intervals. No timing threshold is used.
Software rendering and animation callbacks do not measure actual display
presentation or physical GPU performance.

The net test job enables the HTTP experiments with test domains, exercises
multiplexed Hyper HTTP/2 streams, and tests missing partitions, site exceptions,
priority, cache hits, cross-site misses, oversize responses and no-store.

For an optional live-site check, use a development machine with the built
prototype in an isolated test environment. This contacts servo.org and
www.w3.org with fresh profiles and compares four pairs per site. It records
title, origin, page measurements and Flow admission counts. It excludes
browser logs from the report. Page or network changes may invalidate pairs.

```sh
cargo +stable build --release --locked --manifest-path benchmarks/Cargo.toml --bin flow_sites
benchmarks/target/release/flow_sites --binary upstream-servo/target/production/servoshell \
    --cwd upstream-servo --output live-flow
```

## macOS build

The pinned Brewfile requests only cmake and pkg-config. Reuse working installed
copies or install missing tools without routine upgrades. Use the pinned Rust
toolchain and Mach's GStreamer installer. A changed Brewfile selects upstream
bootstrap. Production builds, packaging, text verification and uploads still run.
Compare bootstrap duration and complete job time on matching Intel runners.
