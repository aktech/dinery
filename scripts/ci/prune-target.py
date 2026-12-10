"""Removes from a cargo target dir the build units no build of this job used.

Each unit lives in <target>/<profile>/build/<package>/<hash>/. After a
lockfile change, the target dir restored from the cache still holds every
unit of the old dependency versions next to the new ones, and the cache
saved from it grows with each change (1.4 GB instead of 0.8 GB after one
bump), which makes every later restore and save slower. cargo names every
unit a build used, fresh or rebuilt, in its JSON messages; any other unit
directory goes.

Usage: python3 -I scripts/ci/prune-target.py TARGET_PROFILE_DIR MESSAGES.json...
"""

import json
import os
import shutil
import sys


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


def main():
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
            for root, _, files in os.walk(udir):
                for f in files:
                    try:
                        freed += os.lstat(os.path.join(root, f)).st_size
                    except OSError:
                        pass
            shutil.rmtree(udir)
            removed += 1
    print(f"prune-target: kept {len(used)} units, removed {removed} ({freed / 1e6:.0f} MB)")


main()
