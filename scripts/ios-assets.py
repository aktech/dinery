#!/usr/bin/env python3
"""Writes the iPhone app's asset catalog (ios/Dine/Assets.xcassets) from the
web app's brand and colours, so neither is drawn twice:

- AppIcon: web/public/brand/app-icon.svg rendered as one 1024x1024 opaque
  RGB PNG (the single size iOS 18 takes).
- LaunchBackground: the app's --canvas colour in web/src/styles.css, light
  and dark, for the launch screen and the web view behind the page.
- LaunchLogo: the logo (web/public/brand/dine-logo.svg, dine-logo-white.svg
  in dark) drawn on that canvas, centred on the launch screen.

Python's standard library only: the SVGs are a square and filled paths
(fill-opacity allowed), which this renders itself.

  python3 -I scripts/ios-assets.py          write the files
  python3 -I scripts/ios-assets.py --check  exit 1 if they are out of date
"""
import json
import math
import os
import re
import struct
import sys
import tempfile
import xml.etree.ElementTree as ET
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SVG = os.path.join(ROOT, "web", "public", "brand", "app-icon.svg")
CSS = os.path.join(ROOT, "web", "src", "styles.css")
ASSETS = os.path.join(ROOT, "ios", "Dine", "Assets.xcassets")
ICON = os.path.join(ASSETS, "AppIcon.appiconset", "AppIcon.png")
BRAND = os.path.join(ROOT, "web", "public", "brand")
LAUNCH = os.path.join(ASSETS, "LaunchLogo.imageset")
LAUNCH_PT = 170  # the logo's width on the launch screen, in points (its letters about 32 pt tall)
LAUNCH_SCALE = 3
SIZE = 1024
SUB = 16  # sample rows per pixel row; horizontal coverage is exact

# ---- SVG -------------------------------------------------------------------


def _transform(text):
    """`translate(a b) scale(s) ...` as a function on points (rightmost first)."""
    ops = re.findall(r"(translate|scale)\(([^)]*)\)", text or "")
    if re.sub(r"(translate|scale)\([^)]*\)", "", text or "").strip():
        raise ValueError(f"unsupported transform: {text}")

    def apply(p):
        x, y = p
        for name, args in reversed(ops):
            v = [float(a) for a in re.split(r"[\s,]+", args.strip())]
            if name == "translate":
                x, y = x + v[0], y + (v[1] if len(v) > 1 else 0)
            else:
                x, y = x * v[0], y * (v[1] if len(v) > 1 else v[0])
        return x, y

    return apply


def _polygons(d, steps=24):
    """Absolute M L H V Q Z path data as closed polygons."""
    tokens = re.findall(r"[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?", d)
    polys, cur, i, cmd = [], [], 0, None
    x = y = 0.0

    def num():
        nonlocal i
        i += 1
        return float(tokens[i - 1])

    while i < len(tokens):
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
            if cmd not in "MLHVQZ":
                raise ValueError(f"unsupported path command: {cmd}")
            if cmd == "Z":
                if cur:
                    polys.append(cur)
                cur = []
                continue
        if cmd == "M":
            if cur:
                polys.append(cur)
            x, y = num(), num()
            cur = [(x, y)]
            cmd = "L"
        elif cmd == "L":
            x, y = num(), num()
            cur.append((x, y))
        elif cmd == "H":
            x = num()
            cur.append((x, y))
        elif cmd == "V":
            y = num()
            cur.append((x, y))
        elif cmd == "Q":
            cx, cy, ex, ey = num(), num(), num(), num()
            for k in range(1, steps + 1):
                t = k / steps
                u = 1 - t
                cur.append((u * u * x + 2 * u * t * cx + t * t * ex, u * u * y + 2 * u * t * cy + t * t * ey))
            x, y = ex, ey
        else:
            raise ValueError("path data before a command")
    if cur:
        polys.append(cur)
    return polys


def _hex(c):
    c = c.lstrip("#")
    return tuple(int(c[k : k + 2], 16) for k in (0, 2, 4))


