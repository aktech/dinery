#!/usr/bin/env python3
"""Tests for scripts/ios-assets.py. Run: python3 -I scripts/ios_assets_test.py"""
import importlib.util
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
spec = importlib.util.spec_from_file_location("ios_assets", os.path.join(HERE, "ios-assets.py"))
ios_assets = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ios_assets)

BRAND = os.path.join(ROOT, "web", "public", "brand")


class IconTest(unittest.TestCase):
    def test_the_icon_is_the_web_apps_icon(self):
        # icon-512.png is the same artwork, made elsewhere: rendered at its
        # size, every pixel is within a few levels of it.
        w, h, want = ios_assets.read_png(os.path.join(BRAND, "icon-512.png"))
        got = ios_assets.render_icon(os.path.join(BRAND, "app-icon.svg"), 512)
        self.assertEqual((w, h), (512, 512))
        diffs = [abs(a - b) for a, b in zip(got, want)]
        self.assertLess(sum(diffs) / len(diffs), 1.0)
        self.assertLess(sum(d > 64 for d in diffs) / len(diffs), 0.002)

    def test_the_icon_is_1024_square_opaque_rgb(self):
        png = ios_assets.png_bytes(1024, 1024, bytes(1024 * 1024 * 3))
        with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as f:
            f.write(png)
        try:
            # Colour type 2 (RGB, no alpha), 8 bits: what the App Store asks for.
            self.assertEqual(png[16:26], (1024).to_bytes(4, "big") * 2 + bytes([8, 2]))
            self.assertEqual(ios_assets.read_png(f.name)[:2], (1024, 1024))
        finally:
            os.unlink(f.name)

    def test_the_launch_colours_are_the_apps_canvas(self):
        css = ":root {\n\t--canvas: #f6f7f5;\n}\n@media (prefers-color-scheme: dark) {\n\t:root {\n\t\t--canvas: #0d1013;\n"
        self.assertEqual(ios_assets.canvas_colours(css), ("#f6f7f5", "#0d1013"))

    def test_a_path_with_fill_opacity_blends_into_the_ground(self):
        svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><rect width="4" height="4" fill="#000000"/><path fill="#ffffff" fill-opacity="0.5" d="M0 0H4V4H0Z"/></svg>'
        with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as f:
            f.write(svg)
        try:
            self.assertEqual(ios_assets.render_icon(f.name, 4)[:3], bytes([128, 128, 128]))
        finally:
            os.unlink(f.name)

    def test_the_launch_logo_is_the_lockup_on_the_canvas_in_each_theme(self):
        light, dark = ios_assets.canvas_colours(open(ios_assets.CSS).read())
        # The front cursor: Ink blue on the light canvas, the light Ink blue on the dark one (web/src/brand-mark.ts).
        for name, canvas, cursor in (("dine-logo.svg", light, "#1D3A6B"), ("dine-logo-white.svg", dark, "#8FB3E8")):
            w, h, rgb = ios_assets.launch_logo(os.path.join(BRAND, name), canvas)
            corner = rgb[:3]
            self.assertEqual(corner, bytes(ios_assets._hex(canvas)), name)
            pixels = {rgb[i : i + 3] for i in range(0, len(rgb), 3)}
            self.assertIn(bytes(ios_assets._hex(cursor)), pixels, f"{name}: the front cursor")

    def test_the_checked_in_assets_are_the_generators(self):
        self.assertEqual(ios_assets.stale(), [], "run: python3 -I scripts/ios-assets.py")


if __name__ == "__main__":
    unittest.main()
