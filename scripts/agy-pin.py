#!/usr/bin/env python3
"""Find the Google Antigravity CLI (agy) build to pin, and print the pin.

Usage: scripts/agy-pin.py [days=7]

Reads the build list from Google's updater (the service install.sh asks),
takes the newest build uploaded at least `days` ago, reads that build's
manifest.json next to it on Google's storage, downloads the archive,
checks it against the manifest's SHA-512 and prints the lines to put in
crates/dine/src/presets.rs. It changes no file: a bump is a reviewed edit.
"""
import hashlib
import json
import re
import sys
import tempfile
import urllib.request
from datetime import datetime, timedelta, timezone
from email.utils import parsedate_to_datetime

UPDATER = "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app"
STORE = "https://storage.googleapis.com/antigravity-public/antigravity-cli"
PLATFORM = "linux-x64"
UA = {"User-Agent": "dine-agy-pin (https://github.com/aktech/dinery)"}


def pick(builds, now, days):
    """The version of the newest (version, uploaded) at least `days` old."""
    old = [(t, v) for v, t in builds if now - t >= timedelta(days=days)]
    return max(old)[1] if old else None


def check_manifest(m, version, build):
    """Refuse a manifest that is not for this build on Google's storage."""
    if m.get("version") != version:
        raise ValueError(f"manifest version {m.get('version')!r}, expected {version!r}")
    want = f"{STORE}/{version}-{build}/{PLATFORM}/cli_linux_x64.tar.gz"
    if m.get("url") != want:
        raise ValueError(f"manifest url {m.get('url')!r}, expected {want!r}")
    if not re.fullmatch(r"[0-9a-f]{128}", m.get("sha512", "")):
        raise ValueError(f"manifest sha512 {m.get('sha512')!r} is not a SHA-512")


def verify(path, sha512):
    h = hashlib.sha512()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    if h.hexdigest() != sha512:
        raise ValueError(f"{path}: sha512 {h.hexdigest()}, manifest says {sha512}")


def get(url, method="GET"):
    return urllib.request.urlopen(urllib.request.Request(url, headers=UA, method=method), timeout=60)


def uploaded(url):
    with get(url, "HEAD") as r:
        return parsedate_to_datetime(r.headers["Last-Modified"])


def main():
    days = int(sys.argv[1]) if len(sys.argv) > 1 else 7
    now = datetime.now(timezone.utc)
    with get(f"{UPDATER}/releases") as r:
        releases = json.load(r)
    ids, builds = {}, []
    for rel in releases:
        v, build = rel["version"], rel["execution_id"]
        ids[v] = build
        t = uploaded(f"{STORE}/{v}-{build}/{PLATFORM}/cli_linux_x64.tar.gz")
        builds.append((v, t))
        print(f"{v}: uploaded {t:%Y-%m-%d %H:%M} UTC ({(now - t).days} days ago)", file=sys.stderr)
        if now - t >= timedelta(days=days):
            break
    version = pick(builds, now, days)
    if version is None:
        sys.exit(f"no build is {days} days old yet")
    build = ids[version]
    with get(f"{STORE}/{version}-{build}/{PLATFORM}/manifest.json") as r:
        m = json.load(r)
    check_manifest(m, version, build)
    d = tempfile.mkdtemp(prefix="agy-pin-")
    path = f"{d}/cli_linux_x64.tar.gz"
    with get(m["url"]) as r, open(path, "wb") as f:
        while chunk := r.read(1 << 20):
            f.write(chunk)
    verify(path, m["sha512"])
    t = dict(builds)[version]
    print(f"{version} (uploaded {t:%Y-%m-%d}) matches its manifest's SHA-512; archive in {path}", file=sys.stderr)
    print(f'version: "{version}",')
    print(f'url: "{m["url"]}",')
    print(f'sha512: "{m["sha512"]}",')


if __name__ == "__main__":
    main()
