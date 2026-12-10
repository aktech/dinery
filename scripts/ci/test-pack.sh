#!/bin/bash
# Builds the test binaries of the given cargo packages/targets once and
# packs them, with the binaries they start (CARGO_BIN_EXE_*), into
# tests-NAME.tar.zst, listed in tests-NAME.list (binary, package folder)
# for scripts/ci/test-shard.sh. Paths stay relative to the workspace, so
# unpacked in the same checkout path the compiled-in paths hold.
# Usage: scripts/ci/test-pack.sh NAME [cargo test args...]
set -euo pipefail
name=${1:?usage: test-pack.sh NAME [cargo args...]}
shift
root=$PWD
# cargo's messages stay in target/ci-messages for scripts/ci/prune-target.py.
mkdir -p target/ci-messages
json=target/ci-messages/pack-$name.json
scripts/ci/in-time.sh cargo test --locked --no-run --message-format=json-render-diagnostics "$@" > "$json"
python3 -I - "$json" "$root" "tests-$name.list" "tests-$name.files" <<'PY'
import json, os, sys
src, root, listf, filesf = sys.argv[1:]
tests, files = [], set()
for line in open(src):
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") != "compiler-artifact" or not m.get("executable"):
        continue
    exe = os.path.relpath(m["executable"], root)
    files.add(exe)
    if m["profile"]["test"]:
        tests.append((exe, os.path.relpath(os.path.dirname(m["manifest_path"]), root)))
assert tests, "no test binaries were built"
with open(listf, "w") as f:
    for exe, d in sorted(set(tests)):
        f.write(f"{exe}\t{d}\n")
with open(filesf, "w") as f:
    f.write("\n".join(sorted(files)) + "\n")
PY
tar -I 'zstd -T0' -cf "tests-$name.tar.zst" -T "tests-$name.files" "tests-$name.list"
rm -f "tests-$name.files"
echo "packed $(wc -l < "tests-$name.list") test binaries into tests-$name.tar.zst ($(du -h "tests-$name.tar.zst" | cut -f1))"
