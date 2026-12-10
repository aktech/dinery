#!/bin/bash
# Runs one shard of the tests that scripts/ci/test-pack.sh packed: every
# test binary in each tests-*.list, each with its 1-in-SHARDS share of its
# tests (by position in the binary's sorted list), run by the binary
# itself as `cargo test` runs it (one process, from its package's folder),
# so tests that share a process-wide lock still share it.
# Usage: scripts/ci/test-shard.sh SHARD SHARDS LIST...
set -euo pipefail
shard=${1:?usage: test-shard.sh SHARD SHARDS LIST...}
shards=${2:?}
shift 2
root=$PWD
failed=0
ran=0
for list in "$@"; do
  while IFS=$'\t' read -r exe dir; do
    [ -n "$exe" ] || continue
    mapfile -t pick < <("$root/$exe" --list --format terse 2>/dev/null |
      sed -n 's/: test$//p' | awk -v k="$shard" -v n="$shards" '(NR - 1) % n == k - 1')
    [ "${#pick[@]}" -gt 0 ] || continue
    ran=$((ran + ${#pick[@]}))
    echo "::group::$exe: ${#pick[@]} tests"
    (cd "$root/$dir" && "$root/$exe" --exact "${pick[@]}") || failed=1
    echo "::endgroup::"
    [ "$failed" = 0 ] || echo "::error::$exe: a test failed (the group above)"
  done < "$list"
done
echo "shard $shard of $shards: $ran tests"
exit "$failed"
