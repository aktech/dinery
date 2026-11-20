#!/usr/bin/env bash
# Reinstalls the current build on this machine through the real installer,
# as the dined systemd user service.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/package.sh >/dev/null
DINE_FROM="$PWD/dist" DINE_NO_SETUP=1 sh dist/install.sh >"$HOME/.local/share/dine-install.log" 2>&1
systemctl --user is-active dined
