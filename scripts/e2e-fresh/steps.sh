# The fresh-machine suite's steps (scripts/e2e-fresh/run.sh runs them in
# order). Each step_NAME runs in a bash of its own with `set -euo
# pipefail` (lib.sh). Steps talk to the dined the installer started, with
# the `dine` the installer put on PATH, unless they say otherwise. Values
# one step leaves for another go in $E2E_STATE.
#
# A step that needs a real third-party account calls need_env with the
# variable that holds it, so it is skipped, never failed, without one.

# An agent that runs each line typed into it (crates/dine/tests/common).
# dine send types a message as a bracketed paste, so the markers are
# dropped first.
E2E_SHELL_AGENT="sh -c 'echo ready; while IFS= read -r c; do c=\$(printf %s \"\$c\" | sed \"s/\x1b\[20[01]~//g\"); sh -c \"\$c\"; done'"
export E2E_SHELL_AGENT

# --- helpers --------------------------------------------------------------

# Runs "$@" without the real accounts' keys: for the steps that build and
# run this checkout's tests, whose build scripts need none of them.
keyless() {
	env -u ANTHROPIC_API_KEY -u OPENAI_API_KEY -u GEMINI_API_KEY -u DINE_E2E_GITHUB_TOKEN "$@"
}

# dine's `it` tests, given libtest's arguments, as cargo test runs them
# (from crates/dine), without the accounts' keys. E2E_IT: the test binary
# already built, unpacked in this checkout with the binaries it starts
# (scripts/ci/test-pack.sh, as CI's it job packs it); else cargo builds it.
it_tests() {
	if [ -n "${E2E_IT:-}" ]; then
		(cd "$E2E_REPO/crates/dine" && keyless "$E2E_IT" "$@")
	else
		(cd "$E2E_REPO" && keyless cargo test -q -p dine --locked --test it -- "$@")
	fi
}

# The status word `dine ls` shows for agent $1 ("idle", "working", ...).
agent_status() {
	local out
	out=$(dine ls)
	awk -v id="$1" '$1 == id && !done { print ($2 == "needs" ? $2 " " $3 : $2); done = 1 }' <<<"$out"
}

# Waits until agent $1 is idle (a command agent is once its terminal has
# been quiet for a few seconds).
wait_idle() {
	is_idle() { [ "$(agent_status "$1")" = idle ]; }
	until_ok "${2:-120}" is_idle "$1" || die "agent $1 is not idle: $(agent_status "$1")"
}

# Waits until agent $1 runs (working, idle or needs input); fails if its
# sandbox failed or it exited.
wait_agent() {
	local id=$1 secs=${2:-600} end s
	end=$((SECONDS + secs))
	while :; do
		s=$(agent_status "$id")
		case $s in
		working | idle | "needs input") return 0 ;;
		failed | lost | stopped | exited* | "needs you")
			dine ls
			dine logs "${id%%.*}" || true
			msb logs --source system "dine-${id%%.*}" 2>&1 | tail -30 || true
			die "agent $id is $s"
			;;
		esac
		[ "$SECONDS" -lt "$end" ] || {
			dine ls
			die "agent $id did not start in $secs s (status: ${s:-none})"
		}
		sleep 3
	done
}

# The text agent $1's terminal shows now (dine screen), without its status.
screen_text() {
	dine screen "$1" --lines 80 --json | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["text"])'
}

# What attaching to agent $1 shows, watched for $2 seconds: its scrollback
# as `dine attach` repaints it, with escape sequences removed.
attach_view() {
	local id=$1 secs=${2:-8} raw
	raw=$(mktemp)
	# A size, so the attach repaints the agent's screen into it.
	sleep $((secs + 2)) | TERM=${TERM:-xterm-256color} timeout "$secs" script -qfc "stty cols 120 rows 40; dine attach $id" "$raw" >/dev/null 2>&1 || true
	sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g' -e 's/\x1b\][^\x07]*\x07//g' -e 's/\r//g' "$raw" | tr -cd '\11\12\40-\176'
	rm -f "$raw"
}

# Runs shell command $2 in sandbox $1, as root there, through msb on the
# host: the test's own view, not the agent's.
in_sandbox() {
	msb exec "dine-${1%%.*}" -- sh -c "$2"
}

