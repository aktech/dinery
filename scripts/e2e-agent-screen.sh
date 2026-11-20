#!/usr/bin/env bash
# The agent screen on a phone and a desk (web/tests/agent-screen.mjs) on the built-in demo
# data: no dined or agent sandboxes, one browser sandbox serves web/dist.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester="${AGENT_SCREEN_TESTER:-$(sandbox_name dine-agent-screen)}"
(cd web && npm run build >/dev/null)
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8093 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8093/; do sleep 0.2; done; cp /src/web/tests/agent-screen.mjs /opt/t/ && cd /opt/t && node agent-screen.mjs http://127.0.0.1:8093"
