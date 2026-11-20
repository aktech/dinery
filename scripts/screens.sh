#!/usr/bin/env bash
# Screenshots every app screen on iPhone (WebKit) and desktop (Chromium),
# light and dark, against real machines and agents. Output: docs/screenshots/ui/.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
tester=$(sandbox_name dine-browser-tester)
scripts/build-web.sh >/dev/null
scripts/build.sh >/dev/null
dine="$repo/target/release/dine"
export DINE_GUEST="$repo/target/release/dine-guest" DINE_APP_URL="http://localhost:8080/" DINE_SANDBOX_MEMORY=640M

a=$(mktemp -d); b=$(mktemp -d); c=$(mktemp -d)
DINE_HOME=$a DINE_NAME=machine-a $dine daemon >"$a/log" 2>&1 & pa=$!
DINE_HOME=$b DINE_NAME=machine-b $dine daemon >"$b/log" 2>&1 & pb=$!
DINE_HOME=$c DINE_NAME=studio $dine daemon >"$c/log" 2>&1 & pc=$!
# Test browsers sign in without Google: screens.mjs writes each browser's
# key here (web/tests/signin.mjs) and the loop below adds it on machine a or c.
signin="$repo/target/e2e-screens-signin"
adder=
cleanup() {
	[ -z "$adder" ] || kill "$adder" 2>/dev/null || true
	rm -rf "$signin"
	for ws in $(DINE_HOME=$a $dine ls --ids 2>/dev/null); do DINE_HOME=$a $dine rm "$ws" || true; done
	kill $pa $pb $pc 2>/dev/null || true
	msb stop -q "$tester" 2>/dev/null || true
	rm -rf "$a" "$b" "$c"
}
trap cleanup EXIT
for h in $a $b $c; do until DINE_HOME=$h $dine ls >/dev/null 2>&1; do sleep 0.2; done; done
DINE_HOME=$b $dine join "$(DINE_HOME=$a $dine invite | grep -o 'dine-invite-[A-Za-z0-9_-]*')"

# Stored credentials, with fake values.
echo "fake-github-token" | DINE_HOME=$a $dine cred add github >/dev/null
echo "fake-claude-token" | DINE_HOME=$a $dine cred add claude >/dev/null
# A profile with placeholder identity, instructions and two skills.
DINE_HOME=$a $dine profile git "Alice Example" alice@example.com
printf '# How we work\n\n- Write the failing test first.\n- Keep commits small.\n' | DINE_HOME=$a $dine profile put .claude/CLAUDE.md
printf -- '---\nname: review\n---\nReview the diff for bugs.\n' | DINE_HOME=$a $dine profile put .claude/skills/review/SKILL.md
printf -- '---\nname: release\n---\nCut a release.\n' | DINE_HOME=$a $dine profile put .claude/skills/release/SKILL.md

# One sandbox with three agents: one needs you, one works, one is idle.
ws=$(DINE_HOME=$a $dine new https://github.com/octocat/Hello-World --agent "sh -c 'printf \"Hello World, with a friendlier greeting.\\n\" > README && git commit -qam \"Refactor the greeting\" && printf \"def greet(name):\\n    return name\\n\" > greet.py && printf \"\\nRun greet.py to say hello.\\n\" >> README; sleep 2; dine-guest hook needs_input; printf \"\\n  The refactor is ready. Push the branch and open a pull request? [y/N] \"; cat'" "Refactor the greeting module and open a pull request" --no-attach)
until DINE_HOME=$a $dine ls | grep "^$ws " | grep -q running; do sleep 0.5; done
DINE_HOME=$a $dine agent "${ws%%.*}" --agent "sh -c 'n=0; while true; do n=\$((n+1)); echo \"  test \$n passed\"; sleep 1; done'" "Run the test suite until it is green" --no-attach >/dev/null
DINE_HOME=$a $dine agent "${ws%%.*}" --agent "sh -c 'echo Summary written to NOTES.md; cat'" "Summarize the open issues" --no-attach >/dev/null
DINE_HOME=$a $dine browser "${ws%%.*}"
rm -rf "$signin"
mkdir -p "$signin"
DINE_HOME=$a $dine web-config >"$signin/config-a.json"
DINE_HOME=$c $dine web-config >"$signin/config-c.json"
add_devices() {
	while :; do
		for f in "$signin"/*.req; do
			[ -e "$f" ] || continue
			{ read -r machine; read -r key; read -r name; } <"$f"
			case $machine in
			c) home=$c ;;
			*) home=$a ;;
			esac
			DINE_HOME=$home $dine device add "$key" --name "$name" || echo "dine device add failed for $name" >&2
			mv "$f" "$f.done"
		done
		sleep 0.3
	done
}
add_devices &
adder=$!
# Machine B goes offline, so the list shows an unreachable machine.
kill $pb 2>/dev/null || true

browser_sandbox "$tester" "$repo"
msb cp -q "$dine" "$tester:/opt/dine"
msb exec -d "$tester" -- /opt/dine app --port 8080 >/dev/null
mkdir -p docs/screenshots/ui
msb exec "$tester" -- bash -c "cp /src/web/tests/screens.mjs /src/web/tests/signin.mjs /opt/t/ && cd /opt/t && node screens.mjs /src/docs/screenshots/ui /src/target/e2e-screens-signin"
