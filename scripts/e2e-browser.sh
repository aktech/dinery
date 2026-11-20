#!/usr/bin/env bash
# Signs real Chromium and WebKit (iPhone profile) in to a real dined through
# the relay (their keys added with `dine device add`), lists agents, opens a
# terminal and types into it.
# Browsers run in a sandbox: the host has no browser libraries.
# Screenshots land in docs/screenshots/.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester=$(sandbox_name dine-browser-tester)
# Always rebuild: the wasm client embeds the protocol types, and a stale
# build silently drops fields the daemon now sends.
scripts/build-web.sh >/dev/null
scripts/build.sh >/dev/null

home=$(mktemp -d)
export DINE_HOME="$home" DINE_GUEST="$repo/target/release/dine-guest" DINE_APP_URL="http://localhost:8080/" DINE_SANDBOX_MEMORY=768M DINE_NAME=machine-a
dine=target/release/dine
$dine daemon >"$home/dined.log" 2>&1 &
pid=$!
# A second machine joins the fleet; the app must show it without signing in again.
home_b=$(mktemp -d)
DINE_HOME="$home_b" DINE_NAME=machine-b $dine daemon >"$home_b/dined.log" 2>&1 &
pid_b=$!
# Test browsers sign in without Google: app.mjs writes each browser's key
# here (web/tests/signin.mjs) and the loop below adds it on the machine.
signin="$repo/target/e2e-signin"
adder=
cleanup() {
	[ -z "$adder" ] || kill "$adder" 2>/dev/null || true
	rm -rf "$signin"
	for ws in $($dine ls --ids 2>/dev/null); do $dine rm "$ws" || true; done
	kill $pid $pid_b 2>/dev/null || true
	rm -rf "$home_b"
	msb stop -q "$tester" 2>/dev/null || true
	rm -rf "$home"
}
trap cleanup EXIT
until $dine ls >/dev/null 2>&1; do sleep 0.2; done
until DINE_HOME="$home_b" $dine ls >/dev/null 2>&1; do sleep 0.2; done
token=$($dine invite | grep -o 'dine-invite-[A-Za-z0-9_-]*')
DINE_HOME="$home_b" $dine join "$token"

# The agent serves a page whose script fetches a second file through the preview.
site=$(tar -C web/tests/site -cz . | base64 -w0)
agent=$($dine new --agent "sh -c 'mkdir -p /tmp/site && echo $site | base64 -d | tar -xz -C /tmp/site && (cd /tmp/site && python3 -m http.server 8000 >/dev/null 2>&1 &) ; echo browser-ready; cat'" --no-attach)
until $dine ls | grep "^$agent " | grep -qv starting; do sleep 0.3; done
rm -rf "$signin"
mkdir -p "$signin"
$dine web-config >"$signin/config-a.json"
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

browser_sandbox "$tester" "$repo"
# Serve the app with the real `dine app`, embedded in the binary under test.
msb cp -q "$repo/target/release/dine" "$tester:/opt/dine"
msb exec -d "$tester" -- /opt/dine app --port 8080 >/dev/null
msb exec "$tester" -- bash -c "cp /src/web/tests/app.mjs /src/web/tests/signin.mjs /opt/t/ && cd /opt/t && node app.mjs '$agent' /src/target/e2e-signin /src/docs/screenshots"
