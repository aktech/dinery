#!/usr/bin/env python3
"""Vet one dependency before it is added or bumped.

Usage: scripts/vet-dep.py <crates.io|npm> <name> <exact-version>

Prints OSV advisories, owners/maintainers, recent publish history and,
for npm, install scripts. Exits 1 when any check needs a human look.
"""
import json
import sys
import urllib.request
from datetime import datetime, timezone

UA = {"User-Agent": "dine-vet-dep (https://github.com/aktech/dinery)"}


def get(url, data=None):
    req = urllib.request.Request(url, data=data, headers={**UA, "content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def age_days(ts):
    t = datetime.fromisoformat(ts.replace("Z", "+00:00"))
    return (datetime.now(timezone.utc) - t).days


def osv(eco, name, version):
    body = json.dumps({"package": {"name": name, "ecosystem": eco}, "version": version}).encode()
    return get("https://api.osv.dev/v1/query", body).get("vulns", [])


def crates(name, version):
    flags = []
    d = get(f"https://crates.io/api/v1/crates/{name}")
    owners = get(f"https://crates.io/api/v1/crates/{name}/owners")["users"]
    print(f"repo: {d['crate'].get('repository')}")
    print("owners:", ", ".join(o["login"] for o in owners) or "NONE")
    if not owners:
        flags.append("no owners")
    vs = d["versions"]
    match = [v for v in vs if v["num"] == version]
    if not match:
        flags.append(f"version {version} not found")
    else:
        v = match[0]
        if v["yanked"]:
            flags.append("version is yanked")
        a = age_days(v["created_at"])
        print(f"{version}: published {v['created_at'][:10]} ({a}d ago) by {(v.get('published_by') or {}).get('login')}")
        if a < 7:
            flags.append(f"{version} is only {a} days old")
    print("recent:", ", ".join(f"{v['num']}@{v['created_at'][:10]}" for v in vs[:10]))
    return flags


def npm(name, version):
    flags = []
    d = get(f"https://registry.npmjs.org/{name.replace('/', '%2F')}")
    maint = d.get("maintainers", [])
    print(f"repo: {(d.get('repository') or {}).get('url')}")
    print("maintainers:", ", ".join(m["name"] for m in maint) or "NONE")
    if not maint:
        flags.append("no maintainers")
    v = d.get("versions", {}).get(version)
    if not v:
        flags.append(f"version {version} not found")
    else:
        scripts = {k: s for k, s in (v.get("scripts") or {}).items() if k in ("preinstall", "install", "postinstall", "prepare")}
        if scripts:
            flags.append(f"install scripts: {scripts}")
        else:
            print("install scripts: none")
        a = age_days(d["time"][version])
        print(f"{version}: published {d['time'][version][:10]} ({a}d ago) by {(v.get('_npmUser') or {}).get('name')}")
        if a < 7:
            flags.append(f"{version} is only {a} days old")
    times = sorted(((t, k) for k, t in d["time"].items() if k not in ("created", "modified")), reverse=True)
    print("recent:", ", ".join(f"{k}@{t[:10]}" for t, k in times[:10]))
    return flags


def main():
    if len(sys.argv) != 4:
        print(__doc__)
        sys.exit(2)
    eco, name, version = sys.argv[1:]
    print(f"== {eco} {name}@{version}")
    flags = {"crates.io": crates, "npm": npm}[eco](name, version)
    vulns = osv(eco, name, version)
    print("osv:", ", ".join(v["id"] for v in vulns) or "clean")
    if vulns:
        flags.append("OSV advisories")
    for f in flags:
        print("FLAG:", f)
    sys.exit(1 if flags else 0)


if __name__ == "__main__":
    main()