def _shapes(svg_path, size):
    """(background, [(fill, polygons in pixels)]) of the icon SVG."""
    root = ET.parse(svg_path).getroot()
    ns = "{http://www.w3.org/2000/svg}"
    vx, vy, vw, vh = (float(v) for v in root.get("viewBox").split())
    if (vx, vy, vw, vh) != (0, 0, vw, vw):
        raise ValueError("the icon's viewBox must be a square at 0 0")
    scale = size / vw
    background, fills = None, []

    def walk(el, outer):
        nonlocal background
        here = _transform(el.get("transform"))
        to_px = lambda p: outer(here(p))  # noqa: E731
        tag = el.tag.replace(ns, "")
        if tag == "rect":
            if el.get("width") != el.get("height") or float(el.get("width")) != vw or el.get("rx"):
                raise ValueError("the rect must be the full square background")
            background = _hex(el.get("fill"))
        elif tag == "path":
            polys = [[to_px(p) for p in poly] for poly in _polygons(el.get("d"))]
            fills.append((_hex(el.get("fill")), polys, float(el.get("fill-opacity", 1))))
        elif tag not in ("svg", "g"):
            raise ValueError(f"unsupported element: {tag}")
        for child in el:
            walk(child, to_px)

    walk(root, lambda p: (p[0] * scale, p[1] * scale))
    if background is None:
        raise ValueError("the icon needs an opaque background rect")
    return background, fills


def _coverage(polys, size):
    """Per pixel, how much of it the polygons cover (nonzero rule), 0..1."""
    rows = [[] for _ in range(size * SUB)]
    for poly in polys:
        for (x0, y0), (x1, y1) in zip(poly, poly[1:] + poly[:1]):
            if y0 == y1:
                continue
            direction = 1 if y1 > y0 else -1
            lo, hi = min(y0, y1), max(y0, y1)
            first = max(0, math.ceil(lo * SUB - 0.5))
            last = min(size * SUB - 1, math.ceil(hi * SUB - 0.5) - 1)
            for s in range(first, last + 1):
                y = (s + 0.5) / SUB
                rows[s].append((x0 + (y - y0) * (x1 - x0) / (y1 - y0), direction))
    cover = [[0.0] * size for _ in range(size)]
    w = 1.0 / SUB
    for s, hits in enumerate(rows):
        if not hits:
            continue
        hits.sort()
        line, diff = cover[s // SUB], [0.0] * (size + 1)
        winding = 0
        for k, (x, d) in enumerate(hits):
            was = winding
            winding += d
            if was == 0 or winding != 0 or k == 0:
                if was == 0 and winding != 0:
                    start = x
                continue
            a, b = max(0.0, start), min(float(size), x)
            if b <= a:
                continue
            ia, ib = int(a), int(b)
            if ia == ib:
                line[ia] += (b - a) * w
                continue
            line[ia] += (ia + 1 - a) * w
            if ib < size:
                line[ib] += (b - ib) * w
            diff[ia + 1] += w
            diff[ib] -= w
        run = 0.0
        for i in range(size):
            run += diff[i]
            line[i] += run
    return cover


def render_icon(svg_path, size):
    """The icon as opaque RGB bytes, row by row."""
    background, fills = _shapes(svg_path, size)
    pixels = bytearray(bytes(background) * size * size)
    for colour, polys, opacity in fills:
        cover = _coverage(polys, size)
        for y in range(size):
            row = cover[y]
            for x in range(size):
                c = min(1.0, row[x]) * opacity
                if c <= 0:
                    continue
                o = (y * size + x) * 3
                for k in range(3):
                    pixels[o + k] = round(pixels[o + k] + (colour[k] - pixels[o + k]) * c)
    return bytes(pixels)


def launch_logo(svg_path, canvas):
    """(width, height, RGB) of the launch screen's logo: the lockup centred on a
    square of the canvas colour, LAUNCH_PT points wide, at LAUNCH_SCALE."""
    text = open(svg_path).read()
    vx, vy, vw, vh = (float(v) for v in re.search(r'viewBox="([^"]+)"', text).group(1).split())
    inner = text[text.index(">", text.index("<svg")) + 1 : text.rindex("</svg>")]
    side = LAUNCH_PT
    k = side / vw
    square = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}"><rect width="{side}" height="{side}" fill="{canvas}"/>'
        f'<g transform="translate({side / 2} {side / 2}) scale({k}) translate({-(vx + vw / 2)} {-(vy + vh / 2)})">{inner}</g></svg>'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as f:
        f.write(square)
    try:
        px = side * LAUNCH_SCALE
        return px, px, render_icon(f.name, px)
    finally:
        os.unlink(f.name)


def launch_pngs():
    """{path: (width, height, RGB)} of the launch logo, light and dark."""
    light, dark = canvas_colours(open(CSS).read())
    return {
        os.path.join(LAUNCH, "LaunchLogo.png"): launch_logo(os.path.join(BRAND, "dine-logo.svg"), light),
        os.path.join(LAUNCH, "LaunchLogo-dark.png"): launch_logo(os.path.join(BRAND, "dine-logo-white.svg"), dark),
    }


# ---- PNG -------------------------------------------------------------------


