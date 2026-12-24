# SPDX-License-Identifier: MPL-2.0
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import browser_compare as runner
from browser_report import paired, summarize, save


class ConfigurationTests(unittest.TestCase):
    def test_mode_isolation(self):
        inherited = {"IGNITE_EXPECT_ASM": "1", "SCORCH_EXPERIMENTAL_FLOW": "1",
                     "SCORCH_EXPERIMENTAL_DAMAGE": "1", "PATH": "/bin"}
        for mode, switches in {"servo": [], "reference": [], "flow": ["FLOW"],
                               "graph": ["FLOW", "GRAPH"], "cache": ["CACHE"], "default": [],
                               "combined": ["FLOW", "GRAPH", "CACHE"]}.items():
            env = runner.environment(mode, inherited)
            self.assertEqual({k for k in env if k.startswith("SCORCH_EXPERIMENTAL_")},
                             {"SCORCH_EXPERIMENTAL_" + name for name in switches})
            self.assertNotIn("IGNITE_EXPECT_ASM", env)
            if mode == "servo":
                self.assertEqual(env, {"PATH": "/bin", "LIBGL_ALWAYS_SOFTWARE": "1"})
            else:
                self.assertEqual(env["SCORCH_BENCH_RENDER"],
                                 "optimized" if mode in ("default", "combined") else "reference")

    def test_balanced_rotation(self):
        for modes in (tuple(runner.FEATURES), runner.LIVE):
            rows = [runner.order(modes, i) for i in range(len(modes))]
            for column in zip(*rows):
                self.assertCountEqual(column, modes)
        orders = {tuple(runner.order(runner.LIVE, i)) for i in range(6)}
        self.assertEqual(len(orders), 6)

    def test_policy_proof(self):
        render = b"Scorch Render benchmark: optimized\n"
        flow = b"Scorch Flow benchmark: profile=tuned\nScorch Flow benchmark: admitted wait_us=7\n"
        graph = b"Scorch Graph: ranked resource\n"
        cache = b"Scorch Cache: partitioned key\n"
        self.assertEqual(runner.proof("servo", b"")["render"], "stock")
        self.assertEqual(runner.proof("combined", render + flow + graph + cache)["flowProcessAdmissions"], 1)
        for mode, log in [("servo", render), ("default", render + graph), ("default", render + flow),
                          ("combined", render + flow + cache), ("combined", render + graph + cache),
                          ("combined", render + flow + graph), ("reference", render)]:
            with self.assertRaises((ValueError, RuntimeError)):
                runner.proof(mode, log)

    def test_cpu_includes_both_user_and_system_ticks(self):
        with patch.object(Path, "read_text", return_value="12 (test ) thread) S " + "0 " * 10 + "3 8 0"), \
                patch("os.sysconf", return_value=100):
            self.assertEqual(runner.cpu_ms(12), 110)

    def test_rejects_broken_geometry_and_invalid_paint(self):
        page = {"origin": "http://localhost", "text": 220, "title": "Colour atlas",
                "swatches": 16, "images": 16, "figureWidth": 203, "broken": 0,
                "firstPaintMs": 11, "fcpMs": 12, "loadMs": None}
        runner.verify_page(page, "http://localhost", True)
        for change in ({"origin": "about:blank"}, {"images": 15}, {"broken": 1},
                       {"fcpMs": None}, {"firstPaintMs": float("nan")}, {"figureWidth": 0}):
            with self.assertRaises(ValueError):
                runner.verify_page({**page, **change}, "http://localhost", True)


def row(i, mode, site="atlas"):
    return {"site": site, "mode": mode, "trial": i, "pixels": "abc", "size": [800, 600],
            "titleHash": "title", "text": 900, "broken": 0, "images": 16, "assetRequests": 16,
            "navigationMs": 120 if mode == "default" else 100, "fcpMs": 8}


