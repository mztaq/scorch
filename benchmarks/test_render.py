# SPDX-License-Identifier: MPL-2.0
import unittest

from render import FRAMES, compare, frame_stats, pixel_backend, scroll_stats, scroll_summary


class RenderTests(unittest.TestCase):
    def test_pixel_backend_proof(self):
        scalar = b"Scorch RGBA8 backend: scalar"
        native = b"Scorch RGBA8 backend: avx2"
        self.assertEqual(pixel_backend(b"Scorch RGBA8 backend: neon", "optimized", False), "neon")
        self.assertEqual(pixel_backend(scalar, "reference", True), "scalar")
        self.assertEqual(pixel_backend(scalar, "optimized", False), "scalar")
        self.assertEqual(pixel_backend(native, "optimized", True), "avx2")
        for log, mode in [(b"", "optimized"), (scalar, "optimized"), (native, "reference")]:
            with self.assertRaises(RuntimeError):
                pixel_backend(log, mode, True)
        with self.assertRaises(ValueError):
            frame_stats({"error": "RGBA fixture failed to load"})

    def test_scroll_measurements_require_real_motion(self):
        sample = {"rows": 200, "height": 20000, "top": FRAMES * 40, "intervals": [10] * FRAMES,
                  "offsets": [40 * (i + 1) for i in range(FRAMES)]}
        result = scroll_stats(sample)
        self.assertEqual(result["callbackHz"], 100)
        result["afterKiB"] = {"VmRSS": 120, "VmHWM": 150}
        rows = [{"mode": mode, "scroll": result} for mode in ("reference", "optimized")]
        self.assertEqual(scroll_summary(rows)["optimized"]["VmHWMKiB"], 150)
        for change in ({"rows": 0}, {"offsets": [0] * FRAMES}, {"top": 0}, {"intervals": []}):
            with self.assertRaises(ValueError):
                scroll_stats({**sample, **change})

    def test_frame_statistics_and_missing_samples(self):
        scene = {"width": 18, "left": 8, "count": 192, "intervals": [16] * 85 + [36] * 5}
        self.assertEqual(frame_stats(scene), {"medianMs": 16, "p95Ms": 36, "over33ms": 5})
        for intervals in ([0] * FRAMES, [1] * (FRAMES - 1), [float("nan")] * FRAMES):
            with self.assertRaises(ValueError):
                frame_stats({**scene, "intervals": intervals})

    def test_pixel_mismatch_and_pair_order(self):
        a = {"trial": 0, "mode": "reference", "medianMs": 16,
             "p95Ms": 32, "pixels": "abc", "size": [800, 600]}
        b = {**a, "mode": "optimized", "p95Ms": 24}
        self.assertEqual(compare([b, a]), {"medianMs": 1, "p95Ms": .75})
        with self.assertRaises(ValueError):
            compare([a, {**b, "pixels": "changed"}])


class SiteTests(unittest.TestCase):
    def test_site_requires_usable_documents(self):
        from flow_sites import validate_pair
        row = {"origin": "https://servo.org", "title": "Servo", "broken": 0, "text": 500}
        validate_pair("https://servo.org/", row, row)
        for change in [{"text": 0}, {"title": "error"}, {"origin": "about:blank"}, {"broken": 1}]:
            with self.assertRaises(ValueError):
                validate_pair("https://servo.org/", row, {**row, **change})
