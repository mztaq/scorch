# SPDX-License-Identifier: MPL-2.0
import unittest
import json
from pathlib import Path
import shutil
import subprocess
from run import (MAX_TEXT_READS, MIN_TEXT_MS, TEXT_BYTES, TEXT_CASES, TEXT_METRICS,
                 comparison, flow_comparison, require_resolved_text, summarize, validate,
                 verify_backend, verify_flow, verify_text_calls)

class ReportTests(unittest.TestCase):
    def test_percentiles(self):
        rows = [{"state": "fresh-process", "domMs": float(i)} for i in range(1, 21)]
        result = summarize(rows)["fresh-process"]["domMs"]
        self.assertEqual(result, {"n": 20, "median": 10.5, "p95": 19.0})

    def test_missing_optional_metric(self):
        self.assertNotIn("loadMs", summarize([{"state": "repeat-navigation", "loadMs": None}])["repeat-navigation"])

    def test_reject_wrong_page(self):
        with self.assertRaises(AssertionError):
            validate({"cells": 2})

    def test_text_checksum(self):
        sample = {
            "cells": 256, "imageCount": 16, "imagesOk": True,
            "width": 64, "color": "rgb(12, 34, 56)",
            "sum": sum(i % 97 for i in range(200000)),
            "domMs": 1, "layoutMs": 2, "computeMs": 3,
            "textCases": {name: {"reads": reads, "checksum": reads * units + reads // 8 * 448,
                                 "ms": MIN_TEXT_MS}
                          for name, (reads, units) in TEXT_CASES.items()}
        }
        validate(sample)
        for metric, (reads, _) in zip(TEXT_METRICS, TEXT_CASES.values()):
            self.assertEqual(sample[metric], MIN_TEXT_MS * 1_000_000 / reads)
        sample["textCases"]["ascii64k"] = {
            "reads": MAX_TEXT_READS, "checksum": MAX_TEXT_READS * TEXT_CASES["ascii64k"][1]
            + MAX_TEXT_READS // 8 * 448,
            "ms": 2.0
        }
        validate(sample)
        self.assertIsNone(sample["text_ascii64k_ns_per_read"])
        flow_sample = {**sample, "flowFixture": True, "textCases": {}, "flowImageMs": 40.0}
        validate(flow_sample, expected_flow=True)
        with self.assertRaises(AssertionError):
            validate(flow_sample)
        sample["textCases"]["mixed4k"]["checksum"] -= 1
        with self.assertRaises(AssertionError):
            validate(sample)

    def test_backend_proof(self):
        self.assertEqual(verify_backend("scalar", b"Scorch text benchmark backend: Rust\n"), "Rust")
        self.assertEqual(verify_backend("native", b"Scorch text benchmark backend: Avx2\n"), "Avx2")
        self.assertEqual(verify_backend("native", b"Scorch text benchmark backend: Neon\n"), "Neon")
        with self.assertRaises(RuntimeError):
            verify_backend("native", b"Scorch text benchmark backend: Rust\n")
        with self.assertRaises(RuntimeError):
            verify_backend("native", b"")

    def test_flow_proof(self):
        output = (b"Scorch Flow benchmark: profile=tuned\n"
                  b"Scorch Flow benchmark: admitted wait_us=12\nScorch Flow benchmark: admitted wait_us=50\n")
        self.assertEqual(verify_flow("ignite-flow", output),
                         {"flowProcessAdmissions": 2, "flowProcessWaitUs": 62,
                          "flowProcessWaitP95Us": 50, "flowProcessWaitMaxUs": 50})
        self.assertEqual(verify_flow("stock-flow", b""),
                         {"flowProcessAdmissions": 0, "flowProcessWaitUs": 0,
                          "flowProcessWaitP95Us": 0, "flowProcessWaitMaxUs": 0})
        self.assertEqual(verify_flow("legacy-flow", output.replace(b"tuned", b"legacy")),
                         verify_flow("ignite-flow", output))
        with self.assertRaises(RuntimeError):
            verify_flow("legacy-flow", output)
        with self.assertRaises(RuntimeError):
            verify_flow("ignite-flow", b"")
        with self.assertRaises(RuntimeError):
            verify_flow("stock-flow", output)

    def test_text_call_proof_rejects_hoisted_getters(self):
        rows = [{"textCases": {name: {"reads": 4096} for name in TEXT_CASES}}] * 2
        output = b"".join(f"Scorch text benchmark calls: {size} 1024\n".encode()
                          for size in TEXT_BYTES.values())
        self.assertEqual(verify_text_calls(rows, output), {size: 1024 for size in TEXT_BYTES.values()})
        with self.assertRaises(RuntimeError):
            verify_text_calls(rows, output.replace(b"65530 1024", b"65530 16"))
        with self.assertRaises(RuntimeError):
            verify_text_calls(rows, b"Scorch text benchmark backend: Avx2\n")

    @unittest.skipUnless(shutil.which("node"), "Node.js required for fixture regression")
    def test_varied_receiver_workload(self):
        # Exercise the shipped JS against a small DOM/timer double. This
        # verifies the permutation and checksums, not browser performance.
        script = r"""
const fs = require("fs");
const vm = require("vm");
let time = 0;
const counts = new Map();
class CharacterData {
  constructor(data) { this.data = data; }
  get length() {
    time += 0.025;
    counts.set(this, (counts.get(this) || 0) + 1);
    return this.data.length;
  }
}
function element() {
  return {
    children: [],
    appendChild(child) {
      if (child.fragment) this.children.push(...child.children);
      else this.children.push(child);
    },
    get firstElementChild() { return this.children[0]; },
    getBoundingClientRect() { return {width: 64}; }
  };
}
const window = {};
const grid = element();
vm.runInNewContext(fs.readFileSync(process.argv[1], "utf8"), {
  window, CharacterData, URLSearchParams, location: {search: ""},
  performance: {now: () => time},
  getComputedStyle: () => ({color: "rgb(12, 34, 56)"}),
  document: {
    getElementById: () => grid,
    createElement: element,
    createDocumentFragment: () => ({...element(), fragment: true}),
    createTextNode: data => new CharacterData(data)
  }
});
if (counts.size !== 32) throw Error("expected eight distinct receivers per text case");
console.log(JSON.stringify({...window.scorchResult, imageCount: 16, imagesOk: true,
  observedReads: [...counts.values()]}));
"""
        path = Path(__file__).with_name("fixtures") / "workload.js"
        output = subprocess.check_output(["node", "-e", script, str(path)], text=True)
        row = json.loads(output)
        validate(row)
        for name, reads in zip(TEXT_CASES, [row["observedReads"][i:i + 8] for i in range(0, 32, 8)]):
            self.assertEqual(reads, [row["textCases"][name]["reads"] // 8] * 8)

    def test_flow_paired_latency(self):
        rows = [{"trial": i, "state": "fresh-process", "mode": mode, "loadMs": latency}
                for i in range(7) for mode, latency in
                [("stock-flow", 100), ("legacy-flow", 160), ("ignite-flow", 110)]]
        ratios = flow_comparison(rows)["fresh-process"]
        self.assertEqual(ratios["legacy-flow/vs/stock-flow"]["loadMs"],
                         {"n": 7, "medianLatencyRatio": 1.6})
        self.assertEqual(ratios["ignite-flow/vs/legacy-flow"]["loadMs"],
                         {"n": 7, "medianLatencyRatio": 110 / 160})

    def test_flow_requires_resolved_navigation_and_images(self):
        from run import require_resolved_flow, FLOW_MODES
        rows = [{"trial": i, "state": state, "mode": mode,
                 "webdriverNavigationMs": 50, "flowImageMs": 10}
                for state in ("fresh-process", "repeat-navigation")
                for i in range(5) for mode in FLOW_MODES]
        require_resolved_flow(flow_comparison(rows))
        rows[0]["flowImageMs"] = 0
        with self.assertRaises(RuntimeError):
            require_resolved_flow(flow_comparison(rows))

    def test_paired_speedups(self):
        rows = []
        for trial, baseline, native in [(0, 8, 2), (1, 30, 10), (2, 12, 0), (3, 8, 2), (4, 30, 10), (5, 7, 2)]:
            for mode, value in [("scalar", baseline), ("native", native)]:
                rows.append({"state": "fresh-process", "trial": trial, "mode": mode,
                             **{metric: value for metric in TEXT_METRICS}})
        report = comparison(rows)["fresh-process"]
        self.assertEqual(report[TEXT_METRICS[0]], {"n": 5, "medianSpeedup": 3.5})
        incomplete = comparison(rows[:-1])["fresh-process"][TEXT_METRICS[0]]
        self.assertEqual(incomplete, {"n": 4, "reason": "insufficient resolved pairs"})
        with self.assertRaises(RuntimeError):
            require_resolved_text(comparison(rows))
        warm = [{**row, "state": "repeat-navigation"} for row in rows]
        require_resolved_text(comparison(rows + warm))

if __name__ == "__main__":
    unittest.main()
