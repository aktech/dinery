"""Reads stdin to its end and prints "<bytes> bytes <n> matches <p> proofs":
how many times $E2E_NEEDLE and $E2E_PROOF (optional) occur in it, also
across read boundaries. Both come in the environment, never as arguments."""

import os
import sys

needles = [os.environb[b"E2E_NEEDLE"], os.environb.get(b"E2E_PROOF", b"")]
assert needles[0]
counts = [0, 0]
total = 0
tail = b""
keep = max(len(n) for n in needles) - 1
while chunk := sys.stdin.buffer.read(1 << 20):
    total += len(chunk)
    buf = tail + chunk
    # A match that ends in the kept tail was counted already; skip those.
    seen = len(tail)
    for i, n in enumerate(needles):
        if not n:
            continue
        at = buf.find(n)
        while at != -1:
            if at + len(n) > seen:
                counts[i] += 1
            at = buf.find(n, at + 1)
    tail = buf[-keep:] if keep > 0 else b""
print(f"{total} bytes {counts[0]} matches {counts[1]} proofs")
