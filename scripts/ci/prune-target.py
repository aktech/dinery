"""Removes from a cargo target dir the build units no build of this job used.

Each unit lives in <target>/<profile>/build/<package>/<hash>/. After a
lockfile change, the target dir restored from the cache still holds every
unit of the old dependency versions next to the new ones, and the cache
saved from it grows with each change (1.4 GB instead of 0.8 GB after one
bump), which makes every later restore and save slower. cargo names every
unit a build used, fresh or rebuilt, in its JSON messages; any other unit
directory goes.

Incremental state (<profile>/incremental/<crate>-<hash>/) grows the same
way: when a dependency changes, rustc starts a new folder for every crate
that depends on it and leaves the old one. `--restored` records the
folders the cache restored, before the build; afterwards a recorded folder
goes when its crate got a new folder and the build did not write to it
(rustc writes to the folder of every crate it compiles; a crate cargo
found fresh is not compiled, so its folder, with no new sibling, stays).

Usage: python3 -I scripts/ci/prune-target.py --restored TARGET_PROFILE_DIR
       python3 -I scripts/ci/prune-target.py TARGET_PROFILE_DIR MESSAGES.json...
"""

import json
import os
import shutil
import sys

RECORD = ".incremental-restored"


def used_units(paths, build):
    used = set()
    prefix = os.path.realpath(build) + os.sep
    for path in paths:
        for line in open(path, errors="replace"):
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if not isinstance(m, dict):
                continue
            names = list(m.get("filenames") or [])
            if m.get("executable"):
                names.append(m["executable"])
            if m.get("out_dir"):
                names.append(m["out_dir"])
            for name in names:
                real = os.path.realpath(name)
                if real.startswith(prefix):
                    parts = real[len(prefix):].split(os.sep)
                    if len(parts) >= 2:
                        used.add((parts[0], parts[1]))
    return used


def size_of(path):
    total = 0
    for root, _, files in os.walk(path):
        for f in files:
            try:
                total += os.lstat(os.path.join(root, f)).st_size
            except OSError:
                pass
    return total


def stale_incremental(profile_dir):
    """Recorded folders replaced by a new folder of the same crate."""
    incremental = os.path.join(profile_dir, "incremental")
    record = os.path.join(profile_dir, RECORD)
    if not (os.path.isdir(incremental) and os.path.isfile(record)):
        return []
    restored = set(open(record).read().split())
    since = os.stat(record).st_mtime
    names = [n for n in os.listdir(incremental) if os.path.isdir(os.path.join(incremental, n))]
    crate = lambda n: n.rsplit("-", 1)[0]
    renewed = {crate(n) for n in names if n not in restored}
    return [
        os.path.join(incremental, n) for n in names
        if n in restored and crate(n) in renewed
        and os.stat(os.path.join(incremental, n)).st_mtime <= since
    ]


def main():
    if sys.argv[1] == "--restored":
        profile_dir = sys.argv[2]
        incremental = os.path.join(profile_dir, "incremental")
        names = sorted(os.listdir(incremental)) if os.path.isdir(incremental) else []
        os.makedirs(profile_dir, exist_ok=True)
        with open(os.path.join(profile_dir, RECORD), "w") as f:
            f.write("".join(n + "\n" for n in names))
        return
    profile_dir, messages = sys.argv[1], sys.argv[2:]
    build = os.path.join(profile_dir, "build")
    used = used_units(messages, build)
    if not used:
        sys.exit("prune-target: the messages name no unit; nothing removed")
    removed = freed = 0
    for package in sorted(os.listdir(build)):
        pdir = os.path.join(build, package)
        if not os.path.isdir(pdir):
            continue
        for unit in os.listdir(pdir):
            if (package, unit) in used:
                continue
            udir = os.path.join(pdir, unit)
            freed += size_of(udir)
            shutil.rmtree(udir)
            removed += 1
    stale = stale_incremental(profile_dir)
    for d in stale:
        freed += size_of(d)
        shutil.rmtree(d)
    print(f"prune-target: kept {len(used)} units, removed {removed} units and "
          f"{len(stale)} stale incremental folders ({freed / 1e6:.0f} MB)")


main()