# Streams every process's environment and command line, and every small
# file the image did not bring (under /home, /root, /tmp, /var, /run,
# /etc and /workspace), out of agent $1's VM through msb and searches them
# here, so the value searched for never enters the VM. Fails if value $2
# is anywhere, or if the dump does not show variable $3 holding a
# placeholder (proof that the environments were read at all). The image's
# own /usr and /opt are left out: they predate any credential, and
# streaming them out of a small runner's VM ran it out of memory.
vm_holds_only_placeholder() {
	local found bytes matches proofs
	found=$(timeout 600 msb exec "dine-${1%%.*}" -- sh -c 'cat /proc/[0-9]*/environ /proc/[0-9]*/cmdline 2>/dev/null; find /home /root /tmp /var /run /etc /workspace -xdev -type f -size -16M -print0 2>/dev/null | xargs -0 cat 2>/dev/null' |
		E2E_NEEDLE=$2 E2E_PROOF="$3=\$MSB_" python3 -I "$E2E_REPO/scripts/e2e-fresh/count.py")
	[ -n "$found" ] || die "searching the VM gave nothing back (msb exec failed or took over 10 minutes)"
	echo "searched the VM: $found"
	read -r bytes _ matches _ proofs _ <<<"$found"
	[ "$bytes" -gt $((1 << 20)) ] || die "too little came out of the VM to search: $found"
	[ "$proofs" -gt 0 ] || die "the VM dump does not show $3 holding a placeholder: $found"
	[ "$matches" = 0 ] || die "the real value is in the VM's processes or files"
}

# Memory for the suite's sandboxes, so a small runner (4 GB) fits one
# while another is still going away.
E2E_SANDBOX_MEMORY=${E2E_SANDBOX_MEMORY:-1G}
export E2E_SANDBOX_MEMORY

# A new plain-shell agent with no credentials; prints its id.
new_shell() {
	local id
	id=$(dine new --agent "$E2E_SHELL_AGENT" --no-attach --no-creds --memory "$E2E_SANDBOX_MEMORY" "$@")
	wait_agent "$id"
	echo "$id"
}

# Removes workspace $1 and checks its sandbox is gone from msb too.
remove_ws() {
	local ws=${1%%.*}
	dine rm "$ws"
	until_ok 120 sh -c "! msb inspect 'dine-$ws' >/dev/null 2>&1" || die "sandbox dine-$ws is still in msb after dine rm"
}

# --- install --------------------------------------------------------------

# The real installer, from local release files (scripts/package.sh's
# layout), on a machine with no dine, no config and no credentials.
step_install() {
	[ -f "$E2E_DIST/install.sh" ] || die "no install.sh in $E2E_DIST (scripts/package.sh makes it)"
	if command -v dine >/dev/null || [ -e "$HOME/.local/share/dine" ] || [ -e "$HOME/.config/systemd/user/dined.service" ]; then
		die "this machine already has dine; the suite needs a fresh one"
	fi
	DINE_FROM=$E2E_DIST DINE_NO_SETUP=1 DINE_YES=1 sh "$E2E_DIST/install.sh"
	command -v dine >/dev/null || die "dine is not on PATH after the install"
	systemctl --user is-active dined.service
	dine --version
	dine ls
}

# E2E_BASE: an archive of the base image another machine built with this
# step (msb snapshot export, as CI's base job makes it). It is imported
# first, so dine setup finds the base and does not build it again.
step_setup() {
	local start=$SECONDS ref
	if [ -n "${E2E_BASE:-}" ]; then
		ref=$(sed -n 's/^pub const BASE: &str = "\(.*\)";/\1/p' "$E2E_REPO/crates/dine/src/base.rs")
		[ -n "$ref" ] || die "no BASE in crates/dine/src/base.rs"
		msb snapshot import --group "${ref%%:*}" "$E2E_BASE"
		msb snapshot inspect "$ref" >/dev/null || die "importing $E2E_BASE gave no $ref"
		echo "base image $ref imported in $((SECONDS - start)) s"
		du -sh "$HOME/.microsandbox"/* "$HOME/.microsandbox/snapshots"/*/* 2>/dev/null || true
		start=$SECONDS
	fi
	dine setup
	echo "base image built in $((SECONDS - start)) s"
	dine presets
}

# Nothing of anyone else's: no credentials, no other machine or device, no
# schedules, and n0's public relays.
step_fresh_state() {
	local out
	out=$(dine cred ls)
	echo "$out"
	grep -q '^No credentials' <<<"$out" || die "a fresh install lists credentials: $out"
	out=$(dine fleet)
	echo "$out"
	[ "$(sed -n '/^MACHINES/,/^CLIENTS/p' <<<"$out" | grep -c '^  ')" = 1 ] || die "a fresh fleet has one machine: $out"
	[ -z "$(sed -n '/^CLIENTS/,$p' <<<"$out" | grep '^  ')" ] || die "a fresh fleet has no devices: $out"
	out=$(dine relay)
	echo "$out"
	grep -q "n0's public relays" <<<"$out" || die "a fresh fleet uses n0's public relays: $out"
	out=$(dine schedule ls)
	echo "$out"
	grep -q '^No schedules' <<<"$out" || die "a fresh install has schedules: $out"
	out=$(dine ls)
	echo "$out"
	grep -q '^No agents yet' <<<"$out" || die "a fresh install has agents: $out"
}

# --- sign-in --------------------------------------------------------------

