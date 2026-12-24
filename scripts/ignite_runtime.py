# SPDX-License-Identifier: MPL-2.0
"""Small, revision-checked edits to Servo. The original checkout stays upstream-owned."""
import os
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def wire_crates(checkout, directory, package, names, replace):
    """Generate path dependencies with the same pins as the parent workspace."""
    manifest = directory / "Cargo.toml"
    lock = checkout / "Cargo.lock"
    entries = []
    source = lock.read_text(encoding="utf-8")
    for name in names:
        rel = Path(os.path.relpath(ROOT / "crates" / name, directory)).as_posix()
        features = ', features = ["native"]' if package == "servo-pixels" else ""
        entries.append(f'{name} = {{ path = "{rel}", default-features = false{features} }}')
        stanza = f'[[package]]\nname = "{name}"\nversion = "0.1.0"\n'
        if name in ("ignite-core", "ignite-render"):
            stanza += 'dependencies = [\n "ignite-native",\n]\n'
        if stanza not in source:
            assert f'name = "{name}"\n' not in source, name
            source = stanza_before_image(source, stanza)
    # Preserve prepare_servo’s dependency anchors on subsequent applications.
    marker = {"servo-net": "async-compression = { workspace",
              "servo-pixels": "euclid = { workspace",
              "servo-paint": "bitflags = { workspace"}[package]
    block = "\n".join(entries) + "\n"
    replace(manifest, marker, block + marker)
    start = source.index(f'[[package]]\nname = "{package}"\n')
    end = source.index("\n[[package]]", start + 1)
    part = source[start:end]
    for name in names:
        line = f' "{name}",\n'
        if line not in part:
            assert part.count("dependencies = [\n") == 1
            part = part.replace("dependencies = [\n", "dependencies = [\n" + line)
    lock.write_text(source[:start] + part + source[end:], encoding="utf-8")


def stanza_before_image(source, stanza):
    marker = '[[package]]\nname = "image"\n'
    if source.count(marker) != 1:
        raise RuntimeError("Unexpected Servo lockfile")
    return source.replace(marker, stanza + "\n" + marker, 1)


def integrate_documents(checkout, replace):
    """Use delimiter and ASCII scans without changing HTML or CSS parsing rules."""
    base = checkout / "components/shared/base/lib.rs"
    replace(base, "pub mod text;", "pub mod text;\npub use ignite_native::scan as scorch_scan;")
    script = checkout / "components/script"
    parser = script / "dom/servoparser"
    marker = "        let remaining_byte_stream = byte_stream.get(position..)?;"
    replace(parser / "encoding.rs", marker, """        // All branches of the encoding prescan start at a '<'.
        // Keep comment, attribute and UTF-16 handling in the original parser.
        let rest = byte_stream.get(position..)?;
        if rest.first() != Some(&b'<') {
            position += servo_base::scorch_scan::find(rest, b'<')?;
        }
""" + marker)
    replace(parser / "encoding.rs", """            position += remaining_byte_stream
                .iter()
                .position(|byte| *byte == b'>')?;""",
            """            position += servo_base::scorch_scan::find(remaining_byte_stream, b'>')?;""")
    # Do not fetch a speculative fallback URL that the real image selection
    # algorithm may discard, or defeat an explicit lazy-loading request.
    marker = '                if let Some(url) = self.get_url(tag, local_name!("src")) {\n                    debug!("Prefetch {} {}", tag.name, url);'
    replace(parser / "prefetch.rs", marker, """                if tag.attrs.iter().any(|attr| {
                    let name: &str = attr.name.local.as_ref();
                    (name == "loading" && attr.value.eq_ignore_ascii_case("lazy")) ||
                        (name == "srcset" && !attr.value.trim().is_empty()) ||
                        (name == "src" && attr.value.trim().is_empty())
                }) {
                    return TokenSinkResult::Continue;
                }
""" + marker)
    css = script / "css/stylesheet_loader.rs"
    marker = '        let _span = profile_traits::trace_span!("ParseStylesheet").entered();'
    replace(css, marker, marker + """
        if metadata.charset.is_none() &&
            let Some(css) = servo_base::scorch_scan::ascii_css(&self.data)
        {
            return Arc::new(Stylesheet::from_str(
                css, UrlExtraData(metadata.final_url.get_arc()), Origin::Author,
                self.media.clone(), shared_lock, Some(&loader), Some(css_error_reporter),
                quirks_mode, style::stylesheets::AllowImportRules::Yes,
            ));
        }""")
    replace(css, "        self.data.reserve(size.saturating_sub(self.data.len()));",
            """        // A Content-Length is a hint, never an allocation requirement.
        self.data.reserve(size.min(256 * 1024).saturating_sub(self.data.len()));""")


