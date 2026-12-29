// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Context, Result};
use clap::Parser;
use scorch_bench::{
    digest, local_get, markers, merge, process_memory, report, verify_flow, Browser, Env, Fixture,
    SITES,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const MODES: [&str; 10] = [
    "servo",
    "reference",
    "flow",
    "graph",
    "cache",
    "default",
    "immediate",
    "combined",
    "baseline",
    "baseCombined",
];
const LIVE: [&str; 6] = [
    "servo",
    "default",
    "immediate",
    "combined",
    "baseline",
    "baseCombined",
];

// Measure callback intervals while scrolling a fixed distance on the local
// fixture. Leave network requests and the earlier RSS snapshots untouched.
const SCROLL: &str = r##"
window.scorchScroll = null;
const strip = document.createElement('div');
for (let i = 0; i < 64; i++) {
    const row = document.createElement('div');
    row.style.cssText = 'height:64px;padding:16px;background:' + (i % 2 ? '#efdca1' : '#cceeff');
    row.textContent = 'Atlas row ' + i;
    strip.appendChild(row);
}
document.body.appendChild(strip);
window.scrollTo(0, 0);
const intervals = [];
let previous, step = 0, target = 0;
function tick(now) {
    if (Math.abs(window.scrollY - target) > 1 || !Number.isFinite(window.scrollY)) {
        window.scorchScroll = {error: 'offset'};
        return;
    }
    if (step > 0) intervals.push(now - previous);
    if (step === 48) {
        window.scorchScroll = {intervals};
        return;
    }
    previous = now;
    step++;
    target = 64 * Math.min(step, 48 - step);
    window.scrollTo(0, target);
    requestAnimationFrame(tick);
}
requestAnimationFrame(() => requestAnimationFrame(tick));
return true;
"##;

fn scroll_metrics(row: &Value) -> Result<Value> {
    let mut times: Vec<f64> = serde_json::from_value(row["intervals"].clone())?;
    ensure!(
        times.len() == 48 && times.iter().all(|t| t.is_finite() && *t > 0.0),
        "Incorrect scroll intervals"
    );
    times.sort_by(f64::total_cmp);
    let median = (times[23] + times[24]) / 2.0;
    // Nearest rank, ceil(0.95 * 48) = 46.
    Ok(json!({"scrollMedianMs": median, "scrollP95Ms": times[45]}))
}

const SCRIPT: &str = r##"if (!window.scorchSettled) return null;
if (document.readyState !== 'complete' || !document.body) return null;
const paint = performance.getEntriesByType('paint');
const nav = performance.getEntriesByType('navigation')[0];
const at = name => paint.find(e => e.name === name)?.startTime ?? null;
const images = Array.from(document.images);
const box = document.querySelector('figure')?.getBoundingClientRect();
return {origin: location.origin, title: document.title,
  text: document.body.innerText.length, images: images.length,
  decoded: images.filter(i => i.complete && i.naturalWidth > 0).length,
  broken: images.filter(i => i.complete && i.currentSrc && !i.naturalWidth).length,
  swatches: images.filter(i => i.naturalWidth === 32 && i.naturalHeight === 32).length,
  figureWidth: box?.width ?? null,
  firstPaintMs: at('first-paint'), fcpMs: at('first-contentful-paint'),
  firstByteMs: nav?.responseStart || null,
  responseMs: nav?.responseStart && nav.responseEnd > nav.responseStart
    ? nav.responseEnd - nav.responseStart : null,
  afterResponseMs: nav?.responseEnd && nav.domInteractive > nav.responseEnd
    ? nav.domInteractive - nav.responseEnd : null,
  loadMs: nav?.loadEventEnd || null};
"##;
fn features(m: &str) -> &'static [&'static str] {
    match m {
        "servo" | "reference" | "default" | "immediate" | "baseline" => &[],
        "flow" => &["FLOW"],
        "graph" => &["FLOW", "GRAPH"],
        "cache" => &["CACHE"],
        "combined" | "baseCombined" => &["FLOW", "GRAPH", "CACHE"],
        _ => unreachable!(),
    }
}

fn environment(m: &str) -> Env {
    let mut env = Env::from([("LIBGL_ALWAYS_SOFTWARE".into(), "1".into())]);
    if m != "servo" {
        let painter = match m {
            "default" | "immediate" | "combined" | "baseline" | "baseCombined" => "optimized",
            _ => "reference",
        };
        if m == "immediate" {
            env.insert("SCORCH_BENCH_IMMEDIATE".into(), "1".into());
        }
        env.insert("SCORCH_BENCH_RENDER".into(), painter.into());
        env.insert("SCORCH_BENCH_POLICIES".into(), "1".into());
        env.insert("SCORCH_BENCH_FLOW".into(), "1".into());
        for k in features(m) {
            env.insert(format!("SCORCH_EXPERIMENTAL_{k}"), "1".into());
        }
    }
    env
}

fn expected_upload(mode: &str) -> &'static str {
    match mode {
        "immediate" => "immediate",
        _ => "pbo",
    }
}

fn proof(m: &str, log: &str) -> Result<Value> {
    let env = environment(m);
    let render = env.get("SCORCH_BENCH_RENDER").map(String::as_str);
    ensure!(
        markers(log, "Scorch Render benchmark: ").collect::<BTreeSet<_>>()
            == render.into_iter().collect(),
        "Unexpected Render path"
    );
    let mut out = verify_flow(
        if features(m).contains(&"FLOW") {
            "ignite-flow"
        } else {
            "stock-flow"
        },
        log,
    )?;
    out["render"] = json!(render.unwrap_or("stock"));
    if matches!(m, "default" | "immediate") {
        let expected = expected_upload(m);
        let actual = markers(log, "ScorchUpload ").collect::<BTreeSet<_>>();
        let verified = actual == BTreeSet::from([expected]);
        ensure!(verified, "Unexpected texture upload policy");
        let draw = markers(log, "ScorchDraw ").collect::<BTreeSet<_>>();
        ensure!(draw == BTreeSet::from(["clear"]), "Expected direct clears");
        out["draw"] = json!("clear");
        out["upload"] = json!(expected);
    }
    for (k, msg) in [
        ("GRAPH", "Scorch Graph: ranked resource"),
        ("CACHE", "Scorch Cache: partitioned key"),
    ] {
        ensure!(
            log.contains(msg) == features(m).contains(&k),
            "Unexpected {k} path"
        );
        out[k] = json!(log.contains(msg));
    }
    Ok(out)
}

fn ticks(stat: &str) -> Result<u64> {
    let mut fields = stat
        .rsplit_once(')')
        .context("Missing comm")?
        .1
        .split_whitespace();
    let user = fields.nth(11).context("Missing utime")?.parse::<u64>()?;
    Ok(user + fields.next().context("Missing stime")?.parse::<u64>()?)
}

fn verify(row: &mut Value, origin: &str, local: bool) -> Result<()> {
    ensure!(
        row["origin"] == origin
            && row["title"].as_str().is_some_and(|s| !s.trim().is_empty())
            && row["text"].as_u64().unwrap_or(0) >= 50,
        "Missing document or unexpected origin"
    );
    if local {
        ensure!(
            row["title"] == "Colour atlas"
                && row["swatches"] == 16
                && row["images"] == 16
                && row["figureWidth"].as_f64() == Some(203.0)
                && row["broken"] == 0,
            "Incorrect fixture images or geometry"
        );
    }
    for k in ["firstPaintMs", "fcpMs", "loadMs"] {
        if !row[k].as_f64().is_some_and(|n| n > 0.0) {
            row[k] = Value::Null;
        }
    }
    ensure!(
        !local || (!row["firstPaintMs"].is_null() && !row["fcpMs"].is_null()),
        "Missing fixture paint timing"
    );
    Ok(())
}

struct Case<'a> {
    site: &'a str,
    origin: &'a str,
    dir: &'a Path,
    hz: f64,
}
impl Case<'_> {
    fn settled(browser: &Browser, origin: &str, local: bool) -> Result<Value> {
        browser.execute(
            "window.scorchSettled=false; requestAnimationFrame(()=>requestAnimationFrame(()=>window.scorchSettled=true)); return true;",
            json!([]),
        )?;
        let mut row = browser.wait(SCRIPT, 12)?;
        verify(&mut row, origin, local)?;
        Ok(row)
    }

    // Run only after the measured first and repeat visits. Extra tabs
    // must never change a timing, screenshot or cache request count.
    fn tab_metrics(&self, browser: &Browser, row: &mut Value) -> Result<()> {
        ensure!(browser.tab_count()? == 1, "Unexpected initial tab count");
        for n in 2..=10 {
            browser.open_tab()?;
            browser.navigate(&format!("{}/atlas?visit=tab{n}", self.origin), 10)?;
            Self::settled(browser, self.origin, true)?;
            ensure!(browser.tab_count()? == n, "Incorrect tab count");
            if n == 3 || n == 10 {
                let key = if n == 3 {
                    "threeTabRssMiB"
                } else {
                    "tenTabRssMiB"
                };
                let rss = process_memory(browser.pid())["VmRSS"]
                    .as_f64()
                    .context("Missing tab RSS")?;
                row[key] = json!(rss / 1024.0);
            }
        }
        browser.execute(SCROLL, json!([]))?;
        let sample = browser.wait("return window.scorchScroll;", 8)?;
        merge(row, scroll_metrics(&sample)?);
        row["scrollIntervalsMs"] = sample["intervals"].clone();
        Ok(())
    }

    fn visit(&self, binary: &Path, m: &str, trial: i32) -> Result<Vec<Value>> {
        let browser = Browser::open(binary, binary.parent().unwrap(), environment(m), None)?;
        let initial_rss = process_memory(browser.pid())["VmRSS"]
            .as_f64()
            .context("Missing initial RSS")?
            / 1024.0;
        let site = self.site;
        let local = site == "atlas";
        let mut rows = vec![];
        let cpu = || {
            ticks(&fs::read_to_string(format!(
                "/proc/{}/stat",
                browser.pid()
            ))?)
        };
        let assets = || -> Result<i64> {
            Ok(local_get(&format!("{}/asset-count", self.origin))?
                .trim()
                .parse()?)
        };
        for state in states(site) {
            let url = if local {
                format!("{}/atlas?visit={state}", self.origin)
            } else {
                format!("{}/", self.origin)
            };
            let count = if local { assets()? } else { 0 };
            let start = cpu()?;
            let ms = browser.navigate(&url, 60)?;
            let cost = (cpu()? - start) as f64 * 1000.0 / self.hz;
            let memory = process_memory(browser.pid());
            let rss = memory["VmRSS"].as_f64().context("Missing RSS")? / 1024.0;
            let peak = memory["VmHWM"].as_f64().context("Missing peak RSS")? / 1024.0;
            let mut row = Self::settled(&browser, self.origin, local)?;
            let name = format!("{site}-{trial}-{m}-{state}.png");
            let (hash, size) = browser.capture(&self.dir.join(&name))?;
            if local {
                row["assetRequests"] = json!(assets()? - count);
            }
            let title = row.as_object_mut().unwrap().remove("title").unwrap();
            row["titleHash"] = json!(digest(title.as_str().unwrap().as_bytes()));
            merge(
                &mut row,
                json!({"navigationMs":ms,"cpuMs":cost,"rssMiB":rss,"screenshot":name,"pixels":hash,
                "size":size,"site":site,"trial":trial,"state":state,"mode":m,"startupMs":(state=="first").then_some(browser.startup)}),
            );
            row["peakRssMiB"] = json!(peak);
            if state == "first" {
                row["initialRssMiB"] = json!(initial_rss);
            }
            rows.push(row);
        }
        if local && LIVE.contains(&m) {
            let repeat = rows.last_mut().context("Missing repeat visit")?;
            if self.tab_metrics(&browser, repeat).is_err() {
                println!("::warning::Incomplete tab or scroll measurements for {m} round {trial}");
            }
        }
        let evidence = proof(m, &browser.finish()?)?;
        for r in &mut rows {
            r["processProof"] = evidence.clone();
        }
        Ok(rows)
    }
}

