#!/bin/bash
# Runs one shard of the tests that scripts/ci/test-pack.sh packed: every
# test binary in each tests-*.list, each with its 1-in-SHARDS share of the
# tests (dealt in turn across all binaries' sorted lists, so shards get
# the same count), run by the binary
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
dealt=0
for list in "$@"; do
  while IFS=$'\t' read -r exe dir; do
    [ -n "$exe" ] || continue
    mapfile -t names < <("$root/$exe" --list --format terse | sed -n 's/: test$//p')
    pick=()
    for i in "${!names[@]}"; do
      [ $(((dealt + i) % shards)) -eq $((shard - 1)) ] && pick+=("${names[$i]}")
    done
    dealt=$((dealt + ${#names[@]}))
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