def integrate_image_buffers(checkout, replace):
    cache = checkout / "components/net/image_cache.rs"
    # Defer global pool initialization until work is submitted. Keep the
    # shared pool and its shutdown accounting rather than creating a new one.
    replace(cache, """    broken_image_icon_data: Arc<ResourceBytes>,
    /// Thread pool for image decoding
    thread_pool: Arc<ThreadPool>,
}

impl ImageCacheFactoryImpl""", """    broken_image_icon_data: Arc<ResourceBytes>,
}

impl ImageCacheFactoryImpl""")
    replace(cache, """            broken_image_icon_data: Arc::new(broken_image_icon_data),
            thread_pool: ThreadPool::global(),
        }""", """            broken_image_icon_data: Arc::new(broken_image_icon_data),
        }""")
    replace(cache, """            broken_image_icon_data: self.broken_image_icon_data.clone(),
            thread_pool: self.thread_pool.clone(),
            usvg_options: Arc::new(opt),""",
            """            broken_image_icon_data: self.broken_image_icon_data.clone(),
            usvg_options: Arc::new(opt),""")
    replace(cache, """    /// Thread pool for image decoding. This is shared with other [`ImageCache`]s in the
    /// same process.
    thread_pool: Arc<ThreadPool>,
    /// The options for usvg. Contains a fontdb::Database and fontresolver.""",
            """    /// Options and resolver for SVG rasterization.""")
    original = "self.thread_pool.spawn(move || {"
    deferred = "ThreadPool::global().spawn(move || {"
    source = cache.read_text()
    if source.count(original) == 3:
        cache.write_text(source.replace(original, deferred))
    elif source.count(deferred) != 3:
        raise RuntimeError("Image cache pool submission sites changed")
    replace(cache, "items.reserve(size.saturating_sub(items.len()))",
            "items.reserve(size.min(1024 * 1024).saturating_sub(items.len()))")
    replace(cache, "        bytes.shrink_to_fit();", """        // Avoid moving a complete image under the cache lock for small savings.
        if bytes.capacity() - bytes.len() >= 64 * 1024 {
            bytes.shrink_to_fit();
        }""")
    decoder = checkout / "components/pixels/decoding.rs"
    replace(decoder, """    let mut frame_data = vec![];
    let mut total_number_of_bytes = 0;""", """    let mut bytes = Vec::new();
    let mut total_number_of_bytes = 0;""")
    replace(decoder, "            frame_data.push(animated_frame);", """            // Keep just the current frame alongside the shared output.
            if frame_start == 0 {
                bytes = animated_frame.into_buffer().into_raw();
            } else {
                bytes.extend_from_slice(animated_frame.buffer());
            }""")
    replace(decoder, """    // Coalesce the frame data into one single shared memory region.
    let mut bytes = Vec::with_capacity(total_number_of_bytes);
    for frame in frame_data {
        bytes.extend_from_slice(frame.buffer());
    }""", """    debug_assert_eq!(bytes.len(), total_number_of_bytes);
    if bytes.capacity() - bytes.len() >= 1024 * 1024 {
        bytes.shrink_to_fit();
    }""")


