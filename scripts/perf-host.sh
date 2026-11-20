#!/usr/bin/env bash
# What makes work in this host's sandboxes fast or slow, measured on the
# host (docs/notes/perf.md): CPUs, memory and pressure, the sandboxes'
# cgroup limits, write speed where sandbox disks live, and msb's own
# latency (`msb ls`, and an exec round trip into a running sandbox, which
# dined makes dozens of times per new sandbox and about once a second per
# running one). Changes nothing but a 512 MB scratch file it deletes.
# Usage: scripts/perf-host.sh [SANDBOX]   (default: the first running one)
set -euo pipefail

msb_home=${MSB_HOME:-$HOME/.microsandbox}
section() { printf '\n== %s\n' "$1"; }
# Milliseconds a command takes, whatever it exits with.
ms() {
	local s
	s=$(date +%s%N)
	"$@" >/dev/null 2>&1 || true
	echo $((($(date +%s%N) - s) / 1000000))
}

section host
echo "cpus: $(nproc)  load: $(cut -d' ' -f1-3 /proc/loadavg)"
grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo
for r in cpu memory io; do
	echo "$r pressure: $(head -1 "/proc/pressure/$r" 2>/dev/null || echo unknown)"
done
echo "transparent huge pages: $(cat /sys/kernel/mm/transparent_hugepage/enabled)"
echo "msb processes: $(pgrep -c -x msb || true)"

section "sandbox units (dine-sandboxes.slice)"
find /sys/fs/cgroup -path '*dine-sandboxes.slice*' -name memory.max 2>/dev/null | while read -r f; do
	d=${f%/memory.max}
	printf '%s cpu.max=%s memory.max=%s memory.high=%s current=%sMB\n' "${d##*/}" \
		"$(cat "$d/cpu.max" 2>/dev/null || echo -)" "$(cat "$d/memory.max")" \
		"$(cat "$d/memory.high" 2>/dev/null || echo -)" "$(($(cat "$d/memory.current") >> 20))"
done

section "disk where sandbox disks live ($msb_home)"
df -h "$msb_home" | tail -1
scratch=$(mktemp -p "$msb_home" perf.XXXXXX)
trap 'rm -f "$scratch"' EXIT
dd if=/dev/zero of="$scratch" bs=1M count=512 conv=fsync 2>&1 | tail -1

section msb
command -v msb >/dev/null || {
	echo "msb is not on PATH: run this on a machine whose dined runs sandboxes" >&2
	exit 1
}
msb --version 2>/dev/null || true
for _ in 1 2 3; do echo "msb ls: $(ms msb ls --format json) ms"; done
name=${1:-$(msb ls --format json | python3 -I -c 'import json, sys
print(next((s["name"] for s in json.load(sys.stdin) if str(s.get("status", "")).lower() == "running"), ""))')}
if [ -z "$name" ]; then
	echo "no running sandbox to probe"
	exit 0
fi
for _ in 1 2 3 4 5; do echo "msb exec $name true: $(ms msb exec -q "$name" -- true) ms"; done
echo "inside $name:"
msb exec -q "$name" -- sh -c 'echo "  nproc $(nproc)"; grep -E "^(MemTotal|MemAvailable):" /proc/meminfo | sed "s/^/  /"; echo "  memory pressure: $(head -1 /proc/pressure/memory 2>/dev/null)"'