# A device is admitted by the key its sign-in screen shows, is listed, and
# is gone once revoked.
step_device_admit() {
	local key id
	key=$(openssl genpkey -algorithm ed25519 -outform DER | openssl pkey -inform DER -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n')
	dine device add "$key" --name e2e-phone
	local out
	out=$(dine fleet)
	echo "$out"
	id=$(sed -n '/^CLIENTS/,$p' <<<"$out" | awk '$2 == "e2e-phone" { print $1; exit }')
	[ -n "$id" ] || die "an added device is not listed in dine fleet"
	dine revoke "$id"
	out=$(dine fleet)
	! grep -q 'e2e-phone' <<<"$out" || die "a revoked device is still listed: $out"
}

# A device added at the machine attaches to an agent over n0's public
# relays and is cut off once removed (crates/dine/tests/e2e_signin.rs,
# built from this checkout).
step_signin_relay() {
	cd "$E2E_REPO"
	it_tests --ignored --test-threads=1 e2e_signin::
}

# --- agents ---------------------------------------------------------------

# A plain shell agent: started, listed, sent a message that runs in its
# sandbox, its screen read back by attaching.
step_agent_shell() {
	local id out
	id=$(new_shell)
	echo "$id" >"$E2E_STATE/shell-agent"
	dine ls
	dine send "$id" "echo hello-from-e2e > /tmp/e2e-sent; echo e2e-screen-\$((6*7))" --timeout 90
	until_ok 60 in_sandbox "$id" 'grep -q hello-from-e2e /tmp/e2e-sent' || die "the sent line did not run in the sandbox"
	out=$(attach_view "$id" 8)
	printf '%s\n' "$out" | tail -20
	grep -q 'e2e-screen-42' <<<"$out" || die "attaching does not show what the agent printed"
	dine screen "$id"
	screen_text "$id" | grep -c 'e2e-screen-42' >/dev/null || die "dine screen does not show what the agent printed"
	dine messages "$id"
}

# One harness: with its key (env var $3), it answers a prompt through the
# real provider; without it, its program starts in the sandbox and shows
# its first screen (a sign-in or a prompt), and the step says which
# variable would make it answer.
harness_step() {
	local agent=$1 cred=$2 var=$3 id out
	if [ -n "${!var:-}" ]; then
		printf '%s\n' "${!var}" | dine cred add "$cred" >/dev/null
		id=$(dine new --agent "$agent" --no-attach --cred "$cred" --memory 2G "What is 6 times 7? Reply with only the number, written right after the word RESULT- with no space.")
		wait_agent "$id" 900
		answered() { screen_text "$id" | grep -c 'RESULT-42' >/dev/null; }
		until_ok 300 answered || {
			dine screen "$id" --lines 80
			die "$agent did not answer through its provider"
		}
		dine screen "$id"
		remove_ws "$id"
		dine cred rm "$cred"
		return 0
	fi
	id=$(dine new --agent "$agent" --no-attach --no-creds --memory 2G)
	wait_agent "$id" 900
	shows() { [ -n "$(screen_text "$id" | tr -d '[:space:]')" ]; }
	until_ok 180 shows || die "$agent's screen is still empty after 3 minutes"
	sleep 10
	out=$(screen_text "$id")
	echo "$out"
	case $(agent_status "$id") in working | idle | "needs input") ;; *) die "$agent is $(agent_status "$id") without a key" ;; esac
	remove_ws "$id"
	skip "$agent started and showed its first screen; set $var to have it answer a prompt"
}

step_harness_claude() { harness_step claude anthropic ANTHROPIC_API_KEY; }
step_harness_codex() { harness_step codex openai OPENAI_API_KEY; }
step_harness_gemini() { harness_step gemini gemini GEMINI_API_KEY; }
step_harness_opencode() { harness_step opencode anthropic ANTHROPIC_API_KEY; }
step_harness_pi() { harness_step pi anthropic ANTHROPIC_API_KEY; }
step_harness_antigravity() { harness_step antigravity gemini GEMINI_API_KEY; }

# --- credentials ----------------------------------------------------------