def integrate_render(checkout, replace):
    pixels = checkout / "components/pixels"
    wire_crates(checkout, pixels, "servo-pixels", ["ignite-render"], replace)
    # Use Servo's existing Rayon dependency only from a decoder worker.
    replace(pixels / "Cargo.toml", "image = { workspace = true }",
            "image = { workspace = true }\nrayon = { workspace = true }")
    lock = checkout / "Cargo.lock"
    source = lock.read_text()
    start = source.index('[[package]]\nname = "servo-pixels"\n')
    end = source.index("\n[[package]]", start + 1)
    stanza = source[start:end]
    if ' "rayon",\n' not in stanza:
        assert stanza.count(' "serde",\n') == 1
        lock.write_text(source[:start] + stanza.replace(' "serde",\n', ' "rayon",\n "serde",\n') + source[end:])
    marker = "pub(crate) fn decode_static_image("
    replace(pixels / "decoding.rs", marker, """#[test]
fn scorch_rgb_decode_preserves_pixels() {
    use image::{ExtendedColorType as Color, ImageEncoder};
    for (layout, stride) in [
        (Color::Rgb8, 3), (Color::L8, 1), (Color::La8, 2), (Color::Rgba8, 4),
        (Color::L16, 2), (Color::La16, 4), (Color::Rgb16, 6), (Color::Rgba16, 8),
    ] {
        let raw: Vec<u8> = (0..67 * 5 * stride).map(|i| (i * 53) as u8).collect();
        let mut encoded = Vec::new();
        png::PngEncoder::new(&mut encoded).write_image(&raw, 67, 5, layout).unwrap();
        let decoder = || png::PngDecoder::new(Cursor::new(encoded.as_slice())).unwrap();
        let mut expected = DynamicImage::from_decoder(decoder()).unwrap().into_rgba8();
        let opaque = crate::scorch_scalar_premultiply(&mut expected);
        let raster = decode_static_image(CorsStatus::Safe, decoder()).unwrap();
        assert_eq!(raster.is_opaque, opaque, "{layout:?}");
        assert_eq!((raster.metadata.width, raster.metadata.height), (67, 5));
        assert_eq!(raster.bytes.as_slice(), expected.as_raw().as_slice(), "{layout:?}");
    }

    // Verify both halves run even if the left half reports transparency.
    let mut large = vec![127u8; 4 * 1024 * 1024 + 12];
    let mut scalar = large.clone();
    let opaque = crate::scorch_scalar_premultiply(&mut scalar);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    let result = pool.install(|| scorch_decode_alpha(&mut large));
    assert_eq!(result, opaque);
    assert!(large == scalar);

    struct Frames;
    impl<'a> AnimationDecoder<'a> for Frames {
        fn loop_count(&self) -> LoopCount { LoopCount::Infinite }
        fn into_frames(self) -> image::Frames<'a> {
            image::Frames::new(Box::new([255, 128, 0].into_iter().map(|a| {
                let pixel = image::Rgba([255, 0, 255, a]);
                Ok(image::Frame::new(image::RgbaImage::from_pixel(11, 5, pixel)))
            })))
        }
    }
    let animation = decode_animated_image(CorsStatus::Safe, Frames).unwrap();
    assert!(!animation.is_opaque);
    assert_eq!(animation.frames.len(), 3);
    assert_eq!(animation.bytes.len(), 660);
    for (i, alpha) in [255, 128, 0].into_iter().enumerate() {
        let range = i * 220..(i + 1) * 220;
        assert_eq!(animation.frames[i].byte_range, range);
        for pixel in animation.bytes[range].as_chunks::<4>().0 {
            assert_eq!(*pixel, [alpha, 0, alpha, alpha]);
        }
    }

    let input: Vec<u8> = (0..67 * 4).map(|i| (i * 73) as u8).collect();
    for swap in [false, true] {
        for clear in [false, true] {
            let mut expected = input.clone();
            for pixel in expected.as_chunks_mut::<4>().0 {
                if swap { pixel.swap(0, 2); }
                if clear { pixel[3] = 255; }
            }
            let mut actual = input.clone();
            crate::transform_inplace(&mut actual, crate::Multiply::None, swap, clear);
            assert_eq!(actual, expected);
        }
    }
    let mut expected = input.clone();
    crate::scorch_scalar_swap_premultiply(&mut expected);
    let mut actual = input.clone();
    crate::rgba8_byte_swap_and_premultiply_inplace(&mut actual);
    assert_eq!(actual, expected);
    let mut actual = input;
    crate::transform_inplace(&mut actual, crate::Multiply::PreMultiply, true, false);
    assert_eq!(actual, expected);
}

""" + marker)
    replace(pixels / "decoding.rs", "    let mut rgba = dynamic_image.into_rgba8();",
            """    use ignite_render::convert::{Decoded, expand};
    let expanded = match &dynamic_image {
        DynamicImage::ImageLuma8(i) => expand(Decoded::L8(i.as_raw())),
        DynamicImage::ImageLumaA8(i) => expand(Decoded::La8(i.as_raw())),
        DynamicImage::ImageRgb8(i) => expand(Decoded::Rgb8(i.as_raw())),
        DynamicImage::ImageLuma16(i) => expand(Decoded::L16(i.as_raw())),
        DynamicImage::ImageLumaA16(i) => expand(Decoded::La16(i.as_raw())),
        DynamicImage::ImageRgb16(i) => expand(Decoded::Rgb16(i.as_raw())),
        DynamicImage::ImageRgba16(i) => expand(Decoded::Rgba16(i.as_raw())),
        _ => None,
    };
    let mut rgba = expanded
        .and_then(|bytes| image::RgbaImage::from_raw(dynamic_image.width(), dynamic_image.height(), bytes))
        .unwrap_or_else(|| dynamic_image.into_rgba8());""")
    marker = "pub(crate) fn decode_animated_image"
    replace(pixels / "decoding.rs", marker, """fn scorch_decode_alpha(bytes: &mut [u8]) -> bool {
    // Split once, on a whole vector boundary. No global pool startup on a
    // synchronous decode. Both halves finish before the raster is published.
    if bytes.len() >= 4 * 1024 * 1024 && !ignite_render::reference() &&
        rayon::current_thread_index().is_some() && rayon::current_num_threads() > 1
    {
        let mid = (bytes.len() / 2) & !31;
        let (a, b) = bytes.split_at_mut(mid);
        let (left, right) = rayon::join(
            || rgba8_premultiply_inplace(a), || rgba8_premultiply_inplace(b),
        );
        return left && right;
    }
    rgba8_premultiply_inplace(bytes)
}

""" + marker)
    replace(pixels / "decoding.rs", "!has_alpha || rgba8_premultiply_inplace(&mut rgba)",
            "!has_alpha || scorch_decode_alpha(&mut rgba)")
    replace(pixels / "decoding.rs", "rgba8_premultiply_inplace(animated_frame.buffer_mut())",
            "scorch_decode_alpha(animated_frame.buffer_mut())")
    # Both static and animated image decoders pass their RGBA8 frames here.
    marker = "pub fn rgba8_premultiply_inplace(pixels: &mut [u8]) -> bool {"
    replace(pixels / "lib.rs", marker, marker + """
    ignite_render::premultiply_rgba8(pixels, scorch_scalar_premultiply)
}

fn scorch_scalar_premultiply(pixels: &mut [u8]) -> bool {""")
    paint = checkout / "components/paint"
    wire_crates(checkout, paint, "servo-paint", ["ignite-render", "ignite-core"], replace)
    main = paint / "paint.rs"
    painter = paint / "painter.rs"
    replace(main, "use std::collections::HashMap;\n",
            "use std::collections::HashMap;\nuse ignite_render::FrameBatch;\n")
    # Keep the exact Servo method bodies as a same-binary control. Do not
    # duplicate the ack logic or change dispatch order within an event batch.
    messages = "    pub fn handle_messages(&self, mut messages: Vec<PaintMessage>) {"
    if "fn reference_handle_messages(" not in main.read_text():
        source = main.read_text()
        start = source.index(messages)
        end = source.index("\n    }", start) + len("\n    }")
        body = source[start:end]
        reference = body.replace("pub fn handle_messages", "fn reference_handle_messages")
        optimized = body.replace("HashMap::new()", "FrameBatch::default()")
        old = """                    *saw_webrender_frame_ready_for_painter
                        .entry(*painter_id)
                        .or_insert(*need_repaint) |= *need_repaint;"""
        if optimized.count(old) != 1 or optimized.count("FrameBatch::default()") != 1:
            raise RuntimeError("Unexpected Servo frame aggregation")
        optimized = optimized.replace(old, """                    saw_webrender_frame_ready_for_painter.record(*painter_id, *need_repaint);""")
        optimized = optimized.replace(messages, messages + """
        if ignite_render::reference() {
            return self.reference_handle_messages(messages);
        }""")
        replace(main, body, optimized + "\n\n" + reference)
    dirty = """        self.painters
            .iter()
            .flat_map(|painter| painter.borrow().webviews_needing_repaint())
            .collect()"""
    replace(main, dirty, """        if ignite_render::reference() {
            return self.painters.iter()
                .flat_map(|painter| painter.borrow().webviews_needing_repaint()).collect();
        }
        let mut dirty = Vec::new();
        for painter in &self.painters {
            painter.borrow().append_webviews_needing_repaint(&mut dirty);
        }
        dirty""")
    marker = "    pub(crate) fn webviews_needing_repaint(&self) -> Vec<WebViewId> {"
    replace(painter, marker, """    pub(crate) fn append_webviews_needing_repaint(&self, dirty: &mut Vec<WebViewId>) {
        if self.needs_repaint() {
            dirty.extend(self.webview_renderers.values().map(|renderer| renderer.id));
        }
    }

""" + marker)
    # Cursor refresh needs only the frontmost pipeline. Leave complete hit
    # testing intact for input, scrolling, script and reference runs.
    replace(painter, """        let Some(hit_test_result) = Self::hit_test_at_point_with_api_and_document(
            &self.webrender_api,
            self.webrender_document,
            last_mouse_move_position,
        )
        .first()
        .cloned() else {""", """        let pipeline = if ignite_render::reference() {
            Self::hit_test_at_point_with_api_and_document(
                &self.webrender_api, self.webrender_document, last_mouse_move_position,
            ).first().map(|hit| hit.pipeline_id)
        } else {
            let point = WorldPoint::from_untyped(last_mouse_move_position.to_untyped());
            let hits = self.webrender_api.hit_test(self.webrender_document, point);
            hits.items.first().map(|front| front.pipeline.into())
        };
        let Some(pipeline_id) = pipeline else {""")
    replace(painter, "EmbedderToConstellationMessage::RefreshCursor(hit_test_result.pipeline_id)",
            "EmbedderToConstellationMessage::RefreshCursor(pipeline_id)")
    replace(painter, "        let worker_threads = std::thread::available_parallelism()",
            """        let parallelism = std::thread::available_parallelism();
        let worker_threads = parallelism.as_ref()""")
    replace(painter, "        let workers = Some(Arc::new(",
            """        let worker_threads = if std::env::var_os("SCORCH_EXPERIMENTAL_CORE").is_some_and(|v| v == "1") {
            let cpus = parallelism.map_or(worker_threads, |n| n.get());
            ignite_core::render_workers(worker_threads, cpus)
        } else {
            worker_threads
        };
        let workers = Some(Arc::new(""")


