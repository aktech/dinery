#!/usr/bin/env bash
# The README's screenshots (docs/images/phone-*.webp and desktop-*.webp) from the web app's built-in demo data
# (web/tests/readme-shots.mjs): no dined or agent sandboxes, one browser sandbox serves web/dist.
# Usage: scripts/readme-shots.sh [out-dir]   (default docs/images); ONLY=phone-agents-dark,... makes just those.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
out="${1:-docs/images}"
. scripts/sandbox.sh
tester="${README_SHOTS_TESTER:-$(sandbox_name dine-readme-shots)}"
(cd web && npm run build >/dev/null)
mkdir -p "$out"
browser_sandbox "$tester" "$repo" 1500M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8095 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8095/; do sleep 0.2; done; cp /src/web/tests/readme-shots.mjs /opt/t/ && cd /opt/t && ONLY='${ONLY:-}' node readme-shots.mjs http://127.0.0.1:8095 '/src/$out'"