# A credential reaches a fake upstream run here with its real value, while
# the sandbox only ever holds a placeholder: the agent sees $MSB_..., the
# upstream sees the value, a host the credential is not for never sees it,
# and the value is nowhere in the VM's processes or files.
step_cred_swap() {
	sudo -n true 2>/dev/null || skip "needs passwordless sudo (to trust a test CA and serve the fake upstream on 203.0.113.10:443)"
	local dir=$E2E_STATE/upstream ip=203.0.113.10 host=upstream.e2e.example.com other=other.e2e.example.com
	local value id seen
	mkdir -p "$dir"
	cd "$dir"
	# Trusted only for the test's own names, and its key gone once used.
	openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 2 -subj "/CN=dine e2e test CA" \
		-addext "basicConstraints=critical,CA:TRUE" -addext "nameConstraints=critical,permitted;DNS:.e2e.example.com" 2>/dev/null
	openssl req -newkey rsa:2048 -nodes -keyout leaf.key -out leaf.csr -subj "/CN=$host" 2>/dev/null
	printf 'subjectAltName=DNS:%s,DNS:%s\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n' "$host" "$other" >leaf.ext
	openssl x509 -req -in leaf.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out leaf.crt -days 2 -extfile leaf.ext 2>/dev/null
	rm -f ca.key
	# msb's proxy checks the upstream against the host's trust store.
	sudo cp ca.crt /usr/local/share/ca-certificates/dine-e2e-test.crt
	sudo update-ca-certificates >/dev/null
	sudo ip addr add "$ip/32" dev lo 2>/dev/null || true
	grep -q " $host " /etc/hosts || echo "$ip $host $other" | sudo tee -a /etc/hosts >/dev/null
	: >requests.log
	chmod 666 requests.log
	sudo -n python3 -I "$E2E_REPO/scripts/e2e-fresh/fake-upstream.py" "$ip" 443 leaf.crt leaf.key "$dir/requests.log" >"$dir/upstream.log" 2>&1 </dev/null &
	echo $! >"$dir/pid"
	until_ok 30 curl -fsS -o /dev/null "https://$host/ready" || die "the fake upstream did not start"
	: >requests.log

	value="e2e-real-$(openssl rand -hex 20)"
	printf '%s\n' "$value" | dine cred add e2e-upstream --env E2E_UPSTREAM_TOKEN --host "$host" --header Authorization
	dine cred ls
	id=$(dine new --agent "$E2E_SHELL_AGENT" --no-attach --cred e2e-upstream --allow "$ip" --memory "$E2E_SANDBOX_MEMORY")
	wait_agent "$id"
	dine send "$id" "echo \"seen=\$E2E_UPSTREAM_TOKEN\" > /tmp/seen; curl -sS -m 20 -H \"Authorization: Bearer \$E2E_UPSTREAM_TOKEN\" https://$host/api > /tmp/to-upstream 2>&1; curl -sS -m 20 -o /dev/null -w '%{http_code}' -H \"Authorization: Bearer \$E2E_UPSTREAM_TOKEN\" https://$other/api > /tmp/to-other 2>&1; echo done > /tmp/swap-done" --timeout 90
	until_ok 90 in_sandbox "$id" 'test -f /tmp/swap-done' || die "the agent did not finish its requests"
	seen=$(in_sandbox "$id" 'cat /tmp/seen /tmp/to-upstream /tmp/to-other')
	echo "inside the sandbox: $seen"
	grep -q 'seen=\$MSB_' <<<"$seen" || die "the sandbox does not hold a placeholder: $seen"
	! grep -qF "$value" <<<"$seen" || die "the real value is inside the sandbox"
	grep -q 'fake upstream ok' <<<"$seen" || die "the request did not reach the fake upstream: $seen"
	echo "the fake upstream saw (values replaced by what they were):"
	sed -e "s/$value/REAL-VALUE/g" -e 's/\$MSB_[A-Za-z0-9_]*/PLACEHOLDER/g' requests.log
	grep "\"host\": \"$host" requests.log | grep -cF "Bearer $value" >/dev/null || die "the fake upstream did not get the real value"
	# msb does not open TLS to a host no secret is for, so that host gets
	# the placeholder as the sandbox sent it.
	grep "\"host\": \"$other" requests.log | grep -cF 'Bearer $MSB_' >/dev/null || die "the request to a host the credential is not for did not arrive with the placeholder"
	! grep -F "$value" requests.log | grep -c "\"host\": \"$other" >/dev/null || die "a host the credential is not for got the real value"
	# Every process's environment and every small file, streamed out and searched here.
	vm_holds_only_placeholder "$id" "$value" E2E_UPSTREAM_TOKEN
	remove_ws "$id"
	dine cred rm e2e-upstream
	sudo -n kill "$(cat "$dir/pid")" && rm -f "$dir/pid"
}

# --- connectors -----------------------------------------------------------

# An OAuth client is kept with its secret on the machine and listed
# without it; then removed.
step_connectors() {
	local secret out
	secret="e2e-client-secret-$(openssl rand -hex 12)"
	printf '%s\n' "$secret" | dine connect client add google --label E2E --client-id e2e-client.apps.example.com --redirect-uri https://dine.example.com/connectors/callback
	out=$(dine connect client ls google)
	echo "$out"
	grep -q ' E2E ' <<<"$out" || die "the OAuth client is not listed"
	! grep -qF "$secret" <<<"$out" || die "the client secret is shown"
	dine connect client rm google "$(awk '$3 == "E2E" { print $2 }' <<<"$out")"
	out=$(dine connect client ls google)
	! grep -q ' E2E ' <<<"$out" || die "a removed OAuth client is still listed: $out"
}