def png_bytes(width, height, rgb):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    stride = width * 3
    raw = b"".join(b"\0" + rgb[y * stride : (y + 1) * stride] for y in range(height))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def read_png(path):
    """(width, height, RGB bytes) of an 8-bit RGB or RGBA PNG; alpha dropped."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a PNG")
    pos, idat, head = 8, b"", None
    while pos < len(data):
        (n,) = struct.unpack(">I", data[pos : pos + 4])
        kind, body = data[pos + 4 : pos + 8], data[pos + 8 : pos + 8 + n]
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    width, height, depth, ctype, _, _, interlace = head
    if depth != 8 or ctype not in (2, 6) or interlace:
        raise ValueError(f"{path}: only 8-bit RGB or RGBA, not interlaced")
    bpp = 3 if ctype == 2 else 4
    stride = width * bpp
    raw = zlib.decompress(idat)
    out, prev = bytearray(), bytearray(stride)
    for y in range(height):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        for x in range(width):
            out += line[x * bpp : x * bpp + 3]
    return width, height, bytes(out)


# ---- the catalog -----------------------------------------------------------


def canvas_colours(css):
    """(light, dark) --canvas of the app's stylesheet."""
    light = re.search(r"--canvas:\s*(#[0-9a-fA-F]{6})", css)
    dark_at = css.find("prefers-color-scheme: dark")
    dark = re.search(r"--canvas:\s*(#[0-9a-fA-F]{6})", css[dark_at:]) if dark_at >= 0 else None
    if not light or not dark:
        raise ValueError("styles.css has no light and dark --canvas")
    return light.group(1).lower(), dark.group(1).lower()


def _colour(hex_):
    r, g, b = _hex(hex_)
    comps = {"red": f"0x{r:02X}", "green": f"0x{g:02X}", "blue": f"0x{b:02X}", "alpha": "1.000"}
    return {"color-space": "srgb", "components": comps}


def _json(value):
    return json.dumps(value, indent=2, sort_keys=True) + "\n"


def catalog():
    """Every text file of the catalog, by path."""
    info = {"author": "xcode", "version": 1}
    light, dark = canvas_colours(open(CSS).read())
    return {
        os.path.join(ASSETS, "Contents.json"): _json({"info": info}),
        os.path.join(ASSETS, "AppIcon.appiconset", "Contents.json"): _json(
            {"images": [{"filename": "AppIcon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}], "info": info}
        ),
        os.path.join(LAUNCH, "Contents.json"): _json(
            {
                "images": [
                    {"filename": "LaunchLogo.png", "idiom": "universal", "scale": f"{LAUNCH_SCALE}x"},
                    {"appearances": [{"appearance": "luminosity", "value": "dark"}], "filename": "LaunchLogo-dark.png", "idiom": "universal", "scale": f"{LAUNCH_SCALE}x"},
                ],
                "info": info,
            }
        ),
        os.path.join(ASSETS, "LaunchBackground.colorset", "Contents.json"): _json(
            {
                "colors": [
                    {"color": _colour(light), "idiom": "universal"},
                    {"appearances": [{"appearance": "luminosity", "value": "dark"}], "color": _colour(dark), "idiom": "universal"},
                ],
                "info": info,
            }
        ),
    }


def stale():
    """Catalog files that differ from what this script writes. The icon is
    compared by its pixels: zlib versions may compress the same image
    differently."""
    out = [p for p, text in catalog().items() if not os.path.exists(p) or open(p).read() != text]
    try:
        same = read_png(ICON) == (SIZE, SIZE, render_icon(SVG, SIZE))
    except (OSError, ValueError):
        same = False
    for path, (w, h, rgb) in launch_pngs().items():
        try:
            if read_png(path) != (w, h, rgb):
                out.append(path)
        except (OSError, ValueError):
            out.append(path)
    return out + ([] if same else [ICON])


def main():
    if sys.argv[1:] == ["--check"]:
        old = stale()
        for p in old:
            print(f"out of date: {os.path.relpath(p, ROOT)}", file=sys.stderr)
        if old:
            print("run: python3 -I scripts/ios-assets.py", file=sys.stderr)
        return 1 if old else 0
    if sys.argv[1:]:
        print(__doc__, file=sys.stderr)
        return 2
    for path, text in catalog().items():
        os.makedirs(os.path.dirname(path), exist_ok=True)
        open(path, "w").write(text)
    open(ICON, "wb").write(png_bytes(SIZE, SIZE, render_icon(SVG, SIZE)))
    for path, (w, h, rgb) in launch_pngs().items():
        open(path, "wb").write(png_bytes(w, h, rgb))
    print(f"wrote {os.path.relpath(ASSETS, ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
