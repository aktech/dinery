#!/usr/bin/env bash
# Tests scripts/chaos/run.sh with a stand-in test binary (DINE_CHAOS_IT):
# each round runs the binary with the same filter and threads cargo test
# would get, in crates/dine as cargo runs it, never cargo itself, and the
# report holds every round's scenarios. Needs no Rust: CI runs it before
# the real suite.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() {
	echo "FAIL: $*" >&2
	echo "--- output" >&2
	cat "$t/out" >&2
	exit 1
}

# A test binary that records how it was run and reports one scenario.
cat >"$t/it" <<SH
#!/bin/sh
echo "\$PWD \$*" >>"$t/calls"
echo '{"scenario":"stand-in","fault":"none","invariants":[],"result":"pass","detail":"","secs":0}' >>"\$DINE_CHAOS_REPORT"
SH
# cargo must not be needed when the binary is given.
mkdir "$t/bin"
printf '#!/bin/sh\necho "cargo ran: $*" >>"%s/calls"\nexit 1\n' "$t" >"$t/bin/cargo"
chmod +x "$t/it" "$t/bin/cargo"

set +e
PATH="$t/bin:$PATH" HOME="$t" DINE_CHAOS_IT="$t/it" DINE_CHAOS_REPORT="$t/report.jsonl" \
	"$root/scripts/chaos/run.sh" --soak 2 >"$t/out" 2>&1
status=$?
set -e
[ "$status" = 0 ] || fail "two passing rounds pass (exit $status)"
! grep -q "cargo ran" "$t/calls" || fail "cargo ran though a test binary was given"
[ "$(grep -cxF "$root/crates/dine chaos:: --test-threads=2" "$t/calls")" = 2 ] ||
	fail "each round runs the binary in crates/dine with the chaos:: filter: $(cat "$t/calls")"
[ "$(grep -c '"stand-in"' "$t/report.jsonl")" = 2 ] || fail "the report holds both rounds' scenarios"
[ "$(grep -c '"a deploy to a dead host"' "$t/report.jsonl")" = 2 ] || fail "each round runs the deploy scenario"
echo "chaos runner tests passed"
