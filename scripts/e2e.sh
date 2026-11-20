#!/usr/bin/env bash
# Runs the end-to-end tests against real microsandbox VMs.
# Usage: scripts/e2e.sh [test-name-filter]
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo build -q --release --target x86_64-unknown-linux-musl -p dine-guest
export DINE_GUEST="$PWD/target/x86_64-unknown-linux-musl/release/dine-guest"
# Every test of the e2e_* files (one test binary holds all of them),
# narrowed by the filter when one is given.
filter=${1:-}
[ $# -eq 0 ] || shift
tests=$(cargo test -q -p dine --test it -- --ignored --list 2>/dev/null |
	sed -n 's/: test$//p' | grep '^e2e_' | grep -e "$filter" || true)
[ -n "$tests" ] || { echo "no e2e test matches ${filter:-anything}" >&2; exit 1; }
# One VM at a time: dev hosts may have little memory.
# shellcheck disable=SC2086 # one argument per test name
cargo test -q -p dine --test it -- --ignored --test-threads=1 --exact $tests "$@"
