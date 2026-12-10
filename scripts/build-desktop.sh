#!/usr/bin/env bash
# Builds the Linux desktop app (desktop/, Tauri 2) as
# target/desktop/dine-desktop_<version>_amd64.deb and
# target/desktop/dine-desktop-<version>-x86_64.AppImage.
# Everything runs in a builder sandbox with the WebKitGTK 4.1 build
# dependencies; nothing is installed on the host. Needs web/dist, which
# scripts/build-web.sh builds.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
# The image is the multi-arch index digest (one platform's manifest fails on the other
# architecture), and the builder's name carries it, so a new image never reuses an old builder.
image="rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94"
builder=${DINE_DESKTOP_BUILDER:-$(sandbox_name "dine-desktop-builder-$(printf %s "$image" | sha1sum | cut -c1-6)")}

desktop/stage-web.sh web/dist

state=$(msb ls --format json | python3 -c "import json,sys; print(next((r['status'] for r in json.load(sys.stdin) if r['name']=='$builder'), 'missing'))")
if [ "$state" = missing ]; then
	msb create -q --name "$builder" -m 2G -c 2 --root-disk 14G -v "$repo:/src" -w /src "$image"
	msb exec "$builder" -- bash -c 'set -e
		export DEBIAN_FRONTEND=noninteractive
		apt-get update -qq
		apt-get install -y -qq --no-install-recommends libwebkit2gtk-4.1-dev libdbus-1-dev librsvg2-bin squashfs-tools >/dev/null'
elif [ "$state" != Running ]; then
	msb start -q "$builder"
fi
msb exec "$builder" -- bash /src/desktop/package.sh
msb stop -q "$builder"
echo "built target/desktop"
