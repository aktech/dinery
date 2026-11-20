# The step runner of the fresh-machine suite (scripts/e2e-fresh/run.sh).
# Sourced. Each step is a function step_NAME, run by `e2e_step NAME` in a
# bash of its own with `set -euo pipefail`, so it stops at its first failing
# command and one step's failure never stops the next. Its output streams
# to this terminal as it runs and is kept in $E2E_WORK/logs/NAME.log.
# A function e2e_after_step, when defined, is called with each step's name
# and result after it ran (to clean up after a failed one).
# `e2e_summary` prints the table of results and returns non-zero when any
# step failed. Skipped steps never fail the run.
#
#   E2E_WORK           where logs, notes and shared state go (default: a new temporary dir)
#   E2E_ONLY           comma-separated step names: run only these
#   E2E_STEP_TIMEOUT   seconds a step may take (default 1200; a step may set its own)

E2E_WORK=${E2E_WORK:-$(mktemp -d "${TMPDIR:-/tmp}/dine-e2e-fresh.XXXXXX")}
export E2E_WORK
export E2E_STATE=$E2E_WORK/state
mkdir -p "$E2E_WORK/logs" "$E2E_WORK/notes" "$E2E_STATE"
declare -gA E2E_RESULT=()
declare -ga E2E_ORDER=()
declare -gA E2E_SECS=() E2E_NOTE=()

# In a step: stop here and report it skipped, saying why.
skip() {
	printf '%s\n' "$*" >"$E2E_NOTE_FILE"
	echo "SKIP: $*"
	exit 77
}

# In a step: skip unless variable $1 is set; $2 says what it is.
need_env() {
	[ -n "${!1:-}" ] || skip "set $1 ($2) to run this step"
}

# In a step: fail with a message that becomes the step's note.
die() {
	printf '%s\n' "$*" >"$E2E_NOTE_FILE"
	echo "FAIL: $*" >&2
	exit 1
}

# Polls command "$@" every 2 s until it succeeds or $1 seconds pass.
until_ok() {
	local secs=$1
	shift
	local end=$((SECONDS + secs))
	until "$@"; do
		[ "$SECONDS" -lt "$end" ] || return 1
		sleep 2
	done
}

# e2e_step NAME [--needs STEP]... [--timeout SECS]
e2e_step() {
	local name=$1
	shift
	local needs=() timeout=${E2E_STEP_TIMEOUT:-1200}
	while [ $# -gt 0 ]; do
		case $1 in
		--needs) needs+=("$2") && shift 2 ;;
		--timeout) timeout=$2 && shift 2 ;;
		*) echo "e2e_step: unknown option $1" >&2 && return 2 ;;
		esac
	done
	E2E_ORDER+=("$name")
	local note=$E2E_WORK/notes/$name log=$E2E_WORK/logs/$name.log
	: >"$note"
	if [ -n "${E2E_ONLY:-}" ] && [[ ",$E2E_ONLY," != *",$name,"* ]]; then
		E2E_RESULT[$name]=skip E2E_SECS[$name]=0 E2E_NOTE[$name]="not in E2E_ONLY"
		return 0
	fi
	local n
	for n in "${needs[@]}"; do
		if [ "${E2E_RESULT[$n]:-}" != pass ]; then
			E2E_RESULT[$name]=skip E2E_SECS[$name]=0 E2E_NOTE[$name]="needs $n, which did not pass"
			echo "== $name: skipped (needs $n, which did not pass)"
			return 0
		fi
	done
	[ -z "${GITHUB_ACTIONS:-}" ] || echo "::group::$name"
	echo "== $name"
	local start=$SECONDS rc
	set +e
	E2E_NOTE_FILE=$note timeout --kill-after=10 "$timeout" \
		bash -c "$(declare -f); set -euo pipefail; step_$name" 2>&1 </dev/null | tee "$log"
	rc=${PIPESTATUS[0]}
	set -e
	[ -z "${GITHUB_ACTIONS:-}" ] || echo "::endgroup::"
	E2E_SECS[$name]=$((SECONDS - start))
	case $rc in
	0) E2E_RESULT[$name]=pass ;;
	77) E2E_RESULT[$name]=skip ;;
	*)
		E2E_RESULT[$name]=fail
		if [ "$rc" = 124 ]; then
			echo "timed out after $timeout s" >"$note"
		elif [ "$rc" = 137 ]; then
			echo "killed (SIGKILL: out of memory, or still running $timeout s after its time ran out)" >"$note"
		elif [ ! -s "$note" ]; then
			grep -v '^[[:space:]]*$' "$log" | tail -1 | cut -c1-160 >"$note" || true
		fi
		echo "== $name: FAILED ($(cat "$note"))"
		;;
	esac
	E2E_NOTE[$name]=$(cat "$note")
	if declare -F e2e_after_step >/dev/null; then
		e2e_after_step "$name" "${E2E_RESULT[$name]}" || true
	fi
}

# Prints the results table (also to $GITHUB_STEP_SUMMARY when set) and
# returns 1 when any step failed.
e2e_summary() {
	local name pass=0 failed=0 skipped=0 table
	table=$(
		printf '| %-24s | %-6s | %6s | %s |\n' step result secs note
		printf '|%s|%s|%s|%s|\n' "--------------------------" "--------" "--------" "------"
		for name in "${E2E_ORDER[@]}"; do
			printf '| %-24s | %-6s | %6s | %s |\n' "$name" "${E2E_RESULT[$name]}" "${E2E_SECS[$name]}" "${E2E_NOTE[$name]//|/\\|}"
		done
	)
	for name in "${E2E_ORDER[@]}"; do
		case ${E2E_RESULT[$name]} in
		pass) pass=$((pass + 1)) ;;
		fail) failed=$((failed + 1)) ;;
		*) skipped=$((skipped + 1)) ;;
		esac
	done
	echo
	echo "$table"
	echo
	echo "$pass passed, $failed failed, $skipped skipped. Logs: $E2E_WORK/logs"
	if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
		{
			echo "## Fresh-machine end-to-end suite"
			echo
			echo "$table"
			echo
			echo "$pass passed, $failed failed, $skipped skipped."
		} >>"$GITHUB_STEP_SUMMARY"
	fi
	[ "$failed" = 0 ]
}
