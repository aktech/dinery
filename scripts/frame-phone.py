#!/usr/bin/env python3
# Usage: scripts/frame-phone.py SCREENSHOT.webp|RECORDING.gif OUT (needs Pillow). Makes the README's framed phones.
"""Puts a phone screenshot (or every frame of a GIF) inside an iPhone body like the landing page's: rounded screen,
12-point dark bezel, a 1-point rim and a soft shadow, on a transparent background."""
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageSequence

def body(w, h, island):
    k = w / 402
    b, r = round(12 * k), round(55 * k)
    pad = round(28 * k)
    W, H = w + 2 * b + 2 * pad, h + 2 * b + 2 * pad
    base = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    sh = Image.new("L", (W, H), 0)
    ImageDraw.Draw(sh).rounded_rectangle((pad, pad + round(10 * k), W - pad, H - pad + round(6 * k)), r + b, fill=110)
    base.putalpha(sh.filter(ImageFilter.GaussianBlur(round(14 * k))))
    base = Image.composite(Image.new("RGBA", (W, H), (0, 0, 0, 255)), Image.new("RGBA", (W, H), (0, 0, 0, 0)), base.split()[3])
    d = ImageDraw.Draw(base)
    d.rounded_rectangle((pad - 1, pad - 1, W - pad, H - pad), r + b + 1, fill=(42, 44, 49, 255))
    d.rounded_rectangle((pad, pad, W - pad - 1, H - pad - 1), r + b, fill=(18, 19, 22, 255))
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, w - 1, h - 1), r, fill=255)
    def put(screen):
        out = base.copy()
        s = screen.convert("RGBA")
        if island:
            sd = ImageDraw.Draw(s)
            iw, ih, top = round(125 * k), round(37 * k), round(11 * k)
            sd.rounded_rectangle(((w - iw) // 2, top, (w + iw) // 2, top + ih), ih // 2, fill=(0, 0, 0, 255))
        out.paste(s, (pad + b, pad + b), mask)
        return out
    return put

src, dst = sys.argv[1], sys.argv[2]
im = Image.open(src)
if getattr(im, "n_frames", 1) > 1:
    # A recording of the app's page has no status bar: give it the iPhone's (54 points) in the page's own colour.
    inset = round(54 * im.width / 402)
    put = body(im.width, im.height + inset, island=True)
    frames, durs = [], []
    for f in ImageSequence.Iterator(im):
        f = f.convert("RGBA")
        tall = Image.new("RGBA", (f.width, f.height + inset), f.getpixel((4, 4)))
        tall.paste(f, (0, inset))
        frames.append(put(tall))
        durs.append(f.info.get("duration", 80))
    # A GIF pixel is either fully shown or fully clear: the soft shadow would turn into a black box, so it goes, and
    # everything outside the phone body is clear.
    gif = []
    for f in frames:
        a = f.split()[3].point(lambda v: 255 if v >= 250 else 0)
        rgb = f.convert("RGB").quantize(255, dither=Image.Dither.NONE)
        rgb.paste(255, mask=Image.eval(a, lambda v: 255 - v))
        rgb.info["transparency"] = 255
        gif.append(rgb)
    gif[0].save(dst, save_all=True, append_images=gif[1:], duration=durs, loop=0, disposal=2, transparency=255, optimize=True)
else:
    put = body(im.width, im.height, island=False)
    out = put(im)
    out.save(dst, quality=90, method=6) if dst.endswith(".webp") else out.save(dst)
