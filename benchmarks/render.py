#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare identical WebDriver scenes with the original and optimized painter."""
import argparse
import base64
import contextlib
import hashlib
import io
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

from run import free_port, request, stop, wait_until

FRAMES = 90
MODES = ("reference", "optimized", "paced", "damage")
SCENE = """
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
"""


# Exercise repeated image use, scrolling, clipping and newly exposed rows.
# Read the actual viewport after each scroll instead of measuring a JS loop.
SCROLL = """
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
"""


def process_memory(pid):
    """Linux main process resident memory (KiB), not total GPU or child memory."""
    try:
        lines = Path(f"/proc/{pid}/status").read_text().splitlines()
    except OSError:
        return {}
    return {line.split(":")[0]: int(line.split()[1]) for line in lines
            if line.startswith(("VmRSS:", "VmHWM:"))}


def scroll_stats(result):
    if (result.get("rows"), result.get("height"), result.get("top")) != (200, 20000, FRAMES * 40):
        raise ValueError(f"Invalid feed geometry: {result.get('top')}")
    if result["offsets"] != list(range(40, 40 * FRAMES + 1, 40)):
        raise ValueError("Scroll positions diverged")
    values = result["intervals"]
    return {**interval_stats(values), "callbackHz": 1000 / statistics.mean(values),
            "over16ms": sum(x > 1000 / 60 for x in values), "intervals": values}


def rgba_fixture():
    from PIL import Image
    image = Image.new("RGBA", (127, 83))
    image.putdata([((x * 7) % 256, (y * 13) % 256, 173, (x + y * 11) % 256)
                   for y in range(image.height) for x in range(image.width)])
    data = io.BytesIO()
    image.save(data, format="PNG")
    return "data:image/png;base64," + base64.b64encode(data.getvalue()).decode("ascii")


def pixel_backend(log, mode, avx2):
    expected = "avx2" if mode == "optimized" and avx2 else "scalar"
    if mode == "optimized" and not avx2 and b"Scorch RGBA8 backend: neon" in log:
        expected = "neon"
    if f"Scorch RGBA8 backend: {expected}".encode() not in log:
        raise RuntimeError(f"Missing RGBA8 proof for {mode} ({expected})")
    return expected


def frame_stats(result):
    if "error" in result:
        raise ValueError(result["error"])
    values = result["intervals"]
    if (result["count"], result["width"], result["left"]) != (192, 18, 8):
        raise ValueError("Incorrect final scene geometry")
    return interval_stats(values)


def interval_stats(values):
    if len(values) != FRAMES or any(not math.isfinite(n) or n < 0 for n in values):
        raise ValueError("Invalid frame intervals")
    if statistics.median(values) <= 0:
        raise ValueError("Unresolved frame timing")
    return {"medianMs": statistics.median(values),
            "p95Ms": sorted(values)[math.ceil(.95 * FRAMES) - 1],
            "over33ms": sum(x > 1000 / 30 for x in values)}


def pixels(png):
    from PIL import Image
    with Image.open(io.BytesIO(png)) as image:
        image = image.convert("RGB")
        colors = image.getcolors(8)
        if (colors is not None and len(colors) < 3) or image.width < 128 or image.height < 128:
            raise ValueError("Blank or unexpectedly small WebDriver screenshot")
        return hashlib.sha256(image.tobytes()).hexdigest(), image.size


