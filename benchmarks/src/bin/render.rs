// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use clap::Parser;
use image::{
    codecs::gif::{GifEncoder, Repeat},
    Delay, Frame, ImageFormat, RgbImage, RgbaImage,
};
use scorch_bench::{markers, median, merge, p95, process_memory, save, Browser, BrowserArgs, Env};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    io::Cursor,
    path::Path,
    time::{Duration, Instant},
};

const MODES: [&str; 4] = ["reference", "optimized", "paced", "damage"];
const FRAMES: usize = 90;
const SCENE: &str = r###"
const total = arguments[0], png = arguments[1];
document.body.style.cssText = 'margin:0;overflow:hidden;background:#112233';
const tiles = [];
for (let i = 0; i < 192; i++) {
    const tile = document.createElement('div');
    const x = 8 + (i % 16) * 24;
    const y = 8 + Math.floor(i / 16) * 24;
    tile.style.cssText = 'position:absolute;width:18px;height:18px;left:' +
        x + 'px;top:' + y + 'px;background:' + (i % 2 ? '#038765' : '#ed7731');
    document.body.appendChild(tile);
    tiles.push(tile);
}
let frame = -10, last;
const intervals = [];
function draw() {
    const now = performance.now();
    if (frame > 0) intervals.push(now - last);
    last = now;
    for (let i = 0; i < tiles.length; i++) {
        const delta = frame === total ? 0 : (i + frame + 10) % 6;
        tiles[i].style.transform = 'translateX(' + delta + 'px)';
    }
    if (frame++ < total) {
        requestAnimationFrame(draw);
    } else {
        requestAnimationFrame(() => requestAnimationFrame(() => {
            window.scorchFrames = {intervals, count: tiles.length,
                width: tiles[0].getBoundingClientRect().width,
                left: tiles[0].getBoundingClientRect().left};
        }));
    }
}
// Decode a real RGBA image before timing the animation. A non-multiple
// of eight pixels exercises both full vector blocks and the Rust tail.
const image = new Image();
image.style.cssText = 'position:absolute;left:0;top:0';
image.onload = () => {
    if (image.naturalWidth === 127 && image.naturalHeight === 83) {
        requestAnimationFrame(draw);
    } else {
        window.scorchFrames = {error: 'wrong RGBA fixture dimensions'};
    }
};
image.onerror = () => { window.scorchFrames = {error: 'RGBA fixture failed to load'}; };
document.body.prepend(image);
image.src = png;
return true;
"###;
const SCROLL: &str = r###"
const total = arguments[0], png = arguments[1];
document.body.replaceChildren();
const feed = document.createElement('div');
feed.style.cssText = 'height:540px;width:720px;overflow:auto;scroll-behavior:auto';
document.body.appendChild(feed);
const image = new Image();
image.onload = () => {
    for (let i = 0; i < 200; ++i) {
        const row = document.createElement('div');
        row.style.cssText = 'height:100px;display:flex;align-items:center;color:white;' +
            'font:18px sans-serif;background:rgb(' + (20 + i % 160) + ',47,79)';
        const thumb = image.cloneNode();
        thumb.style.cssText = 'width:127px;height:83px;margin:0 24px';
        row.append(thumb, document.createTextNode('Image ' + i + '   /   Scorch Render'));
        feed.appendChild(row);
    }
    let frame = -10, last;
    const intervals = [], offsets = [];
    function draw() {
        const now = performance.now();
        if (frame > 0) intervals.push(now - last);
        last = now;
        feed.scrollTop = Math.max(0, frame) * 40;
        if (frame > 0) offsets.push(feed.scrollTop);
        if (frame++ < total) {
            requestAnimationFrame(draw);
        } else {
            requestAnimationFrame(() => requestAnimationFrame(() => {
                window.scorchScroll = {intervals, offsets, top: feed.scrollTop,
                    rows: feed.children.length, height: feed.scrollHeight};
            }));
        }
    }
    requestAnimationFrame(draw);
};
image.onerror = () => { window.scorchScroll = {failed: true}; };
image.src = png;
return true;
"###;

