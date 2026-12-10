#!/usr/bin/env bash
# Every still picture and recording of the app in the README and on the website, from the web app's demo data:
#   docs/images/{phone,desktop}-*.webp   scripts/readme-shots.sh (in its browser sandbox)
#   site/assets/img/*-{600,1200,2400}.webp   scripts/site-shots.py, from those
#   docs/images/demo.gif   scripts/readme-demo.mjs + scripts/readme-demo-gif.py
#   docs/images/*-framed.webp, demo-framed.gif   scripts/frame-phone.py
# The social card (og.png) and the footer art are not app screens and are left alone.
# Usage: scripts/app-images.sh
# Needs what scripts/readme-shots.sh needs (web/pkg, web/node_modules, msb), Node 22+ and chromium on PATH,
# ImageMagick (convert) and uv (for Pillow).
set -euo pipefail
cd "$(dirname "$0")/.."
py() { uv run -q --no-project --with pillow==13.0.0 python3 -I "$@"; }

scripts/readme-shots.sh docs/images
py scripts/site-shots.py docs/images site/assets/img

take=$(mktemp -d)
port=8096
python3 -m http.server "$port" --bind 127.0.0.1 --directory web/dist >/dev/null 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true; rm -rf "$take"' EXIT
until curl -sf -o /dev/null "http://127.0.0.1:$port/"; do sleep 0.2; done
node scripts/readme-demo.mjs "http://127.0.0.1:$port/?demo=agents" "$take"
python3 -I scripts/readme-demo-gif.py "$take" docs/images/demo.gif 432

for s in light dark; do
	for p in agents agent new-agent signin; do
		py scripts/frame-phone.py "docs/images/phone-$p-$s.webp" "docs/images/phone-$p-$s-framed.webp"
	done
done
py scripts/frame-phone.py docs/images/demo.gif docs/images/demo-framed.gif
echo "app images done"
