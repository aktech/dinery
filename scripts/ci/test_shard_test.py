"""Tests for scripts/ci/test-shard.sh: python3 -I scripts/ci/test_shard_test.py"""

import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def fake_test_binary(path, code):
    """Lists two tests, as libtest does, and exits with `code` when run."""
    with open(path, "w") as f:
        f.write("#!/bin/sh\n")
        f.write('[ "$1" = --list ] && { echo "a: test"; echo "b: test"; exit 0; }\n')
        f.write(f"exit {code}\n")
    os.chmod(path, 0o755)


with tempfile.TemporaryDirectory() as root:
    fake_test_binary(os.path.join(root, "fails"), 1)
    fake_test_binary(os.path.join(root, "passes"), 0)
    with open(os.path.join(root, "tests.list"), "w") as f:
        f.write("fails\t.\npasses\t.\n")
    r = subprocess.run(
        ["bash", os.path.join(HERE, "test-shard.sh"), "1", "1", "tests.list"],
        cwd=root, capture_output=True, text=True, env={**os.environ, "SLOW_SHARDS": "0"},
    )
    out = r.stdout + r.stderr
    assert r.returncode != 0, out
    assert "::error::fails: a test failed" in out, out
    # A binary that passes after one that failed is not reported as failed.
    assert "::error::passes" not in out, out

print("test-shard: ok")
