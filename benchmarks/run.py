#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Headless Servo baseline and same-binary Ignite A/B on loopback."""
import argparse
import contextlib
import json
import math
import os
import platform
import socket
import statistics
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

SCRIPT = """
const r = window.scorchResult;
if (!r || document.readyState !== 'complete') return null;
const images = Array.from(document.images);
if (images.some(i => !i.complete)) return null;
const nav = performance.getEntriesByType
  ? performance.getEntriesByType('navigation')[0] : null;
return Object.assign({}, r, {
  imageCount: images.length,
  imagesOk: images.every(i => i.naturalWidth === 32 && i.naturalHeight === 32),
  loadMs: nav && nav.loadEventEnd > 0 ? nav.loadEventEnd - nav.startTime : null
});
"""

# Independent expected UTF-16 code units, not JavaScript's own length result.
TEXT_CASES = {
    "ascii4k": (4096, 1024 * 4),
    "mixed4k": (4096, 409 * 5),
    "ascii64k": (256, 16384 * 4),
    "mixed64k": (256, 6553 * 5),
}
TEXT_METRICS = tuple(f"text_{name}_ms" for name in TEXT_CASES)


def request(base, path, data=None, method=None, timeout=45):
    body = None if data is None else json.dumps(data).encode()
    req = urllib.request.Request(base + path, data=body, method=method,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as response:
        result = json.load(response)
    value = result.get("value", result)
    if isinstance(value, dict) and "error" in value:
        raise RuntimeError(str(value))
    return value


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_until(fn, timeout=45):
    end = time.monotonic() + timeout
    last = None
    while time.monotonic() < end:
        try:
            value = fn()
            if value:
                return value
        except (OSError, urllib.error.URLError, json.JSONDecodeError) as exc:
            last = exc
        time.sleep(0.1)
    raise RuntimeError(f"Timed out: {last}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=10)


def validate(result):
    assert result["cells"] == 256, result
    assert result["imageCount"] == 16 and result["imagesOk"], result
    assert result["width"] == 64, result
    assert result["color"] == "rgb(12, 34, 56)", result
    assert result["sum"] == sum(i % 97 for i in range(200000)), result
    for metric in ("domMs", "layoutMs", "computeMs"):
        assert math.isfinite(result[metric]) and result[metric] >= 0, result
    assert set(result["textCases"]) == set(TEXT_CASES), result
    for name, (reads, units) in TEXT_CASES.items():
        case = result["textCases"][name]
        assert case["reads"] == reads and case["checksum"] == reads * units, result
        assert math.isfinite(case["ms"]) and case["ms"] >= 0, result
        result[f"text_{name}_ms"] = case["ms"]


def sample(base, session, url):
    start = time.perf_counter()
    request(base, f"/session/{session}/url", {"url": url})
    navigation_ms = (time.perf_counter() - start) * 1000
    result = wait_until(lambda: request(base, f"/session/{session}/execute/sync",
                                        {"script": SCRIPT, "args": []}))
    validate(result)
    result["webdriverNavigationMs"] = navigation_ms
    return result


def pair(binary, cwd, url, log, index, mode=None):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = os.environ.copy()
    env.pop("SCORCH_BENCH_TEXT_BACKEND", None)
    if mode is not None:
        env["SCORCH_BENCH_TEXT_BACKEND"] = mode
    log_start = log.stat().st_size if log.exists() else 0
    with tempfile.TemporaryDirectory(prefix="scorch-profile-") as profile:
        with log.open("ab") as output:
            process = subprocess.Popen(
                [str(binary), "--headless", f"--webdriver={port}",
                 "--config-dir", profile, "about:blank"],
                cwd=cwd, env=env, stdout=output, stderr=subprocess.STDOUT)
            session = None
            try:
                def ready():
                    if process.poll() is not None:
                        raise RuntimeError(f"Servo exited {process.returncode}; see {log}")
                    return request(base, "/status", timeout=2)
                wait_until(ready, 60)
                value = request(base, "/session", {"capabilities": {"alwaysMatch": {},
                                                                      "firstMatch": [{}]}})
                session = value["sessionId"]
                cold = sample(base, session, url)
                request(base, f"/session/{session}/url", {"url": "about:blank"})
                warm = sample(base, session, url)
                rows = [{"trial": index, "state": "fresh-process", **cold},
                        {"trial": index, "state": "repeat-navigation", **warm}]
            finally:
                if session:
                    with contextlib.suppress(Exception):
                        request(base, f"/session/{session}", method="DELETE", timeout=5)
                stop(process)
    if mode is not None:
        # Read only this process's log segment. Do not silently compare two
        # scalar runs when the requested native instruction set is unavailable.
        with log.open("rb") as output:
            output.seek(log_start)
            backend = verify_backend(mode, output.read())
        for row in rows:
            row.update({"mode": mode, "backend": backend})
    return rows


def verify_backend(mode, output):
    prefix = b"Scorch text benchmark backend: "
    names = {line.split(prefix, 1)[1].strip().decode("ascii")
             for line in output.splitlines() if prefix in line}
    allowed = {"Rust"} if mode == "scalar" else {"Avx2", "Neon"}
    if len(names) != 1 or not names.issubset(allowed):
        raise RuntimeError(f"Requested {mode} but observed backend(s) {names}")
    return names.pop()


def summarize(samples):
    output = {}
    for state in ("fresh-process", "repeat-navigation"):
        rows = [s for s in samples if s["state"] == state]
        output[state] = {}
        for metric in ("webdriverNavigationMs", "domMs", "layoutMs", "computeMs", "loadMs", *TEXT_METRICS):
            values = sorted(r[metric] for r in rows if r.get(metric) is not None)
            if values:
                output[state][metric] = {"n": len(values), "median": statistics.median(values),
                                         "p95": values[math.ceil(0.95 * len(values)) - 1]}
    return output


def comparison(samples):
    """Median of within-trial scalar/native ratios, not ratios across runners."""
    output = {}
    for state in ("fresh-process", "repeat-navigation"):
        rows = [s for s in samples if s["state"] == state]
        pairs = {(r["trial"], r["mode"]): r for r in rows}
        output[state] = {}
        for metric in TEXT_METRICS:
            ratios = []
            for (trial, mode), scalar in pairs.items():
                if mode != "scalar":
                    continue
                native = pairs.get((trial, "native"))
                if native is not None and scalar[metric] > 0 and native[metric] > 0:
                    ratios.append(scalar[metric] / native[metric])
            if ratios:
                output[state][metric] = {"n": len(ratios), "medianSpeedup": statistics.median(ratios)}
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--cwd", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--compare-text-backends", action="store_true")
    args = parser.parse_args()
    if not 1 <= args.runs <= 100:
        parser.error("--runs must be between 1 and 100")
    args.output.mkdir(parents=True, exist_ok=True)
    modes = ("scalar", "native") if args.compare_text_backends else (None,)
    logs = {mode: args.output / (f"servo-{mode}.log" if mode else "servo.log")
            for mode in modes}
    for log in logs.values():
        log.write_text("")
    port = free_port()
    server = subprocess.Popen([str(args.fixture.resolve()), str(port)],
                              stdout=subprocess.DEVNULL)
    url = f"http://127.0.0.1:{port}/"
    samples = []
    try:
        wait_until(lambda: urllib.request.urlopen(url + "health", timeout=2).read() == b"ok")
        for i in range(args.runs):
            # Alternate A/B order to reduce warm-up and runner drift bias.
            order = modes if i % 2 == 0 else modes[::-1]
            for mode in order:
                samples.extend(pair(args.binary.resolve(), args.cwd.resolve(),
                                    url, logs[mode], i, mode))
                print(f"Validated trial {i + 1}/{args.runs} ({mode or 'stock'})", flush=True)
    finally:
        stop(server)
        report = {"schema": 2, "engine": "scorch-overlay" if args.compare_text_backends else "stock-servo",
                  "revision": args.revision, "platform": platform.platform(),
                  "machine": platform.machine(), "cpuCount": os.cpu_count(),
                  "requestedPairs": args.runs, "complete": len(samples) == 2 * args.runs * len(modes),
                  "samples": samples}
        if args.compare_text_backends:
            report["summary"] = {mode: summarize([s for s in samples if s["mode"] == mode])
                                 for mode in modes}
            report["pairedTextSpeedups"] = comparison(samples)
        else:
            report["summary"] = summarize(samples)
        (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report["summary"], indent=2))
    if args.compare_text_backends:
        print(json.dumps(report["pairedTextSpeedups"], indent=2))


if __name__ == "__main__":
    main()
