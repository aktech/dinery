# Sandboxes the scripts keep between runs, each with one checkout at /src.
# Sourced by the scripts that build or test in such a sandbox.

# A sandbox's /src mount is fixed when it is created, so each checkout
# (main or a worktree) gets its own, named after a hash of its path.
# Usage: name=$(sandbox_name dine-browser-tester)
sandbox_name() {
	printf '%s-%s' "$1" "$(printf %s "$PWD" | sha1sum | cut -c1-8)"
}

PLAYWRIGHT_IMAGE="mcr.microsoft.com/playwright:v1.65.0-noble@sha256:f6fe3cf9a493670b9a20f33597a807262abb25c40c31839ba4ac1dbc51fe7366"

# Prints the status of sandbox $1 (Running, Stopped, ...), or "missing".
# A stopped one made for another checkout (a worktree, a second clone) is
# removed and reported missing, so a run never builds or tests a different
# tree. A running one is in use by that checkout, so this fails instead.
sandbox_state() {
	local name=$1 repo=$2 info src status
	info=$(msb inspect "$name" --format json 2>/dev/null) || {
		echo missing
		return
	}
	src=$(python3 -c 'import json,sys; print(next((m["host"] for m in json.load(sys.stdin)["config"]["mounts"] if m["guest"] == "/src"), ""))' <<<"$info")
	status=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["status"])' <<<"$info")
	if [ "$src" != "$repo" ]; then
		if [ "$status" = Running ]; then
			echo "sandbox $name is running for $src; wait for that run to finish" >&2
			return 1
		fi
		msb rm --force -q "$name" >/dev/null
		echo missing
		return
	fi
	echo "$status"
}

# Starts the Playwright sandbox $1 with checkout $2 at /src, creating it and
# installing Playwright on first use. $3 is its memory when created.
browser_sandbox() {
	local name=$1 repo=$2 memory=${3:-1536M} state
	state=$(sandbox_state "$name" "$repo") || return 1
	case $state in
	missing)
		msb create -q --name "$name" -m "$memory" -c 2 -v "$repo:/src" "$PLAYWRIGHT_IMAGE"
		msb exec "$name" -- bash -c 'mkdir -p /opt/t && cd /opt/t && npm init -y >/dev/null && npm i --ignore-scripts --no-audit --no-fund --save-exact playwright@1.65.0 >/dev/null'
		;;
	Running) ;;
	*) msb start -q "$name" ;;
	esac
}
