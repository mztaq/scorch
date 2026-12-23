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
# Results below this aggregate duration are preserved, but excluded from ratios.
MIN_TEXT_MS = 100
MAX_TEXT_READS = 16777216
MIN_PAIRED_TRIALS = 5
TEXT_METRICS = tuple(f"text_{name}_ns_per_read" for name in TEXT_CASES)
TEXT_BYTES = {"ascii4k": 4096, "mixed4k": 4090, "ascii64k": 65536, "mixed64k": 65530}
FLOW_MODES = ("stock-flow", "legacy-flow", "ignite-flow")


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


def validate(result, expected_flow=False):
    assert result["cells"] == 256, result
    assert result["imageCount"] == 16 and result["imagesOk"], result
    assert result["width"] == 64, result
    assert result["color"] == "rgb(12, 34, 56)", result
    assert result["sum"] == sum(i % 97 for i in range(200000)), result
    for metric in ("domMs", "layoutMs", "computeMs"):
        assert math.isfinite(result[metric]) and result[metric] >= 0, result
    assert result.get("flowFixture", False) == expected_flow, result
    if expected_flow:
        assert result["textCases"] == {}, result
        assert math.isfinite(result["flowImageMs"]) and result["flowImageMs"] >= 0, result
        return
    assert set(result["textCases"]) == set(TEXT_CASES), result
    for name, (initial_reads, units) in TEXT_CASES.items():
        case = result["textCases"][name]
        reads = case["reads"]
        assert type(reads) is int and initial_reads <= reads <= MAX_TEXT_READS, result
        assert reads % 8 == 0, result
        assert case["checksum"] == reads * units + (reads // 8) * 448, result
        assert math.isfinite(case["ms"]) and case["ms"] >= 0, result
        assert case["ms"] >= MIN_TEXT_MS or reads == MAX_TEXT_READS, result
        result[f"text_{name}_ns_per_read"] = (
            case["ms"] * 1_000_000 / reads if case["ms"] >= MIN_TEXT_MS else None
        )


def sample(base, session, url):
    start = time.perf_counter()
    request(base, f"/session/{session}/url", {"url": url})
    navigation_ms = (time.perf_counter() - start) * 1000
    result = wait_until(lambda: request(base, f"/session/{session}/execute/sync",
                                        {"script": SCRIPT, "args": []}))
    validate(result, expected_flow=url.endswith("?flow=1"))
    result["webdriverNavigationMs"] = navigation_ms
    return result


def pair(binary, cwd, url, log, index, mode=None, proof=False):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = {k: v for k, v in os.environ.items() if not k.startswith("SCORCH_")}
    if mode in ("scalar", "native"):
        env["SCORCH_BENCH_TEXT_BACKEND"] = mode
        if proof:
            env["SCORCH_BENCH_TEXT_PROOF"] = "1"
    elif mode in FLOW_MODES:
        env["SCORCH_BENCH_FLOW"] = "1"
        if mode != "stock-flow":
            env["SCORCH_EXPERIMENTAL_FLOW"] = "1"
            env["SCORCH_BENCH_FLOW_PROFILE"] = "legacy" if mode == "legacy-flow" else "tuned"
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
    if mode in ("scalar", "native"):
        # Read only this process's log segment. Do not silently compare two
        # scalar runs when the requested native instruction set is unavailable.
        with log.open("rb") as output:
            output.seek(log_start)
            segment = output.read()
            backend = verify_backend(mode, segment)
            if proof:
                counts = verify_text_calls(rows, segment)
                for row in rows:
                    row["textCallProof"] = counts
        for row in rows:
            row.update({"mode": mode, "backend": backend})
    elif mode in FLOW_MODES:
        with log.open("rb") as output:
            output.seek(log_start)
            counts = verify_flow(mode, output.read())
        for row in rows:
            row.update({"mode": mode, **counts})
    return rows


def verify_flow(mode, output):
    prefix = b"Scorch Flow benchmark: admitted wait_us="
    waits = [int(line.split(prefix, 1)[1].strip())
             for line in output.splitlines() if prefix in line]
    profiles = {line.split(b"Scorch Flow benchmark: profile=", 1)[1].strip().decode("ascii")
                for line in output.splitlines() if b"Scorch Flow benchmark: profile=" in line}
    expected = {"stock-flow": set(), "legacy-flow": {"legacy"}, "ignite-flow": {"tuned"}}[mode]
    if profiles != expected or (mode != "stock-flow") != bool(waits) or any(w < 0 for w in waits):
        raise RuntimeError(f"Requested {mode} but observed {len(waits)} admissions")
    waits.sort()
    return {"flowProcessAdmissions": len(waits), "flowProcessWaitUs": sum(waits),
            "flowProcessWaitP95Us": waits[math.ceil(0.95 * len(waits)) - 1] if waits else 0,
            "flowProcessWaitMaxUs": max(waits, default=0)}


def verify_text_calls(rows, output):
    """Separate instrumented process: reject JIT-hoisted or bypassed scans.

    The hook logs power-of-two milestones for each base byte length. Each
    group of eight getter calls visits its base length once. The last
    milestone must cover at least half the expected calls (rounded down).
    """
    prefix = b"Scorch text benchmark calls: "
    counts = {}
    for line in output.splitlines():
        if prefix in line:
            size, count = (int(value) for value in line.split(prefix, 1)[1].split())
            counts[size] = max(counts.get(size, 0), count)
    for name, size in TEXT_BYTES.items():
        expected = sum(row["textCases"][name]["reads"] // 8 for row in rows)
        minimum = 1 << (expected.bit_length() - 1)
        if counts.get(size, 0) < minimum:
            raise RuntimeError(f"{name}: expected milestone >= {minimum}, observed {counts.get(size, 0)}")
    return counts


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
        for metric in ("webdriverNavigationMs", "domMs", "layoutMs", "computeMs", "loadMs", "flowImageMs", *TEXT_METRICS):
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
                a = scalar.get(metric)
                b = native.get(metric) if native is not None else None
                if a is not None and b is not None and a > 0 and b > 0:
                    ratios.append(a / b)
            output[state][metric] = {"n": len(ratios)}
            if len(ratios) >= MIN_PAIRED_TRIALS:
                output[state][metric]["medianSpeedup"] = statistics.median(ratios)
            else:
                output[state][metric]["reason"] = "insufficient resolved pairs"
    return output


def require_resolved_text(report):
    missing = [f"{state}/{metric}" for state, metrics in report.items()
               for metric, result in metrics.items() if result["n"] < MIN_PAIRED_TRIALS]
    if missing:
        raise RuntimeError("Unresolved integrated text comparisons: " + ", ".join(missing))


def flow_comparison(samples):
    """Median paired latency ratios; values >1 mean the tested mode is slower."""
    output = {}
    for state in ("fresh-process", "repeat-navigation"):
        pairs = {(row["trial"], row["mode"]): row for row in samples if row["state"] == state}
        output[state] = {}
        for baseline, tested in (("stock-flow", "legacy-flow"), ("stock-flow", "ignite-flow"),
                                 ("legacy-flow", "ignite-flow")):
            metrics = {}
            for metric in ("webdriverNavigationMs", "loadMs", "flowImageMs"):
                ratios = []
                for (trial, mode), row in pairs.items():
                    other = pairs.get((trial, tested))
                    a = row.get(metric)
                    b = other.get(metric) if other else None
                    if mode == baseline and a is not None and b is not None and a > 0 and b > 0:
                        ratios.append(b / a)
                metrics[metric] = {"n": len(ratios)}
                if len(ratios) >= MIN_PAIRED_TRIALS:
                    metrics[metric]["medianLatencyRatio"] = statistics.median(ratios)
            output[state][f"{tested}/vs/{baseline}"] = metrics
    return output


def require_resolved_flow(pairs):
    for state in ("fresh-process", "repeat-navigation"):
        for name in ("legacy-flow/vs/stock-flow", "ignite-flow/vs/stock-flow", "ignite-flow/vs/legacy-flow"):
            for metric in ("webdriverNavigationMs", "flowImageMs"):
                if pairs[state][name][metric]["n"] < MIN_PAIRED_TRIALS:
                    raise RuntimeError(f"Unresolved Flow comparison: {state}/{name}/{metric}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--cwd", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--runs", type=int, default=7)
    choices = parser.add_mutually_exclusive_group()
    choices.add_argument("--compare-text-backends", action="store_true")
    choices.add_argument("--compare-flow", action="store_true")
    args = parser.parse_args()
    if not 1 <= args.runs <= 100:
        parser.error("--runs must be between 1 and 100")
    if (args.compare_text_backends or args.compare_flow) and args.runs < MIN_PAIRED_TRIALS:
        parser.error(f"comparison requires at least {MIN_PAIRED_TRIALS} pairs")
    args.output.mkdir(parents=True, exist_ok=True)
    modes = (("scalar", "native") if args.compare_text_backends else
             FLOW_MODES if args.compare_flow else (None,))
    logs = {mode: args.output / (f"servo-{mode}.log" if mode else "servo.log")
            for mode in modes}
    for log in logs.values():
        log.write_text("")
    port = free_port()
    server = subprocess.Popen([str(args.fixture.resolve()), str(port)],
                              stdout=subprocess.DEVNULL)
    url = f"http://127.0.0.1:{port}/"
    samples = []
    proofs = {}
    try:
        wait_until(lambda: urllib.request.urlopen(url + "health", timeout=2).read() == b"ok")
        if args.compare_text_backends:
            for mode in modes:
                proof_log = args.output / f"servo-{mode}-proof.log"
                proof_log.write_text("")
                proof_rows = pair(args.binary.resolve(), args.cwd.resolve(), url, proof_log, 0, mode, proof=True)
                proofs[mode] = proof_rows[0]["textCallProof"]
                print(f"Verified {mode} text hook calls: {proofs[mode]}", flush=True)
        for i in range(args.runs):
            # Alternate A/B order to reduce warm-up and runner drift bias.
            if args.compare_flow:
                offset = i % len(modes)
                order = modes[offset:] + modes[:offset]
                if (i // len(modes)) % 2:
                    order = order[::-1]
            else:
                order = modes if i % 2 == 0 else modes[::-1]
            for mode in order:
                samples.extend(pair(args.binary.resolve(), args.cwd.resolve(),
                                    url + ("?flow=1" if args.compare_flow else ""),
                                    logs[mode], i, mode))
                print(f"Validated trial {i + 1}/{args.runs} ({mode or 'stock'})", flush=True)
    finally:
        stop(server)
        report = {"schema": 4, "engine": "scorch-overlay" if args.compare_text_backends or args.compare_flow else "stock-servo",
                  "revision": args.revision, "platform": platform.platform(),
                  "machine": platform.machine(), "cpuCount": os.cpu_count(),
                  "requestedPairs": args.runs, "complete": len(samples) == 2 * args.runs * len(modes),
                  "samples": samples}
        if args.compare_text_backends or args.compare_flow:
            report["summary"] = {mode: summarize([s for s in samples if s["mode"] == mode])
                                 for mode in modes}
            if args.compare_text_backends:
                report["pairedTextSpeedups"] = comparison(samples)
                report["textCallProofs"] = proofs
            else:
                report["pairedFlowLatencyRatios"] = flow_comparison(samples)
                report["flowProcesses"] = [
                    {key: s[key] for key in ("trial", "mode", "flowProcessAdmissions", "flowProcessWaitUs",
                                              "flowProcessWaitP95Us", "flowProcessWaitMaxUs")}
                    for s in samples if s["state"] == "fresh-process"
                ]
        else:
            report["summary"] = summarize(samples)
        (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report["summary"], indent=2))
    if args.compare_text_backends:
        print(json.dumps(report["pairedTextSpeedups"], indent=2))
        require_resolved_text(report["pairedTextSpeedups"])
    if args.compare_flow:
        print(json.dumps(report["pairedFlowLatencyRatios"], indent=2))
        print(json.dumps(report["flowProcesses"], indent=2))
        require_resolved_flow(report["pairedFlowLatencyRatios"])


if __name__ == "__main__":
    main()
