#!/usr/bin/env bash
# Avatars when GitHub's avatar host fails (web/tests/avatars.mjs) on the built-in demo
# data: no dined or agent sandboxes, one browser sandbox serves web/dist.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester="${AVATARS_TESTER:-$(sandbox_name dine-avatars)}"
(cd web && npm run build >/dev/null)
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8096 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8096/; do sleep 0.2; done; cp /src/web/tests/avatars.mjs /opt/t/ && cd /opt/t && node avatars.mjs http://127.0.0.1:8096"
