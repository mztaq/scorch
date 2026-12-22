# SPDX-License-Identifier: MPL-2.0
import unittest
from run import TEXT_CASES, TEXT_METRICS, comparison, summarize, validate, verify_backend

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
            "textCases": {name: {"reads": reads, "checksum": reads * units, "ms": 1.0}
                          for name, (reads, units) in TEXT_CASES.items()}
        }
        validate(sample)
        self.assertTrue(all(sample[metric] == 1.0 for metric in TEXT_METRICS))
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

    def test_paired_speedups(self):
        rows = []
        for trial, baseline, native in [(0, 8, 2), (1, 30, 10), (2, 12, 0)]:
            for mode, value in [("scalar", baseline), ("native", native)]:
                rows.append({"state": "fresh-process", "trial": trial, "mode": mode,
                             **{metric: value for metric in TEXT_METRICS}})
        report = comparison(rows)["fresh-process"]
        self.assertEqual(report[TEXT_METRICS[0]], {"n": 2, "medianSpeedup": 3.5})
        self.assertEqual(comparison(rows[:-1])["fresh-process"], report)

if __name__ == "__main__":
    unittest.main()
