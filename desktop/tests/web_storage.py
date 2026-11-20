#!/usr/bin/env python3
"""Reads a copy of the desktop app's web storage (WebKitGTK's localStorage
databases under ~/.local/share/io.github.aktech.dine/), for tests that run
the app with no WebDriver, such as the AppImage in desktop/tests/appimage.sh.

Usage:
  web_storage.py key <dir>          print this device's key (exit 1 if none yet)
  web_storage.py has <dir> <text>   exit 0 once the stored fleet mentions <text>

Standard library and the openssl command only. Runs on the host
(scripts/e2e-desktop.sh).
"""
import os
import sqlite3
import subprocess
import sys

# PKCS #8 for an Ed25519 private key (RFC 8410), before its 32-byte seed.
ED25519_PKCS8 = bytes.fromhex("302e020100300506032b657004220420")


def items(root):
    """Every localStorage key and value in the databases under `root`."""
    found = {}
    for dirpath, _, files in os.walk(root):
        for name in files:
            if name.endswith(("-wal", "-shm", "-journal")):
                continue
            try:
                db = sqlite3.connect(f"file:{os.path.join(dirpath, name)}?mode=ro", uri=True)
                tables = [r[0] for r in db.execute("select name from sqlite_master where type = 'table'")]
                for t in tables:
                    cols = [r[1] for r in db.execute(f'pragma table_info("{t}")')]
                    if "key" in cols and "value" in cols:
                        for k, v in db.execute(f'select key, value from "{t}"'):
                            found[k] = decode(v)
                db.close()
            except sqlite3.DatabaseError:
                continue
    return found


def decode(v):
    # WebKit stores values as UTF-16 blobs.
    if isinstance(v, bytes):
        return v.decode("utf-16-le", errors="replace")
    return str(v)


def public_key(secret_hex):
    """The iroh device key (an Ed25519 public key, in hex) for a stored secret."""
    der = ED25519_PKCS8 + bytes.fromhex(secret_hex)
    out = subprocess.run(["openssl", "pkey", "-inform", "DER", "-pubout", "-outform", "DER"], input=der, capture_output=True, check=True).stdout
    return out[-32:].hex()


def main():
    cmd, root = sys.argv[1], sys.argv[2]
    stored = items(root)
    if cmd == "key":
        secret = stored.get("dine.secret")
        if not secret:
            sys.exit(1)
        print(public_key(secret))
    elif cmd == "has":
        sys.exit(0 if sys.argv[3] in stored.get("dine.machines", "") else 1)
    else:
        sys.exit(f"unknown command {cmd}")


if __name__ == "__main__":
    main()
