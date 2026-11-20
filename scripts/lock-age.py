#!/usr/bin/env python3
"""Flag locked crates.io or npm versions published less than N days ago.

Usage: scripts/lock-age.py Cargo.lock|package-lock.json [days=7]
Results are cached in .dine-dev/lock-age.json since publish dates never change.
"""
import json, os, sys, time, tomllib, urllib.request
from datetime import datetime, timezone

UA = {"User-Agent": "dine-lock-age (https://github.com/aktech/dinery)"}
CACHE = os.path.join(os.path.dirname(__file__), "..", ".dine-dev", "lock-age.json")


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30) as r:
        return json.load(r)


def packages(lock):
    if lock.endswith("Cargo.lock"):
        for p in tomllib.load(open(lock, "rb"))["package"]:
            if p.get("source", "").startswith("registry+"):
                yield "crates", p["name"], p["version"]
    else:
        for path, p in json.load(open(lock))["packages"].items():
            if path and "version" in p:
                yield "npm", path.split("node_modules/")[-1], p["version"]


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


def main():
    lock, days = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 7
    os.makedirs(os.path.dirname(CACHE), exist_ok=True)
    cache = json.load(open(CACHE)) if os.path.exists(CACHE) else {}
    now, young = datetime.now(timezone.utc), []
    try:
        for eco, name, version in sorted(set(packages(lock))):
            age = (now - published(eco, name, version, cache)).days
            if age < days:
                young.append(f"{name}@{version} ({age}d)")
    finally:
        json.dump(cache, open(CACHE, "w"), indent=0)
    for y in young:
        print("YOUNG:", y)
    print(f"{len(young)} locked versions younger than {days} days")
    sys.exit(1 if young else 0)


if __name__ == "__main__":
    main()