fn states(site: &str) -> Vec<&'static str> {
    if site == "atlas" {
        vec!["first", "repeat"]
    } else {
        vec!["first"]
    }
}
fn order<'a>(modes: &[&'a str], index: i32) -> Vec<&'a str> {
    let mut v = modes.to_vec();
    if index >= 0 {
        if (index as usize / modes.len()) % 2 == 1 {
            v.reverse();
        }
        v.rotate_left(index as usize % modes.len());
    }
    v
}

#[derive(Parser)]
struct Args {
    #[arg(long)]
    servo: PathBuf,
    #[arg(long)]
    scorch: PathBuf,
    #[arg(long)]
    baseline: Option<PathBuf>,
    #[arg(long)]
    fixture: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    live: bool,
}

fn benchmark(
    a: &Args,
    local: &str,
    mut visit: impl FnMut(&Case<'_>, &Path, &str, i32) -> Result<Vec<Value>>,
) -> Result<()> {
    let dir = &a.output;
    fs::create_dir_all(dir)?;
    let stock = digest(&fs::read(&a.servo)?);
    let current = digest(&fs::read(&a.scorch)?);
    let mut sha = json!({"servo":stock, "scorch":current});
    ensure!(
        sha["servo"] != sha["scorch"],
        "Need distinct browser binaries"
    );
    if let Some(path) = &a.baseline {
        sha["baseline"] = json!(digest(&fs::read(path)?));
    }
    let hz = String::from_utf8(Command::new("getconf").arg("CLK_TCK").output()?.stdout)?
        .trim()
        .parse::<u64>()?;
    ensure!(hz > 0, "Invalid clock ticks");
    let mut manifest = json!({"revision":include_str!("../../../engine/servo-revision.txt").trim(),"sha256":sha,
        "commit":std::env::var("GITHUB_SHA").ok(),"machine":std::env::consts::ARCH,"runnerImage":std::env::var("ImageVersion").ok(),
        "cpuCount":std::thread::available_parallelism()?.get(),"clockTicksPerSecond":hz,"live":a.live,"softwareGL":true,"warmups":[]});
    let mut local_modes = &MODES[..];
    let mut live_modes = &LIVE[..];
    if a.baseline.is_none() {
        local_modes = &MODES[..MODES.len() - 2];
        live_modes = &LIVE[..LIVE.len() - 2];
    } else {
        manifest["baselineCommit"] = json!(std::env::var("SCORCH_BASELINE_SHA").ok());
    }
    for &mode in local_modes {
        manifest["features"][mode] = json!(features(mode));
    }
    // Rotate both directions so each upload policy goes first equally often.
    let rounds = 2 * local_modes.len() as i32;
    let mut cases = vec![("atlas", local, local_modes, rounds)];
    if a.live {
        for url in SITES {
            let origin = url.trim_end_matches('/');
            let rounds = 2 * live_modes.len() as i32;
            let site = origin.trim_start_matches("https://");
            cases.push((site, origin, live_modes, rounds));
        }
    }
    let (mut groups, mut rows, mut errors) = (vec![], Vec::<Value>::new(), vec![]);
    for (site, origin, modes, rounds) in cases {
        let case = Case {
            site,
            origin,
            dir,
            hz: hz as f64,
        };
        for i in -1..rounds {
            for mode in order(modes, i) {
                let bin = match mode {
                    "servo" => &a.servo,
                    "baseline" | "baseCombined" => {
                        a.baseline.as_ref().context("Missing baseline")?
                    }
                    _ => &a.scorch,
                };
                match visit(&case, bin, mode, i) {
                    Ok(batch) => {
                        println!("{site} {i} {mode} {}", batch[0]["navigationMs"]);
                        if i < 0 {
                            manifest["warmups"].as_array_mut().unwrap().extend(batch);
                        } else {
                            rows.extend(batch);
                        }
                    }
                    Err(e) => {
                        // Only emit fixed diagnostics. Remote text and error bodies stay private.
                        let msg = e.to_string();
                        let reason = if [
                            "Missing ",
                            "Incorrect ",
                            "Unexpected ",
                            "Browser failed",
                            "Requested ",
                        ]
                        .iter()
                        .any(|prefix| msg.starts_with(*prefix))
                        {
                            msg.chars().take(120).collect::<String>()
                        } else {
                            "Browser visit failed".into()
                        };
                        let item = json!({"site":site,"mode":mode,"trial":i,"reason":reason});
                        println!("::warning::{site} {i} {mode} {reason}");
                        if i < 0 {
                            manifest["warmups"].as_array_mut().unwrap().push(item);
                        } else {
                            errors.push(item);
                        }
                    }
                }
                report::checkpoint(dir, &groups, &rows, &errors, &manifest)?;
            }
            if i >= 1 && !rows.iter().any(|r| r["site"] == site) {
                break;
            }
        }
        for state in states(site) {
            let g = report::summarize(&rows, site, state, modes, rounds)?;
            if g["missing"] != json!([]) {
                println!("::warning::Missing visits for {site} {state}");
            }
            for (label, pair) in g["comparisons"].as_object().unwrap() {
                if pair["incompatible"] != json!([]) {
                    println!("::warning::Incompatible visits for {site} {state} {label}");
                }
                for (k, v) in pair["metrics"].as_object().unwrap() {
                    if v["warning"] == true {
                        println!(
                            "::warning::Review {site} {state} {label} {k} +{:.1}% across {} pairs",
                            100.0 * (v["ratio"].as_f64().unwrap() - 1.0),
                            v["n"]
                        );
                    }
                }
            }
            groups.push(g);
        }
        report::publish(dir, &groups, &rows, &errors, &manifest)?;
        ensure!(
            groups.iter().all(|g| g["problems"] == json!([])),
            "Fixture validation failed. Inspect errors.json and screenshots."
        );
    }
    Ok(())
}

// The instrumented processes run only after every scored visit. Record stage
// totals per fresh process. Durations include nested work and may overlap.
const STAGES: &[&str] = &[
    "image.decode",
    "image.static",
    "reuse.rgb",
    "image.convert",
    "image.frame",
    "image.alpha",
    "image.resize",
    "svg.parse",
    "svg.raster",
    "svg.surface",
    "svg.classify",
    "native.svgFill",
    "texture.svgOpaque",
    "paint.prepare",
    "paint.current",
    "paint.screenshots",
    "paint.clear",
    "layout.reflow",
    "paint.update",
    "paint.render",
    "paint.coalesced",
    "native.glyph",
    "texture.submit",
    "texture.raw",
    "texture.replace",
    "copy.surface",
    "copy.rect",
    "copy.crop",
    "copy.append",
    "copy.shared",
    "copy.ipc",
    "copy.readback",
    "reuse.arc",
    "alloc.rgba",
    "alloc.svg",
    "alloc.grow",
    "native.rect",
];

// Keep these separate so older builds still report comparable copy totals.
const PIPELINE: &[&str] = &[
    "png.inflateAttempt",
    "png.rows",
    "native.png",
    "native.pngIndexed",
    "native.pngRgb",
    "png.indexRead",
    "png.fallback",
    "png.limit",
    "png.format",
    "png.interlaced",
    "svg.hasBlur",
    "svg.hasShadow",
    "svg.hasNoise",
    "svg.hasMorphology",
    "svg.hasColor",
    "svg.hasBlend",
    "svg.hasImage",
    "svg.hasLighting",
    "svg.hasKernel",
    "svg.hasOther",
    "input.queue",
    "input.reuse",
    "input.copy",
    "image.png",
    "image.jpeg",
    "image.webp",
    "image.gif",
    "image.bmp",
    "image.ico",
    "image.other",
    "image.read",
    "image.rgbRead",
    "svg.queue",
    "svg.filtered",
    "svg.masked",
    "svg.embedded",
    "svg.complex",
    "svg.text",
    "svg.paths",
    "svg.hit",
    "svg.join",
    "svg.cancel",
    "layout.skip",
    "layout.query",
    "layout.render",
    "layout.scroll",
    "layout.style",
    "layout.boxes",
    "layout.partial",
    "layout.retry",
    "layout.full",
    "layout.stack",
    "layout.display",
];

fn stage_totals(log: &str) -> Result<Value> {
    // Only fixed names and numeric counters leave the process log.
    let names = STAGES.iter().chain(PIPELINE);
    let mut totals = vec![[0u64; 4]; STAGES.len() + PIPELINE.len()];
    let mut render_ns = Vec::new();
    let mut frames = Vec::new();
    let mut pending_bytes = 0u64;
    let mut updates = 0u64;
    for line in log.lines() {
        let Some(record) = line.strip_prefix("ScorchStage ") else {
            continue;
        };
        let mut fields = record.split_whitespace();
        let name = fields.next().context("Missing stage")?;
        let Some(i) = names.clone().position(|&s| s == name) else {
            continue;
        };
        let ns = fields.next().context("Missing duration")?.parse::<u64>()?;
        let bytes = fields
            .next()
            .context("Missing byte count")?
            .parse::<u64>()?;
        ensure!(fields.next().is_none(), "Invalid stage event");
        // Correlate submissions with the next observed render call. WebRender
        // queues asynchronously, so these are not GPU completion timestamps.
        match name {
            "texture.raw" | "texture.replace" => {
                pending_bytes = pending_bytes
                    .checked_add(bytes)
                    .context("Texture overflow")?;
            }
            "paint.update" => {
                updates = updates.checked_add(ns).context("Update overflow")?;
            }
            "paint.render" => {
                frames.push(
                    json!({"renderNs":ns, "updateNs":updates, "submittedBytes":pending_bytes}),
                );
                render_ns.push(ns);
                pending_bytes = 0;
                updates = 0;
            }
            _ => {}
        }
        let t = &mut totals[i];
        t[0] += 1;
        t[1] = t[1].checked_add(ns).context("Duration overflow")?;
        t[2] = t[2].max(ns);
        t[3] = t[3].checked_add(bytes).context("Byte count overflow")?;
    }
    let mut stages = json!({});
    let mut copies = 0u64;
    let mut allocations = 0u64;
    for (&name, [calls, total, max, bytes]) in names.zip(totals) {
        if calls == 0 {
            continue;
        }
        if name.starts_with("copy.") {
            copies = copies.checked_add(bytes).context("Copy count overflow")?;
        }
        if name.starts_with("alloc.")
            || matches!(
                name,
                "copy.crop" | "copy.shared" | "copy.ipc" | "copy.readback"
            )
        {
            allocations += calls;
        }
        stages[name] = json!({"calls":calls,"totalNs":total,"maxNs":max,"bytes":bytes});
    }
    Ok(json!({
        "stages": stages,
        "copiedBytes": copies,
        "bufferAllocationsOrGrowth": allocations,
        "renderNs": render_ns,
        "frames": frames,
        "pendingTextureBytes": pending_bytes,
    }))
}

// The painter emits one fixed-size record per phase. Keep driver calls
// separate from wall time, which also includes WebRender's own CPU work.
const GL_FIELDS: [&str; 18] = [
    "elapsedNs",
    "compileNs",
    "linkNs",
    "programNs",
    "transferNs",
    "drawNs",
    "syncNs",
    "otherNs",
    "compiles",
    "links",
    "draws",
    "maxDrawNs",
    "blitNs",
    "clearNs",
    "stateNs",
    "afterBindNs",
    "afterBindDraws",
    "binds",
];

// Only compiled-in shader families cross the log boundary. An untagged
// measurement retains the original GL record format and avoids state queries.
const FAMILIES: &[&str] = &[
    "brush_solid",
    "brush_image",
    "brush_blend",
    "brush_mix_blend",
    "brush_opacity",
    "brush_yuv_image",
    "cs_blur",
    "cs_svg_filter_node",
    "cs_clip_rectangle",
    "cs_scale",
    "cs_line_decoration",
    "cs_border_segment",
    "cs_border_solid",
    "ps_quad_mask",
    "ps_quad_textured",
    "ps_quad_repeat",
    "ps_quad_gradient",
    "ps_quad_box_shadow",
    "ps_text_run",
    "ps_split_composite",
    "ps_clear",
    "ps_copy",
    "composite",
    "other",
    "unknown",
];

fn draw_sample(kind: &str, record: &str) -> Result<Value> {
    let mut fields = record.split(':');
    let ns = fields.next().context("Missing draw time")?.parse::<u64>()?;
    let mut draw = json!({"kind":kind, "ns":ns});
    if let Some(family) = fields.next() {
        ensure!(FAMILIES.contains(&family), "Unknown shader family");
        let usage = fields.next().context("Missing shader use")?;
        ensure!(
            matches!(usage, "first" | "reuse" | "unknown")
                && (family == "unknown") == (usage == "unknown")
                && fields.next().is_none(),
            "Invalid shader use"
        );
        draw["family"] = json!(family);
        draw["usage"] = json!(usage);
    }
    Ok(draw)
}

// Only the tile comparison requests per-call GL timings and shader queries.
const CLEAR_PAIR: [&str; 2] = ["off", "clear"];
const TILE_PAIR: [&str; 2] = ["standard", "tall"];

fn gl_trace(log: &str) -> Result<Value> {
    let mut calls = Vec::new();
    for line in log.lines() {
        let Some(record) = line.strip_prefix("ScorchGL ") else {
            continue;
        };
        let mut parts = record.split_whitespace();
        let phase = parts.next().context("Missing GL phase")?;
        ensure!(matches!(phase, "render" | "update"), "Invalid GL phase");
        let mut row = json!({"phase":phase});
        for key in GL_FIELDS {
            let field = parts.next().context("Incomplete GL event")?;
            row[key] = json!(field.parse::<u64>()?);
        }
        let count = row["draws"].as_u64().unwrap().min(64) as usize;
        let mut draws = Vec::with_capacity(count);
        for part in parts {
            if let Some(counts) = part.strip_prefix("targets=") {
                ensure!(
                    phase == "render" && row["colorTargets"].is_null() && draws.is_empty(),
                    "Unexpected target record"
                );
                let (color, alpha) = counts.split_once(':').context("Missing alpha count")?;
                row["colorTargets"] = json!(color.parse::<u64>()?);
                row["alphaTargets"] = json!(alpha.parse::<u64>()?);
                continue;
            }
            let (kind, ns) = part.split_once('=').context("Malformed draw")?;
            ensure!(
                matches!(
                    kind,
                    "arrays" | "arraysInstanced" | "elements" | "elementsInstanced" | "other"
                ),
                "Unknown draw"
            );
            ensure!(draws.len() < count, "Excess draw records");
            draws.push(draw_sample(kind, ns)?);
        }
        ensure!(draws.len() == count, "Missing draw records");
        row["drawCalls"] = json!(draws);
        calls.push(row);
    }
    let peak = calls
        .iter()
        .filter(|row| row["phase"] == "render")
        .max_by_key(|row| row["elapsedNs"].as_u64())
        .context("Missing GL render trace")?;
    Ok(json!({"peak":peak,"phases":calls}))
}

fn program_counts(log: &str) -> Value {
    let mut counts = json!({
        "enabled":0, "loaded":0, "miss":0, "stored":0, "skipped":0, "rejected":0
    });
    for line in log.lines() {
        if let Some(key) = line.strip_prefix("ScorchProgram ") {
            if let Some(count) = counts.get_mut(key) {
                *count = json!(count.as_u64().unwrap() + 1);
            }
        }
    }
    counts
}

// Both live workloads are image-rich. A single-image response was served
// in place of the W3 page during an earlier run. Compare only complete
// documents with the same title and image count, without storing titles.
fn live_draw_document(page: &Value) -> Result<Value> {
    let title = page["title"].as_str().context("Missing title")?;
    let images = page["images"].as_u64().context("Missing image count")?;
    ensure!(
        images > 1 && page["decoded"] == images && page["broken"] == 0,
        "Incomplete live draw workload"
    );
    Ok(json!({"titleHash":digest(title.as_bytes()), "images":images}))
}

// Exercise the metadata and packed formats found on live sites using
// reproducible images. The 17th color forces a byte per palette index.
fn pipeline_png(color: png::ColorType, width: u32, height: u32) -> Result<String> {
    use base64::Engine;
    use png::ColorType::{Indexed, Rgb, Rgba};

    let mut raw = Vec::new();
    for y in 0..height {
        for x in 0..width {
            match color {
                Indexed => raw.push(((x / 7 + y / 3) % 17) as u8),
                Rgb => raw.extend_from_slice(&[x as u8, y as u8, 123]),
                Rgba => {
                    let pixel = [x as u8, y as u8, (x / 8) as u8, (x + y) as u8];
                    raw.extend_from_slice(&pixel);
                }
                _ => unreachable!(),
            }
        }
    }
    let mut encoded = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut encoded, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.add_text_chunk("Title".into(), "Scorch fixture".into())?;
        if color == Indexed {
            let palette: Vec<u8> = (0..51).map(|i| (i * 73) as u8).collect();
            encoder.set_palette(palette);
            encoder.set_trns(vec![0, 63, 128, 254]);
        }
        let mut writer = encoder.write_header()?;
        writer.write_chunk(png::chunk::tIME, &[7, 234, 1, 1, 0, 0, 0])?;
        writer.write_image_data(&raw)?;
        writer.finish()?;
    }
    let body = base64::engine::general_purpose::STANDARD.encode(encoded);
    Ok(format!("data:image/png;base64,{body}"))
}

