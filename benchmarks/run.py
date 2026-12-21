#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Headless Servo baseline, driven through W3C WebDriver on loopback."""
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


def sample(base, session, url):
    start = time.perf_counter()
    request(base, f"/session/{session}/url", {"url": url})
    navigation_ms = (time.perf_counter() - start) * 1000
    result = wait_until(lambda: request(base, f"/session/{session}/execute/sync",
                                        {"script": SCRIPT, "args": []}))
    validate(result)
    result["webdriverNavigationMs"] = navigation_ms
    return result


def pair(binary, cwd, url, log, index):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    with tempfile.TemporaryDirectory(prefix="scorch-profile-") as profile:
        with log.open("ab") as output:
            process = subprocess.Popen(
                [str(binary), "--headless", f"--webdriver={port}",
                 "--config-dir", profile, "about:blank"],
                cwd=cwd, stdout=output, stderr=subprocess.STDOUT)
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
                return [{"trial": index, "state": "fresh-process", **cold},
                        {"trial": index, "state": "repeat-navigation", **warm}]
            finally:
                if session:
                    with contextlib.suppress(Exception):
                        request(base, f"/session/{session}", method="DELETE", timeout=5)
                stop(process)


def summarize(samples):
    output = {}
    for state in ("fresh-process", "repeat-navigation"):
        rows = [s for s in samples if s["state"] == state]
        output[state] = {}
        for metric in ("webdriverNavigationMs", "domMs", "layoutMs", "computeMs", "loadMs"):
            values = sorted(r[metric] for r in rows if r.get(metric) is not None)
            if values:
                output[state][metric] = {"n": len(values), "median": statistics.median(values),
                                         "p95": values[math.ceil(0.95 * len(values)) - 1]}
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--cwd", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--runs", type=int, default=7)
    args = parser.parse_args()
    if not 1 <= args.runs <= 100:
        parser.error("--runs must be between 1 and 100")
    args.output.mkdir(parents=True, exist_ok=True)
    log = args.output / "servo.log"
    log.write_text("")
    port = free_port()
    server = subprocess.Popen([str(args.fixture.resolve()), str(port)],
                              stdout=subprocess.DEVNULL)
    url = f"http://127.0.0.1:{port}/"
    samples = []
    try:
        wait_until(lambda: urllib.request.urlopen(url + "health", timeout=2).read() == b"ok")
        for i in range(args.runs):
            samples.extend(pair(args.binary.resolve(), args.cwd.resolve(), url, log, i))
            print(f"Validated trial {i + 1}/{args.runs}", flush=True)
    finally:
        stop(server)
        report = {"schema": 1, "engine": "stock-servo", "revision": args.revision,
                  "platform": platform.platform(), "machine": platform.machine(),
                  "cpuCount": os.cpu_count(), "requestedPairs": args.runs,
                  "complete": len(samples) == 2 * args.runs,
                  "samples": samples, "summary": summarize(samples)}
        (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report["summary"], indent=2))


if __name__ == "__main__":
    main()
