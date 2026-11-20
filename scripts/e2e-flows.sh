#!/usr/bin/env bash
# Drives the flows web/tests/flows.mjs lists in iPhone WebKit and desktop
# Chromium against two real joined dined instances. The test asks for the
# second machine to go offline by writing a file this script watches.
# Screenshots land in target/flows/.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester=$(sandbox_name dine-browser-tester)
scripts/build-web.sh >/dev/null
scripts/build.sh >/dev/null

dine="$repo/target/release/dine"
export DINE_GUEST="$repo/target/release/dine-guest" DINE_APP_URL="http://localhost:8080/" DINE_SANDBOX_MEMORY=640M
a=$(mktemp -d)
b=$(mktemp -d)
out="$repo/target/flows"
rm -rf "$out" && mkdir -p "$out"
DINE_HOME=$a DINE_NAME=machine-a $dine daemon >"$a/log" 2>&1 &
pa=$!
DINE_HOME=$b DINE_NAME=machine-b $dine daemon >"$b/log" 2>&1 &
pb=$!
cleanup() {
	for ws in $(DINE_HOME=$a $dine ls --ids 2>/dev/null); do DINE_HOME=$a $dine rm "$ws" || true; done
	kill $pa $pb ${adder:-} 2>/dev/null || true
	rm -rf "${signin:-}"
	msb stop -q "$tester" 2>/dev/null || true
	rm -rf "$a" "$b"
}
trap cleanup EXIT
for h in $a $b; do until DINE_HOME=$h $dine ls >/dev/null 2>&1; do sleep 0.2; done; done
DINE_HOME=$b $dine join "$(DINE_HOME=$a $dine invite | grep -o 'dine-invite-[A-Za-z0-9_-]*')"
DINE_HOME=$a $dine profile git "Alice Example" alice@example.com
printf -- '---\nname: review\n---\nReview the diff for bugs.\n' | DINE_HOME=$a $dine profile put .claude/skills/review/SKILL.md
# Test browsers sign in by having their keys added here (web/tests/signin.mjs).
signin="$repo/target/flows-signin"
rm -rf "$signin" && mkdir -p "$signin"
DINE_HOME=$a $dine web-config >"$signin/config-a.json"
(while :; do
	for f in "$signin"/*.req; do
		[ -e "$f" ] || continue
		{ read -r _machine; read -r key; read -r name; } <"$f"
		DINE_HOME=$a $dine device add "$key" --name "$name" || echo "dine device add failed for $name" >&2
		mv "$f" "$f.done"
	done
	sleep 0.3
done) &
adder=$!

# The test writes this file when it wants the second machine to stop answering.
flag="$out/stop-machine-b"
(while [ ! -e "$flag" ]; do sleep 0.3; done; kill $pb) &

browser_sandbox "$tester" "$repo"
msb cp -q "$dine" "$tester:/opt/dine"
msb exec -d "$tester" -- /opt/dine app --port 8080 >/dev/null
msb exec "$tester" -- bash -c "cp /src/web/tests/flows.mjs /src/web/tests/signin.mjs /opt/t/ && cd /opt/t && node flows.mjs /src/target/flows-signin /src/target/flows /src/target/flows/stop-machine-b"