fn png_counts(stages: &Value) -> [u64; 4] {
    [
        "image.png",
        "native.png",
        "native.pngIndexed",
        "native.pngRgb",
    ]
    .map(|key| stages[key]["calls"].as_u64().unwrap_or(0))
}

fn diagnostic_visit(
    binary: &Path,
    origin: &str,
    site: &str,
    mode: &str,
    programs: Option<&Path>,
) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let log = dir.path().join("stages.log");
    let tile_probe = TILE_PAIR.contains(&mode);
    let draw_policy = CLEAR_PAIR.contains(&mode) || tile_probe;
    let profile_gl = matches!(mode, "gl" | "shaders") || tile_probe;
    let repeat_visit = profile_gl || draw_policy;
    let mut env = environment(if repeat_visit { "default" } else { mode });
    let policy = if mode == "standard" { "off" } else { mode };
    // Exercise the actual default. The log must still prove it selected clear.
    if draw_policy && mode != "clear" {
        env.insert("SCORCH_EXPERIMENTAL_DRAW".into(), policy.into());
    }
    if profile_gl {
        env.insert("SCORCH_BENCH_GL".into(), "1".into());
        if mode == "shaders" || tile_probe {
            env.insert("SCORCH_BENCH_SHADERS".into(), "1".into());
        }
        if let Some(path) = programs {
            env.insert(
                "SCORCH_PROGRAM_CACHE_DIR".into(),
                path.to_str().context("Non-UTF8 cache path")?.into(),
            );
        }
    }
    env.insert("SCORCH_BENCH_STAGES".into(), "1".into());
    let launch = std::time::Instant::now();
    let browser = Browser::open(binary, binary.parent().unwrap(), env, Some(&log))?;
    let start = usize::try_from(fs::metadata(&log)?.len())?;
    let url = match site {
        "atlas" => format!("{origin}/atlas?visit=profile"),
        "rgb" => format!("{origin}/rgb"),
        "pipeline" => format!("{origin}/pipeline"),
        _ => format!("{origin}/"),
    };
    let nav = browser.navigate(&url, 60)?;
    if site == "pipeline" {
        let urls = [
            pipeline_png(png::ColorType::Rgba, 513, 257)?,
            pipeline_png(png::ColorType::Indexed, 241, 73)?,
            pipeline_png(png::ColorType::Rgb, 247, 73)?,
        ];
        browser.execute(
            "['rows','palette','rgb'].forEach((id,i)=>document.getElementById(id).src=arguments[i]); return true;",
            json!(urls),
        )?;
        browser.wait(
            "return Array.from(document.images).every(i => i.complete && i.naturalWidth > 0);",
            12,
        )?;
    }
    let page = Case::settled(&browser, origin, site == "atlas")?;
    let settled_ms = launch.elapsed().as_secs_f64() * 1000.0;
    let live_draw = draw_policy && !matches!(site, "rgb" | "atlas");
    let end = usize::try_from(fs::metadata(&log)?.len())?;
    let bytes = fs::read(&log)?;
    let trace = bytes.get(start..end).context("Incomplete trace")?;
    let trace = String::from_utf8_lossy(trace);
    let mut totals = stage_totals(&trace)?;
    if repeat_visit {
        totals["startupMs"] = json!(browser.startup);
        totals["launchToSettledMs"] = json!(settled_ms);
    }
    if draw_policy {
        let log = String::from_utf8_lossy(&bytes[..end]);
        let active: BTreeSet<_> = markers(&log, "ScorchDraw ").collect();
        ensure!(active == BTreeSet::from([policy]), "Wrong draw policy");
        ensure!(
            !log.lines().any(|line| line.starts_with("ScorchProgram ")),
            "Unexpected program cache"
        );
        let memory = process_memory(browser.pid());
        let rss = memory["VmRSS"].as_f64().context("Missing draw RSS")?;
        totals["rssMiB"] = json!(rss / 1024.0);
        totals["render"] = render_metrics(&totals)?;
        if live_draw {
            totals["drawDocument"] = live_draw_document(&page)?;
        }
        if !profile_gl {
            ensure!(!log.contains("ScorchGL "), "Unexpected GL timing");
        }
    }
    if profile_gl {
        totals["gl"] = gl_trace(&trace)?;
        if tile_probe {
            totals["tiles"] = tile_costs(&totals["gl"]["peak"])?;
        }
        totals["programs"] = program_counts(&String::from_utf8_lossy(&bytes[..end]));
        totals["navigationPrograms"] = program_counts(&trace);
    }
    // Mode selection happens before navigation. Retain only a fixed label.
    let startup = String::from_utf8_lossy(&bytes[..start]);
    totals["upload"] = json!(startup.lines().find_map(|line| match line {
        "ScorchUpload immediate" => Some("immediate"),
        "ScorchUpload pbo" => Some("pbo"),
        _ => None,
    }));
    ensure!(
        !totals["stages"]["layout.reflow"].is_null(),
        "Missing layout trace"
    );
    if site == "pipeline" {
        ensure!(
            page["title"] == "Image pipeline" && page["decoded"] == 4 && page["broken"] == 0,
            "Incomplete image pipeline fixture"
        );
        let (hash, size) = browser.capture(&dir.path().join("pipeline.png"))?;
        totals["pixels"] = json!(hash);
        totals["size"] = json!(size);
    } else if site == "rgb" {
        ensure!(
            page["title"] == "RGB surface" && page["decoded"] == 1 && page["broken"] == 0,
            "Incomplete RGB fixture"
        );
        let (hash, size) = browser.capture(&dir.path().join("rgb.png"))?;
        totals["pixels"] = json!(hash);
        totals["size"] = json!(size);
    } else if site == "atlas" {
        ensure!(
            !totals["stages"]["svg.parse"].is_null(),
            "Missing Atlas SVG trace"
        );
        if repeat_visit {
            let (hash, size) = browser.capture(&dir.path().join("atlas.png"))?;
            totals["pixels"] = json!(hash);
            totals["size"] = json!(size);
        }
    }
    if repeat_visit {
        // Reload in this exact process and context. Exclude setup, the first
        // navigation and any screenshot work from the repeat trace.
        let offset = usize::try_from(fs::metadata(&log)?.len())?;
        let repeat_start = std::time::Instant::now();
        browser.navigate(&url, 60)?;
        let page = Case::settled(&browser, origin, site == "atlas")?;
        let repeat_ms = repeat_start.elapsed().as_secs_f64() * 1000.0;
        let data = fs::read(&log)?;
        let repeat = data.get(offset..).context("Missing repeat trace")?;
        let repeat = String::from_utf8_lossy(repeat);
        if profile_gl {
            totals["repeatGl"] = gl_trace(&repeat)?;
        }
        if live_draw {
            ensure!(
                live_draw_document(&page)? == totals["drawDocument"],
                "Live document changed on repeat"
            );
        }
        if draw_policy {
            totals["repeatRender"] = render_metrics(&stage_totals(&repeat)?)?;
            totals["repeatSettledMs"] = json!(repeat_ms);
            totals["repeatFcpMs"] = page["fcpMs"].clone();
        }
        if draw_policy && matches!(site, "rgb" | "atlas") {
            let (hash, size) = browser.capture(&dir.path().join("repeat.png"))?;
            totals["repeatPixels"] = json!(hash);
            totals["repeatSize"] = json!(size);
        }
    }
    totals["navigationMs"] = json!(nav);
    for key in ["loadMs", "fcpMs", "images", "decoded", "broken"] {
        totals[key] = page[key].clone();
    }
    Ok(totals)
}

