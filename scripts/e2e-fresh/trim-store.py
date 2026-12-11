#!/usr/bin/env python3
"""Stops storing the free blocks of every ext4 disk image under a directory.

usage: trim-store.py DIR

msb's snapshot of the sandbox base image is an ext4 disk whose free blocks
still hold what the image's recipe downloaded and then deleted (its VM's
disk takes no discards, so fstrim inside it frees nothing). Each free
block range, as dumpe2fs lists it, becomes a hole in the image file: the
filesystem and its files are unchanged, its blocks read as zeros, and
the file's length stays.
"""

import ctypes
import os
import re
import subprocess
import sys

EXT4_MAGIC = b"\x53\xef"  # at byte 1080: the superblock's s_magic
PUNCH_HOLE = 0x02 | 0x01  # FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE

libc = ctypes.CDLL(None, use_errno=True)
libc.fallocate.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_long, ctypes.c_long]


def is_ext4(path):
    with open(path, "rb") as f:
        f.seek(1080)
        return f.read(2) == EXT4_MAGIC


def trim(path):
    out = subprocess.run(["dumpe2fs", path], capture_output=True, text=True, check=True).stdout
    block = int(re.search(r"^Block size:\s+(\d+)", out, re.M).group(1))
    freed = 0
    fd = os.open(path, os.O_RDWR)
    try:
        for ranges in re.findall(r"^\s+Free blocks: (.+)$", out, re.M):
            for r in ranges.split(", "):
                first, _, last = r.partition("-")
                start, length = int(first) * block, (int(last or first) - int(first) + 1) * block
                if libc.fallocate(fd, PUNCH_HOLE, start, length) != 0:
                    err = ctypes.get_errno()
                    raise OSError(err, os.strerror(err), path)
                freed += length
    finally:
        os.close(fd)
    return freed


def main():
    os.environ["PATH"] += ":/usr/sbin:/sbin"
    for root, _, files in os.walk(sys.argv[1]):
        for name in files:
            path = os.path.join(root, name)
            if os.path.isfile(path) and not os.path.islink(path) and os.path.getsize(path) > 1100 and is_ext4(path):
                print(f"{path}: its free blocks ({trim(path) / 2**30:.2f} GiB) are holes now")


main()
