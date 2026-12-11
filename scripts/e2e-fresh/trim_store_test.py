"""Tests for scripts/e2e-fresh/trim-store.py: python3 -I scripts/e2e-fresh/trim_store_test.py

Needs e2fsprogs (mkfs.ext4, debugfs, e2fsck), as on GitHub's Ubuntu runner.
"""

import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
os.environ["PATH"] += ":/usr/sbin:/sbin"


def sh(*cmd, **kw):
    return subprocess.run(cmd, capture_output=True, check=True, **kw)


def allocated(path):
    return os.stat(path).st_blocks * 512


with tempfile.TemporaryDirectory() as t:
    disk = os.path.join(t, "snap", "layers", "layer_1.raw")
    os.makedirs(os.path.dirname(disk))
    sh("mkfs.ext4", "-q", "-F", disk, "64M")
    kept, gone = os.urandom(4 << 20), os.urandom(16 << 20)
    for name, data in (("kept", kept), ("gone", gone)):
        src = os.path.join(t, name)
        with open(src, "wb") as f:
            f.write(data)
        sh("debugfs", "-w", "-R", f"write {src} {name}", disk)
    # Deleting a file frees its blocks but leaves its bytes in the image.
    sh("debugfs", "-w", "-R", "rm gone", disk)
    other = os.path.join(t, "image.erofs")
    with open(other, "wb") as f:
        f.write(os.urandom(1 << 20))
    before, other_before = allocated(disk), allocated(other)

    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "trim-store.py"), t],
                       capture_output=True, text=True)
    assert r.returncode == 0, r.stderr

    # The deleted file's blocks are no longer stored.
    assert allocated(disk) <= before - (16 << 20), (before, allocated(disk))
    # The filesystem is intact, with the file still in it unchanged.
    sh("e2fsck", "-fn", disk)
    assert sh("debugfs", "-R", "cat kept", disk).stdout == kept
    # A file that is not an ext4 disk is left alone.
    assert allocated(other) == other_before
    assert os.path.getsize(disk) == 64 << 20

print("trim-store: ok")