def animation_probe(base, path, output, name):
    """Check a full frame, a small patch and the return transition."""
    from PIL import Image, ImageDraw
    background = Image.new("RGB", (128, 128), "#246888")
    patch = background.copy()
    ImageDraw.Draw(patch).rectangle((32, 32, 47, 47), fill="#ffaa00")
    data = io.BytesIO()
    background.save(data, "GIF", save_all=True, append_images=[patch], duration=300, loop=0)
    url = "data:image/gif;base64," + base64.b64encode(data.getvalue()).decode("ascii")
    request(base, path + "/execute/sync", {"script": """
        const img = new Image();
        img.onload = () => {window.gifReady = true;};
        document.body.replaceChildren(img);
        img.src = arguments[0];
        return true;
    """, "args": [url]})
    wait_until(lambda: request(base, path + "/execute/sync", {
        "script": "return !!window.gifReady;", "args": []}), 15)
    expected = [background.tobytes(), patch.tobytes()]
    states = []

    def observe():
        png = base64.b64decode(request(base, path + "/screenshot"))
        with Image.open(io.BytesIO(png)) as image:
            raw = image.crop((0, 0, 128, 128)).convert("RGB").tobytes()
        if raw not in expected:
            # A screenshot taken just after onload might precede the first paint.
            if not states and raw == bytes((17, 34, 51)) * (128 * 128):
                return False
            (output / (name + "-invalid.gif-frame.png")).write_bytes(png)
            raise ValueError("Unexpected pixels outside or inside the animated patch")
        state = expected.index(raw)
        if not states or states[-1] != state:
            (output / f"{name}-animation-{state}.png").write_bytes(png)
            states.append(state)
        return len(states) >= 3

    wait_until(observe, 20)


def scroll_summary(rows):
    result = {}
    for mode in MODES:
        feeds = [row["scroll"] for row in rows if row["mode"] == mode]
        stats = {key: statistics.median(r[key] for r in feeds)
                 for key in ("medianMs", "p95Ms", "over16ms", "over33ms", "callbackHz")}
        for key in ("VmHWM", "VmRSS"):
            if all(key in r["afterKiB"] for r in feeds):
                stats[key + "KiB"] = statistics.median(r["afterKiB"][key] for r in feeds)
        result[mode] = stats
    return result


def trial_env(mode, environ):
    if mode not in MODES:
        raise ValueError(f"Unknown render mode: {mode}")
    env = {k: v for k, v in environ.items() if not k.startswith("SCORCH_")}
    env["SCORCH_BENCH_RENDER"] = "reference" if mode == "reference" else "optimized"
    if mode == "paced":
        env["SCORCH_EXPERIMENTAL_PACING"] = "1"
    # Explicitly isolate the partial upload path even when enabled by default.
    env["SCORCH_EXPERIMENTAL_DAMAGE"] = "1" if mode == "damage" else "0"
    return env


def verify_experiments(messages, mode, index):
    expected = b"paced" if mode == "paced" else b"default"
    timers = {line.split(b"Scorch software timer: ")[1] for line in messages.splitlines()
              if b"Scorch software timer: " in line}
    if timers != {expected}:
        raise RuntimeError(f"Missing or unexpected software timer for {mode}")
    if mode != "damage" and b"Scorch texture damage:" in messages:
        raise RuntimeError(f"Unexpected animated texture update for {mode}")
    if index == 0 and mode == "damage" and b"Scorch texture damage: 32,32,48,48" not in messages:
        raise RuntimeError("No proof of the 16 by 16 animated texture update")


