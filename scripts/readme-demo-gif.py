"""The README's demo GIF from scripts/readme-demo.mjs's frames: at most 10 frames a second, each held as long as
the page showed it, the last for 3 s. Needs ImageMagick (convert). Frames are resized one at a time first, so
ImageMagick's default memory policy is enough.
Usage: python3 -I scripts/readme-demo-gif.py FRAMES_DIR OUT.gif WIDTH"""
import json, os, subprocess, sys

take, out, width = sys.argv[1], sys.argv[2], int(sys.argv[3])
ts = json.load(open(os.path.join(take, "timing.json")))
small = os.path.join(take, f"w{width}")
os.makedirs(small, exist_ok=True)
frames = [os.path.join(small, f"f{i:04d}.jpg") for i in range(len(ts))]
for i, f in enumerate(frames):
    if not os.path.exists(f):
        subprocess.run(["convert", os.path.join(take, f"f{i:04d}.jpg"), "-resize", f"{width}x", "-quality", "95", f], check=True)
keep, delays = [0], []
for i in range(1, len(ts)):
    if ts[i] - ts[keep[-1]] >= 0.1:
        delays.append(round((ts[i] - ts[keep[-1]]) * 100))
        keep.append(i)
if keep[-1] != len(ts) - 1:  # always end on the final frame
    delays.append(round((ts[-1] - ts[keep[-1]]) * 100))
    keep.append(len(ts) - 1)
delays.append(300)  # hold the last frame
args = ["convert"]
for i, d in zip(keep, delays):
    args += ["-delay", str(max(d, 2)), frames[i]]
args += ["-dither", "None", "-colors", "96", "-layers", "Optimize", "-loop", "0", out]
subprocess.run(args, check=True)
print(len(keep), "frames,", os.path.getsize(out) // 1024, "KiB,", round(sum(delays) / 100, 1), "s")
