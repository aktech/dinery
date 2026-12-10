#!/usr/bin/env bash
# Installs the desktop app's .deb (scripts/build-desktop.sh) in a clean
# sandbox and drives it against a real dined through the relay: signing in
# by `dine device add`, one running copy, the agent list, a terminal,
# notifications, previews and links, window size and theme. Then starts the
# AppImage on Ubuntu with no GTK or WebKitGTK and checks that it signs in
# the same way. The same dined setup as scripts/e2e-browser.sh.
# Screenshots land in docs/screenshots/desktop/.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
# The image is the multi-arch index digest (one platform's manifest fails on the other
# architecture), and the builder's name carries it, so a new image never reuses an old builder.
image="rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94"
tester=${DINE_DESKTOP_TESTER:-$(sandbox_name "dine-desktop-tester-$(printf %s "$image" | sha1sum | cut -c1-6)")}
# The AppImage runs on another distribution, without WebKitGTK or GTK.
other="$tester-noble"
other_image="ubuntu:24.04@sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289"
deb=$(ls target/desktop/dine-desktop_*_amd64.deb 2>/dev/null | head -1)
[ -n "$deb" ] || { echo "no .deb: run scripts/build-desktop.sh first" >&2; exit 1; }
[ -x target/release/dine ] || scripts/build.sh >/dev/null

