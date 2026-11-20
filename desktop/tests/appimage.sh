#!/usr/bin/env bash
# Starts the AppImage on a system without WebKitGTK, asks to be added on the
# machine, and keeps a screenshot of its window. There is no WebDriver here:
# the app's web storage is copied to <signin-dir>/appimage-storage, where
# scripts/e2e-desktop.sh reads the device key, runs `dine device add`, and
# writes <signin-dir>/appimage.done once the app has stored the fleet.
# Usage: appimage.sh <AppImage> <signin-dir> <screenshot-dir>
set -euo pipefail
image=$1 signin=$2 shots=$3
if ldconfig -p | grep -qE 'libwebkit2gtk|libgtk-3'; then
	echo "WebKitGTK or GTK is installed here; this test needs a system without them" >&2
	exit 1
fi
storage=~/.local/share/io.github.aktech.dine
rm -rf ~/.config/dine-desktop "$storage"
mkdir -p ~/.config/dine-desktop
cp "$signin/config.json" ~/.config/dine-desktop/config.json
# A microVM has no FUSE; the runtime then unpacks itself instead of mounting.
export APPIMAGE_EXTRACT_AND_RUN=1
"$image" >/tmp/appimage.log 2>&1 &
# Unpacking, starting WebKit and loading the wasm client.
timeout 60 xdotool search --sync --onlyvisible --class dine-desktop >/dev/null
sleep 10
for _ in $(seq 120); do
	[ -e "$signin/appimage.done" ] && break
	rm -rf "$signin/appimage-storage.tmp"
	cp -r "$storage" "$signin/appimage-storage.tmp" 2>/dev/null || true
	rm -rf "$signin/appimage-storage"
	mv "$signin/appimage-storage.tmp" "$signin/appimage-storage" 2>/dev/null || true
	sleep 1
done
sleep 2
import -window root "$shots/appimage-ubuntu-agents-window.png"
pgrep -a WebKit | sed 's/^[0-9]* /running: /' || true
