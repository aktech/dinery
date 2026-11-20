#!/usr/bin/env python3
"""Writes the Mac app's 1024x1024 icon from web/public/brand/app-icon.svg, so
the mark is not drawn twice: the square icon (rendered by ios-assets.py)
shrunk to the 824-pixel rounded body of Apple's macOS icon grid, on a
transparent canvas. scripts/build-macos-app.sh turns it into an .icns.

Python's standard library only.

  python3 -I scripts/macos-icon.py <out.png>
"""
import importlib.util
import math
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CANVAS = 1024
BODY = 824  # Apple's macOS icon grid: an 824-point body, 100 points in from each edge
RADIUS = 185.4


def _ios_assets():
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location("ios_assets", os.path.join(ROOT, "scripts", "ios-assets.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _inside(px, py):
    """How much of the pixel at (px, py) of the body lies inside its rounded corners, 0..1."""
    n, hit = 4, 0
    for sy in range(n):
        for sx in range(n):
            x, y = px + (sx + 0.5) / n, py + (sy + 0.5) / n
            cx = min(max(x, RADIUS), BODY - RADIUS)
            cy = min(max(y, RADIUS), BODY - RADIUS)
            hit += math.hypot(x - cx, y - cy) <= RADIUS
    return hit / (n * n)


def png_rgba(width, height, rgba):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    stride = width * 4
    raw = b"".join(b"\x00" + bytes(rgba[y * stride : (y + 1) * stride]) for y in range(height))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def render():
    body = _ios_assets().render_icon(os.path.join(ROOT, "web", "public", "brand", "app-icon.svg"), BODY)
    out = bytearray(CANVAS * CANVAS * 4)
    edge = RADIUS + 2
    pad = (CANVAS - BODY) // 2
    for y in range(BODY):
        for x in range(BODY):
            near_corner = (x < edge or x >= BODY - edge) and (y < edge or y >= BODY - edge)
            a = _inside(x, y) if near_corner else 1.0
            if a == 0:
                continue
            i, o = (y * BODY + x) * 3, ((y + pad) * CANVAS + x + pad) * 4
            out[o : o + 3] = body[i : i + 3]
            out[o + 3] = round(255 * a)
    return png_rgba(CANVAS, CANVAS, out)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: macos-icon.py <out.png>")
    with open(sys.argv[1], "wb") as f:
        f.write(render())