// Draw the same long runs on both paths, outside all timed visits.
fn glyph_probe(binary: &Path, local: &str, mode: &str) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let log = dir.path().join("glyph.log");
    let mut env = environment(mode);
    env.insert("SCORCH_BENCH_STAGES".into(), "1".into());
    let browser = Browser::open(binary, binary.parent().unwrap(), env, Some(&log))?;
    browser.navigate(&format!("{local}/atlas?visit=glyph"), 15)?;
    Case::settled(&browser, local, true)?;
    let start = usize::try_from(fs::metadata(&log)?.len())?;
    browser.execute(
        r#"document.body.innerHTML = '';
        document.body.style.cssText = 'background:white;color:black;display:block;margin:0';
        for (const length of [31,32,33,35,39,40,47,64,72]) {
            const line = document.createElement('pre');
            line.style.cssText = 'margin:0 0 0 3.25px;font:13px monospace;line-height:24px';
            line.textContent = '1234567890'.repeat(8).slice(0,length);
            document.body.appendChild(line);
        }
        window.readyGlyphs = false;
        requestAnimationFrame(()=>requestAnimationFrame(()=>window.readyGlyphs=true));
        return true;"#,
        json!([]),
    )?;
    browser.wait("return window.readyGlyphs;", 10)?;
    let (hash, size) = browser.capture(&dir.path().join("glyphs.png"))?;
    let data = fs::read(&log)?;
    let tail = data.get(start..).context("Missing glyph log")?;
    let result = stage_totals(&String::from_utf8_lossy(tail))?;
    let bytes = result["stages"]["native.glyph"]["bytes"].as_u64();
    let glyphs = bytes.unwrap_or(0) / 12;
    if mode == "reference" {
        ensure!(glyphs == 0, "Reference used native glyph preparation");
    }
    #[cfg(target_arch = "x86_64")]
    if mode == "default" && std::is_x86_feature_detected!("avx2") {
        ensure!(glyphs >= 32, "Glyph probe missed the AVX2 path");
    }
    Ok(json!({"hash":hash,"size":size,"nativeGlyphs":glyphs}))
}

