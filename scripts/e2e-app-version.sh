#!/usr/bin/env bash
# An open tab follows the build its origin serves (web/tests/app-version.mjs),
# on the built-in demo data: no dined. The test serves its own copy of web/dist.
# Needs web/pkg (the wasm client) and web/node_modules, as for npm run build.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester="${APP_VERSION_TESTER:-$(sandbox_name dine-app-version)}"
(cd web && npm run build >/dev/null)
browser_sandbox "$tester" "$repo" 1200M
trap 'msb stop -q "$tester" 2>/dev/null || true' EXIT
msb exec "$tester" -- bash -c "cp /src/web/tests/app-version.mjs /opt/t/ && cd /opt/t && node app-version.mjs /src/web/dist"
