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

    # Incremental state: after a dependency changed, rustc starts a new
    # folder for each crate that depends on it and leaves the old one.
    # Folders the cache restored are recorded before the build (--restored).
    inc = os.path.join(profile, "incremental")
    def folder(name, mtime):
        d = os.path.join(inc, name)
        os.makedirs(os.path.join(d, "s-1"), exist_ok=True)
        os.utime(d, (mtime, mtime))
        return d
    folder("dine-old", 1000)      # replaced by dine-new: goes
    folder("dine_proto-a", 1000)  # fresh (cargo did not recompile it): stays
    folder("dine_guest-a", 1000)  # recompiled, and a sibling is new: stays
    folder("it-a", 1000)          # never recorded: stays
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "prune-target.py"), "--restored", profile],
                       capture_output=True, text=True)
    assert r.returncode == 0, r.stderr
    snap = os.path.join(profile, ".incremental-restored")
    os.utime(snap, (2000, 2000))
    os.rmdir(os.path.join(inc, "it-a", "s-1"))
    os.rmdir(os.path.join(inc, "it-a"))
    folder("it-a", 3000)
    folder("dine-new", 3000)
    folder("dine_guest-a", 3000)
    folder("dine_guest-b", 3000)
    r = run(profile, msgs)
    assert r.returncode == 0, r.stderr
    left = sorted(os.listdir(inc))
    assert left == ["dine-new", "dine_guest-a", "dine_guest-b", "dine_proto-a", "it-a"], left

    # Without a record of what was restored, incremental state is kept.
    folder("dine-old", 1000)
    os.remove(snap)
    r = run(profile, msgs)
    assert r.returncode == 0, r.stderr
    assert os.path.isdir(os.path.join(inc, "dine-old"))

print("prune-target: ok")
