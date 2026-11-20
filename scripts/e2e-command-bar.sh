#!/usr/bin/env bash
# The command bar end to end (web/tests/command-bar.mjs, then ask-steps.mjs) on the built-in demo
# data: no dined or agent sandboxes, one browser sandbox serves web/dist.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester="${COMMAND_BAR_TESTER:-$(sandbox_name dine-command-bar)}"
(cd web && npm run build >/dev/null)
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8092 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8092/; do sleep 0.2; done; cp /src/web/tests/command-bar.mjs /src/web/tests/ask-steps.mjs /opt/t/ && cd /opt/t && node command-bar.mjs http://127.0.0.1:8092 && node ask-steps.mjs http://127.0.0.1:8092"
