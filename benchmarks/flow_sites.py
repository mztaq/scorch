#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Opt-in compatibility smoke runs against public pages in disposable profiles."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
from urllib.parse import urlsplit

from run import free_port, request, stop, verify_flow, wait_until

SITES = ("https://servo.org/", "https://www.w3.org/")
SCRIPT = """
if (document.readyState !== 'complete') return null;
const nav = performance.getEntriesByType?.('navigation')?.[0];
return {origin: location.origin, title: document.title,
  text: document.body?.innerText?.length || 0, images: document.images.length,
  broken: Array.from(document.images).filter(i => i.complete && i.currentSrc && !i.naturalWidth).length,
  loadMs: nav?.loadEventEnd || null, protocol: nav?.nextHopProtocol || null};
"""


def validate_pair(url, control, tuned):
    expected = 'https://' + urlsplit(url).netloc
    for row in (control, tuned):
        if row['origin'] != expected or not row['title'] or row['text'] < 50:
            raise ValueError(f"Missing document or unexpected origin for {url}")
    if control['title'] != tuned['title'] or tuned['broken'] > control['broken']:
        raise ValueError(f"Page title or broken image regression for {url}")


def visit(args, url, mode):
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = {k: v for k, v in os.environ.items() if not k.startswith("SCORCH_")}
    env["SCORCH_BENCH_FLOW"] = "1"
    if mode == "ignite-flow":
        env["SCORCH_EXPERIMENTAL_FLOW"] = "1"
    with tempfile.TemporaryDirectory() as profile, tempfile.TemporaryFile() as log:
        process = subprocess.Popen([str(args.binary.resolve()), "--headless", f"--webdriver={port}",
                                    "--config-dir", profile, "about:blank"],
                                   env=env, cwd=args.cwd, stdout=log, stderr=subprocess.STDOUT)
        path = None
        try:
            wait_until(lambda: request(base, "/status", timeout=2), 60)
            session = request(base, "/session", {"capabilities": {
                "alwaysMatch": {}, "firstMatch": [{}]}})["sessionId"]
            path = f"/session/{session}"
            start = time.perf_counter()
            request(base, path + "/url", {"url": url}, timeout=90)
            elapsed = (time.perf_counter() - start) * 1000
            row = wait_until(lambda: request(base, path + "/execute/sync",
                                              {"script": SCRIPT, "args": []}))
        finally:
            if path:
                with contextlib.suppress(Exception):
                    request(base, path, method="DELETE", timeout=5)
            stop(process)
        log.seek(0)
        return {**row, "mode": mode, "navigationMs": elapsed, **verify_flow(mode, log.read())}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--cwd", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    rows = []
    args.output.mkdir(parents=True, exist_ok=True)
    for site in SITES:
        ratios = []
        for trial in range(4):
            modes = ["stock-flow", "ignite-flow"]
            pair = {}
            for mode in (modes if trial % 2 == 0 else reversed(modes)):
                row = visit(args, site, mode)
                pair[mode] = row
                rows.append({"trial": trial, **row})
                (args.output / "site-summary.json").write_text(json.dumps(rows, indent=2))
            validate_pair(site, pair["stock-flow"], pair["ignite-flow"])
            ratios.append(pair["ignite-flow"]["navigationMs"] / pair["stock-flow"]["navigationMs"])
        print(site, "median paired navigation time ratio", statistics.median(ratios))


if __name__ == "__main__":
    main()
