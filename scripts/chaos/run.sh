#!/usr/bin/env bash
# The chaos suite: injects the faults seen in production (dined killed,
# deployed or OOM-killed mid-work and mid-creation, sandboxes out of memory,
# full disks, secret rules rotated, credentials revoked and granted again,
# many agents near the memory cap, deploys to a dead host) and checks after
# each that no agent loses work, agents keep running or resume by
# themselves, status is truthful and nothing answers 403. See
# docs/notes/robustness.md.
#
#   scripts/chaos/run.sh               the set that needs no KVM (CI): a real
#                                      dined against the stand-in msb, and
#                                      the deploy faults
#   scripts/chaos/run.sh --soak N      that set N times over
#   scripts/chaos/run.sh --here        everything, on this machine: needs
#                                      KVM, msb and Rust
#   scripts/chaos/run.sh MACHINE       everything, on fleet machine MACHINE
#                                      (an ssh destination): copies this
#                                      tree to a throwaway directory there,
#                                      runs --here, prints the report and
#                                      removes the directory
#
# The real-VM scenarios run their own dined with a throwaway state
# directory, never the machine's own, and remove every sandbox they made,
# also when a test fails or is killed. Prints a report; exits non-zero if
# any scenario failed. DINE_CHAOS_REPORT names the report's JSON lines
# file (default: under the run's work directory, printed at the end).
# DINE_CHAOS_IT names an already built `it` test binary (cargo test -p dine
# --test it --no-run) to run instead of building one with cargo.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-1}

mode=ci rounds=1 machine=
case ${1:-} in
"") ;;
--soak) rounds=${2:?--soak N} ;;
--here) mode=here ;;
-h | --help)
	sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'
	exit 0
	;;
-*)
	echo "unknown option $1" >&2
	exit 2
	;;
*) mode=remote machine=$1 ;;
esac

if [ "$mode" = remote ]; then
	# The tree as it is here (tracked and new files, not target/), unpacked
	# and run on the machine; its own work directory goes with it.
	dir="/tmp/dine-chaos-$(date +%s)-$$"
	echo "chaos: copying the tree to $machine:$dir"
	git ls-files -z --cached --others --exclude-standard | tar --null -T - -czf - |
		ssh -o BatchMode=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=4 "$machine" \
			"mkdir -p '$dir' && tar -xzf - -C '$dir'"
	status=0
	ssh -o BatchMode=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=4 "$machine" \
		"cd '$dir' && trap 'rm -rf \"$dir\"' EXIT && DINE_CHAOS_REPORT='$dir.jsonl' scripts/chaos/run.sh --here" ||
		status=$?
	ssh -o BatchMode=yes "$machine" "cat '$dir.jsonl' && rm -f '$dir.jsonl'" >"chaos-report-$machine.jsonl" || true
	echo "chaos: report kept in chaos-report-$machine.jsonl"
	exit "$status"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/dine-chaos.XXXXXX")
report=${DINE_CHAOS_REPORT:-$work/report.jsonl}
export DINE_CHAOS_REPORT=$report
: >>"$report"
# Every dined a test starts keeps its state under here.
export TMPDIR=$work/tmp
mkdir -p "$TMPDIR"

# Removes every sandbox a test dined recorded, whatever happened to the test.
cleanup() {
	local left=0
	if command -v msb >/dev/null && [ "$mode" = here ]; then
		for rec in "$TMPDIR"/dine-e2e-*/data/workspaces/*.json; do
			[ -f "$rec" ] || continue
			name="dine-$(basename "$rec" .json)"
			msb stop "$name" >/dev/null 2>&1 || true
			msb rm "$name" >/dev/null 2>&1 || true
			if msb inspect "$name" >/dev/null 2>&1; then
				echo "chaos: could not remove sandbox $name" >&2
				left=1
			fi
		done
	fi
	rm -rf "$TMPDIR"
	[ "$left" = 0 ] || exit 1
}
trap cleanup EXIT

# One JSON line for a scenario run outside cargo test.
record() { # scenario fault result detail secs
	python3 -I -c 'import json,sys; print(json.dumps({"scenario":sys.argv[1],"fault":sys.argv[2],"invariants":["status truthful"],"result":sys.argv[3],"detail":sys.argv[4],"secs":float(sys.argv[5])}))' "$@" >>"$report"
}

# The `it` test binary with these arguments, as cargo test runs it.
it() {
	if [ -n "${DINE_CHAOS_IT:-}" ]; then
		(cd "$root/crates/dine" && "$DINE_CHAOS_IT" "$@")
	else
		cargo test -q -p dine --locked --test it -- "$@"
	fi
}

status=0
for round in $(seq 1 "$rounds"); do
	[ "$rounds" = 1 ] || echo "chaos: round $round of $rounds"
	it chaos:: --test-threads=2 || status=1
	t=$(date +%s)
	if scripts/deploy.test.sh >"$work/deploy.log" 2>&1; then
		record "a deploy to a dead host" "one host's ssh connection answers nothing, ever" pass "" $(($(date +%s) - t))
	else
		cat "$work/deploy.log"
		record "a deploy to a dead host" "one host's ssh connection answers nothing, ever" fail "see scripts/deploy.test.sh output" $(($(date +%s) - t))
		status=1
	fi
done

if [ "$mode" = here ]; then
	if [ ! -c /dev/kvm ] || ! command -v msb >/dev/null; then
		echo "chaos: --here needs /dev/kvm and msb; this machine lacks them" >&2
		status=1
	else
		cargo build -q --locked --release --target x86_64-unknown-linux-musl -p dine-guest
		export DINE_GUEST="$root/target/x86_64-unknown-linux-musl/release/dine-guest"
		# One VM-booting test at a time: the machine runs real agents too.
		cargo test -q -p dine --locked --test it -- --ignored --test-threads=1 e2e_chaos:: || status=1
	fi
fi

scripts/chaos/report.sh "$report" || status=1
echo "chaos: report lines in $report"
exit "$status"
