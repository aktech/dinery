#!/usr/bin/env bash
# The fresh-machine end-to-end suite: installs dine with the real installer
# on a machine that has never had it (no config, no credentials, nobody's
# accounts), then runs every feature as a named step and prints a table of
# pass, fail and skip. Steps that need a real third-party account are
# skipped, naming the variable to set. docs/notes/e2e-features.md lists each
# feature, its step and what it needs. CI: .github/workflows/e2e-fresh.yml.
#
#   E2E_FRESH_MACHINE=1 scripts/e2e-fresh/run.sh --dist DIR
#
# DIR holds release files as scripts/package.sh makes them (install.sh and
# the tarball). The suite installs into this user's home and starts dined
# as their systemd user service, so it refuses to run unless
# E2E_FRESH_MACHINE=1 says this machine is a throwaway one. It needs KVM,
# systemd, and for the steps that test this checkout's sources (marked in
# docs/notes/e2e-features.md) a Rust toolchain; the credential step needs
# passwordless sudo. E2E_ONLY=step,step runs only those steps.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)

dist=
while [ $# -gt 0 ]; do
	case $1 in
	--dist) dist=$(cd "$2" && pwd) && shift 2 ;;
	-h | --help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//' && exit 0 ;;
	*) echo "unknown argument $1" >&2 && exit 2 ;;
	esac
done
[ -n "$dist" ] || { echo "--dist DIR is required (scripts/package.sh makes one)" >&2; exit 2; }
[ "${E2E_FRESH_MACHINE:-}" = 1 ] || {
	echo "This suite installs dine into $HOME and starts dined there. Run it only on a throwaway machine, with E2E_FRESH_MACHINE=1." >&2
	exit 2
}

export E2E_REPO=$repo E2E_DIST=$dist
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
# The steps that run this checkout's e2e tests ship this guest.
guest=$repo/target/x86_64-unknown-linux-musl/release/dine-guest
[ ! -x "$guest" ] || export DINE_GUEST=$guest

. "$here/lib.sh"
. "$here/steps.sh"

# Stops what the steps started, and undoes the credential step's changes
# to the machine: its test CA, its /etc/hosts line, its address on lo.
cleanup() {
	local pid
	pid=$(cat "$E2E_STATE/machine-b/pid" 2>/dev/null) && [ "$(ps -p "$pid" -o comm= 2>/dev/null)" = dine ] && kill "$pid" || true
	pid=$(cat "$E2E_STATE/upstream/pid" 2>/dev/null) && ps -p "$pid" -o args= 2>/dev/null | grep -q fake-upstream.py && sudo -n kill "$pid" || true
	if [ -f /usr/local/share/ca-certificates/dine-e2e-test.crt ]; then
		sudo -n rm -f /usr/local/share/ca-certificates/dine-e2e-test.crt && sudo -n update-ca-certificates --fresh >/dev/null || true
	fi
	if grep -q ' upstream.e2e.example.com ' /etc/hosts 2>/dev/null; then
		sudo -n sed -i '/ upstream.e2e.example.com /d' /etc/hosts || true
	fi
	sudo -n ip addr del 203.0.113.10/32 dev lo 2>/dev/null || true
}
trap cleanup EXIT

# A step that failed (or a run a schedule started) may leave sandboxes
# behind; they would hold memory the next steps need.
e2e_after_step() {
	local ws
	command -v dine >/dev/null || return 0
	[ "$2" != fail ] || echo "after $1 failed: $(ls -l /dev/kvm 2>&1); $(free -m | sed -n 2p)"
	for ws in $(dine ls --ids 2>/dev/null); do
		echo "removing $ws, left by $1"
		dine rm "$ws" || true
		until_ok 120 sh -c "! msb inspect 'dine-$ws' >/dev/null 2>&1" || echo "dine-$ws is still in msb"
	done
}

e2e_step install --timeout 600
e2e_step setup --needs install --timeout 1200
e2e_step fresh_state --needs install
e2e_step device_admit --needs install
e2e_step agent_shell --needs setup
e2e_step harness_claude --needs setup
e2e_step harness_codex --needs setup
e2e_step harness_gemini --needs setup
e2e_step harness_opencode --needs setup
e2e_step harness_pi --needs setup
e2e_step harness_antigravity --needs setup
e2e_step connectors --needs install
e2e_step connect_zero_config --needs install
e2e_step connector_github --needs setup
e2e_step workflows --needs setup
e2e_step schedules --needs setup
e2e_step pause_resume_rm --needs setup
e2e_step net_audit --needs setup
e2e_step admission --needs setup
e2e_step guest_rollout --needs setup
e2e_step reinstall --needs setup
e2e_step fleet_join --needs install
e2e_step relay_public --needs install
e2e_step signin_relay --needs setup --timeout 1800
e2e_step relay_self_hosted --needs install --timeout 1800
e2e_step sharing --timeout 1800
e2e_step voice --timeout 1800
# Last: it streams a VM's files out, the heaviest step on a small runner.
e2e_step cred_swap --needs setup
e2e_summary
