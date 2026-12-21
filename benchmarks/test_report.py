# SPDX-License-Identifier: MPL-2.0
import unittest
from run import summarize, validate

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

if __name__ == "__main__":
    unittest.main()
