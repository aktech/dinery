#!/usr/bin/env python3
"""Renders the web app's brand PNGs (web/public/brand) from the brand SVGs that
web/tests/brand.mjs writes, with the same renderer as the iPhone icon
(scripts/ios-assets.py), so every icon is the same artwork:

- icon-180.png: the home-screen icon iOS rounds itself, full bleed, opaque.
- icon-192.png, icon-512.png: the rounded icon (radius 112 of 512) with
  transparent corners, for the web manifest, notifications and the desktop app.
- icon-maskable-512.png: the mark inside the maskable safe zone, opaque.
- favicon-16.png, favicon-32.png: the favicon drawings hinted to whole pixels
  at their own sizes, rounded.

Python's standard library only.

  python3 -I scripts/brand-pngs.py
"""
import importlib.util
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRAND = os.path.join(ROOT, "web", "public", "brand")


def _module(name, file):
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location(name, os.path.join(ROOT, "scripts", file))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


ios = _module("ios_assets", "ios-assets.py")
mac = _module("macos_icon", "macos-icon.py")


def _render(svg, size):
    """RGB bytes of a brand SVG; a rounded tile is drawn square here and rounded by the alpha."""
    with open(os.path.join(BRAND, svg)) as f:
        text = re.sub(r'(<rect width="(\d+)" height="\2") rx="[\d.]+"', r"\1", f.read(), count=1)
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as t:
        t.write(text)
    try:
        return ios.render_icon(t.name, size)
    finally:
        os.unlink(t.name)


def _rounded(rgb, size, radius):
    """RGBA with the corners outside a rounded square of `radius` transparent (antialiased)."""
    out = bytearray(size * size * 4)
    n = 4
    for y in range(size):
        for x in range(size):
            near = (x < radius + 1 or x >= size - radius - 1) and (y < radius + 1 or y >= size - radius - 1)
            if near:
                hit = 0
                for sy in range(n):
                    for sx in range(n):
                        px, py = x + (sx + 0.5) / n, y + (sy + 0.5) / n
                        cx, cy = min(max(px, radius), size - radius), min(max(py, radius), size - radius)
                        hit += (px - cx) ** 2 + (py - cy) ** 2 <= radius * radius
                a = hit / (n * n)
            else:
                a = 1.0
            i, o = (y * size + x) * 3, (y * size + x) * 4
            out[o : o + 3] = rgb[i : i + 3]
            out[o + 3] = round(255 * a)
    return mac.png_rgba(size, size, out)


def pngs():
    """{file name: PNG bytes} for every brand PNG."""
    files = {
        "icon-180.png": ios.png_bytes(180, 180, _render("app-icon.svg", 180)),
        "icon-maskable-512.png": ios.png_bytes(512, 512, _render("app-icon-maskable.svg", 512)),
    }
    for size in (192, 512):
        files[f"icon-{size}.png"] = _rounded(_render("app-icon.svg", size), size, 112 * size / 512)
    for size, svg in ((16, "favicon-16.svg"), (32, "favicon-32.svg")):
        files[f"favicon-{size}.png"] = _rounded(_render(svg, size), size, size * 0.225)
    return files


if __name__ == "__main__":
    for name, data in pngs().items():
        with open(os.path.join(BRAND, name), "wb") as f:
            f.write(data)
    print("brand PNGs written")