fn stats(row: &Value, scroll: bool) -> Result<Value> {
    ensure!(row.get("error").is_none(), "Scene reported an error");
    let v: Vec<_> = row["intervals"]
        .as_array()
        .context("Missing frame intervals")?
        .iter()
        .map(|n| n.as_f64().filter(|v| *v >= 0.0).context("Invalid interval"))
        .collect::<Result<_>>()?;
    ensure!(
        v.len() == FRAMES && median(v.clone()) > 0.0,
        "Unresolved frame timing"
    );
    let mut out = json!({"medianMs":median(v.clone()),"p95Ms":p95(v.clone()),"intervals":v,
        "over33ms":v.iter().filter(|&&n|n>1000.0/30.0).count()});
    if scroll {
        ensure!(
            row["rows"] == 200
                && row["height"] == 20000
                && row["top"] == FRAMES * 40
                && row["offsets"] == json!((1..=FRAMES).map(|i| 40 * i).collect::<Vec<_>>()),
            "Invalid scroll positions"
        );
        out["callbackHz"] = json!(1000.0 * FRAMES as f64 / v.iter().sum::<f64>());
        out["over16ms"] = json!(v.iter().filter(|&&n| n > 1000.0 / 60.0).count());
    } else {
        ensure!(
            row["count"] == 192
                && row["width"].as_f64() == Some(18.0)
                && row["left"].as_f64() == Some(8.0),
            "Incorrect scene geometry"
        );
    }
    Ok(out)
}

fn fixture() -> Result<String> {
    let img = RgbaImage::from_fn(127, 83, |x, y| {
        image::Rgba([(x * 7) as u8, (y * 13) as u8, 173, (x + y * 11) as u8])
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(buf.into_inner())
    ))
}