def integrate_frame_updates(checkout, replace):
    paint = checkout / "components/paint"
    pixels = checkout / "components/pixels/lib.rs"
    marker = "pub fn rgba8_byte_swap_and_premultiply_inplace(pixels: &mut [u8]) {"
    replace(pixels, marker, marker + """
    use ignite_render::convert::{transform, Transform};
    transform(pixels, Transform::SwapPremultiply, scorch_scalar_swap_premultiply)
}

fn scorch_scalar_swap_premultiply(pixels: &mut [u8]) {""")
    # Share the same paths with generic canvas conversions. Unmultiplication
    # and premultiply-then-clear retain Servo's exact ordering and rounding.
    marker = """    let (chunks, remainder) = pixels.as_chunks_mut::<4>();
    debug_assert!(remainder.is_empty());
    for rgba in chunks {
        match MULTIPLY {"""
    replace(pixels, marker, """    debug_assert!(pixels.len().is_multiple_of(4));
    if !pixels.len().is_multiple_of(4) {
        return scorch_scalar_transform::<MULTIPLY, SWAP_RB, CLEAR_ALPHA>(pixels);
    }
    use ignite_render::convert::{transform, Transform};
    match (MULTIPLY, SWAP_RB, CLEAR_ALPHA) {
        (0, _, true) => transform(pixels, Transform::Opaque { swap: SWAP_RB },
            scorch_scalar_transform::<0, SWAP_RB, true>),
        (0, true, false) => rgba8_byte_swap_colors_inplace(pixels),
        (0, false, false) => {},
        (1, true, false) => rgba8_byte_swap_and_premultiply_inplace(pixels),
        (1, false, false) => { rgba8_premultiply_inplace(pixels); },
        _ => scorch_scalar_transform::<MULTIPLY, SWAP_RB, CLEAR_ALPHA>(pixels),
    }
}

fn scorch_scalar_transform<const MULTIPLY: u8, const SWAP_RB: bool, const CLEAR_ALPHA: bool>(
    pixels: &mut [u8],
) {
""" + marker)
    marker = "pub fn rgba8_byte_swap_colors_inplace(pixels: &mut [u8]) {"
    replace(pixels, marker, marker + """
    ignite_render::convert::swap_red_blue(pixels, scorch_scalar_swap)
}

fn scorch_scalar_swap(pixels: &mut [u8]) {""")
    marker = "    let filter = match quality {"
    replace(pixels, marker, """    if quality == FilterQuality::None &&
        size.width.checked_mul(2) == Some(required_size.width) &&
        size.height.checked_mul(2) == Some(required_size.height)
    {
        if let Some(scaled) = ignite_render::convert::double_rgba(pixels, size.width, size.height) {
            return Some(scaled);
        }
    }
""" + marker)
    # Keep full-frame invalidation for canvas, video and external images.
    painter = paint / "painter.rs"
    shutil.copyfile(ROOT / "engine/ignite_texture.rs", paint / "ignite_texture.rs")
    replace(paint / "lib.rs", "mod painter;", "mod painter;\nmod ignite_texture;")
    replace(painter, "animation_image_cache: FxHashMap<ImageKey, Arc<Vec<u8>>>",
            "animation_image_cache: FxHashMap<ImageKey, crate::ignite_texture::AnimatedTexture>")
    replace(painter, "        is_animated_image: bool,\n    ) -> ImageData {",
            "        is_animated_image: bool,\n        desc: webrender_api::ImageDescriptor,\n    ) -> ImageData {")
    replace(painter, "                            is_animated_image,\n                        ),",
            "                            is_animated_image,\n                            description,\n                        ),")
    replace(painter, "self.animation_image_cache.insert(key, Arc::clone(&data));",
            """self.animation_image_cache.insert(key,
                        crate::ignite_texture::AnimatedTexture::new(Arc::clone(&data), desc));""")
    marker = "                    txn.update_image(key, desc, data.into(), &DirtyRect::All)"
    replace(painter, marker, """                    if let Some(entry) = self.animation_image_cache.get_mut(&key) {
                        entry.invalidate();
                    }
""" + marker)
    replace(painter, "self.animation_image_cache.get(&image_key)", "self.animation_image_cache.get_mut(&image_key)")
    replace(painter, """                    txn.update_image(
                        image_key,
                        desc,
                        ImageData::new_shared(image.clone()),
                        &DirtyRect::All,
                    );""", """                    if let Some(dirty) = image.update(desc) {
                        txn.update_image(image_key, desc, ImageData::new_shared(image.bytes.clone()), &dirty);
                    }""")
    # Avoid empty transactions when all animation frames were unchanged.
    # Always preserve pending canvas work and screenshot notifications.
    marker = """        let mut txn = Transaction::new();
        for update in updates {
            match update {"""
    replace(painter, marker, """        let mut has_updates = false;
        let mut txn = Transaction::new();
        for update in updates {
            match update {""")
    replace(painter, """                    }
                },
            }
        }

        if self.frame_delayer.needs_new_frame() {""", """                    } else {
                        continue;
                    }
                },
            }
            has_updates = true;
        }

        if !has_updates && !self.frame_delayer.needs_new_frame() {
            return;
        }
        if self.frame_delayer.needs_new_frame() {""")
    # Hidden roots are absent from the root display list. Servo rebuilds it
    # (including all offsets) when a webview is shown or its viewport resizes.
    marker = "            for details in webview_renderer.pipelines.values() {\n                for node in details.scroll_tree.nodes.iter() {"
    replace(painter, marker, """            if !ignite_render::reference() && (webview_renderer.hidden() || webview_renderer.rect.is_empty()) {
                continue;
            }
""" + marker)
    marker = "            if webview_renderer.hidden() {\n                continue;\n            }"
    replace(painter, marker, """            if webview_renderer.hidden() || (!ignite_render::reference() && webview_renderer.rect.is_empty()) {
                continue;
            }""")
    # Leave physical vsync and non-animation timers entirely alone.
    timer = paint / "refresh_driver.rs"
    marker = "        self.queue_timer(FRAME_DURATION, new_start_frame_callback);"
    replace(timer, marker, """        static CLOCK: std::sync::OnceLock<Option<std::time::Instant>> = std::sync::OnceLock::new();
        let clock = CLOCK.get_or_init(|| {
            let enabled = std::env::var_os("SCORCH_EXPERIMENTAL_PACING").is_some_and(|v| v == "1");
            let paced = enabled && !ignite_render::reference();
            if std::env::var_os("SCORCH_BENCH_RENDER").is_some() {
                let mode = if paced { "paced" } else { "default" };
                eprintln!("Scorch software timer: {mode}");
            }
            paced.then(std::time::Instant::now)
        });
        let delay = clock.as_ref().map_or(FRAME_DURATION, |epoch| {
            ignite_render::pacing::next_delay(epoch.elapsed(), FRAME_DURATION)
        });
        self.queue_timer(delay, new_start_frame_callback);""")


