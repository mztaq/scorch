#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare pinned Linux production packages on one runner, one process at a time."""
import argparse
import base64
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time
from urllib.parse import urlsplit
from urllib.request import urlopen

from flow_sites import SITES
from render import pixels, process_memory
from run import free_port, request, stop, verify_flow, wait_until

# Only the default and combined modes have the normal Render path. Graph ranks
# requests at the Flow gate, so measure its incremental cost relative to Flow.
FEATURES = {
    "servo": (),
    "reference": (),
    "flow": ("FLOW",),
    "graph": ("FLOW", "GRAPH"),
    "cache": ("CACHE",),
    "default": (),
    "combined": ("FLOW", "GRAPH", "CACHE"),
}
LIVE = ("servo", "default", "combined")
SCRIPT = """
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
  loadMs: nav?.loadEventEnd || null};
"""


def environment(mode, environ):
    env = {k: v for k, v in environ.items() if not k.startswith(
        ("SCORCH_", "IGNITE_", "GITHUB_", "ACTIONS_", "RUNNER_"))}
    env["LIBGL_ALWAYS_SOFTWARE"] = "1"
    if mode != "servo":
        env["SCORCH_BENCH_RENDER"] = "optimized" if mode in ("default", "combined") else "reference"
        env["SCORCH_BENCH_FLOW"] = "1"
        env["SCORCH_BENCH_POLICIES"] = "1"
        for feature in FEATURES[mode]:
            env["SCORCH_EXPERIMENTAL_" + feature] = "1"
    return env


def proof(mode, log):
    env = environment(mode, {})
    painter = {line.split(b"Scorch Render benchmark: ")[1].strip().decode()
               for line in log.splitlines() if b"Scorch Render benchmark: " in line}
    if painter != ({env["SCORCH_BENCH_RENDER"]} if mode != "servo" else set()):
        raise ValueError("Unexpected Render path")
    observed = {"GRAPH": b"Scorch Graph: ranked resource" in log,
                "CACHE": b"Scorch Cache: partitioned key" in log}
    for feature, active in observed.items():
        if active != (feature in FEATURES[mode]):
            raise ValueError(f"Unexpected {feature} path")
    profile = "ignite-flow" if "FLOW" in FEATURES[mode] else "stock-flow"
    return {**verify_flow(profile, log), **observed, "render": next(iter(painter), "stock")}


def cpu_ms(pid):
    # /proc/PID/stat aggregates all threads in the browser process. Field 2
    # (the comm in parentheses) may include spaces or closing parentheses.
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) * 1000 / os.sysconf("SC_CLK_TCK")


def assets(origin):
    with urlopen(origin + "/asset-count", timeout=3) as response:
        return int(response.read())


def verify_page(data, origin, local):
    if data["origin"] != origin or not data["title"].strip() or data["text"] < 50:
        raise ValueError("Missing document or unexpected origin")
    if local and (data["title"], data["swatches"], data["images"], data["figureWidth"],
                  data["broken"]) != ("Colour atlas", 16, 16, 203, 0):
        raise ValueError("Incorrect fixture images or geometry")
    for key in ("firstPaintMs", "fcpMs", "loadMs"):
        v = data[key]
        if v is not None and (not math.isfinite(v) or v <= 0):
            data[key] = None
    if local and (data["firstPaintMs"] is None or data["fcpMs"] is None):
        raise ValueError("Missing fixture paint timing")


def navigate(base, path, pid, url, local, output, name):
    target = urlsplit(url)
    origin = f"{target.scheme}://{target.netloc}"
    count = assets(origin) if local else None
    cpu = cpu_ms(pid)
    start = time.perf_counter()
    request(base, path + "/url", {"url": url}, timeout=60)
    elapsed = (time.perf_counter() - start) * 1000
    cpu = cpu_ms(pid) - cpu
    memory = process_memory(pid)
    # Wait for two animation callbacks before taking a screenshot. These and
    # the WebDriver reads below are excluded from navigation wall time and CPU.
    request(base, path + "/execute/sync", {"script": """
      window.scorchSettled = false;
      requestAnimationFrame(() => requestAnimationFrame(() => window.scorchSettled = true));
      return true;
    """, "args": []})
    row = wait_until(lambda: request(base, path + "/execute/sync", {
        "script": "if (!window.scorchSettled) return null;" + SCRIPT, "args": []}), 12)
    png = base64.b64decode(request(base, path + "/screenshot"))
    (output / (name + ".png")).write_bytes(png)
    digest, size = pixels(png)
    verify_page(row, origin, local)
    if local:
        row["assetRequests"] = assets(origin) - count
    # Neither external document text nor arbitrary titles enter summaries.
    row["titleHash"] = hashlib.sha256(row.pop("title").encode()).hexdigest()
    return {**row, "navigationMs": elapsed, "cpuMs": cpu, "rssMiB": memory["VmRSS"] / 1024,
            "screenshot": name + ".png", "pixels": digest, "size": list(size)}