fn animation(browser: &Browser, dir: &Path, name: &str) -> Result<()> {
    let bg = RgbImage::from_pixel(128, 128, image::Rgb([36, 104, 136]));
    let mut patch = bg.clone();
    for y in 32..48 {
        for x in 32..48 {
            patch.put_pixel(x, y, image::Rgb([255, 170, 0]));
        }
    }
    let mut data = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut data);
        enc.set_repeat(Repeat::Infinite)?;
        for frame in [&bg, &patch] {
            let rgba = RgbaImage::from_fn(128, 128, |x, y| {
                let [r, g, b] = frame.get_pixel(x, y).0;
                image::Rgba([r, g, b, 255])
            });
            enc.encode_frame(Frame::from_parts(
                rgba,
                0,
                0,
                Delay::from_numer_denom_ms(300, 1),
            ))?;
        }
    }
    let url = format!("data:image/gif;base64,{}", STANDARD.encode(data));
    browser.execute("const img=new Image(); img.onload=()=>{window.gifReady=true;}; document.body.replaceChildren(img); img.src=arguments[0]; return true;",json!([url]))?;
    browser.wait("return !!window.gifReady;", 15)?;
    let start = Instant::now();
    let mut states = vec![];
    while states.len() < 3 {
        ensure!(
            start.elapsed().as_secs() < 20,
            "Missing animation transition"
        );
        let png = browser.screenshot()?;
        let img = image::load_from_memory(&png)?
            .crop_imm(0, 0, 128, 128)
            .into_rgb8();
        let state = if img == bg {
            Some(0)
        } else if img == patch {
            Some(1)
        } else if states.is_empty() && img.pixels().all(|p| p.0 == [17, 34, 51]) {
            None
        } else {
            fs::write(dir.join(format!("{name}-invalid.gif-frame.png")), png)?;
            anyhow::bail!("Animated patch mismatch");
        };
        if let Some(i) = state {
            if states.last() != Some(&i) {
                fs::write(dir.join(format!("{name}-animation-{i}.png")), png)?;
                states.push(i);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn environment(mode: &str) -> Env {
    let mut env = Env::new();
    env.insert(
        "SCORCH_BENCH_RENDER".into(),
        if mode == "reference" {
            "reference"
        } else {
            "optimized"
        }
        .into(),
    );
    env.insert(
        "SCORCH_EXPERIMENTAL_DAMAGE".into(),
        u8::from(mode == "damage").to_string(),
    );
    if mode == "paced" {
        env.insert("SCORCH_EXPERIMENTAL_PACING".into(), "1".into());
    }
    env
}

fn experiments(log: &str, mode: &str, i: usize) -> Result<()> {
    let timer = if mode == "paced" { "paced" } else { "default" };
    ensure!(
        markers(log, "Scorch software timer: ").collect::<BTreeSet<_>>() == BTreeSet::from([timer]),
        "Unexpected software timer for {mode}"
    );
    if mode != "damage" {
        ensure!(!log.contains("Scorch texture damage:"), "Unexpected damage");
    } else if i == 0 {
        ensure!(
            log.contains("Scorch texture damage: 32,32,48,48"),
            "Missing 16x16 damage proof"
        );
    }
    Ok(())
}

fn pixel_backend(log: &str, painter: &str, avx2: bool) -> Result<&'static str> {
    let name = if painter == "optimized" && avx2 {
        "avx2"
    } else if painter == "optimized" && log.contains("Scorch RGBA8 backend: neon") {
        "neon"
    } else if painter == "optimized" && log.contains("Scorch RGBA8 backend: blood") {
        "blood"
    } else {
        "scalar"
    };
    ensure!(
        log.contains(&format!("Scorch RGBA8 backend: {name}")),
        "Missing {name} pixel backend"
    );
    Ok(name)
}

fn trial(args: &BrowserArgs, mode: &str, i: usize) -> Result<Value> {
    let name = format!("{i}-{mode}");
    let dir = &args.output;
    let log = dir.join(format!("{name}.log"));
    fs::write(&log, "")?;
    let env = environment(mode);
    let painter = env["SCORCH_BENCH_RENDER"].clone();
    let b = Browser::open(&args.binary, &args.cwd, env, Some(&log))?;
    b.navigate("data:text/html,%3C!doctype%20html%3E%3Cbody%3E", 45)?;
    let inputs = json!([FRAMES, fixture()?]);
    b.execute(SCENE, inputs.clone())?;
    let mut row = stats(&b.wait("return window.scorchFrames || null;", 60)?, false)?;
    let (hash, size) = b.capture(&dir.join(format!("{name}.png")))?;
    let before = process_memory(b.pid());
    b.execute(SCROLL, inputs)?;
    let mut feed = stats(&b.wait("return window.scorchScroll || null;", 60)?, true)?;
    feed["beforeKiB"] = before;
    feed["afterKiB"] = process_memory(b.pid());
    let (shash, ssize) = b.capture(&dir.join(format!("{name}-scroll.png")))?;
    merge(&mut feed, json!({"pixels":shash,"size":ssize}));
    if i == 0 {
        animation(&b, dir, &name)?;
    }
    let messages = b.finish()?;
    ensure!(
        messages.contains(&format!("Scorch Render benchmark: {painter}")),
        "Missing painter proof"
    );
    let avx2 = fs::read_to_string("/proc/cpuinfo")
        .map(|s| s.split_whitespace().any(|k| k == "avx2"))
        .unwrap_or_else(|_| messages.contains("Scorch RGBA8 backend: avx2"));
    let backend = pixel_backend(&messages, &painter, avx2)?;
    experiments(&messages, mode, i)?;
    merge(
        &mut row,
        json!({"mode":mode,"trial":i,"pixels":hash,"size":size,"rgbaBackend":backend,"scroll":feed}),
    );
    Ok(row)
}

fn compare(rows: &[Value], a: &str, b: &str, scroll: bool) -> Result<Value> {
    let mut out = json!({});
    for k in ["medianMs", "p95Ms"] {
        let mut ratios = vec![];
        for x in rows.iter().filter(|r| r["mode"] == a) {
            let y = rows
                .iter()
                .find(|r| r["mode"] == b && r["trial"] == x["trial"])
                .context("Missing render pair")?;
            let (x, y) = if scroll {
                (&x["scroll"], &y["scroll"])
            } else {
                (x, y)
            };
            ensure!(
                x["pixels"] == y["pixels"] && x["size"] == y["size"],
                "Rendered pixels differ for {a} and {b}"
            );
            ratios.push(y[k].as_f64().unwrap() / x[k].as_f64().unwrap());
        }
        ensure!(!ratios.is_empty(), "Missing {a} samples");
        out[k] = json!(median(ratios));
    }
    Ok(out)
}

fn summary(rows: &[Value]) -> Result<Value> {
    let mut out = json!({});
    for m in MODES {
        let feeds: Vec<_> = rows
            .iter()
            .filter(|r| r["mode"] == m)
            .map(|r| &r["scroll"])
            .collect();
        for k in [
            "medianMs",
            "p95Ms",
            "over16ms",
            "over33ms",
            "callbackHz",
            "VmHWM",
            "VmRSS",
        ] {
            let mem = k.starts_with("Vm");
            let values: Option<Vec<_>> = feeds
                .iter()
                .map(|r| {
                    if mem {
                        r["afterKiB"][k].as_f64()
                    } else {
                        r[k].as_f64()
                    }
                })
                .collect();
            if let Some(v) = values {
                ensure!(!v.is_empty(), "Missing {m}");
                out["scroll"][m][if mem { format!("{k}KiB") } else { k.into() }] = json!(median(v));
            }
        }
    }
    for (a, b, suffix) in [
        ("reference", "optimized", "OptimizedOverReference"),
        ("optimized", "paced", "PacedOverOptimized"),
        ("optimized", "damage", "DamageOverOptimized"),
    ] {
        for (prefix, scroll) in [("paired", false), ("scroll", true)] {
            out[format!("{prefix}IntervalRatios{suffix}")] = compare(rows, a, b, scroll)?;
        }
    }
    Ok(out)
}

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    browser: BrowserArgs,
}
fn main() -> Result<()> {
    let args = Args::parse().browser;
    fs::create_dir_all(&args.output)?;
    let mut rows = vec![];
    for i in 0..5 {
        let mut order = MODES;
        order.rotate_left(i / 2);
        if i % 2 == 1 {
            order.reverse();
        }
        for mode in order {
            rows.push(trial(&args, mode, i)?);
            save(args.output.join("samples.json"), &json!(rows))?;
        }
    }
    let data = summary(&rows)?;
    println!("{data}");
    save(args.output.join("summary.json"), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_isolate_experiments() {
        for m in MODES {
            let e = environment(m);
            assert_eq!(e.contains_key("SCORCH_EXPERIMENTAL_PACING"), m == "paced");
            assert_eq!(e["SCORCH_EXPERIMENTAL_DAMAGE"] == "1", m == "damage");
            assert_eq!(e["SCORCH_BENCH_RENDER"] == "reference", m == "reference");
        }
    }
    #[test]
    fn timer_and_damage_proof() {
        let d = "Scorch software timer: default\n";
        let p = "Scorch software timer: paced\n";
        let damage = format!("{d}Scorch texture damage: 32,32,48,48\n");
        for (log, m) in [(d, "optimized"), (p, "paced"), (damage.as_str(), "damage")] {
            experiments(log, m, 0).unwrap();
        }
        for (log, m) in [
            ("", "reference"),
            (d, "paced"),
            (p, "optimized"),
            (&damage, "optimized"),
            (d, "damage"),
            (&format!("{d}{p}"), "paced"),
        ] {
            assert!(experiments(log, m, 0).is_err());
        }
    }
    #[test]
    fn pixel_proof() {
        let scalar = "Scorch RGBA8 backend: scalar";
        let native = "Scorch RGBA8 backend: avx2";
        assert_eq!(
            pixel_backend("Scorch RGBA8 backend: neon", "optimized", false).unwrap(),
            "neon"
        );
        assert_eq!(
            pixel_backend("Scorch RGBA8 backend: blood", "optimized", false).unwrap(),
            "blood"
        );
        pixel_backend(scalar, "reference", true).unwrap();
        pixel_backend(scalar, "optimized", false).unwrap();
        pixel_backend(native, "optimized", true).unwrap();
        for (log, m) in [
            ("", "optimized"),
            (scalar, "optimized"),
            (native, "reference"),
        ] {
            assert!(pixel_backend(log, m, true).is_err());
        }
        assert!(stats(&json!({"error":"fixture failed"}), false).is_err());
    }
    #[test]
    fn frame_statistics() {
        let mut v = vec![16; 85];
        v.extend([36; 5]);
        let mut row = json!({"width":18,"left":8,"count":192,"intervals":v});
        let s = stats(&row, false).unwrap();
        assert_eq!(s["medianMs"], 16.0);
        assert_eq!(s["p95Ms"], 36.0);
        assert_eq!(s["over33ms"], 5);
        for v in [
            json!(vec![0; FRAMES]),
            json!(vec![1; FRAMES - 1]),
            json!(vec![Value::Null; FRAMES]),
        ] {
            row["intervals"] = v;
            assert!(stats(&row, false).is_err());
        }
    }
    #[test]
    fn scroll_requires_real_motion() {
        let row = json!({"rows":200,"height":20000,"top":3600,"intervals":vec![10;FRAMES],"offsets":(1..=FRAMES).map(|i|40*i).collect::<Vec<_>>()});
        let mut feed = stats(&row, true).unwrap();
        assert_eq!(feed["callbackHz"], 100.0);
        merge(
            &mut feed,
            json!({"afterKiB":{"VmRSS":120,"VmHWM":150},"pixels":"x","size":[800,600]}),
        );
        let rows:Vec<_>=MODES.iter().map(|m|json!({"mode":m,"scroll":feed,"trial":0,"medianMs":1,"p95Ms":2,"pixels":"x","size":[800,600]})).collect();
        assert_eq!(
            summary(&rows).unwrap()["scroll"]["optimized"]["VmHWMKiB"],
            150.0
        );
        for k in ["rows", "offsets", "top", "intervals"] {
            let mut r = row.clone();
            r[k] = json!(0);
            assert!(stats(&r, true).is_err());
        }
    }
    #[test]
    fn reject_pixel_mismatch() {
        let mut rows:Vec<_>=MODES.into_iter().zip([32,24,12,8]).map(|(m,n)|json!({"trial":0,"mode":m,"medianMs":16,"p95Ms":n,"pixels":"abc","size":[800,600]})).collect();
        rows.reverse();
        assert_eq!(
            compare(&rows, "reference", "optimized", false).unwrap()["p95Ms"],
            0.75
        );
        assert_eq!(
            compare(&rows, "optimized", "paced", false).unwrap()["p95Ms"],
            0.5
        );
        rows[2]["pixels"] = json!("changed");
        assert!(compare(&rows, "reference", "optimized", false).is_err());
        assert!(compare(&rows, "optimized", "paced", false).is_err());
    }
}
