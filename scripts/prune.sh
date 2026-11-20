#!/usr/bin/env bash
# Frees disk that dev runs leave behind: stopped builder and tester
# sandboxes (wasm, desktop, browser, design shots; they are made again on the
# next run), and old cargo build-script output, which cargo never removes.
# Agent sandboxes (dine-<id>) are never touched.
# Usage: scripts/prune.sh
set -euo pipefail
cd "$(dirname "$0")/.."
msb ls 2>/dev/null |
	awk '$1 ~ /^dine-(wasm-builder|desktop-builder|desktop-tester|browser-tester|design)/ && $3 == "stopped" { print $1 }' |
	while read -r name; do msb rm --force -q "$name" && echo "removed sandbox $name"; done
# Each build-script crate keeps one directory per build hash; the newest two
# are the current debug and test builds.
for target in target .claude/worktrees/*/target; do
	[ -d "$target/debug/build" ] || continue
	for crate in "$target"/debug/build/*/; do
		ls -1td "$crate"*/ 2>/dev/null | tail -n +3 | xargs -r rm -rf
	done
done
df -h . | tail -1