fn stage_profiles(a: &Args, local: &str) -> Result<()> {
    use std::io::Write;
    let mut sites = vec![("atlas", local), ("rgb", local)];
    if a.live {
        for url in SITES {
            let origin = url.trim_end_matches('/');
            sites.push((origin.trim_start_matches("https://"), origin));
        }
    }
    let mut report = fs::OpenOptions::new()
        .append(true)
        .open(a.output.join("report.md"))?;
    writeln!(report, "\n## Separate diagnostic visits\n")?;
    writeln!(report, "Median summed milliseconds per visit. Stages overlap. Texture submission measures CPU work, excluding GPU completion. Buffer counts cover instrumented copies, allocations and growth requests. Reference uses this build with the reference renderer. First and peak refer to observed render calls. Fills and opaque SVGs are counts. See stages.json for ordered render durations and individual visits.\n")?;
    writeln!(report, "RGB uses a fixed 1025 × 769 bitmap. Reused KiB counts RGB input sharing its output allocation. SVG surface includes eligibility, allocation and drawing. Frames in stages.json associate submissions with the next render call.\n")?;
    writeln!(report, "Submits shows the number of texture submission calls. Atlas expects one submission per image. Coalesced counts duplicate frame requests removed before dispatch.\n")?;
    writeln!(report, "|Site|Mode|Upload|n|Raster decode|Convert|Reused KiB|SVG parse|SVG surface|Alpha scan|Layout|Update|Render|First|Peak|Fills|Opaque SVGs|Texture submit|Copied KiB|Buffers|Submits|Coalesced|")?;
    writeln!(
        report,
        "|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    )?;
    let mut samples = vec![];
    let mut diagnostics = sites.clone();
    diagnostics.push(("pipeline", local));
    for &(site, origin) in &diagnostics {
        // The manual workflow's older control predates stage logging.
        let mut modes = vec!["default", "reference", "immediate"];
        let event = std::env::var("GITHUB_EVENT_NAME").unwrap_or_default();
        if a.baseline.is_some() && event == "pull_request" {
            modes.push("baseline");
        }
        for trial in 0..2 * modes.len() as i32 {
            for mode in order(&modes, trial) {
                let binary = if mode == "baseline" {
                    a.baseline.as_ref().context("Missing baseline")?
                } else {
                    &a.scorch
                };
                let mut row = match diagnostic_visit(binary, origin, site, mode, None) {
                    Ok(sample) => sample,
                    Err(_) => {
                        println!("::warning::Missing diagnostic visit for {site} {mode} {trial}");
                        json!({"missing":true})
                    }
                };
                merge(&mut row, json!({"site":site,"mode":mode,"trial":trial}));
                samples.push(row);
            }
        }
        scorch_bench::save(a.output.join("stages.json"), &json!(samples))?;
        for mode in modes {
            let rows: Vec<_> = samples
                .iter()
                .filter(|r| r["site"] == site && r["mode"] == mode && r["missing"] != true)
                .collect();
            let upload = rows
                .first()
                .and_then(|r| r["upload"].as_str())
                .unwrap_or("–");
            write!(report, "|{site}|{mode}|{upload}|{}|", rows.len())?;
            for key in [
                "image.decode",
                "image.convert",
                "reuse.rgb",
                "svg.parse",
                "svg.surface",
                "svg.classify",
                "layout.reflow",
                "paint.update",
                "paint.render",
                "firstRender",
                "peakRender",
                "native.svgFill",
                "texture.svgOpaque",
                "texture.submit",
                "copiedBytes",
                "bufferAllocationsOrGrowth",
                "submits",
                "paint.coalesced",
            ] {
                let coalesced = key == "paint.coalesced";
                let svg = matches!(key, "native.svgFill" | "texture.svgOpaque");
                let counter = svg || coalesced;
                let render_time = matches!(key, "firstRender" | "peakRender");
                if rows.is_empty() || (mode == "baseline" && coalesced) {
                    write!(report, "–|")?;
                    continue;
                }
                let values: Vec<_> = rows
                    .iter()
                    .filter(|row| !render_time || !row["renderNs"][0].is_null())
                    .map(|row| match key {
                        "firstRender" => row["renderNs"][0].as_f64().unwrap_or(0.0) / 1e6,
                        "peakRender" => {
                            let peak = row["stages"]["paint.render"]["maxNs"].as_f64();
                            peak.unwrap_or(0.0) / 1e6
                        }
                        "submits" => {
                            let count = &row["stages"]["texture.submit"]["calls"];
                            count.as_f64().unwrap_or(0.0)
                        }
                        _ if counter => row["stages"][key]["calls"].as_f64().unwrap_or(0.0),
                        "reuse.rgb" => row["stages"][key]["bytes"].as_f64().unwrap_or(0.0) / 1024.0,
                        "copiedBytes" => row[key].as_f64().unwrap() / 1024.0,
                        "bufferAllocationsOrGrowth" => row[key].as_f64().unwrap(),
                        _ => row["stages"][key]["totalNs"].as_f64().unwrap_or(0.0) / 1e6,
                    })
                    .collect();
                if values.is_empty() {
                    write!(report, "–|")?;
                } else {
                    write!(report, "{:.3}|", scorch_bench::median(values))?;
                }
            }
            writeln!(report)?;
            if site == "atlas" && mode == "default" {
                ensure!(rows.len() >= 5, "Insufficient Atlas submission samples");
                for row in &rows {
                    let raw = row["stages"]["texture.raw"]["calls"].as_u64().unwrap_or(0);
                    let calls = &row["stages"]["texture.submit"]["calls"];
                    let submits = calls.as_u64().unwrap_or(0);
                    ensure!(
                        raw == 16 && submits == 16,
                        "Atlas trial {} expected 16 images and submissions, got {raw} and {submits}",
                        row["trial"]
                    );
                }
            }
            if site == "pipeline" {
                ensure!(rows.len() >= 5, "Too few pipeline samples");
                let first = samples
                    .iter()
                    .find(|s| s["site"] == site && s["missing"] != true)
                    .context("Missing image pipeline capture")?;
                for row in rows {
                    ensure!(
                        row["pixels"] == first["pixels"] && row["size"] == first["size"],
                        "Image pipeline pixel mismatch in {mode}"
                    );
                    let stages = &row["stages"];
                    ensure!(
                        stages["svg.filtered"]["calls"] == 1 && stages["image.png"]["calls"] == 3,
                        "Expected a filtered SVG and three PNGs in {mode}"
                    );
                    if mode == "reference" {
                        ensure!(png_counts(stages) == [3, 0, 0, 0], "Expected fallback");
                    }
                    #[cfg(target_arch = "x86_64")]
                    if matches!(mode, "default" | "immediate")
                        && std::is_x86_feature_detected!("avx2")
                    {
                        ensure!(
                            png_counts(stages) == [3, 1, 1, 1]
                                && stages["native.png"]["bytes"] == 513 * 257 * 4
                                && stages["native.pngIndexed"]["bytes"] == 241 * 73 * 4
                                && stages["native.pngRgb"]["bytes"] == 247 * 73 * 4,
                            "Missing or incorrect AVX2 PNG output in {mode}"
                        );
                    }
                }
                continue;
            }
            if site == "rgb" {
                ensure!(rows.len() >= 5, "Insufficient RGB samples for {mode}");
                let first = samples
                    .iter()
                    .find(|s| s["site"] == "rgb" && s["missing"] != true)
                    .context("Missing RGB capture")?;
                ensure!(
                    rows.iter()
                        .all(|r| r["pixels"] == first["pixels"] && r["size"] == first["size"]),
                    "RGB screenshot mismatch in {mode}"
                );
                if mode != "baseline" {
                    let expected = expected_upload(mode);
                    ensure!(
                        rows.iter().all(|r| r["upload"] == expected),
                        "Unexpected RGB upload policy in {mode}"
                    );
                }
                #[cfg(target_arch = "x86_64")]
                let native = matches!(mode, "default" | "immediate");
                #[cfg(target_arch = "x86_64")]
                if native && std::is_x86_feature_detected!("avx2") {
                    ensure!(
                        rows.iter()
                            .all(|r| r["stages"]["reuse.rgb"]["bytes"] == 1025 * 769 * 3),
                        "Missing in-place RGB expansion in {mode}"
                    );
                }
            }
        }
    }
    ensure!(
        ["default", "reference"].iter().all(|mode| {
            samples
                .iter()
                .any(|s| s["site"] == "atlas" && s["mode"] == *mode && s["missing"] != true)
        }),
        "No valid Atlas stage profiles"
    );
    writeln!(report, "\n## PNG coverage\n")?;
    writeln!(report, "Totals across default diagnostic visits. RGBA uses assembly row reconstruction. Indexed uses palette expansion. RGB uses the existing in-place conversion. Other includes unsupported images and failed decodes.\n")?;
    writeln!(report, "|Site|PNGs|RGBA|Indexed|RGB|Other|")?;
    writeln!(report, "|---|---:|---:|---:|---:|---:|")?;
    for &(site, _) in &diagnostics {
        let mut counts = [0u64; 4];
        for sample in &samples {
            let valid = sample["mode"] == "default" && sample["missing"] != true;
            if valid && sample["site"] == site {
                for (counter, n) in counts.iter_mut().zip(png_counts(&sample["stages"])) {
                    *counter += n;
                }
            }
        }
        let [total, rgba, indexed, rgb] = counts;
        if total > 0 {
            let other = total.saturating_sub(rgba + indexed + rgb);
            writeln!(report, "|{site}|{total}|{rgba}|{indexed}|{rgb}|{other}|")?;
            #[cfg(target_arch = "x86_64")]
            let live = matches!(site, "servo.org" | "www.w3.org");
            #[cfg(target_arch = "x86_64")]
            if live && std::is_x86_feature_detected!("avx2") {
                ensure!(other < total, "No native PNG coverage on {site}");
            }
        }
    }
    writeln!(report, "\n## Image and layout breakdown\n")?;
    writeln!(report, "Pipeline uses tagged RGBA, indexed and RGB PNGs plus a 512 × 280 blurred SVG. Captures must agree across modes. SVG presence counters show which primitives occur in each draw’s filter definitions. They overlap and do not measure primitive time. PNG inflate attempts include fallbacks.\n")?;
    writeln!(report, "Default mode. Medians across valid visits, including zeros. Peak is the longest call per visit. Format times include conversion. SVG draw classes use the first match among filters, masks or clips, embedded images, traversal limit, text and paths. Layout goals overlap their phases. Skip, retry, hit, join and cancel are counters. Input copies are separate from the pixel copy total.\n")?;
    writeln!(
        report,
        "|Site|Stage|Visits with calls|Calls|Total ms|Peak ms|KiB|"
    )?;
    writeln!(report, "|---|---|---:|---:|---:|---:|---:|")?;
    for &(site, _) in &diagnostics {
        let rows: Vec<_> = samples
            .iter()
            .filter(|r| r["site"] == site && r["mode"] == "default" && r["missing"] != true)
            .collect();
        for &name in PIPELINE {
            let active = rows.iter().filter(|r| !r["stages"][name].is_null()).count();
            if active == 0 {
                continue;
            }
            let median = |field: &str| {
                let values = rows
                    .iter()
                    .map(|r| r["stages"][name][field].as_f64().unwrap_or(0.0))
                    .collect();
                scorch_bench::median(values)
            };
            let visits = rows.len();
            let calls = median("calls");
            let total = median("totalNs") / 1e6;
            let peak = median("maxNs") / 1e6;
            let kib = median("bytes") / 1024.0;
            writeln!(
                report,
                "|{site}|{name}|{active}/{visits}|{calls:.1}|{total:.3}|{peak:.3}|{kib:.1}|"
            )?;
        }
    }
    let native = glyph_probe(&a.scorch, local, "default")?;
    let reference = glyph_probe(&a.scorch, local, "reference")?;
    let probe = json!({"default":native,"reference":reference});
    scorch_bench::save(a.output.join("glyphs.json"), &probe)?;
    ensure!(
        native["hash"] == reference["hash"] && native["size"] == reference["size"],
        "Native glyph pixel mismatch"
    );
    writeln!(report, "\nGlyph pixels matched. Native glyphs processed in the local probe (including repaints) = {}.", native["nativeGlyphs"])?;
    // GL timing wraps each GL entry point. Never mix these runs into
    // scored visits or into the normal stage comparison above.
    writeln!(report, "\n## Longest WebRender call per diagnostic visit\n")?;
    writeln!(report, "Medians in ms except counts. First and repeat share a browser process. The repeat includes page and driver cache effects. After bind counts the first draw following use_program in the same phase and overlaps Draw. State includes selected binding, blending, uniform and viewport calls. gl.json records the first 64 draws per phase. Shader attribution queries the current program after each bind. Times include waits on the paint thread.\n")?;
    writeln!(report, "|Site|Visit|n|Render|Compile|Link|Program|Transfer|Draw|Sync|Other GL|Compiles|Links|Draws|Longest draw|Blit|Clear|State|After bind|After bind draws|Program binds|")?;
    writeln!(
        report,
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    )?;
    let mut profiles = vec![];
    for &(site, origin) in &sites {
        let mut first = vec![];
        let mut repeat = vec![];
        for trial in 0..6 {
            match diagnostic_visit(&a.scorch, origin, site, "shaders", None) {
                Ok(mut visit) => {
                    merge(&mut visit, json!({"site":site,"trial":trial}));
                    first.push(visit["gl"]["peak"].clone());
                    repeat.push(visit["repeatGl"]["peak"].clone());
                    profiles.push(visit);
                }
                Err(_) => println!("::warning::Missing GL trace for {site} trial {trial}"),
            }
        }
        scorch_bench::save(a.output.join("gl.json"), &json!(profiles))?;
        for (visit, peaks) in [("first", &first), ("repeat", &repeat)] {
            write!(report, "|{site}|{visit}|{}|", peaks.len())?;
            for key in GL_FIELDS {
                if peaks.is_empty() {
                    write!(report, "–|")?;
                    continue;
                }
                let values = peaks.iter().filter_map(|p| p[key].as_f64()).collect();
                let scale = if key.ends_with("Ns") { 1e6 } else { 1.0 };
                write!(report, "{:.3}|", scorch_bench::median(values) / scale)?;
            }
            writeln!(report)?;
        }
        if matches!(site, "atlas" | "rgb") {
            ensure!(first.len() >= 5, "Insufficient local GL traces for {site}");
        }
    }
    shader_report(&profiles, &sites, &mut report)?;
    #[cfg(target_os = "linux")]
    {
        draw_profiles(a, &sites, &mut report)?;
        program_profiles(a, &sites, &mut report)?;
    }
    Ok(())
}

fn shader_costs(peak: &Value, family: &str) -> Result<[u64; 3]> {
    let mut costs = [0u64; 3];
    let calls = peak["drawCalls"].as_array().context("Missing draw list")?;
    for call in calls {
        let name = call["family"].as_str().context("Missing shader tag")?;
        if name != family {
            continue;
        }
        let ns = call["ns"].as_u64().context("Missing draw cost")?;
        let index = match call["usage"].as_str() {
            Some("first") => 0,
            Some("reuse") => 1,
            _ => 2,
        };
        costs[index] = costs[index].checked_add(ns).context("Draw cost overflow")?;
    }
    Ok(costs)
}

fn shader_report(rows: &[Value], sites: &[(&str, &str)], report: &mut fs::File) -> Result<()> {
    use std::io::Write;
    writeln!(report, "\n## Draw cost by WebRender shader family\n")?;
    writeln!(report, "Mean ms per first-visit peak, including zeros for absent families. First counts the first observed draw of each linked program in its context. Reuse counts later draws. Each phase retains up to 64 calls. These CPU timings include driver waits.\n")?;
    writeln!(report, "|Site|Family|Peaks|First|Reuse|Unknown|Total|")?;
    writeln!(report, "|---|---|---:|---:|---:|---:|---:|")?;
    for &(site, _) in sites {
        let peaks: Vec<_> = rows
            .iter()
            .filter(|row| row["site"] == site)
            .map(|row| &row["gl"]["peak"])
            .collect();
        let mut totals = Vec::new();
        for &family in FAMILIES {
            let mut sum = [0.0; 3];
            for peak in &peaks {
                for (i, ns) in shader_costs(peak, family)?.into_iter().enumerate() {
                    sum[i] += ns as f64 / 1e6 / peaks.len() as f64;
                }
            }
            let total = sum.iter().sum::<f64>();
            if total > 0.0 {
                totals.push((total, family, sum));
            }
        }
        if matches!(site, "atlas" | "rgb") {
            ensure!(
                totals.iter().any(|t| !matches!(t.1, "unknown" | "other")),
                "No named shader draws on {site}"
            );
        }
        totals.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (total, family, [first, reuse, unknown]) in totals {
            writeln!(
                report,
                "|{site}|{family}|{}|{first:.3}|{reuse:.3}|{unknown:.3}|{total:.3}|",
                peaks.len()
            )?;
        }
    }
    Ok(())
}

fn render_metrics(totals: &Value) -> Result<Value> {
    let stage = &totals["stages"]["paint.render"];
    let peak = stage["maxNs"].as_u64().context("Missing render peak")?;
    let total = stage["totalNs"].as_u64().context("Missing render time")?;
    let calls = stage["calls"].as_u64().context("Missing render count")?;
    Ok(json!({
        "peakMs": peak as f64 / 1e6,
        "totalMs": total as f64 / 1e6,
        "calls": calls
    }))
}

// Color targets include picture tiles and other offscreen surfaces. Draw
// timings describe CPU time spent inside GL, including any driver waits.
fn tile_costs(peak: &Value) -> Result<Value> {
    let draws = peak["drawCalls"].as_array().context("Missing draws")?;
    ensure!(
        peak["draws"].as_u64() == Some(draws.len() as u64),
        "Partial shader trace"
    );
    let mut costs = json!({
        "color": peak["colorTargets"].as_u64().context("Missing color targets")?,
        "alpha": peak["alphaTargets"].as_u64().context("Missing alpha targets")?,
        "calls": draws.len()
    });
    for family in ["composite", "brush_solid", "ps_quad_textured"] {
        let [first, reuse, _] = shader_costs(peak, family)?;
        let count = draws.iter().filter(|d| d["family"] == family).count();
        costs[family] = json!({
            "calls": count,
            "firstMs": first as f64 / 1e6,
            "reuseMs": reuse as f64 / 1e6,
            "totalMs": (first as f64 + reuse as f64) / 1e6
        });
    }
    Ok(costs)
}

#[cfg(target_os = "linux")]
fn check_draw_pixels(row: &Value, [control, candidate]: [&str; 2]) -> Result<()> {
    for (pixels, size) in [("pixels", "size"), ("repeatPixels", "repeatSize")] {
        ensure!(
            row[control][pixels].is_string()
                && row[control][size].is_array()
                && row[control][pixels] == row[candidate][pixels]
                && row[control][size] == row[candidate][size],
            "{candidate} changed {pixels} or capture was missing"
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
const CLEAR_TRIALS: usize = 30;

#[cfg(target_os = "linux")]
fn paired_metric(rows: &[Value], [control, candidate]: [&str; 2], key: &str) -> Option<Value> {
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut deltas = Vec::new();
    for row in rows {
        let read = |mode: &str| row[mode].pointer(key)?.as_f64();
        if let (Some(a), Some(b)) = (read(control), read(candidate)) {
            before.push(a);
            after.push(b);
            deltas.push(b - a);
        }
    }
    if deltas.is_empty() {
        return None;
    }
    deltas.sort_by(f64::total_cmp);
    let n = deltas.len();
    // For 30 continuous independent paired differences, ranks 10 and 21
    // give a two-sided 95.7% sign interval for the population median.
    let interval = (n == CLEAR_TRIALS).then(|| [deltas[9], deltas[20]]);
    Some(json!({
        "pairs": n,
        "wins": deltas.iter().filter(|&&v| v < 0.0).count(),
        "control": scorch_bench::median(before),
        "candidate": scorch_bench::median(after),
        "interval": interval,
        "delta": scorch_bench::median(deltas)
    }))
}

#[cfg(target_os = "linux")]
fn draw_profiles(a: &Args, sites: &[(&str, &str)], report: &mut fs::File) -> Result<()> {
    use std::io::Write;
    let mut trials = Vec::new();
    let mut summary = json!({});
    for (modes, count, title) in [
        (CLEAR_PAIR, CLEAR_TRIALS, "Direct cache clears"),
        (TILE_PAIR, 8, "Taller picture tiles"),
    ] {
        let [control, candidate] = modes;
        writeln!(report, "\n## {title} (unscored)\n")?;
        if modes == CLEAR_PAIR {
            writeln!(report, "Off versus clear in fresh processes, with stage timers only. No GL wrapper, program cache or wider batch search. First and repeat peaks are the longest render calls per visit. Settled includes startup and WebDriver setup on the first visit.\n")?;
        } else {
            writeln!(report, "1024 × 512 versus 1024 × 768 with the original clear policy. Both use GL tracing. Shader timings and render target counts cover the longest render only. Color targets include picture tiles and other offscreen surfaces.\n")?;
        }
        writeln!(report, "Live pairs require matching titles and image counts with all images decoded, including on repeat visits.\n")?;
        writeln!(report, "Medians in ms unless labelled. Totals sum all render calls in a visit. Negative paired deltas indicate lower values for the candidate. Wins count strictly lower values. The interval uses the 10th and 21st ordered differences for complete sets of 30 pairs. Missing paint timings are excluded in pairs.\n")?;
        write!(report, "|Site|Metric|Pairs|{control}|{candidate}|")?;
        writeln!(report, "Delta|Wins|Interval|")?;
        writeln!(report, "|---|---|---:|---:|---:|---:|---:|---:|")?;
        for &(site, origin) in sites {
            let local = matches!(site, "atlas" | "rgb");
            let start = trials.len();
            // Alternate by completed pairs. Retry a whole live pair when a
            // visit fails, preserving equal counts in both run orders.
            'attempt: for attempt in 0..count + 4 {
                let trial = trials.len() - start;
                if trial == count {
                    break;
                }
                let mut order = modes;
                if trial % 2 == 1 {
                    order.reverse();
                }
                let mut row = json!({
                    "site": site, "trial": trial, "attempt": attempt, "order": order
                });
                for mode in order {
                    match diagnostic_visit(&a.scorch, origin, site, mode, None) {
                        Ok(visit) => row[mode] = visit,
                        Err(error) if local => {
                            return Err(error.context(format!("{site} {mode}")));
                        }
                        Err(_) => {
                            println!("::warning::Incomplete {site} pair {attempt} ({mode})");
                            continue 'attempt;
                        }
                    }
                }
                if local {
                    check_draw_pixels(&row, modes)
                        .with_context(|| format!("{site} {candidate} trial {trial}"))?;
                }
                if !local && row[control]["drawDocument"] != row[candidate]["drawDocument"] {
                    println!("::warning::Different documents on {site} pair {attempt}");
                    continue;
                }
                trials.push(row);
            }
            scorch_bench::save(a.output.join("draws.json"), &json!(trials))?;
            let rows = &trials[start..];
            if rows.len() < count {
                let done = rows.len();
                println!("::warning::Only {done} of {count} {site} {candidate} pairs");
            }
            let mut metrics = vec![
                ("First peak", "/render/peakMs"),
                ("Repeat peak", "/repeatRender/peakMs"),
                ("First total", "/render/totalMs"),
                ("Repeat total", "/repeatRender/totalMs"),
                ("First render calls", "/render/calls"),
                ("Repeat render calls", "/repeatRender/calls"),
                ("First FCP", "/fcpMs"),
                ("Repeat FCP", "/repeatFcpMs"),
                ("First load", "/loadMs"),
                ("Navigation", "/navigationMs"),
                ("First settled", "/launchToSettledMs"),
                ("Repeat settled", "/repeatSettledMs"),
                ("RSS MiB", "/rssMiB"),
            ];
            if modes == TILE_PAIR {
                metrics.extend([
                    ("Color targets", "/tiles/color"),
                    ("Alpha targets", "/tiles/alpha"),
                    ("Draw calls", "/tiles/calls"),
                    ("Composite calls", "/tiles/composite/calls"),
                    ("Composite first", "/tiles/composite/firstMs"),
                    ("Composite reuse", "/tiles/composite/reuseMs"),
                    ("Composite total", "/tiles/composite/totalMs"),
                    ("Solid brush", "/tiles/brush_solid/totalMs"),
                    ("Textured quad", "/tiles/ps_quad_textured/totalMs"),
                ]);
            }
            for (label, key) in metrics {
                let Some(stat) = paired_metric(rows, modes, key) else {
                    writeln!(report, "|{site}|{label}|0|–|–|–|–|–|")?;
                    continue;
                };
                let interval = match stat["interval"].as_array() {
                    Some(v) => {
                        let lo = v[0].as_f64().unwrap();
                        let hi = v[1].as_f64().unwrap();
                        format!("{lo:.3} to {hi:.3}")
                    }
                    None => "–".into(),
                };
                writeln!(
                    report,
                    "|{site}|{label}|{}|{:.3}|{:.3}|{:.3}|{}|{interval}|",
                    stat["pairs"],
                    stat["control"].as_f64().unwrap(),
                    stat["candidate"].as_f64().unwrap(),
                    stat["delta"].as_f64().unwrap(),
                    stat["wins"]
                )?;
                summary[candidate][site][label] = stat;
            }
            scorch_bench::save(a.output.join("draw-summary.json"), &summary)?;
        }
    }
    writeln!(report, "\nAll local first and repeat pixels matched.")?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn validate_program_trial(row: &Value, local: bool) -> Result<()> {
    let control = &row["off"];
    let prime = &row["prime"]["programs"];
    let reuse = &row["reuse"]["programs"];
    ensure!(control["programs"]["enabled"] == 0, "Contaminated control");
    ensure!(
        prime["enabled"].as_u64().unwrap_or(0) > 0
            && prime["stored"].as_u64().unwrap_or(0) > 0
            && prime["loaded"] == 0,
        "Expected an empty, writable program cache"
    );
    ensure!(
        reuse["enabled"].as_u64().unwrap_or(0) > 0
            && reuse["loaded"].as_u64().unwrap_or(0) > 0
            && reuse["rejected"] == 0,
        "Expected accepted program binaries"
    );
    if local {
        for mode in ["prime", "reuse", "damaged"] {
            if mode == "damaged" && row[mode].is_null() {
                continue;
            }
            ensure!(
                control["pixels"].is_string()
                    && control["size"].is_array()
                    && control["pixels"] == row[mode]["pixels"]
                    && control["size"] == row[mode]["size"],
                "Program cache changed {mode} pixels"
            );
        }
    }
    if !row["damaged"].is_null() {
        let fallback = &row["damaged"]["programs"];
        ensure!(
            fallback["loaded"] == 0
                && fallback["rejected"] == 0
                && fallback["miss"].as_u64().unwrap_or(0) > 0
                && fallback["stored"].as_u64().unwrap_or(0) > 0,
            "Damaged records should miss and rebuild before GL submission"
        );
    }
    Ok(())
}

// Run after all other timing. Each arm gets its own browser and profile.
// Only the program directory crosses from prime to reuse within one trial.
#[cfg(target_os = "linux")]
fn program_profiles(a: &Args, sites: &[(&str, &str)], report: &mut fs::File) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    writeln!(
        report,
        "\n## WebRender program cache experiment (unscored)\n"
    )?;
    writeln!(report, "Fresh processes. Prime includes writes to an empty directory. Reuse reads that directory. Driver caches stay enabled throughout. Medians in ms or counts. Settled starts before launch and includes WebDriver setup. GL times refer to the longest render. Program GL includes binary transfers and status queries. Loads include startup. Nav loads exclude startup. See programs.json.\n")?;
    writeln!(report, "|Site|Cache|n|Startup|Navigation|Settled|Peak|Compile|Link|Program GL|Draw|Repeat peak|Stores|Loads|Nav loads|Misses|Skipped|")?;
    writeln!(
        report,
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    )?;
    let mut trials = Vec::new();
    for &(site, origin) in sites {
        let local = matches!(site, "atlas" | "rgb");
        let start = trials.len();
        for trial in 0..6 {
            let dir = tempfile::tempdir()?;
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
            let path = dir.path().canonicalize()?;
            let mut row = json!({"site":site, "trial":trial});
            // Balance control versus reuse order, always priming before reuse.
            let order = if trial % 2 == 0 {
                ["off", "prime", "reuse"]
            } else {
                ["prime", "reuse", "off"]
            };
            for mode in order {
                let cache = (mode != "off").then_some(path.as_path());
                match diagnostic_visit(&a.scorch, origin, site, "gl", cache) {
                    Ok(visit) => row[mode] = visit,
                    Err(error) if local => return Err(error.context(format!("{site} {mode}"))),
                    Err(_) => {
                        println!("::warning::Incomplete program trial {trial} on {site} ({mode})");
                        break;
                    }
                }
            }
            if order.iter().any(|&mode| row[mode].is_null()) {
                continue;
            }
            if local && trial == 0 {
                let mut damaged = 0;
                for entry in fs::read_dir(&path)? {
                    let entry = entry?;
                    if entry.file_type()?.is_file()
                        && entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with("scorch-wr-v1-")
                    {
                        let mut bytes = fs::read(entry.path())?;
                        *bytes.last_mut().context("Empty program record")? ^= 1;
                        fs::write(entry.path(), bytes)?;
                        damaged += 1;
                    }
                }
                ensure!(damaged > 0, "Missing program files");
                row["damaged"] = diagnostic_visit(&a.scorch, origin, site, "gl", Some(&path))?;
            }
            trials.push(row);
            scorch_bench::save(a.output.join("programs.json"), &json!(trials))?;
            validate_program_trial(trials.last().unwrap(), local)
                .with_context(|| format!("{site} trial {trial}"))?;
        }
        let rows = &trials[start..];
        if rows.is_empty() {
            println!("::warning::No complete program trials for {site}");
            continue;
        }
        for mode in ["off", "prime", "reuse"] {
            write!(report, "|{site}|{mode}|{}|", rows.len())?;
            for field in [
                "/startupMs",
                "/navigationMs",
                "/launchToSettledMs",
                "/gl/peak/elapsedNs",
                "/gl/peak/compileNs",
                "/gl/peak/linkNs",
                "/gl/peak/programNs",
                "/gl/peak/drawNs",
                "/repeatGl/peak/elapsedNs",
                "/programs/stored",
                "/programs/loaded",
                "/navigationPrograms/loaded",
                "/programs/miss",
                "/programs/skipped",
            ] {
                let values = rows
                    .iter()
                    .filter_map(|row| row[mode].pointer(field)?.as_f64())
                    .collect::<Vec<_>>();
                ensure!(values.len() == rows.len(), "Missing program metric");
                let scale = if field.ends_with("Ns") { 1e6 } else { 1.0 };
                write!(report, "{:.3}|", scorch_bench::median(values) / scale)?;
            }
            writeln!(report)?;
        }
    }
    writeln!(
        report,
        "\nLocal pixels matched with empty, reused and damaged program files."
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let a = Args::parse();
    let fixture = Fixture::start(&a.fixture)?;
    benchmark(&a, &fixture.origin, |case, bin, m, i| case.visit(bin, m, i))?;
    stage_profiles(&a, &fixture.origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shader_records_keep_only_fixed_labels_and_split_first_use() {
        let calls = [
            draw_sample("elementsInstanced", "50:ps_clear:first").unwrap(),
            draw_sample("elementsInstanced", "7:ps_clear:reuse").unwrap(),
            draw_sample("elementsInstanced", "3:ps_clear:reuse").unwrap(),
            draw_sample("elementsInstanced", "9:brush_solid:first").unwrap(),
            draw_sample("elementsInstanced", "1:unknown:unknown").unwrap(),
        ];
        let peak = json!({"drawCalls":calls});
        assert_eq!(shader_costs(&peak, "ps_clear").unwrap(), [50, 10, 0]);
        assert_eq!(shader_costs(&peak, "unknown").unwrap(), [0, 0, 1]);
        assert_eq!(shader_costs(&peak, "brush_image").unwrap(), [0, 0, 0]);
        for invalid in [
            "20:page:first",
            "20:ps_clear",
            "20:ps_clear:unknown",
            "20:unknown:first",
            "20:ps_clear:first:more",
            "-1:ps_clear:reuse",
        ] {
            assert!(draw_sample("elements", invalid).is_err());
        }
        for mode in MODES {
            assert!(!environment(mode).contains_key("SCORCH_EXPERIMENTAL_DRAW"));
            assert!(!environment(mode).contains_key("SCORCH_BENCH_SHADERS"));
            assert!(!CLEAR_PAIR.contains(&mode));
            assert!(!TILE_PAIR.contains(&mode));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn draw_trials_verify_both_visits() {
        for modes in [CLEAR_PAIR, TILE_PAIR] {
            let mut row = json!({});
            for mode in modes {
                row[mode] = json!({
                    "pixels":"first", "size":[800,600],
                    "repeatPixels":"again", "repeatSize":[800,600]
                });
            }
            check_draw_pixels(&row, modes).unwrap();
            for field in ["size", "pixels", "repeatSize", "repeatPixels"] {
                let mut changed = row.clone();
                changed[modes[1]][field] = Value::Null;
                assert!(check_draw_pixels(&changed, modes).is_err());
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn paired_metrics_use_within_trial_differences_and_exclude_missing_pairs() {
        let mut rows = Vec::new();
        for i in 0..30 {
            let baseline = if i < 10 { 100 } else { 200 };
            let time = baseline + 8 - i;
            rows.push(json!({"off":{"ms":baseline}, "clear":{"ms":time}}));
        }
        let stats = paired_metric(&rows, CLEAR_PAIR, "/ms").unwrap();
        assert_eq!(stats["pairs"], 30);
        assert_eq!(stats["wins"], 21);
        assert_eq!(stats["delta"], -6.5);
        assert_eq!(stats["interval"], json!([-12.0, -1.0]));
        rows[29]["off"]["ms"] = Value::Null;
        let sparse = paired_metric(&rows, CLEAR_PAIR, "/ms").unwrap();
        assert_eq!(sparse["pairs"], 29);
        assert_eq!(sparse["wins"], 20);
        assert_eq!(sparse["delta"], -6.0);
        assert!(sparse["interval"].is_null());
        assert!(paired_metric(&rows, CLEAR_PAIR, "/missing").is_none());
    }

    #[test]
    fn tile_probe_tracks_targets_and_separates_first_and_reused_shaders() {
        let trace = "ScorchGL render 5000000 0 0 0 0 3000000 0 0 0 0 2 2000000 0 0 0 0 0 0 \
                     targets=3:1 elements=2000000:composite:first elements=1000000:composite:reuse";
        let peak = gl_trace(trace).unwrap();
        let costs = tile_costs(&peak["peak"]).unwrap();
        assert_eq!(costs["color"], 3);
        assert_eq!(costs["alpha"], 1);
        assert_eq!(costs["composite"]["calls"], 2);
        assert_eq!(costs["composite"]["firstMs"], 2.0);
        assert_eq!(costs["composite"]["reuseMs"], 1.0);
        assert_eq!(costs["composite"]["totalMs"], 3.0);
        assert_eq!(costs["ps_quad_textured"]["calls"], 0);
        for bad in ["targets=3:1 targets=1:1", "targets=bad:1", "targets=1"] {
            assert!(gl_trace(&trace.replace("targets=3:1", bad)).is_err());
        }
        let old = gl_trace(&trace.replace("targets=3:1 ", "")).unwrap();
        assert!(tile_costs(&old["peak"]).is_err());
        let stages = stage_totals("ScorchStage paint.render 1250000 0").unwrap();
        let metrics = render_metrics(&stages).unwrap();
        assert_eq!(metrics["peakMs"], 1.25);
        assert_eq!(metrics["totalMs"], 1.25);
        assert_eq!(metrics["calls"], 1);
        assert!(render_metrics(&json!({})).is_err());
    }

    #[test]
    fn program_events_are_exact_and_diagnostics_only() {
        let counts = program_counts(
            "ScorchProgram loaded\nScorchProgram loaded\nScorchProgram unknown\n\
             other ScorchProgram loaded\nScorchProgram loaded extra\nScorchProgram rejected\n",
        );
        assert_eq!(counts["loaded"], 2);
        assert_eq!(counts["rejected"], 1);
        assert_eq!(counts["miss"], 0);
        assert!(counts.get("unknown").is_none());
        for mode in MODES {
            assert!(!environment(mode).contains_key("SCORCH_PROGRAM_CACHE_DIR"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn program_trials_require_reuse_matching_pixels_and_clean_fallback() {
        let mut row = json!({
            "off": {"programs":{"enabled":0}},
            "prime": {"programs":{"enabled":1, "stored":3, "loaded":0}},
            "reuse": {"programs":{"enabled":1, "loaded":3, "rejected":0}},
            "damaged": {"programs":{"miss":3, "stored":3, "loaded":0, "rejected":0}}
        });
        for mode in ["off", "prime", "reuse", "damaged"] {
            row[mode]["pixels"] = json!("same");
            row[mode]["size"] = json!([800, 600]);
        }
        validate_program_trial(&row, true).unwrap();
        for (field, value) in [
            ("/off/programs/enabled", json!(1)),
            ("/prime/programs/stored", json!(0)),
            ("/reuse/programs/loaded", json!(0)),
            ("/reuse/programs/rejected", json!(1)),
            ("/damaged/programs/loaded", json!(1)),
            ("/reuse/pixels", json!("different")),
            ("/damaged/size", json!([600, 800])),
        ] {
            let mut invalid = row.clone();
            *invalid.pointer_mut(field).unwrap() = value;
            assert!(validate_program_trial(&invalid, true).is_err(), "{field}");
        }
    }

    #[test]
    fn gl_peak_keeps_one_frame_and_excludes_updates() {
        let trace = "ScorchGL update 930 0 0 0 900 0 0 0 0 0 0 0 0 0 0 0 0 0\n\
                     ScorchGL render 100 10 5 0 0 50 0 0 2 1 2 40 0 0 0 40 1 1 arrays=40 elements=10\n\
                     ScorchGL render 200 0 0 2 7 180 0 0 0 0 2 120 1 0 0 120 1 1 arraysInstanced=120 elements=60\n";
        let row = gl_trace(trace).unwrap();
        assert_eq!(row["peak"]["elapsedNs"], 200);
        assert_eq!(row["peak"]["compiles"], 0);
        assert_eq!(row["peak"]["maxDrawNs"], 120);
        assert_eq!(row["phases"][1]["links"], 1);
        assert_eq!(row["peak"]["drawCalls"][0]["kind"], "arraysInstanced");
        assert_eq!(row["peak"]["afterBindNs"], 120);
        let tagged = trace.replace("Instanced=120", "Instanced=120:ps_text_run:first");
        let tagged = gl_trace(&tagged).unwrap();
        let call = &tagged["peak"]["drawCalls"][0];
        assert_eq!(call["family"], "ps_text_run");
        assert_eq!(call["usage"], "first");
        assert_eq!(call["ns"], 120);
        assert!(gl_trace(&trace.replace("elements=60", "unknown=60")).is_err());
        assert!(gl_trace(&trace.replace("elements=60", "")).is_err());
        assert!(gl_trace("ScorchGL render 20 0").is_err());
        assert!(gl_trace("ScorchGL unknown 0").is_err());
        assert!(gl_trace("unrelated output").is_err());
        for m in MODES {
            assert!(!environment(m).contains_key("SCORCH_BENCH_GL"));
        }
    }
    #[test]
    fn png_coverage_counts_outputs_once_and_excludes_fallbacks() {
        let row = stage_totals(concat!(
            "ScorchStage image.png 10 250\n",
            "ScorchStage image.png 20 300\n",
            "ScorchStage image.png 30 400\n",
            "ScorchStage image.png 40 500\n",
            "ScorchStage png.inflateAttempt 10 250\n",
            "ScorchStage native.png 1 600\n",
            "ScorchStage native.pngIndexed 1 700\n",
            "ScorchStage native.pngRgb 1 800\n",
            "ScorchStage png.fallback 1 500\n",
        ))
        .unwrap();
        assert_eq!(png_counts(&row["stages"]), [4, 1, 1, 1]);
        assert_eq!(png_counts(&json!({})), [0; 4]);
    }

    #[test]
    fn pipeline_stages_keep_peak_time_and_separate_input_from_pixel_copies() {
        let row = stage_totals(concat!(
            "ScorchStage input.copy 2 100\n",
            "ScorchStage input.reuse 1 50\n",
            "ScorchStage image.png 300 100\n",
            "ScorchStage image.png 100 50\n",
            "ScorchStage svg.filtered 500 4000\n",
            "ScorchStage svg.join 1 0\n",
            "ScorchStage layout.full 700 0\n",
            "ScorchStage layout.retry 1 0\n",
            "ScorchStage svg.unknown 10 42\n",
        ))
        .unwrap();
        let stages = &row["stages"];
        assert_eq!(stages["image.png"]["maxNs"], 300);
        assert_eq!(stages["image.png"]["totalNs"], 400);
        assert_eq!(stages["image.png"]["bytes"], 150);
        assert_eq!(stages["svg.filtered"]["bytes"], 4000);
        assert_eq!(stages["svg.join"]["calls"], 1);
        assert_eq!(stages["layout.full"]["totalNs"], 700);
        assert_eq!(stages["layout.retry"]["calls"], 1);
        assert!(stages["svg.unknown"].is_null());
        assert_eq!(stages["input.copy"]["bytes"], 100);
        assert_eq!(row["copiedBytes"], 0);
    }

    #[test]
    fn profile_counts_only_known_events_and_separates_reuse() {
        let log = "ignored ScorchStage copy.rect 100 50\nScorchStage unknown 4 99\n\
                   ScorchStage copy.rect 8 32\nScorchStage copy.rect 17 64\n\
                   ScorchStage native.rect 1 64\nScorchStage reuse.arc 2 1024\n\
                   ScorchStage alloc.rgba 5 4096\nScorchStage copy.ipc 9 16";
        let row = stage_totals(log).unwrap();
        assert_eq!(row["copiedBytes"], 112);
        assert_eq!(row["bufferAllocationsOrGrowth"], 2);
        assert_eq!(row["stages"]["copy.rect"]["calls"], 2);
        assert_eq!(row["stages"]["copy.rect"]["totalNs"], 25);
        assert_eq!(row["stages"]["copy.rect"]["maxNs"], 17);
        assert!(row["stages"]["unknown"].is_null());
        assert!(stage_totals("ScorchStage image.decode NaN 3").is_err());
        assert!(stage_totals("ScorchStage copy.crop 1 2 extra").is_err());
    }

    #[test]
    fn render_call_only_collects_intervening_submissions() {
        let row = stage_totals(
            "ScorchStage texture.raw 3 128\nScorchStage paint.update 8 0\n\
             ScorchStage texture.replace 4 64\nScorchStage paint.render 30 0\n\
             ScorchStage paint.render 21 0\nScorchStage texture.raw 3 32\n\
             ScorchStage reuse.rgb 1 96\nScorchStage svg.surface 11 4096",
        )
        .unwrap();
        assert_eq!(row["frames"][0]["submittedBytes"], 192);
        assert_eq!(row["frames"][0]["updateNs"], 8);
        assert_eq!(row["frames"][1]["submittedBytes"], 0);
        assert_eq!(row["frames"][1]["updateNs"], 0);
        assert_eq!(row["pendingTextureBytes"], 32);
        assert_eq!(row["stages"]["svg.surface"]["totalNs"], 11);
        assert_eq!(row["stages"]["reuse.rgb"]["bytes"], 96);
        assert_eq!(row["copiedBytes"], 0);
    }

    #[test]
    fn profile_preserves_render_order_and_distinguishes_svg_fills() {
        let trace = "ScorchStage paint.render 42 0\nScorchStage native.svgFill 7 1024\n\
                     ScorchStage texture.svgOpaque 1 1024\nScorchStage paint.render 90 0";
        let row = stage_totals(trace).unwrap();
        assert_eq!(row["renderNs"], json!([42, 90]));
        assert_eq!(row["stages"]["paint.render"]["maxNs"], 90);
        assert_eq!(row["stages"]["native.svgFill"]["calls"], 1);
        assert_eq!(row["stages"]["texture.svgOpaque"]["bytes"], 1024);
        assert_eq!(row["copiedBytes"], 0);
    }

    #[test]
    fn mode_isolation() {
        for m in MODES {
            let e = environment(m);
            assert_eq!(e["LIBGL_ALWAYS_SOFTWARE"], "1");
            for k in ["GRAPH", "FLOW", "CACHE"] {
                assert_eq!(
                    e.contains_key(&format!("SCORCH_EXPERIMENTAL_{k}")),
                    match k {
                        "GRAPH" => matches!(m, "graph" | "combined" | "baseCombined"),
                        "FLOW" => matches!(m, "flow" | "graph" | "combined" | "baseCombined"),
                        _ => matches!(m, "cache" | "combined" | "baseCombined"),
                    }
                );
            }
            if m == "servo" {
                assert_eq!(e.len(), 1);
            } else {
                assert_eq!(e["SCORCH_BENCH_RENDER"] == "optimized", LIVE.contains(&m));
            }
        }
    }
    #[test]
    fn live_draw_documents_require_complete_matching_workloads() {
        let mut page = json!({"title":"page", "images":15, "decoded":15, "broken":0});
        let original = live_draw_document(&page).unwrap();
        assert!(original.get("title").is_none());
        page["title"] = json!("other");
        assert_ne!(live_draw_document(&page).unwrap(), original);
        page["broken"] = json!(1);
        assert!(live_draw_document(&page).is_err());
        page["broken"] = json!(0);
        page["decoded"] = json!(1);
        assert!(live_draw_document(&page).is_err());
        page["images"] = json!(1);
        assert!(live_draw_document(&page).is_err());
    }

    #[test]
    fn upload_comparison_changes_one_setting_and_requires_proof() {
        let mut env = environment("immediate");
        assert_eq!(env.remove("SCORCH_BENCH_IMMEDIATE").as_deref(), Some("1"));
        assert_eq!(env, environment("default"));
        let render = "Scorch Render benchmark: optimized\n";
        let pbo = format!("{render}ScorchUpload pbo\nScorchDraw clear\n");
        let direct = format!("{render}ScorchUpload immediate\nScorchDraw clear\n");
        assert!(proof("default", &pbo.replace("clear", "off")).is_err());
        assert!(proof("default", &pbo.replace("ScorchDraw clear", "")).is_err());
        assert_eq!(proof("default", &pbo).unwrap()["upload"], "pbo");
        assert_eq!(proof("immediate", &direct).unwrap()["upload"], "immediate");
        assert!(proof("default", &direct).is_err());
        assert!(proof("immediate", &pbo).is_err());
        for mode in ["default", "immediate"] {
            assert!(proof(mode, render).is_err());
            assert!(proof(mode, &format!("{direct}{pbo}")).is_err());
        }
    }

    #[test]
    fn balanced_rotation() {
        for modes in [&LIVE[..], &MODES[..]] {
            let mut earlier = 0;
            for trial in 0..2 * modes.len() as i32 {
                let run = order(modes, trial);
                let pos = |mode: &str| run.iter().position(|&m| m == mode).unwrap();
                if pos("default") < pos("immediate") {
                    earlier += 1;
                }
            }
            assert_eq!(earlier, modes.len());
            for j in 0..modes.len() {
                assert_eq!(
                    (0..modes.len())
                        .map(|i| order(modes, i as i32)[j])
                        .collect::<BTreeSet<_>>()
                        .len(),
                    modes.len()
                );
            }
        }
        assert_eq!(
            (0..2 * LIVE.len() as i32)
                .map(|i| order(&LIVE, i))
                .collect::<BTreeSet<_>>()
                .len(),
            2 * LIVE.len()
        );
    }
    #[test]
    fn verify_policy_paths() {
        let render = "Scorch Render benchmark: optimized\n";
        let flow =
            "Scorch Flow benchmark: profile=tuned\nScorch Flow benchmark: admitted wait_us=7\n";
        let graph = "Scorch Graph: ranked resource\n";
        let cache = "Scorch Cache: partitioned key\n";
        let all = format!("{render}{flow}{graph}{cache}");
        assert_eq!(proof("servo", "").unwrap()["render"], "stock");
        assert_eq!(environment("baseline"), environment("default"));
        assert_eq!(environment("baseCombined"), environment("combined"));
        assert_eq!(proof("baseline", render).unwrap()["render"], "optimized");
        assert_eq!(proof("combined", &all).unwrap()["flowProcessAdmissions"], 1);
        for item in [flow, graph, cache, render] {
            assert!(proof("combined", &all.replace(item, "")).is_err());
        }
        for m in ["servo", "reference"] {
            assert!(proof(m, render).is_err());
        }
        let default = format!("{render}ScorchUpload pbo\nScorchDraw clear\n");
        assert_eq!(proof("default", &default).unwrap()["draw"], "clear");
        for item in [flow, graph, cache] {
            assert!(proof("default", &format!("{default}{item}")).is_err());
        }
    }
    #[test]
    fn scroll_intervals_require_a_complete_trace() {
        let intervals: Vec<_> = (1..=48).rev().collect();
        let row = scroll_metrics(&json!({"intervals":intervals})).unwrap();
        assert_eq!(row["scrollMedianMs"], 24.5);
        assert_eq!(row["scrollP95Ms"], 46.0);
        assert!(scroll_metrics(&json!({"intervals":[1, 2]})).is_err());
        assert!(scroll_metrics(&json!({"intervals":vec![0; 48]})).is_err());
        assert!(scroll_metrics(&json!({"error":"offset"})).is_err());
    }

    #[test]
    fn linux_cpu_ticks() {
        assert_eq!(
            ticks("12 (a ) b) S 1 2 3 4 5 6 7 8 9 10 31 16 9").unwrap(),
            47
        );
    }
    #[test]
    fn geometry_and_paint() {
        let mut a = json!({"origin":"http://localhost","title":"Colour atlas","text":99,"images":16,"swatches":16,"figureWidth":203,"broken":0,"firstPaintMs":11,"fcpMs":12,"loadMs":null});
        verify(&mut a, "http://localhost", true).unwrap();
        for key in [
            "origin",
            "images",
            "broken",
            "fcpMs",
            "firstPaintMs",
            "figureWidth",
        ] {
            let mut b = a.clone();
            b[key] = Value::Null;
            assert!(verify(&mut b, "http://localhost", true).is_err());
        }
    }
    #[test]
    fn warmup_separation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let args = Args {
            servo: root.join("servo"),
            scorch: root.join("scorch"),
            baseline: None,
            output: root.into(),
            fixture: root.join("unused"),
            live: false,
        };
        fs::write(&args.servo, "a").unwrap();
        fs::write(&args.scorch, "b").unwrap();
        fs::write(root.join("sample.png"), "png").unwrap();
        benchmark(&args,"http://localhost",|_,_,m,i|{
        Ok(states("atlas").into_iter().map(|s|json!({"mode":m,"state":s,"site":"atlas","trial":i,"pixels":"x","size":[800,600],
            "assetRequests":16,"navigationMs":if i<0 {9999} else {100},"screenshot":"sample.png"})).collect())
    }).unwrap();
        let read =
            |p: &str| serde_json::from_slice::<Value>(&fs::read(root.join(p)).unwrap()).unwrap();
        let manifest = read("manifest.json");
        let warm = manifest["warmups"].as_array().unwrap();
        let modes = MODES.len() - 2;
        assert_eq!(warm.len(), 2 * modes);
        assert!(warm.iter().all(|r| r["trial"] == -1));
        let rows = read("samples.json");
        assert_eq!(rows.as_array().unwrap().len(), 4 * modes * modes);
        assert!(rows
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["navigationMs"] == 100));
        assert!(!read("summary.json").to_string().contains("9999"));
    }
}
