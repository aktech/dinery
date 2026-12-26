#!/usr/bin/env python3
"""Writes the Tactile direction's ink blue logo and mark beside the official ones in web/public/brand.

Only the slabs' fills change (the shapes stay byte for byte the official ones): on light grounds the slabs are ink
blue #1D3A6B at their official opacities, on dark grounds #8FB3E8 at 0.3 and 0.6. The chevron and the wordmark keep
their official ink or white. Run: python3 scripts/brand-inkblue.py
"""
from pathlib import Path

BRAND = Path(__file__).resolve().parent.parent / "web" / "public" / "brand"
EMBER = 'fill="#FF6B3D"'
LIGHT = {EMBER: 'fill="#1D3A6B"'}
DARK = {EMBER: 'fill="#8FB3E8"', 'fill-opacity="0.28"': 'fill-opacity="0.3"', 'fill-opacity="0.55"': 'fill-opacity="0.6"'}

for src, out, swaps in [
    ("dine-logo.svg", "dine-logo-inkblue.svg", LIGHT),
    ("dine-logo-white.svg", "dine-logo-inkblue-white.svg", DARK),
    ("dine-mark.svg", "dine-mark-inkblue.svg", LIGHT),
    ("dine-mark-white.svg", "dine-mark-inkblue-white.svg", DARK),
]:
    svg = (BRAND / src).read_text()
    assert svg.count(EMBER) == 3, f"{src}: expected three ember slabs"
    for a, b in swaps.items():
        svg = svg.replace(a, b)
    (BRAND / out).write_text(svg)
    print(out)