def integrate_resources(checkout, replace):
    net = checkout / "components/net"
    wire_crates(checkout, net, "servo-net",
                ["ignite-graph", "ignite-predict", "ignite-cache", "ignite-memory", "scorch-shields"], replace)
    replace(net / "lib.rs", "pub mod resource_thread;", "pub mod resource_thread;\npub mod ignite_runtime;")
    shutil.copyfile(ROOT / "engine/ignite_runtime.rs", net / "ignite_runtime.rs")
    loader = net / "http_loader.rs"
    marker = "    // Step 2. Let response and internalResponse be null."
    replace(loader, marker, """    if crate::ignite_runtime::blocked(request) {
        return Response::network_error(NetworkError::ResourceLoadError(
            "Blocked by Ignite Guard".to_owned(),
        ));
    }

""" + marker)
    cache = net / "http_cache.rs"
    # Only unsafe successful methods need the key again for related-URL invalidation.
    replace(loader, ".get_or_guard(request_key.clone())", ".get_or_guard(request_key)")
    replace(loader, ".invalidate_related_urls(http_request, &forward_response, &request_key)",
            ".invalidate_related_urls(http_request, &forward_response, &CacheKey::new(http_request))")
    replace(cache, "pub struct CacheKey {\n    url: ServoUrl,",
            "pub struct CacheKey {\n    url: ServoUrl,\n    partition: net_traits::request::NetworkPartitionKey,")
    replace(cache, """        CacheKey {
            url: request.current_url(),
        }""", """        CacheKey {
            url: request.current_url(),
            partition: ignite_cache::Mode::current().partition(
                request.client.as_ref().and_then(|c| c.network_partition_key.as_ref())
            ),
        }""")
    replace(cache, "CacheKey { url }", "CacheKey { url, partition: None }")
    replace(cache, "let location_key = CacheKey::from_url(location_url);",
            "let location_key = CacheKey { url: location_url, partition: skip_key.partition.clone() };")
    replace(cache, "    entries: QuickCache,", """    entries: QuickCache,
    pub(crate) budget: Option<ignite_memory::Budget>,""")
    replace(cache, "        let (disk_cache, lifecycle) = DiskCache::new(assignment);",
            """        let budget = crate::ignite_runtime::memory_budget(assignment == HttpCacheAssignment::Private);
        let size: usize = budget.map_or(size, |limits| limits.entries.min(size));
        // Servo's persistent cache uses URL-only SQLite keys. Never fall through
        // to that store while partitioning or enforcing memory retention limits.
        let (disk_cache, lifecycle) = if ignite_cache::Mode::current().use_url_only_disk() && budget.is_none() {
            DiskCache::new(assignment)
        } else {
            (None, MemoryCacheLifecycle::empty())
        };""")
    replace(cache, "            entries: memory_cache,", "            entries: memory_cache,\n            budget,")
    replace(loader, "cache_guard.insert(http_request, forward_response);",
            "cache_guard.insert_with_budget(http_request, forward_response, context.state.http_cache.budget);")
    replace(cache, "guard.insert(request, response);", "guard.insert_with_budget(request, response, self.budget);")
    marker = "    pub fn insert(self, request: &Request, response: &Response) {"
    replace(cache, marker, marker + """
        self.insert_with_budget(request, response, None);
    }

    pub(crate) fn insert_with_budget(self, request: &Request, response: &Response,
                                    budget: Option<ignite_memory::Budget>) {
        let site = request.client.as_ref().and_then(|c| c.network_partition_key.as_ref());
        if !ignite_cache::Mode::current().allow_store(site.is_some()) {
            return;
        }
        let retain = budget.is_none_or(|limits| {
            let length = response.headers.get(header::CONTENT_LENGTH)
                .and_then(|h| h.to_str().ok()).and_then(|s| s.parse::<u64>().ok());
            limits.admits(length, response.headers.contains_key(header::CONTENT_ENCODING))
        });""")
    # Do matching-resource replacement *before* declining the new response so
    # an older matching 200 does not survive a fresh oversized 200.
    replace(cache, "                cached_resources.push(entry_resource);", """                if !retain {
                    return;
                }
                if let Some(limits) = budget {
                    while cached_resources.len() >= limits.variants {
                        let Some(index) = limits.victim(cached_resources.iter().map(|r| r.is_done())) else {
                            return;
                        };
                        cached_resources.remove(index);
                    }
                }
                cached_resources.push(entry_resource);""")
    replace(cache, "                if placeholder_guard\n                    .insert(",
            "                if !retain { return; }\n                if placeholder_guard\n                    .insert(")


