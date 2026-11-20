#!/usr/bin/env python3
"""Fails when tracked files match a private list of forbidden patterns.

The patterns (one person's machine names, domains, accounts, private
projects) live OUTSIDE the repository, so the repository never names
them itself: the file named by DINE_PRIVATE_PATTERNS, else
~/.config/dine/private-patterns. Without that file the check says so and
passes. One pattern per line, `#` comments:

    <rule> <python regex>        e.g.   machine (?i)\\bmachine-x\\b

A hit is allowed only where scripts/owner-check.allow names the rule and
the file, with the reason (a feature that really is about that product):

    <rule> <path-glob>  # reason

    python3 -I scripts/owner-check.py        # exit 1 and list the hits
"""
import fnmatch
import os
import re
import subprocess
import sys
from typing import NamedTuple


class Hit(NamedTuple):
    path: str
    line: int
    rule: str
    text: str


def patterns_path(env):
    return env.get("DINE_PRIVATE_PATTERNS") or os.path.join(env.get("HOME", "~"), ".config", "dine", "private-patterns")


def load_patterns(path):
    """[(rule, compiled regex)] from the patterns file."""
    rules = []
    with open(path) as f:
        for n, raw in enumerate(f, 1):
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            rule, _, pattern = line.partition(" ")
            if not pattern.strip():
                sys.exit(f"{path}:{n}: want '<rule> <regex>'")
            try:
                rules.append((rule, re.compile(pattern.strip())))
            except re.error as e:
                sys.exit(f"{path}:{n}: not a regular expression ({e}): want '<rule> <regex>'")
    return rules


def load_allow(path):
    """[(rule, glob)] from the allowlist; '#' starts a comment."""
    allow = []
    if not os.path.exists(path):
        return allow
    with open(path) as f:
        for n, raw in enumerate(f, 1):
            line = raw.split("#", 1)[0].split()
            if not line:
                continue
            if len(line) != 2:
                sys.exit(f"{path}:{n}: want '<rule> <path-glob>  # reason'")
            allow.append((line[0], line[1]))
    return allow


def allowed(allow, rule, path):
    return any(r == rule and fnmatch.fnmatchcase(path, g) for r, g in allow)


def scan(root, rules, allow):
    files = subprocess.run(
        ["git", "-C", root, "ls-files", "-z"], check=True, capture_output=True
    ).stdout.decode().split("\0")
    hits = []
    for path in sorted(f for f in files if f):
        try:
            with open(os.path.join(root, path), "rb") as f:
                data = f.read()
        except (IsADirectoryError, FileNotFoundError):
            continue
        if b"\0" in data:
            continue
        for n, line in enumerate(data.decode("utf-8", "replace").splitlines(), 1):
            for rule, pat in rules:
                for _ in pat.finditer(line):
                    if not allowed(allow, rule, path):
                        hits.append(Hit(path, n, rule, line.strip()[:160]))
    return hits


def main(root=None, env=None):
    root = root or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    env = os.environ if env is None else env
    path = patterns_path(env)
    if not os.path.exists(path):
        notice = "::notice::" if env.get("GITHUB_ACTIONS") else ""
        print(f"{notice}owner-check: no patterns file at {path} (set DINE_PRIVATE_PATTERNS); nothing checked")
        return
    hits = scan(root, load_patterns(path), load_allow(os.path.join(root, "scripts", "owner-check.allow")))
    for h in hits:
        print(f"{h.path}:{h.line}: {h.rule}: {h.text}")
    if hits:
        print(
            f"\n{len(hits)} match(es) of the private patterns. Use placeholders "
            "(machine-a, example.com, 10.0.0.20), or, if the file really is about that "
            "product, add '<rule> <path>  # reason' to scripts/owner-check.allow.",
            file=sys.stderr,
        )
        sys.exit(1)
    print("owner-check: no matches of the private patterns")


if __name__ == "__main__":
    main()
