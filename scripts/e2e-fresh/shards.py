"""The fresh-machine suite's CI shards as a GitHub Actions matrix.

    python3 -I scripts/e2e-fresh/shards.py scripts/e2e-fresh/shards scripts/e2e-fresh/run.sh

Prints {"include": [{"shard", "minutes", "rust", "steps"}, ...]} from the
shards file (lines "NAME MINUTES RUST STEP,STEP,...", RUST "rust" or "-").
Fails, naming them, when a step of run.sh is in no shard, a shard names a
step run.sh does not have, or a shard runs a step without a step it needs
(run.sh would skip it).
"""

import json
import re
import sys

shards_file, run_sh = sys.argv[1], sys.argv[2]

needs = {}
for line in open(run_sh):
    m = re.match(r"e2e_step (\w+)(.*)", line)
    if m:
        needs[m.group(1)] = re.findall(r"--needs (\w+)", m.group(2))

matrix, errors, covered = [], [], set()
for line in open(shards_file):
    line = line.strip()
    if not line or line.startswith("#"):
        continue
    name, minutes, rust, steps = line.split()
    names = steps.split(",")
    for step in names:
        if step not in needs:
            errors.append(f"shard {name} names {step}, which run.sh does not have")
            continue
        covered.add(step)
        for need in needs[step]:
            if need not in names:
                errors.append(f"shard {name} runs {step} without {need}")
    matrix.append({"shard": name, "minutes": int(minutes), "rust": rust == "rust", "steps": steps})

errors += [f"no shard runs {step}" for step in needs if step not in covered]
if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print(json.dumps({"include": matrix}))
