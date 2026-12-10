#!/usr/bin/env python3
"""The website's app screenshots (site/assets/img) from the README's (docs/images, scripts/readme-shots.sh), at the
widths site/index.html asks for. The phone agent screen is one image for both themes: its terminal is dark in both.
Usage: python3 -I scripts/site-shots.py [SHOTS_DIR] [SITE_IMG_DIR]   (needs Pillow)"""
import sys
from PIL import Image

shots = sys.argv[1] if len(sys.argv) > 1 else "docs/images"
site = sys.argv[2] if len(sys.argv) > 2 else "site/assets/img"

# (source shot, site name, width)
SIZES = [("phone-agent-dark", "phone-agent-600", 600)]
for s in ("light", "dark"):
    SIZES += [
        (f"desktop-agent-{s}", f"desktop-agent-{s}-1200", 1200),
        (f"desktop-agent-{s}", f"desktop-agent-{s}-2400", 2400),
        (f"desktop-agents-{s}", f"desktop-agents-{s}-1200", 1200),
    ]
    SIZES += [(f"phone-{p}-{s}", f"phone-{p}-{s}-600", 600) for p in ("agents", "new-agent", "signin")]

for src, dst, width in SIZES:
    im = Image.open(f"{shots}/{src}.webp")
    out = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
    out.save(f"{site}/{dst}.webp", quality=85, method=6)
    print(f"ok {site}/{dst}.webp {out.width}x{out.height}")
