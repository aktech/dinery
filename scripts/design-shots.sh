#!/usr/bin/env bash
# Screenshots every screen of the web app from its built-in demo data, on
# iPhone and desktop, light and dark. No dined or agent sandboxes: one
# browser sandbox serves web/dist and drives it.
# Usage: scripts/design-shots.sh [out-dir]   (default docs/screenshots/design)
# DESIGN_TESTER names the browser sandbox, so parallel runs do not collide.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
out="${1:-docs/screenshots/design}"
. scripts/sandbox.sh
tester="${DESIGN_TESTER:-$(sandbox_name dine-design)}"
(cd web && npm run build >/dev/null)
mkdir -p "$out"
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec -d "$tester" -- python3 -m http.server 8090 --bind 127.0.0.1 --directory /src/web/dist >/dev/null
msb exec "$tester" -- bash -c "until curl -sf -o /dev/null http://127.0.0.1:8090/; do sleep 0.2; done; cp /src/web/tests/design-shots.mjs /src/web/tests/form-layout.mjs /src/web/tests/page-layout.mjs /src/web/tests/no-secrets.mjs /src/web/tests/settings-nav.mjs /src/web/tests/logos.mjs /src/web/tests/table-heads.mjs /src/web/tests/state-marks.mjs /src/web/tests/hosts-cards.mjs /src/web/tests/meters.mjs /src/web/tests/dictate-fields.mjs /opt/t/ && cd /opt/t && ONLY='${ONLY:-}' node design-shots.mjs http://127.0.0.1:8090 '/src/$out'"
# Settings rows and button groups line up, at phone and desktop width, light and dark.
msb exec "$tester" -- bash -c "cd /opt/t && node form-layout.mjs http://127.0.0.1:8090 '/src/$out'"
# Content columns centred in the panel, action bars as panel footers, nothing sideways.
msb exec "$tester" -- bash -c "cd /opt/t && node page-layout.mjs http://127.0.0.1:8090 '/src/$out'"
# Table headings stay in their header row and on their columns, grouped or not, at every layout break.
msb exec "$tester" -- bash -c "cd /opt/t && node table-heads.mjs http://127.0.0.1:8090"
# Agent states: one shared mark per state everywhere, a shape of its own each, nothing spinning.
msb exec "$tester" -- bash -c "cd /opt/t && node state-marks.mjs http://127.0.0.1:8090"
# Hosts: an even grid of cards that never overflows, each with its OS logo, or its letter when the machine names none.
msb exec "$tester" -- bash -c "cd /opt/t && node hosts-cards.mjs http://127.0.0.1:8090"
# Meters: every resource bar is the one shared meter, 6px and fully rounded.
msb exec "$tester" -- bash -c "cd /opt/t && node meters.mjs http://127.0.0.1:8090"
# Dictation in every plain-language field: the mic inside the field, words in at the cursor, one toast when it cannot start.
msb exec "$tester" -- bash -c "cd /opt/t && node dictate-fields.mjs http://127.0.0.1:8090 '/src/$out'"
# Every service mark on one sheet, light and dark: each the same size in its tile, centred, not a filled box.
msb exec "$tester" -- bash -c "cd /opt/t && node logos.mjs http://127.0.0.1:8090 '/src/$out'"
# No page shows a credential's full key id, client id or fingerprint.
msb exec "$tester" -- bash -c "cd /opt/t && node no-secrets.mjs http://127.0.0.1:8090 '/src/$out'"