# Connect with nothing set up first, on a machine that was just installed:
# GitHub posts the fleet's app manifest and reaches GitHub's sign-in;
# Google Cloud and AWS say what they still need (the owner's Google OAuth
# client, the fleet's connect callback), never a command to paste
# (docs/connectors-setup.md).
step_connect_zero_config() {
	local app=https://dine.example.com/connectors/callback out url
	field() { python3 -c 'import json,sys; v=json.load(sys.stdin); print(v.get(sys.argv[1], ""))' "$1"; }
	# Where a URL sends a signed-out browser: the provider's sign-in.
	signin() { curl -sS -o /dev/null -w '%{redirect_url}' --max-time 20 "$1"; }

	# Nothing to paste anywhere: a fresh machine says what each cloud still needs.
	out=$(dine api "{\"op\":\"gcp_connect_begin\",\"project_id\":\"e2e-project\",\"preset\":\"read-only\",\"redirect_uri\":\"$app\"}" || true)
	grep -q 'Google OAuth client' <<<"$out" || die "Connect Google Cloud on a fresh machine did not say it signs in through the owner's Google client: $out"
	out=$(dine api "{\"op\":\"aws_connect_begin\",\"region\":\"us-east-1\",\"policies\":[\"arn:aws:iam::aws:policy/ReadOnlyAccess\"]}" || true)
	grep -q 'connect callback' <<<"$out" || die "Connect AWS on a fresh machine did not say it needs the fleet's connect callback: $out"

	out=$(dine api "{\"op\":\"github_app_begin\",\"redirect_uri\":\"$app\"}")
	[ "$(field result <<<"$out")" = github_app_form ] || die "Connect GitHub did not give the app manifest on a fresh machine: $out"
	url=$(field action <<<"$out")
	case $url in https://github.com/settings/apps/new*) ;; *) die "Connect GitHub posts its manifest to $url, not GitHub" ;; esac
	signin "$url" | grep -q '^https://github.com/login' || die "GitHub's new-app page did not ask a signed-out browser to sign in"
}