class ReportTests(unittest.TestCase):
    def test_warmup_is_recorded_but_excluded_from_every_median(self):
        from argparse import Namespace

        def sample(binary, output, mode, site, url, index):
            return [{**row(index, mode, site), "navigationMs": 9999 if index < 0 else 100,
                     "state": state, "screenshot": "sample.png"} for state in ("first", "repeat")]

        with tempfile.TemporaryDirectory() as folder, patch.object(runner, "visit", sample), \
                patch("builtins.print"):
            root = Path(folder)
            args = Namespace(output=root, servo=root / "servo", scorch=root / "scorch", live=False)
            args.servo.write_bytes(b"stock")
            args.scorch.write_bytes(b"candidate")
            (root / "sample.png").write_bytes(b"png")
            runner.benchmark(args, "http://localhost/atlas")
            warmups = json.loads((root / "manifest.json").read_text())["warmups"]
            self.assertEqual(len(warmups), 14)
            self.assertTrue(all(r["trial"] == -1 for r in warmups))
            rows = json.loads((root / "samples.json").read_text())
            self.assertEqual(len(rows), 98)
            self.assertTrue(all(r["navigationMs"] == 100 for r in rows))
            self.assertNotIn("9999", (root / "summary.json").read_text())

    def test_noise_and_insufficient_samples(self):
        def compare(values):
            return paired([({"cpuMs": 100}, {"cpuMs": x}) for x in values], "cpuMs")
        self.assertTrue(compare([140, 140, 140, 140, 80])["warning"])
        for values in ([140] * 4, [111] * 6, [150, 80, 150, 80, 150], [None, 0, 200]):
            self.assertFalse(compare(values)["warning"])
        self.assertIsNone(compare([0, None, float("nan")])["ratio"])

    def test_pair_by_round_and_drop_changed_documents(self):
        modes = ("servo", "default")
        rows = [row(i, m, "servo.org") for i in range(6) for m in modes]
        rows[0]["navigationMs"] = 1200
        rows[1]["navigationMs"] = 1440
        rows[2]["navigationMs"] = 300
        rows[3]["titleHash"] = "changed"
        rows[5]["pixels"] = "live animation"
        result = summarize(rows[::-1], "servo.org", "first", modes, 6)
        pair = result["comparisons"]["default/servo"]
        self.assertEqual(pair["incompatible"], [1])
        self.assertEqual(pair["differentPixels"], [2])
        self.assertEqual(pair["metrics"]["navigationMs"]["n"], 5)
        self.assertAlmostEqual(pair["metrics"]["navigationMs"]["ratio"], 1.2)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            save(root, [result], rows, [], {})
            self.assertIn("+20.0%", (root / "report.md").read_text())
            self.assertEqual(json.loads((root / "summary.json").read_text()), [result])

    def test_exclude_incompatible_live_visits(self):
        for change in ({"text": 50}, {"images": 0}, {"size": [300, 200]}, {"broken": 1}):
            rows = [row(0, "servo", "servo.org"), {**row(0, "default", "servo.org"), **change}]
            result = summarize(rows, "servo.org", "first", ("servo", "default"), 1)
            self.assertEqual(result["comparisons"]["default/servo"]["n"], 0)

    def test_fixture_failures_are_not_averaged_away(self):
        modes = ("servo", "default")
        rows = [row(0, m) for m in modes]
        with self.assertRaises(ValueError):
            summarize(rows + [rows[0]], "atlas", "first", modes, 1)
        rows[1]["pixels"] = "different"
        rows[1]["assetRequests"] = 0
        group = summarize(rows, "atlas", "first", modes, 2)
        self.assertEqual(len(group["problems"]), 3)
        self.assertEqual(group["comparisons"]["default/servo"]["n"], 0)

    def test_mobile_report_embeds_captures_and_flags_missing_data(self):
        from browser_page import page
        sample = {**row(0, "servo"), "state": "first", "screenshot": "local.png"}
        group = summarize([sample], "atlas", "first", ("servo", "default"), 1)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "local.png").write_bytes(b"png")
            page(root, [group], [sample], {"revision": "a" * 40})
            report = (root / "Scorch-comparison.html").read_text()
            self.assertIn("data:image/png;base64,cG5n", report)
            self.assertIn("incomplete fixture", report)
            self.assertNotIn("<script", report)