def integrate_tabs(checkout, replace):
    shell = checkout / "ports/servoshell"
    # The last TextureHandle owns the GPU resource. Notify the GUI when a tab
    # disappears so the map does not retain one texture for every closed tab.
    window = shell / "window.rs"
    replace(window, "        self.platform_window\n            .dismiss_embedder_controls_for_webview(webview_id);",
            """        self.pending_favicon_loads.borrow_mut().push(webview_id);
        self.platform_window
            .dismiss_embedder_controls_for_webview(webview_id);""")
    replace(window, """        self.webviews()
            .iter()
            .position(|webview| webview.0 == active_id)""", """        self.webview_collection.borrow().creation_order
            .iter()
            .position(|id| *id == active_id)""")
    gui = shell / "desktop/gui.rs"
    replace(gui, """    for id in window.take_pending_favicon_loads() {
        let Some(webview) = window.webview_by_id(id) else {
            continue;""", """    let mut pending = window.take_pending_favicon_loads();
    if pending.len() > 1 {
        pending.sort_unstable();
        pending.dedup();
    }
    for id in pending {
        let Some(webview) = window.webview_by_id(id) else {
            texture_cache.remove(&id);
            continue;""")


def integrate(checkout, replace):
    integrate_documents(checkout, replace)
    integrate_image_buffers(checkout, replace)
    integrate_render(checkout, replace)
    integrate_frame_updates(checkout, replace)
    integrate_resources(checkout, replace)
    integrate_tabs(checkout, replace)