def trial(binary, cwd, output, index, mode):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = trial_env(mode, os.environ)
    painter = env["SCORCH_BENCH_RENDER"]
    name = f"{index}-{mode}"
    log = output / (name + ".log")
    with tempfile.TemporaryDirectory(prefix="scorch-render-") as profile, log.open("wb") as stream:
        proc = subprocess.Popen([str(binary), "--headless", f"--webdriver={port}",
                                 "--config-dir", profile, "about:blank"],
                                env=env, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT)
        session = None
        try:
            def ready():
                if proc.poll() is not None:
                    raise RuntimeError(f"Servo exited early, see {log}")
                return request(base, "/status", timeout=2)
            wait_until(ready, 60)
            session = request(base, "/session", {"capabilities": {
                "alwaysMatch": {}, "firstMatch": [{}]}})["sessionId"]
            path = f"/session/{session}"
            request(base, path + "/url", {"url": "data:text/html,%3C!doctype%20html%3E%3Cbody%3E"})
            request(base, path + "/execute/sync", {"script": SCENE, "args": [FRAMES, rgba_fixture()]})
            result = wait_until(lambda: request(base, path + "/execute/sync", {
                "script": "return window.scorchFrames || null;", "args": []}), 60)
            stats = frame_stats(result)
            png = base64.b64decode(request(base, path + "/screenshot"))
            (output / (name + ".png")).write_bytes(png)
            digest, size = pixels(png)
            before = process_memory(proc.pid)
            request(base, path + "/execute/sync", {"script": SCROLL, "args": [FRAMES, rgba_fixture()]})
            scroll = wait_until(lambda: request(base, path + "/execute/sync", {
                "script": "return window.scorchScroll || null;", "args": []}), 60)
            feed = scroll_stats(scroll)
            feed["beforeKiB"] = before
            feed["afterKiB"] = process_memory(proc.pid)
            png = base64.b64decode(request(base, path + "/screenshot"))
            (output / (name + "-scroll.png")).write_bytes(png)
            feed["pixels"], feed["size"] = pixels(png)
            if index == 0:
                animation_probe(base, path, output, name)
        finally:
            if session:
                with contextlib.suppress(Exception):
                    request(base, f"/session/{session}", method="DELETE", timeout=5)
            stop(proc)
    messages = log.read_bytes()
    if f"Scorch Render benchmark: {painter}".encode() not in messages:
        raise RuntimeError(f"Missing painter proof for {mode}")
    # On Linux CI require assembly on capable hosts. Elsewhere record the
    # selected backend without assuming all hosts expose /proc/cpuinfo.
    info = Path("/proc/cpuinfo")
    avx2 = ("avx2" in info.read_text().split() if info.exists()
            else b"Scorch RGBA8 backend: avx2" in messages)
    backend = pixel_backend(messages, painter, avx2)
    verify_experiments(messages, mode, index)
    return {"mode": mode, "trial": index, "pixels": digest, "size": size,
            "rgbaBackend": backend, "scroll": feed,
            **stats, "intervals": result["intervals"]}


def compare(rows, baseline="reference", candidate="optimized"):
    samples = {(r["trial"], r["mode"]): r for r in rows}
    timings = {"medianMs": [], "p95Ms": []}
    for index in sorted({r["trial"] for r in rows}):
        a, b = samples[index, baseline], samples[index, candidate]
        if a["pixels"] != b["pixels"] or a["size"] != b["size"]:
            raise ValueError(f"Rendered pixels differ in trial {index}: {baseline} vs {candidate}")
        for metric in timings:
            timings[metric].append(b[metric] / a[metric])
    return {name: statistics.median(values) for name, values in timings.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--cwd", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    rows = []
    # Rotate and reverse to spread cold starts across the four configurations.
    for i in range(5):
        offset = i // 2
        modes = MODES[offset:] + MODES[:offset]
        for mode in (modes if i % 2 == 0 else reversed(modes)):
            rows.append(trial(args.binary.resolve(), args.cwd.resolve(), args.output, i, mode))
            (args.output / "samples.json").write_text(json.dumps(rows, indent=2))
    scroll_rows = [dict(row["scroll"], trial=row["trial"], mode=row["mode"]) for row in rows]
    summary = {"pairedIntervalRatiosOptimizedOverReference": compare(rows),
               "scrollIntervalRatiosOptimizedOverReference": compare(scroll_rows),
               "scroll": scroll_summary(rows)}
    for experiment in ("paced", "damage"):
        suffix = experiment.title() + "OverOptimized"
        summary["pairedIntervalRatios" + suffix] = compare(rows, "optimized", experiment)
        summary["scrollIntervalRatios" + suffix] = compare(scroll_rows, "optimized", experiment)
    print(json.dumps(summary), flush=True)
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
