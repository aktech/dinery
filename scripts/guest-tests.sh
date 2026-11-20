#!/usr/bin/env bash
# Runs dine-guest's tests as static binaries inside a sandbox: that is where
# dine-guest runs, and some dev hosts intercept loopback TCP.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
repo="$PWD"
bins=$(cargo test -q --no-run --target x86_64-unknown-linux-musl -p dine-guest --message-format=json 2>/dev/null |
	python3 -c 'import json,sys; [print(m["executable"]) for m in map(json.loads, sys.stdin) if m.get("profile",{}).get("test") and m.get("executable")]')
name=dine-guest-tests
msb rm --force -q "$name" 2>/dev/null || true
msb restore -q --name "$name" -m 512M -c 2 -v "$repo/target:$repo/target:ro" dine-base:v2
trap 'msb rm --force -q "$name"' EXIT
status=0
for b in $bins; do
	echo "== $(basename "$b")"
	msb exec -u dine -e HOME=/home/dine -e TMPDIR=/tmp "$name" -- "$b" --test-threads=2 -q 2>&1 | grep -E 'test result|FAILED|panicked' || status=1
done
exit $status
