# SPDX-License-Identifier: MPL-2.0
import unittest
from run import MAX_TEXT_READS, TEXT_CASES, TEXT_METRICS, comparison, summarize, validate, verify_backend, verify_flow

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
            "textCases": {name: {"reads": reads, "checksum": reads * units, "ms": 25.0}
                          for name, (reads, units) in TEXT_CASES.items()}
        }
        validate(sample)
        for metric, (reads, _) in zip(TEXT_METRICS, TEXT_CASES.values()):
            self.assertEqual(sample[metric], 25_000_000 / reads)
        sample["textCases"]["ascii64k"] = {
            "reads": MAX_TEXT_READS, "checksum": MAX_TEXT_READS * TEXT_CASES["ascii64k"][1],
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
        output = b"Scorch Flow benchmark: admitted wait_us=12\nScorch Flow benchmark: admitted wait_us=50\n"
        self.assertEqual(verify_flow("ignite-flow", output),
                         {"flowProcessAdmissions": 2, "flowProcessWaitUs": 62})
        self.assertEqual(verify_flow("stock-flow", b""),
                         {"flowProcessAdmissions": 0, "flowProcessWaitUs": 0})
        with self.assertRaises(RuntimeError):
            verify_flow("ignite-flow", b"")
        with self.assertRaises(RuntimeError):
            verify_flow("stock-flow", output)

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

if __name__ == "__main__":
    unittest.main()