home=$(mktemp -d)
export DINE_HOME="$home" DINE_GUEST="$repo/target/release/dine-guest" DINE_APP_URL="http://localhost:8080/" DINE_SANDBOX_MEMORY=512M DINE_NAME=machine-a
dine=target/release/dine
$dine daemon >"$home/dined.log" 2>&1 &
pid=$!
# A second machine joins the fleet; the app must show it without signing in again.
home_b=$(mktemp -d)
DINE_HOME="$home_b" DINE_NAME=machine-b $dine daemon >"$home_b/dined.log" 2>&1 &
pid_b=$!
# The apps sign in without Google, through this shared directory: drive.py
# writes the .deb app's key (desktop.req) and the loop below adds it on the
# machine; for the AppImage, appimage_signin reads the key from its storage.
signin="$repo/target/e2e-desktop-signin"
adder=
cleanup() {
	[ -z "$adder" ] || kill "$adder" 2>/dev/null || true
	rm -rf "$signin"
	for ws in $($dine ls --ids 2>/dev/null); do $dine rm "$ws" || true; done
	kill $pid $pid_b 2>/dev/null || true
	rm -rf "$home_b"
	msb stop -q "$tester" "$other" 2>/dev/null || true
	rm -rf "$home"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
until $dine ls >/dev/null 2>&1; do sleep 0.2; done
until DINE_HOME="$home_b" $dine ls >/dev/null 2>&1; do sleep 0.2; done
token=$($dine invite | grep -o 'dine-invite-[A-Za-z0-9_-]*')
DINE_HOME="$home_b" $dine join "$token"

# The agent serves a page on 8000, echoes what it is sent, and sends its
# owner a message (dine notify) when it reads the line "need".
site=$(tar -C web/tests/site -cz . | base64 -w0)
agent=$($dine new --agent "sh -c 'mkdir -p /tmp/site && echo $site | base64 -d | tar -xz -C /tmp/site && (cd /tmp/site && python3 -m http.server 8000 >/dev/null 2>&1 &) ; echo browser-ready; while read l; do case \$l in need) dine notify --title \"Build done\" \"All tests pass\";; esac; echo \$l; done'" --no-attach)
until $dine ls | grep "^$agent " | grep -qv starting; do sleep 0.3; done
rm -rf "$signin"
mkdir -p "$signin"
$dine web-config >"$signin/config.json"
add_devices() {
	while :; do
		for f in "$signin"/*.req; do
			[ -e "$f" ] || continue
			{ read -r _machine; read -r key; read -r name; } <"$f"
			$dine device add "$key" --name "$name" || echo "dine device add failed for $name" >&2
			mv "$f" "$f.done"
		done
		sleep 0.3
	done
}
add_devices &
adder=$!

state=$(msb ls --format json | python3 -c "import json,sys; print(next((r['status'] for r in json.load(sys.stdin) if r['name']=='$tester'), 'missing'))")
if [ "$state" = missing ]; then
	msb create -q --name "$tester" -m 1400M -c 2 -v "$repo:/src" "$image"
	msb exec "$tester" -- bash -c 'export DEBIAN_FRONTEND=noninteractive; apt-get update -qq && apt-get install -y -qq --no-install-recommends xvfb x11-utils dbus dbus-x11 webkit2gtk-driver imagemagick xdotool python3 desktop-file-utils xdg-utils dunst mutter xdg-desktop-portal xdg-desktop-portal-gtk dconf-gsettings-backend dconf-service gsettings-desktop-schemas >/dev/null'
elif [ "$state" != Running ]; then
	msb start -q "$tester"
fi
# Install the package the way a user would; apt pulls in WebKitGTK.
msb exec "$tester" -- bash -c "rm -rf ~/.config/dine-desktop ~/.local/share/dine-desktop ~/.local/share/io.github.aktech.dine /tmp/opened.txt; DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --reinstall /src/$deb >/dev/null"
msb exec "$tester" -- /src/desktop/tests/session.sh python3 /src/desktop/tests/drive.py /usr/bin/dine-desktop "$agent" /src/target/e2e-desktop-signin /src/docs/screenshots/desktop

# The AppImage on Ubuntu 24.04 with only what any desktop has (X, GL,
# fonts, sound): no GTK, no WebKitGTK. One sandbox at a time.
appimage=$(ls target/desktop/dine-desktop-*-x86_64.AppImage | head -1)
msb stop -q "$tester"
state=$(msb ls --format json | python3 -c "import json,sys; print(next((r['status'] for r in json.load(sys.stdin) if r['name']=='$other'), 'missing'))")
if [ "$state" = missing ]; then
	msb create -q --name "$other" -m 1400M -c 2 -v "$repo:/src" "$other_image"
	msb exec "$other" -- bash -c 'export DEBIAN_FRONTEND=noninteractive; apt-get update -qq && apt-get install -y -qq --no-install-recommends xvfb x11-utils dbus imagemagick procps ca-certificates libgl1 libegl1 libgles2 libgbm1 libfontconfig1 fonts-dejavu-core libharfbuzz0b libfribidi0 libthai0 libasound2t64 libx11-xcb1 libsm6 libice6 xdotool >/dev/null'
elif [ "$state" != Running ]; then
	msb start -q "$other"
fi
machine=$($dine fleet | awk '/^MACHINES/{getline; print $1}')
# Adds the AppImage's key once its storage holds one, then waits for the app
# to store the fleet, which it does only once the machine has let it in.
appimage_signin() {
	local added=
	for _ in $(seq 300); do
		if [ -z "$added" ] && key=$(python3 desktop/tests/web_storage.py key "$signin/appimage-storage" 2>/dev/null); then
			$dine device add "$key" --name "AppImage on Ubuntu" && added=1
		fi
		if [ -n "$added" ] && python3 desktop/tests/web_storage.py has "$signin/appimage-storage" "$machine" 2>/dev/null; then
			touch "$signin/appimage.done"
			return 0
		fi
		sleep 0.5
	done
	touch "$signin/appimage.done"
	return 1
}
appimage_signin &
watcher=$!
msb exec "$other" -- /src/desktop/tests/session.sh /src/desktop/tests/appimage.sh "/src/$appimage" /src/target/e2e-desktop-signin /src/docs/screenshots/desktop
if wait "$watcher"; then
	echo "ok   the AppImage signs in on Ubuntu 24.04 without GTK or WebKitGTK installed (added by dine device add, it stores the fleet)"
else
	echo "FAIL the AppImage did not sign in on Ubuntu 24.04"
	exit 1
fi
