#!/usr/bin/env bash
# Tests the step runner (lib.sh) with stand-in steps: each step's result,
# skips that name what to set, steps that need a failed step, the summary
# table and the exit status. Needs no KVM: CI runs it before the real suite.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() {
	echo "FAIL: $*" >&2
	echo "--- output" >&2
	cat "$t/out" >&2
	exit 1
}

cat >"$t/steps.sh" <<'SH'
step_ok() { echo "ok step ran"; }
step_broken() { echo "about to break"; false; echo "never printed"; }
step_keyless() { need_env E2E_TEST_SOME_KEY "a test account"; echo "ran with the key"; }
step_after_broken() { echo "should not run"; }
step_after_ok() { echo "ran after ok"; }
step_slow() { sleep 30; }
step_writes() { echo "value-from-ok" >"$E2E_STATE/shared"; }
step_reads() { grep -q value-from-ok "$E2E_STATE/shared"; }
SH

run() {
	set +e
	env -u E2E_TEST_SOME_KEY E2E_WORK="$t/work" E2E_STEP_TIMEOUT=3 GITHUB_STEP_SUMMARY="$t/summary.md" "$@" >"$t/out" 2>&1
	status=$?
	set -e
}
row() { grep -E "^\| $1 +\| $2 " "$t/out" >/dev/null || fail "no row: $1 $2"; }

cat >"$t/plan.sh" <<SH
. "$here/lib.sh"
. "$t/steps.sh"
e2e_after_step() { echo "after \$1: \$2" >>"$t/after"; }
e2e_step ok
e2e_step broken
e2e_step keyless
e2e_step after_broken --needs broken
e2e_step after_ok --needs ok
e2e_step slow
e2e_step writes
e2e_step reads --needs writes
e2e_summary
SH

run bash "$t/plan.sh"
[ "$status" = 1 ] || fail "a failed step makes the run fail (exit $status)"
row ok pass
row broken fail
row keyless skip
row after_broken skip
row after_ok pass
row slow fail
row reads pass
grep -q "set E2E_TEST_SOME_KEY (a test account)" "$t/out" || fail "a skip names the variable to set"
grep -q "needs broken, which did not pass" "$t/out" || fail "a skip names the step it needed"
grep -q "never printed" "$t/out" && fail "a step stops at its first failing command"
grep -q "should not run" "$t/out" && fail "a step whose need failed does not run"
grep -q "timed out after 3 s" "$t/out" || fail "a step past its time is stopped and says so"
grep -q "about to break" "$t/work/logs/broken.log" || fail "each step's output is kept in its log"
grep -q "| broken" "$t/summary.md" || fail "the summary goes to the GitHub step summary"
grep -q "4 passed, 2 failed, 2 skipped" "$t/out" || fail "the totals are counted"
grep -qx "after broken: fail" "$t/after" || fail "the after-step hook hears of a failed step"
grep -qx "after ok: pass" "$t/after" || fail "the after-step hook hears of a passed step"
grep -q "after after_broken" "$t/after" && fail "the after-step hook runs only for steps that ran"
rm -f "$t/after"

# Only the steps named in E2E_ONLY run; the rest are skipped and say why.
run env E2E_ONLY="ok,after_ok" bash "$t/plan.sh"
[ "$status" = 0 ] || fail "only passing steps ran, so the run passes (exit $status)"
row ok pass
row after_ok pass
row broken skip
grep -q "not in E2E_ONLY" "$t/out" || fail "a step left out says it was left out"

# With the key set, the keyed step runs.
run env E2E_ONLY=keyless E2E_TEST_SOME_KEY=x bash "$t/plan.sh"
row keyless pass
grep -q "ran with the key" "$t/out" || fail "the keyed step ran"
# count.py finds the credential's value also where it straddles two reads.
got=$({ head -c $(((1 << 20) - 3)) /dev/zero; printf 'SECRETVALUE'; head -c 100 /dev/zero; printf 'SECRETVALUE TOKEN=$MSB_'; } |
	E2E_NEEDLE=SECRETVALUE E2E_PROOF='TOKEN=$MSB_' python3 -I "$here/count.py")
[ "$got" = "$(((1 << 20) - 3 + 100 + 34)) bytes 2 matches 1 proofs" ] || fail "count.py: $got"
got=$(printf 'nothing here' | E2E_NEEDLE=SECRETVALUE python3 -I "$here/count.py")
[ "$got" = "12 bytes 0 matches 0 proofs" ] || fail "count.py with no match: $got"

# shards.py: CI's shards run every step of run.sh, each with the steps it needs.
shards() {
	set +e
	python3 -I "$here/shards.py" "$@" >"$t/out" 2>&1
	status=$?
	set -e
}
shards "$here/shards" "$here/run.sh"
[ "$status" = 0 ] || fail "the real shards cover the real run.sh (exit $status)"
for step in $(sed -n 's/^e2e_step \([a-z_]*\).*/\1/p' "$here/run.sh"); do
	python3 -I -c 'import json, sys; m = json.load(open(sys.argv[1])); sys.exit(0 if any(sys.argv[2] in s["steps"].split(",") for s in m["include"]) else 1)' "$t/out" "$step" ||
		fail "no shard runs $step"
done
printf 'e2e_step install\ne2e_step setup --needs install\ne2e_step a --needs setup\ne2e_step b --needs install\n' >"$t/run.sh"
printf '# name minutes rust steps\none 2 - install,setup,a\n' >"$t/shards"
shards "$t/shards" "$t/run.sh"
[ "$status" != 0 ] || fail "a step in no shard fails the check"
grep -q "no shard runs b" "$t/out" || fail "the check names the step no shard runs"
printf 'one 2 - install,setup,a\ntwo 15 rust install,b,a\n' >"$t/shards"
shards "$t/shards" "$t/run.sh"
[ "$status" != 0 ] || fail "a step without what it needs fails the check"
grep -q "shard two runs a without setup" "$t/out" || fail "the check names the step and what it needs"
printf 'one 2 - install,setup,a\ntwo 15 rust install,b\n' >"$t/shards"
shards "$t/shards" "$t/run.sh"
[ "$status" = 0 ] || fail "shards that run every step with its needs pass"
[ "$(cat "$t/out")" = '{"include": [{"shard": "one", "minutes": 2, "rust": false, "steps": "install,setup,a"}, {"shard": "two", "minutes": 15, "rust": true, "steps": "install,b"}]}' ] ||
	fail "shards.py prints the matrix"
echo "runner tests passed"
