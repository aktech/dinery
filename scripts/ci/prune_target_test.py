"""Tests for scripts/ci/prune-target.py: python3 -I scripts/ci/prune_target_test.py"""

import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def unit(build, package, hash_):
    d = os.path.join(build, package, hash_, "out")
    os.makedirs(d)
    with open(os.path.join(d, "f"), "w") as f:
        f.write("x" * 10)
    return os.path.join(build, package, hash_)


def run(profile, *messages):
    return subprocess.run(
        [sys.executable, "-I", os.path.join(HERE, "prune-target.py"), profile, *messages],
        capture_output=True, text=True,
    )


with tempfile.TemporaryDirectory() as t:
    profile = os.path.join(t, "target", "debug")
    build = os.path.join(profile, "build")
    lib_new = unit(build, "serde", "aaaa")
    lib_old = unit(build, "serde", "bbbb")
    script_run = unit(build, "serde", "cccc")
    test_bin = unit(build, "dine", "dddd")
    other_pkg_old = unit(build, "gone", "eeee")
    msgs = os.path.join(t, "m.json")
    with open(msgs, "w") as f:
        f.write("not json, as cargo test output is\n")
        f.write(json.dumps({"reason": "compiler-artifact", "filenames": [lib_new + "/out/libserde.rlib"], "executable": None}) + "\n")
        f.write(json.dumps({"reason": "build-script-executed", "out_dir": script_run + "/out"}) + "\n")
        f.write(json.dumps({"reason": "compiler-artifact", "filenames": [], "executable": test_bin + "/out/it"}) + "\n")
        f.write("[1, 2]\n")
    r = run(profile, msgs)
    assert r.returncode == 0, r.stderr
    for kept in (lib_new, script_run, test_bin):
        assert os.path.isdir(kept), f"{kept} was removed"
    for gone in (lib_old, other_pkg_old):
        assert not os.path.exists(gone), f"{gone} was kept"
    assert "removed 2" in r.stdout, r.stdout

    # Messages that name no unit (a failed or empty build) remove nothing.
    empty = os.path.join(t, "e.json")
    open(empty, "w").close()
    r = run(profile, empty)
    assert r.returncode != 0
    assert os.path.isdir(lib_new) and os.path.isdir(test_bin)

print("prune-target: ok")