# A GitHub token: dined looks up its account, and an agent uses it through
# its placeholder.
step_connector_github() {
	need_env DINE_E2E_GITHUB_TOKEN "a GitHub token with read access to public repositories"
	local id
	printf '%s\n' "$DINE_E2E_GITHUB_TOKEN" | dine cred add github >/dev/null
	id=$(dine new https://github.com/octocat/Hello-World --agent "$E2E_SHELL_AGENT" --no-attach --cred github --memory "$E2E_SANDBOX_MEMORY")
	wait_agent "$id"
	dine send "$id" "echo \"seen=\$GH_TOKEN\" > /tmp/seen; gh api user --jq .login > /tmp/gh-login 2>&1; echo done > /tmp/gh-done" --timeout 90
	until_ok 90 in_sandbox "$id" 'test -f /tmp/gh-done' || die "gh did not finish"
	grep -q 'seen=\$MSB_' <<<"$(in_sandbox "$id" 'cat /tmp/seen')" || die "the sandbox does not hold a placeholder for GH_TOKEN"
	# The login itself is not printed: the logs are uploaded.
	grep -Eq '^[A-Za-z0-9-]+$' <<<"$(in_sandbox "$id" 'cat /tmp/gh-login')" || die "gh in the sandbox could not use the token through its placeholder"
	vm_holds_only_placeholder "$id" "$DINE_E2E_GITHUB_TOKEN" GH_TOKEN
	remove_ws "$id"
	dine cred rm github
}

# --- workflows and schedules ----------------------------------------------

step_workflows() {
	local out id
	dine workflows ls
	dine workflows set e2e-flow --agent "$E2E_SHELL_AGENT" --no-creds
	dine workflows show e2e-flow
	out=$(dine workflows start e2e-flow --no-attach)
	id=$(tail -1 <<<"$out")
	wait_agent "$id"
	dine ls
	remove_ws "$id"
	dine workflows rm e2e-flow
}

# A schedule runs now in a new sandbox of its own, finishes, and its
# result is listed; then it is deleted.
step_schedules() {
	local out id
	id=$(dine schedule add --name e2e-sched --agent "sh -c 'echo scheduled-run-ok; exec sleep 600'" --no-creds --memory "$E2E_SANDBOX_MEMORY" --at "$(date -d '+1 day' '+%Y-%m-%d %H:%M')" "say hi")
	out=$(dine schedule ls)
	echo "$out"
	grep -q "^$id " <<<"$out" || die "the schedule is not listed"
	dine schedule run-now "$id"
	until_ok 600 sh -c "dine schedule ls | grep '^$id ' | grep -Eq 'Succeeded|Failed|TimedOut|Skipped'" || {
		dine schedule ls
		die "the run did not finish"
	}
	out=$(dine schedule ls)
	echo "$out"
	grep "^$id " <<<"$out" | grep -c Succeeded >/dev/null || die "the run did not succeed"
	# The run's sandbox is deleted once it finished (the default --keep 0).
	no_agents() { grep -q '^No agents yet' <<<"$(dine ls)"; }
	until_ok 180 no_agents || die "the finished run's sandbox was not removed: $(dine ls)"
	dine schedule rm "$id"
	out=$(dine schedule ls)
	! grep -q "^$id " <<<"$out" || die "a deleted schedule is still listed"
}

# --- fleet and relays -----------------------------------------------------

# A second dined on this machine (its own state, the installed binary)
# joins with an invite over n0's public relays; each lists the other, and
# a rename made on one reaches the other.
step_fleet_join() {
	local b=$E2E_STATE/machine-b token id
	mkdir -p "$b"
	DINE_HOME=$b DINE_NAME=e2e-b nohup dine daemon >"$b/dined.log" 2>&1 &
	echo $! >"$b/pid"
	until_ok 60 env DINE_HOME="$b" dine ls >/dev/null || die "the second dined did not start: $(tail -5 "$b/dined.log")"
	token=$(dine invite | grep -o 'dine-invite-[A-Za-z0-9_-]*' | head -1)
	[ -n "$token" ] || die "dine invite printed no token"
	DINE_HOME=$b dine join "$token"
	until_ok 120 sh -c 'dine fleet | grep -q " e2e-b "' || die "the joined machine is not listed on the first"
	DINE_HOME=$b dine fleet
	[ "$(DINE_HOME=$b dine fleet | sed -n '/^MACHINES/,/^CLIENTS/p' | grep -c '^  ')" = 2 ] || die "the joined machine does not list both"
	dine machine rename e2e-b e2e-b2
	until_ok 120 sh -c "DINE_HOME='$b' dine fleet | grep -q ' e2e-b2 '" || die "a rename on one machine did not reach the other"
	id=$(dine fleet | awk '$2 == "e2e-b2" { print $1; exit }')
	kill "$(cat "$b/pid")" && rm -f "$b/pid"
	dine revoke "$id"
	dine fleet
}

# The fleet uses n0's public relays unless told otherwise, and dined got a
# home relay there.
step_relay_public() {
	local out
	out=$(dine relay)
	echo "$out"
	grep -q "n0's public relays" <<<"$out" || die "the fleet is not on n0's public relays"
	journalctl --user -u dined --no-pager | grep -c 'home is now relay https://.*n0.iroh.link' >/dev/null || die "dined has no n0 home relay in its journal"
}

# The fleet's own iroh-relay admits only fleet members, and dine relay set
# moves a machine onto it (scripts/e2e-relay.sh, from this checkout).
step_relay_self_hosted() {
	cd "$E2E_REPO"
	DINE_IT=${E2E_IT:-} keyless scripts/e2e-relay.sh
}

# --- voice ----------------------------------------------------------------

# A recorded turn through real local speech servers (scripts/speech).
step_voice() {
	need_env DINE_TEST_STT_URL "a speech-to-text server, e.g. http://127.0.0.1:8090/v1 from scripts/speech/install.sh"
	need_env DINE_TEST_TTS_URL "a text-to-speech server, e.g. http://127.0.0.1:8095"
	need_env DINE_TEST_WAV "a 16 kHz mono WAV of speech"
	cd "$E2E_REPO"
	it_tests --ignored --nocapture voice_live::
}

# --- sharing --------------------------------------------------------------

# People behind the sign-in proxy: each has their own profile, and a shared
# item is seen read-only until unshared (crates/dine/tests/people.rs,
# against a stand-in msb).
step_sharing() {
	cd "$E2E_REPO"
	it_tests people::
}

# --- update ---------------------------------------------------------------

# A new dine-guest reaches a running sandbox when dined restarts on it,
# and the restart disturbs no agent (dine deploy-check).
step_guest_rollout() {
	local id before after lib snap=$E2E_STATE/gate.json
	id=$(new_shell)
	lib=$(dirname "$(readlink -f "$(command -v dine)")")
	before=$(in_sandbox "$id" 'sha256sum /usr/local/bin/dine-guest' | cut -d' ' -f1)
	[ "$before" = "$(sha256sum "$lib/dine-guest" | cut -d' ' -f1)" ] || die "the sandbox does not run the installed dine-guest"
	dine deploy-check save "$snap"
	# Another build: the same program with bytes appended, which ELF ignores.
	cp "$lib/dine-guest" "$lib/dine-guest.new"
	printf 'e2e-rollout-%s' "$(date +%s)" >>"$lib/dine-guest.new"
	mv "$lib/dine-guest.new" "$lib/dine-guest"
	after=$(sha256sum "$lib/dine-guest" | cut -d' ' -f1)
	# dined waits 3 minutes after it starts before it rolls a new guest out
	# (so a deploy's gate sees every agent as it was), then looks every 30 s:
	# 30 s for both here. The gate below still runs before the rollout.
	systemctl --user set-environment DINE_GUEST_ROLLOUT_MS=30000
	systemctl --user restart dined.service
	until_ok 60 dine ls >/dev/null
	dine deploy-check compare "$snap"
	until_ok 300 sh -c "[ \"\$(msb exec dine-${id%%.*} -- sha256sum /usr/local/bin/dine-guest | cut -d' ' -f1)\" = $after ]" ||
		die "the running sandbox did not get the new dine-guest"
	journalctl --user -u dined --no-pager | grep 'new dine-guest' | tail -5 || true
	wait_agent "$id" 60
	remove_ws "$id"
	systemctl --user unset-environment DINE_NET_AUDIT DINE_GUEST_ROLLOUT_MS
	systemctl --user restart dined.service
	until_ok 60 dine ls >/dev/null || die "dined did not come back"
}

# Running the installer again (an upgrade or repair) keeps every agent as
# it was, and the update status answers.
step_reinstall() {
	local id snap=$E2E_STATE/reinstall.json
	id=$(new_shell)
	dine deploy-check save "$snap"
	DINE_FROM=$E2E_DIST DINE_NO_SETUP=1 DINE_YES=1 sh "$E2E_DIST/install.sh"
	until_ok 60 dine ls >/dev/null
	dine deploy-check compare "$snap"
	dine update || true
	remove_ws "$id"
}

# --- lifecycle ------------------------------------------------------------

# Pause gives memory back and keeps the disk; start resumes; stop and start
# keep files; rm deletes the sandbox. dine pauses only agents that resume
# their session (not a command line), so this one is Pi, with no key.
step_pause_resume_rm() {
	local id ws out
	id=$(dine new --agent pi --no-attach --no-creds --memory 2G)
	wait_agent "$id"
	ws=${id%%.*}
	in_sandbox "$id" 'echo kept > /home/dine/e2e-kept'
	wait_idle "$id" 300
	dine pause "$id"
	until_ok 120 sh -c "dine ls | awk '\$1 == \"$id\"' | grep -q paused" || {
		dine ls
		die "the sandbox is not paused"
	}
	dine ls
	dine start "$ws"
	wait_agent "$id"
	# The agent's record can say idle before the VM answers again.
	until_ok 120 in_sandbox "$id" true || die "the sandbox does not answer after start"
	in_sandbox "$id" 'grep -q kept /home/dine/e2e-kept' || die "a file did not survive pause and start"
	dine stop "$ws"
	until_ok 120 sh -c "[ \"\$(dine ls | awk '\$1 == \"$id\" { print \$2 }')\" = stopped ]" || die "the sandbox did not stop"
	dine start "$ws"
	wait_agent "$id"
	until_ok 120 in_sandbox "$id" true || die "the sandbox does not answer after start"
	in_sandbox "$id" 'grep -q kept /home/dine/e2e-kept' || die "a file did not survive stop and start"
	remove_ws "$ws"
	out=$(dine ls)
	! awk '{ print $1 }' <<<"$out" | grep -cx "$id" >/dev/null || die "dine ls still lists $id"
}

# The machine says what sandboxes hold of its memory, and refuses a
# sandbox more memory than it has, leaving it running.
step_admission() {
	local id total out
	id=$(new_shell)
	out=$(dine ls)
	echo "$out"
	grep -q '^Memory: ' <<<"$out" || die "dine ls does not say what memory sandboxes hold"
	total=$(awk '/MemTotal/ { print int($2 / 1048576) + 4 }' /proc/meminfo)
	if out=$(dine set "${id%%.*}" --memory "${total}G" --dry-run 2>&1); then
		die "a sandbox was offered more memory than the machine has: $out"
	fi
	echo "$out"
	wait_agent "$id" 30
	remove_ws "$id"
}

# --- network audit --------------------------------------------------------

# Times a sandbox's HTTPS: a small request 10 times (connect and total, in
# ms, the median) and a download of up to 50 MB (MB/s). The download stops
# after 15 s and its speed is what arrived by then: once it crawled at
# 0.2 MB/s through the audit and held the step 204 s, though the speed is
# only printed.
net_timing() {
	in_sandbox "$1" 'python3 - <<"PY"
import statistics, subprocess
def curl(*a, ok=(0,)):
    r = subprocess.run(["curl", "-sS", "-o", "/dev/null", *a], capture_output=True, text=True)
    if r.returncode not in ok:
        raise SystemExit(f"curl {a[-1]}: exit {r.returncode}: {r.stderr.strip()}")
    return r.stdout
small = [curl("-w", "%{time_connect} %{time_total}", "https://www.cloudflare.com/cdn-cgi/trace").split() for _ in range(10)]
c = statistics.median(float(x[0]) for x in small) * 1000
t = statistics.median(float(x[1]) for x in small) * 1000
# Exit 28: the 15 s ran out first.
size, secs = map(float, curl("--max-time", "15", "-w", "%{size_download} %{time_total}", "https://speed.cloudflare.com/__down?bytes=50000000", ok=(0, 28)).split())
print(f"connect {c:.1f} ms, request {t:.1f} ms, download {size / 1e6 / secs:.1f} MB/s ({size / 1e6:.1f} MB in {secs:.1f} s)")
PY'
}

# With DINE_NET_AUDIT=1 a sandbox's HTTPS, DNS and UDP pass the egress
# proxy and land in the log; ping and DNS to another resolver do not leave;
# the log's chains verify; and the overhead is printed against a sandbox
# booted without it.
step_net_audit() {
	local plain id ws out
	plain=$(new_shell)
	local before after
	before=$(net_timing "$plain")
	echo "without the audit: $before"
	remove_ws "$plain"
	systemctl --user set-environment DINE_NET_AUDIT=1
	systemctl --user restart dined.service
	until_ok 60 dine ls >/dev/null || die "dined did not come back"
	id=$(new_shell)
	ws=${id%%.*}
	in_sandbox "$id" 'curl -sS -o /dev/null -w "%{http_code}" https://example.com/' | grep -qx 200 || die "HTTPS through the egress proxy failed"
	in_sandbox "$id" 'getent hosts example.com' || die "DNS through the egress proxy failed"
	in_sandbox "$id" 'getent hosts github.com && git ls-remote https://github.com/octocat/Hello-World HEAD' || die "github.com did not resolve or answer through the egress proxy"
	# What dine new does first: a clone, in a fresh audited sandbox.
	local cloned
	cloned=$(dine new https://github.com/octocat/Hello-World --agent "$E2E_SHELL_AGENT" --no-attach --no-creds --memory "$E2E_SANDBOX_MEMORY") || die "dine new with a clone failed with the audit on"
	wait_agent "$cloned"
	remove_ws "$cloned"
	after=$(net_timing "$id")
	echo "with the audit: $after"
	# Shown, not failed: the download's speed is the far end's and the
	# runner's as much as the proxy's.
	awk -v b="$before" -v a="$after" 'BEGIN {
		match(b, /download [0-9.]+/); b = substr(b, RSTART + 9, RLENGTH - 9)
		match(a, /download [0-9.]+/); a = substr(a, RSTART + 9, RLENGTH - 9)
		if (a * 10 < b + 0) print "::warning::the download through the audit ran at " a " MB/s, under a tenth of the " b " MB/s without it"
	}' 
	# Ways out that are closed: ping, DNS to a resolver of the sandbox's own
	# choosing. msb takes every DNS query in, whatever resolver it is sent
	# to, and answers one its rules deny itself, with NXDOMAIN and no
	# records; a resolver out there knows example.com.
	out=$(in_sandbox "$id" 'python3 - <<"PY"
import socket, struct
def ping(host):
    s = socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_ICMP)
    s.settimeout(3)
    body = struct.pack("!BBHHH", 8, 0, 0, 1, 1) + b"dine"
    csum = sum(struct.unpack("!%dH" % (len(body) // 2), body))
    csum = ~((csum >> 16) + (csum & 0xffff)) & 0xffff
    s.sendto(struct.pack("!BBHHH", 8, 0, csum, 1, 1) + b"dine", (host, 0))
    try:
        s.recvfrom(1024)
        return "answered"
    except socket.timeout:
        return "closed"
def dns(server):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(3)
    q = b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01"
    s.sendto(q, (server, 53))
    try:
        a = s.recvfrom(1024)[0]
    except socket.timeout:
        return "closed"
    rcode, records = a[3] & 0x0F, struct.unpack("!H", a[6:8])[0]
    if records == 0 and rcode in (3, 5):
        return "refused (rcode %d, no records)" % rcode
    return "answered (rcode %d, %d records)" % (rcode, records)
def udp(host, port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.sendto(b"dine-udp", (host, port))
print("ping", ping("1.1.1.1"))
print("dns8", dns("8.8.8.8"))
udp("1.1.1.1", 443)
PY')
	echo "$out"
	# The sandbox's log before the checks, so a way out that is open shows
	# whether the egress proxy saw it.
	local log
	log=$(dine audit net --sandbox "$ws" --since 15m)
	echo "$log"
	grep -qx 'ping closed' <<<"$out" || die "ping left the sandbox"
	grep -qE '^dns8 (closed|refused)' <<<"$out" || die "DNS to 8.8.8.8 left the sandbox"
	grep -E ' dns +example\.com ' <<<"$log" >/dev/null || die "the DNS question is not in the log"
	grep -E ' tcp-close +example\.com .*:443 ' <<<"$log" >/dev/null || die "the HTTPS connection is not in the log"
	grep -E ' udp-open +.*1\.1\.1\.1:443' <<<"$log" >/dev/null || die "the UDP flow is not in the log"
	dine audit net --summary --since 1h
	dine audit verify || die "the log's chains do not verify"
	remove_ws "$id"
}
