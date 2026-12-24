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
    if f"Scorch RGBA8 backend: {expected}".encode() not in log:
        raise RuntimeError(f"Missing RGBA8 proof for {mode} ({expected})")
    return expected


def frame_stats(result):
    if "error" in result:
        raise ValueError(result["error"])
    values = result["intervals"]
    if (result["count"], result["width"], result["left"]) != (192, 18, 8):
        raise ValueError("Incorrect final scene geometry")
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


def trial(binary, cwd, output, index, mode):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = {k: v for k, v in os.environ.items() if not k.startswith("SCORCH_")}
    env["SCORCH_BENCH_RENDER"] = mode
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
        finally:
            if session:
                with contextlib.suppress(Exception):
                    request(base, f"/session/{session}", method="DELETE", timeout=5)
            stop(proc)
    messages = log.read_bytes()
    if f"Scorch Render benchmark: {mode}".encode() not in messages:
        raise RuntimeError(f"Missing painter proof for {mode}")
    # On Linux CI require assembly on capable hosts. Elsewhere record the
    # selected backend without assuming all hosts expose /proc/cpuinfo.
    info = Path("/proc/cpuinfo")
    avx2 = ("avx2" in info.read_text().split() if info.exists()
            else b"Scorch RGBA8 backend: avx2" in messages)
    backend = pixel_backend(messages, mode, avx2)
    return {"mode": mode, "trial": index, "pixels": digest, "size": size,
            "rgbaBackend": backend,
            **stats, "intervals": result["intervals"]}


def compare(rows):
    samples = {(r["trial"], r["mode"]): r for r in rows}
    timings = {"medianMs": [], "p95Ms": []}
    for index in sorted({r["trial"] for r in rows}):
        a, b = samples[index, "reference"], samples[index, "optimized"]
        if a["pixels"] != b["pixels"] or a["size"] != b["size"]:
            raise ValueError(f"Rendered pixels differ in trial {index}")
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
    for i in range(5):
        modes = ["reference", "optimized"]
        for mode in (modes if i % 2 == 0 else reversed(modes)):
            rows.append(trial(args.binary.resolve(), args.cwd.resolve(), args.output, i, mode))
            (args.output / "samples.json").write_text(json.dumps(rows, indent=2))
    summary = {"pairedIntervalRatiosOptimizedOverReference": compare(rows)}
    print(json.dumps(summary), flush=True)
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
