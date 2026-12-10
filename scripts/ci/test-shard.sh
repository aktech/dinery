#!/bin/bash
# Runs one shard of the tests that scripts/ci/test-pack.sh packed. Every
# test binary in each tests-*.list runs its share of the tests itself, as
# `cargo test` runs it (one process, from its package's folder), so tests
# that share a process-wide lock still share it.
#
# The tests named in scripts/ci/slow-tests.txt are dealt only to the last
# SLOW_SHARDS shards, which run nothing else, so each starts at once; all
# other tests are dealt in turn, across every binary, to the other shards.
# Every test lands in exactly one shard.
# Usage: SLOW_SHARDS=n scripts/ci/test-shard.sh SHARD SHARDS LIST...
set -euo pipefail
shard=${1:?usage: test-shard.sh SHARD SHARDS LIST...}
shards=${2:?}
shift 2
slow_shards=${SLOW_SHARDS:-0}
fast_shards=$((shards - slow_shards))
[ "$fast_shards" -gt 0 ] || { echo "test-shard: SLOW_SHARDS must be below SHARDS" >&2; exit 2; }
root=$PWD
declare -A slow=() seen=()
if [ "$slow_shards" -gt 0 ]; then
  while read -r name; do
    case $name in ''|'#'*) continue ;; esac
    slow[$name]=1
  done < "$root/scripts/ci/slow-tests.txt"
fi
failed=0 ran=0 fast_dealt=0 slow_dealt=0
for list in "$@"; do
  while IFS=$'\t' read -r exe dir; do
    [ -n "$exe" ] || continue
    mapfile -t names < <("$root/$exe" --list --format terse | sed -n 's/: test$//p')
    pick=()
    for name in "${names[@]}"; do
      if [ -n "${slow[$name]:-}" ]; then
        seen[$name]=1
        [ $((fast_shards + 1 + slow_dealt % slow_shards)) -eq "$shard" ] && pick+=("$name")
        slow_dealt=$((slow_dealt + 1))
      else
        [ $((1 + fast_dealt % fast_shards)) -eq "$shard" ] && pick+=("$name")
        fast_dealt=$((fast_dealt + 1))
      fi
    done
    [ "${#pick[@]}" -gt 0 ] || continue
    ran=$((ran + ${#pick[@]}))
    echo "::group::$exe: ${#pick[@]} tests"
    status=0
    (cd "$root/$dir" && "$root/$exe" --exact "${pick[@]}") || status=$?
    echo "::endgroup::"
    if [ "$status" != 0 ]; then
      failed=1
      echo "::error::$exe: a test failed (the group above)"
    fi
  done < "$list"
done
for name in "${!slow[@]}"; do
  [ -n "${seen[$name]:-}" ] || { echo "::error::scripts/ci/slow-tests.txt names $name, which no test binary has"; failed=1; }
done
echo "shard $shard of $shards: $ran tests"
exit "$failed"
