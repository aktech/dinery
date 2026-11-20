#!/usr/bin/env bash
# Runs the end-to-end tests against the gVisor backend, on a Linux machine
# without KVM: a microsandbox VM, which has root inside and no /dev/kvm.
# A real dined runs there as root with runsc, and the shared e2e tests
# run against it, plus tests/gvisor_e2e.rs.
# Usage: scripts/e2e-gvisor.sh [test-name-filter]
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
repo="$PWD"

# gVisor, pinned like scripts/install.sh.in pins it.
GVISOR_RELEASE=20261102
GVISOR_SHA512=2e6671bb2d033b871c5811ab57e16ac570988b0e0054c525f911cfaf191bab3ca4efb08e0a98daa4b9e7d248f9e5776ef2ef2f8a6b82d829646a42924c98bb05
GVISOR_URL=https://storage.googleapis.com/gvisor/releases/release/$GVISOR_RELEASE/x86_64/gvisor.tar.bz2
# Ubuntu 24.04, whose glibc runs the test binaries built on this host.
IMAGE=mcr.microsoft.com/playwright:v1.65.0-noble@sha256:f6fe3cf9a493670b9a20f33597a807262abb25c40c31839ba4ac1dbc51fe7366

cache="$repo/target/gvisor"
mkdir -p "$cache"
if ! echo "$GVISOR_SHA512  $cache/gvisor.tar.bz2" | sha512sum -c --status 2>/dev/null; then
	curl -fsSL --proto '=https' --tlsv1.2 -o "$cache/gvisor.tar.bz2" "$GVISOR_URL"
	echo "$GVISOR_SHA512  $cache/gvisor.tar.bz2" | sha512sum -c --status || {
		echo "gvisor.tar.bz2 does not match its pinned checksum" >&2
		exit 1
	}
fi

cargo build -q --release --target x86_64-unknown-linux-musl -p dine-guest
# Every shared e2e test except those that grant credentials, mount host
# folders or set network rules, which gVisor refuses (gvisor_e2e checks that).
bin=$(cargo test -q --no-run -p dine --test it --message-format=json 2>/dev/null |
	python3 -c 'import json,sys; [print(m["executable"]) for m in map(json.loads, sys.stdin) if m.get("profile",{}).get("test") and m.get("executable")]')
tests=$("$bin" --ignored --list 2>/dev/null | sed -n 's/: test$//p' |
	grep -E '^(gvisor_e2e|e2e_[a-z_]+)::' | grep -v '^e2e_policy::' |
	grep -vx 'e2e_browser::chrome_trusts_https_when_the_sandbox_holds_a_credential')

name="gv-e2e-$$"
# 3 GB for the VM: dined, the base image build, and two gVisor sandboxes.
msb create -q --name "$name" -m 3G -c 2 \
	-v "$repo/target:$repo/target:ro" \
	--mount-owned /var/lib/dine-gvisor:kind=disk,size=6G \
	"$IMAGE"
trap 'msb rm --force -q "$name"' EXIT
vm() { msb exec -q --no-tty "$name" -- "$@"; }

vm sh -c 'test ! -e /dev/kvm && echo "no /dev/kvm in the test machine"'
vm sh -c 'apt-get update -qq >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends iproute2 iptables bzip2 >/dev/null'
# Laid out as the installer does it: the release in its own directory and
# runsc linked onto PATH, where dined finds it.
vm sh -c "mkdir -p /opt/gvisor && tar -xjf $cache/gvisor.tar.bz2 -C /opt/gvisor && ln -sf /opt/gvisor/runsc /usr/local/bin/runsc && runsc --version | head -1"

env=(
	DINE_BACKEND=gvisor
	DINE_GVISOR_DIR=/var/lib/dine-gvisor
	DINE_GUEST="$repo/target/x86_64-unknown-linux-musl/release/dine-guest"
	DINE_SANDBOX_MEMORY=768M
	RUST_LOG=info
)

# Build the base image once, through a real dined, before the tests time it.
dine="$repo/target/debug/dine"
vm env "${env[@]}" DINE_HOME=/tmp/dine-setup sh -c "
	$dine daemon >/tmp/dine-setup.log 2>&1 &
	pid=\$!
	until [ -S /tmp/dine-setup/dined.sock ]; do sleep 0.2; done
	start=\$(date +%s)
	$dine setup || { tail -40 /tmp/dine-setup.log; exit 1; }
	echo \"base image built in \$((\$(date +%s) - start)) s\"
	kill \$pid"

status=0
# shellcheck disable=SC2086 # one argument per test name
vm env "${env[@]}" "$bin" --ignored --test-threads=1 --nocapture --exact $tests "$@" 2>&1 | grep -E '^test |test result|panicked|internet reached|after the change' || status=1
exit $status
