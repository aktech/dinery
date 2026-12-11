#!/usr/bin/env bash
# Runs the iroh-relay dine pins (crates/dine/src/relay_host.rs) in dev mode (plain HTTP on loopback) with its
# access check pointed at a dined, and tests that fleet members and devices
# asking to join get on, and revoked keys do not
# (crates/dine/tests/e2e_relay.rs).
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
relay_pids=
cleanup() {
	[ -n "$relay_pids" ] && kill $relay_pids 2>/dev/null || true
	rm -rf "$tmp"
}
trap cleanup EXIT
# DINE_IT: dine's `it` test binary already built, unpacked in this checkout
# with target/debug/dine (scripts/ci/test-pack.sh); else cargo builds both.
it_tests() {
	if [ -n "${DINE_IT:-}" ]; then
		(cd crates/dine && "$DINE_IT" "$@")
	else
		cargo test -p dine --test it -- "$@"
	fi
}
[ -n "${DINE_IT:-}" ] || cargo build -q -p dine
# The pinned iroh-relay, checked and unpacked the way `dine relay enable`
# does. DINE_RELAY_TARBALL: a copy already downloaded (it is still checked).
target/debug/dine relay fetch "$tmp" >/dev/null
free_port() { python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
access_port=$(free_port)
# Two relays: the fleet starts on the first and `dine relay set` moves it.
start_relay() {
	cat >"$tmp/$1.toml" <<TOML
http_bind_addr = "127.0.0.1:$2"
enable_metrics = false
[access.http]
url = "http://127.0.0.1:${3:-$access_port}/relay-access"
TOML
	"$tmp/iroh-relay" --dev --config-path "$tmp/$1.toml" >"$tmp/$1.log" 2>&1 &
	relay_pids="$relay_pids $!"
}
old_port=$(free_port)
new_port=$(free_port)
start_relay old "$old_port"
start_relay new "$new_port"
# A third whose access check nothing answers, as when dined is down: it
# must let nobody in.
closed_port=$(free_port)
start_relay closed "$closed_port" "$(free_port)"
DINE_E2E_RELAY="http://127.0.0.1:$old_port" DINE_E2E_RELAY_NEW="http://127.0.0.1:$new_port" \
	DINE_E2E_RELAY_CLOSED="http://127.0.0.1:$closed_port" \
	DINE_E2E_RELAY_ACCESS="127.0.0.1:$access_port" \
	it_tests --ignored --test-threads=1 e2e_relay:: "$@" ||
	{ cat "$tmp"/*.log; exit 1; }
