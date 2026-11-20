#!/usr/bin/env bash
# Every screen and overlay clears a notched iPhone's status and home bars (web/tests/safe-area.mjs) on the built-in demo
# data: no dined or agent sandboxes, one browser sandbox serves web/dist.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester="${SAFE_AREA_TESTER:-$(sandbox_name dine-safe-area)}"
(cd web && npm run build >/dev/null)
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8094 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8094/; do sleep 0.2; done; cp /src/web/tests/safe-area.mjs /opt/t/ && cd /opt/t && node safe-area.mjs http://127.0.0.1:8094"
