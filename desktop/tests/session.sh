#!/usr/bin/env bash
# Runs a command in a headless desktop session inside the test sandbox: an
# X server, a session bus and a runtime directory, like a logged-in user.
set -euo pipefail
export DISPLAY=:9 XDG_RUNTIME_DIR=/tmp/run XDG_CURRENT_DESKTOP=GNOME
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
# A sandbox restarted mid-test keeps the last run's processes and locks.
pkill -x Xvfb || true
pkill -x mutter || true
pkill -x dunst || true
pkill -x WebKitWebDriver || true
pkill -x dine-desktop || true
rm -f /tmp/.X9-lock /tmp/.X11-unix/X9 "$XDG_RUNTIME_DIR/dine-desktop.sock"
Xvfb :9 -screen 0 1440x960x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
for _ in $(seq 100); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
xdpyinfo >/dev/null 2>&1 || { echo "Xvfb did not start:" >&2; cat /tmp/xvfb.log >&2; exit 1; }
exec dbus-run-session -- "$@"
