#!/usr/bin/env bash
# Prints the chaos suite's report (JSON lines, one per scenario, written by
# crates/dine/tests/common/chaos.rs and scripts/chaos/run.sh) as a table,
# Markdown when --markdown is given. Exits non-zero if a scenario failed or
# the report is empty.
#   scripts/chaos/report.sh REPORT.jsonl [--markdown]
set -euo pipefail
exec python3 -I - "$@" <<'PY'
import json, sys
path, md = sys.argv[1], "--markdown" in sys.argv[2:]
rows = [json.loads(l) for l in open(path) if l.strip()]
if not rows:
    print("chaos: no scenario ran", file=sys.stderr)
    sys.exit(1)
mark = {"pass": "PASS", "fail": "FAIL", "skip": "SKIP"}
if md:
    print("| Result | Scenario | Fault injected | Invariants checked | Time |")
    print("|---|---|---|---|---|")
for r in rows:
    res = mark.get(r["result"], r["result"])
    inv = ", ".join(r["invariants"]) or "-"
    extra = f" ({r['detail']})" if r["detail"] else ""
    if md:
        print(f"| {res} | {r['scenario']}{extra} | {r['fault']} | {inv} | {r['secs']:.0f} s |")
    else:
        print(f"{res}  {r['scenario']}{extra}\n      fault: {r['fault']}\n      checked: {inv}  ({r['secs']:.1f} s)")
n = {k: sum(r["result"] == k for r in rows) for k in mark}
print(f"\n{n['pass']} passed, {n['fail']} failed, {n['skip']} skipped of {len(rows)} scenarios")
sys.exit(1 if n["fail"] else 0)
PY
