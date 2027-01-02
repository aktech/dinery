#!/usr/bin/env python3
"""Flag locked crates.io or npm versions published less than N days ago.

Usage: scripts/lock-age.py Cargo.lock|package-lock.json [days=7] [--base REV]
With --base, only versions the lockfile did not have at git revision REV are
checked (CI's dependency check: what a change adds). Results are cached in
.dine-dev/lock-age.json since publish dates never change.
"""
import json, os, subprocess, sys, time, tomllib, urllib.request
from datetime import datetime, timezone

UA = {"User-Agent": "dine-lock-age (https://github.com/aktech/dinery)"}
CACHE = os.path.join(os.path.dirname(__file__), "..", ".dine-dev", "lock-age.json")


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30) as r:
        return json.load(r)


CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
NPM = "https://registry.npmjs.org/"


# Versions taken before they are a week old, each by the owner's decision after
# a full supply-chain review. Each expires when the version turns a week old:
# the check fails once one is past its expiry, so remove it then.
EXCEPTIONS = {
    # RUSTSEC-2026-0756: ammonia 4.2.0 to 4.2.8 panic on deeply nested CSS in a
    # style attribute, which dine's artifact sanitizer filters; 4.2.9 is the fix.
    ("crates", "ammonia", "4.2.9"): "2027-01-07T18:11:45Z",
    # field-offset 0.3.2 to 0.3.7 are yanked (a use-after-free from safe code);
    # 0.3.0 and 0.3.1 can return misaligned references into packed structs.
    # 0.3.8 is the one sound release; gtk (Tauri's GTK 3 stack) needs 0.3.
    ("crates", "field-offset", "0.3.8"): "2027-01-03T20:13:27Z",
}


class Unchecked(Exception):
    """A locked package from somewhere whose publish date this cannot check."""


def packages(lock, text=None):
    if text is None:
        text = open(lock, "rb").read().decode()
    if lock.endswith("Cargo.lock"):
        for p in tomllib.loads(text).get("package", []):
            source = p.get("source")
            if source is None:
                continue  # this workspace's own crates
            if source != CRATES_IO:
                raise Unchecked(f"{p['name']}@{p['version']} comes from {source}, not crates.io")
            yield "crates", p["name"], p["version"]
    else:
        for path, p in json.loads(text).get("packages", {}).items():
            if not path or "version" not in p or p.get("link"):
                continue
            resolved = p.get("resolved", "")
            if not resolved.startswith(NPM):
                raise Unchecked(f"{path} resolves to {resolved or 'nothing'}, not the npm registry")
            # An alias (node_modules/x holding package y) is checked as y.
            yield "npm", p.get("name") or path.split("node_modules/")[-1], p["version"]


def at_revision(lock, rev):
    """The lockfile as it was at git revision `rev`; empty if it was not there."""
    r = subprocess.run(["git", "show", f"{rev}:./{lock}"], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else None


def published(eco, name, version, cache):
    key = f"{eco}:{name}@{version}"
    if key not in cache:
        if eco == "crates":
            d = get(f"https://crates.io/api/v1/crates/{name}/{version}")
            cache[key] = d["version"]["created_at"]
            time.sleep(1)
        else:
            cache[key] = get(f"https://registry.npmjs.org/{name.replace('/', '%2F')}")["time"][version]
    return datetime.fromisoformat(cache[key].replace("Z", "+00:00"))


def problems(todo, days, now, published, exceptions):
    """What fails the check: versions in `todo` published under `days` ago that
    `exceptions` does not name, and every exception past its expiry.
    `published(eco, name, version)` is a datetime."""
    out = []
    for (eco, name, version), expiry in sorted(exceptions.items()):
        if datetime.fromisoformat(expiry.replace("Z", "+00:00")) <= now:
            out.append(f"EXPIRED: the exception for {name}@{version} ended {expiry}: remove it")
    for eco, name, version in sorted(todo):
        age = (now - published(eco, name, version)).days
        if age >= days:
            continue
        if (eco, name, version) in exceptions:
            print(f"EXCEPTION: {name}@{version} ({age}d), allowed until {exceptions[(eco, name, version)]}")
            continue
        out.append(f"YOUNG: {name}@{version} ({age}d)")
    return out


def main():
    args = sys.argv[1:]
    base = None
    if "--base" in args:
        i = args.index("--base")
        base = args[i + 1]
        del args[i : i + 2]
    lock, days = args[0], int(args[1]) if len(args) > 1 else 7
    os.makedirs(os.path.dirname(CACHE), exist_ok=True)
    # In CI the cache is not read: a change could commit one with made-up dates.
    cache = json.load(open(CACHE)) if os.path.exists(CACHE) and not os.environ.get("CI") else {}
    now = datetime.now(timezone.utc)
    try:
        try:
            todo = set(packages(lock))
        except Unchecked as e:
            print("UNCHECKED:", e)
            sys.exit(1)
        if base:
            old = at_revision(lock, base)
            if old is not None:
                try:
                    todo -= set(packages(lock, old))
                except Unchecked:
                    pass
        failed = problems(todo, days, now, lambda *p: published(*p, cache), EXCEPTIONS)
    finally:
        json.dump(cache, open(CACHE, "w"), indent=0)
    for f in failed:
        print(f)
    print(f"{len(failed)} problems (versions younger than {days} days, expired exceptions)")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
