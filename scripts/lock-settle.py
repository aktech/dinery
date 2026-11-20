#!/usr/bin/env python3
"""Move every Cargo.lock entry younger than N days back to the newest
version that is at least N days old and still satisfies the manifests.

Usage: scripts/lock-settle.py [days=7]
"""
import json, subprocess, sys, time, urllib.request
from datetime import datetime, timezone

UA = {"User-Agent": "dine-lock-settle (https://github.com/aktech/dinery)"}


def versions(name):
    req = urllib.request.Request(f"https://crates.io/api/v1/crates/{name}", headers=UA)
    with urllib.request.urlopen(req, timeout=30) as r:
        d = json.load(r)
    time.sleep(1)
    return [(v["num"], datetime.fromisoformat(v["created_at"])) for v in d["versions"] if not v["yanked"]]


def main():
    days = int(sys.argv[1]) if len(sys.argv) > 1 else 7
    now = datetime.now(timezone.utc)
    for _ in range(5):
        # lock-age.py caches publish dates, so only young crates hit the API here.
        out = subprocess.run([sys.executable, "scripts/lock-age.py", "Cargo.lock", str(days)], capture_output=True, text=True).stdout
        young = [l.split()[1].rsplit("@", 1) for l in out.splitlines() if l.startswith("YOUNG:")]
        if not young:
            print("lock settled")
            return
        for name, cur in young:
            old = [v for v, t in versions(name) if (now - t).days >= days and "-" not in v]
            for cand in old:
                r = subprocess.run(["cargo", "update", "-q", "-p", f"{name}@{cur}", "--precise", cand], capture_output=True, text=True)
                if r.returncode == 0:
                    print(f"{name} {cur} -> {cand}")
                    break
            else:
                print(f"STUCK: {name}@{cur} has no older version that resolves")
    print("gave up after 5 passes")
    sys.exit(1)


if __name__ == "__main__":
    main()