def visit(browser, output, mode, site, url, trial):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    local = site == "atlas"
    rows = []
    with tempfile.TemporaryDirectory() as profile, tempfile.TemporaryFile() as log:
        env = environment(mode, os.environ)
        start = time.perf_counter()
        proc = subprocess.Popen([str(browser), "--headless", f"--webdriver={port}",
                                 "--config-dir", profile, "about:blank"], cwd=browser.parent,
                                env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = start + 60
            while True:
                if proc.poll() is not None or time.perf_counter() > deadline:
                    raise RuntimeError("Browser failed to start")
                try:
                    if request(base, "/status", timeout=2).get("ready"):
                        break
                except OSError:
                    pass
                time.sleep(.005)
            startup = (time.perf_counter() - start) * 1000
            session = request(base, "/session", {"capabilities": {
                "alwaysMatch": {}, "firstMatch": [{}]}})["sessionId"]
            path = f"/session/{session}"
            for state in (("first", "repeat") if local else ("first",)):
                target = url + "?visit=" + state if local else url
                name = f"{site}-{trial}-{mode}-{state}"
                data = navigate(base, path, proc.pid, target, local, output, name)
                rows.append({**data, "site": site, "trial": trial, "mode": mode, "state": state,
                             "startupMs": startup if state == "first" else None})
        finally:
            # The disposable session has no state to save. Some builds leave
            # the WebDriver listener running after the last window closes.
            proc.terminate()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)
        log.seek(0)
        evidence = proof(mode, log.read())
        for row in rows:
            row["processProof"] = evidence
    return rows


def order(modes, index):
    modes = list(modes)
    # Across six live rounds, visit all permutations of the three browsers.
    if (index // len(modes)) % 2:
        modes.reverse()
    offset = index % len(modes)
    return modes[offset:] + modes[:offset]


def benchmark(args, local_url):
    from browser_report import save, summarize
    from browser_page import page

    output = args.output
    programs = {"servo": args.servo.resolve(), "scorch": args.scorch.resolve()}
    fingerprints = {name: hashlib.sha256(path.read_bytes()).hexdigest()
                    for name, path in programs.items()}
    if len(set(fingerprints.values())) != 2:
        raise ValueError("Stock Servo and Scorch must be different binaries")
    manifest = {"revision": Path(__file__).resolve().parents[1].joinpath(
        "engine/servo-revision.txt").read_text().strip(), "sha256": fingerprints,
        "commit": os.environ.get("GITHUB_SHA"), "machine": os.uname().machine,
        "runnerImage": os.environ.get("ImageVersion"), "cpuCount": os.cpu_count(),
        "clockTicksPerSecond": os.sysconf("SC_CLK_TCK"), "features": FEATURES,
        "live": args.live, "softwareGL": True, "warmups": []}
    cases = [("atlas", local_url, tuple(FEATURES), 7)]
    if args.live:
        cases += [(urlsplit(url).hostname, url, LIVE, 6) for url in SITES]
    groups, rows, errors = [], [], []
    for site, url, modes, rounds in cases:
        # The first visit on a runner pays shared font, DNS and OS cache costs.
        # Exercise each configuration once in a disposable profile. Keep this
        # round visible in the manifest, outside every measured distribution.
        for index in range(-1, rounds):
            for mode in (modes if index == -1 else order(modes, index)):
                binary = programs["servo" if mode == "servo" else "scorch"]
                try:
                    batch = visit(binary, output, mode, site, url, index)
                    if index == -1:
                        manifest["warmups"].extend(batch)
                    else:
                        rows.extend(batch)
                    print(site, index, mode, round(batch[0]["navigationMs"], 2), flush=True)
                except (OSError, ValueError, RuntimeError, KeyError, subprocess.TimeoutExpired) as exc:
                    # Do not print arbitrary error pages or untrusted WebDriver bodies.
                    reason = type(exc).__name__
                    if isinstance(exc, (ValueError, RuntimeError)) and str(exc).startswith(
                            ("Missing ", "Incorrect ", "Unexpected ", "Browser failed", "Requested ")):
                        reason = str(exc)[:120]
                    failure = {"site": site, "trial": index, "mode": mode, "reason": reason}
                    if index == -1:
                        manifest["warmups"].append(failure)
                        print(f"::warning::Warm-up failed for {site} {mode}")
                    else:
                        errors.append(failure)
                    print(site, index, mode, reason, flush=True)
                save(output, groups, rows, errors, manifest)
            if index >= 1 and not any(r["site"] == site for r in rows):
                break
        for state in (("first", "repeat") if site == "atlas" else ("first",)):
            samples = [r for r in rows if r["site"] == site and r["state"] == state]
            group = summarize(samples, site, state, modes, rounds)
            if site == "atlas" and state == "repeat":
                if len({r["pixels"] for r in rows if r["site"] == site}) != 1:
                    group["problems"].append("first and repeat screenshots differ")
            groups.append(group)
            if group["missing"] or any(pair["incompatible"] for pair in group["comparisons"].values()):
                print(f"::warning::Incomplete or incompatible {site} {state} visits. Check the report.")
            for label, pair in group["comparisons"].items():
                for key, result in pair["metrics"].items():
                    if result["warning"]:
                        print(f"::warning::Review {site} {state} {label} {key} "
                              f"+{result['ratio'] - 1:.1%} across {result['n']} pairs")
        save(output, groups, rows, errors, manifest)
        page(output, groups, rows, manifest)
        if any(g["problems"] for g in groups):
            raise RuntimeError("Fixture validation failed. Inspect errors.json and screenshots.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("servo", "scorch", "fixture", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--live", action="store_true", help="Also contact servo.org and www.w3.org")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    fixture = subprocess.Popen([str(args.fixture.resolve())], stdout=subprocess.PIPE, text=True)
    try:
        port = int(fixture.stdout.readline())
        benchmark(args, f"http://127.0.0.1:{port}/atlas")
    finally:
        stop(fixture)


if __name__ == "__main__":
    main()
