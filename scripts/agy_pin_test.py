#!/usr/bin/env python3
"""Tests for scripts/agy-pin.py's choices. Run: python3 -I scripts/agy_pin_test.py"""
import hashlib
import importlib.util
import os
import tempfile
import sys
import unittest
from datetime import datetime, timedelta, timezone

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "agy_pin", os.path.join(os.path.dirname(os.path.abspath(__file__)), "agy-pin.py")
)
agy_pin = importlib.util.module_from_spec(spec)
spec.loader.exec_module(agy_pin)

NOW = datetime(2026, 12, 8, 12, 0, tzinfo=timezone.utc)
STORE = "https://storage.googleapis.com/antigravity-public/antigravity-cli"


def manifest(version, build, sha512="a" * 128, platform="linux-x64"):
    return {
        "version": version,
        "url": f"{STORE}/{version}-{build}/{platform}/cli_linux_x64.tar.gz",
        "sha512": sha512,
    }


class Pick(unittest.TestCase):
    def test_takes_the_newest_build_at_least_seven_days_old(self):
        builds = [
            ("1.5.3", NOW - timedelta(days=1)),
            ("1.5.2", NOW - timedelta(days=7, minutes=1)),
            ("1.5.1", NOW - timedelta(days=9)),
        ]
        self.assertEqual(agy_pin.pick(builds, NOW, 7), "1.5.2")

    def test_six_days_and_a_bit_is_too_young(self):
        builds = [("1.5.3", NOW - timedelta(days=6, hours=23))]
        self.assertIsNone(agy_pin.pick(builds, NOW, 7))

    def test_order_of_the_list_does_not_matter(self):
        builds = [
            ("1.5.1", NOW - timedelta(days=20)),
            ("1.5.2", NOW - timedelta(days=8)),
        ]
        self.assertEqual(agy_pin.pick(builds, NOW, 7), "1.5.2")


class CheckManifest(unittest.TestCase):
    def test_accepts_googles_storage_url_for_that_build(self):
        agy_pin.check_manifest(manifest("1.5.2", "123"), "1.5.2", "123")

    def test_refuses_any_other_host(self):
        m = manifest("1.5.2", "123")
        m["url"] = "https://github.com/someone/agy/releases/download/1.5.2/cli_linux_x64.tar.gz"
        with self.assertRaisesRegex(ValueError, "url"):
            agy_pin.check_manifest(m, "1.5.2", "123")

    def test_refuses_a_lookalike_bucket(self):
        m = manifest("1.5.2", "123")
        m["url"] = m["url"].replace("antigravity-public", "antigravity-public-x")
        with self.assertRaisesRegex(ValueError, "url"):
            agy_pin.check_manifest(m, "1.5.2", "123")

    def test_refuses_another_version_or_build(self):
        with self.assertRaisesRegex(ValueError, "version"):
            agy_pin.check_manifest(manifest("1.5.3", "123"), "1.5.2", "123")
        with self.assertRaisesRegex(ValueError, "url"):
            agy_pin.check_manifest(manifest("1.5.2", "999"), "1.5.2", "123")

    def test_refuses_another_platform(self):
        with self.assertRaisesRegex(ValueError, "url"):
            agy_pin.check_manifest(manifest("1.5.2", "123", platform="darwin-arm64"), "1.5.2", "123")

    def test_refuses_a_checksum_that_is_not_sha512(self):
        with self.assertRaisesRegex(ValueError, "sha512"):
            agy_pin.check_manifest(manifest("1.5.2", "123", sha512="b" * 64), "1.5.2", "123")


class Verify(unittest.TestCase):
    def setUp(self):
        d = tempfile.mkdtemp()
        self.path = os.path.join(d, "pkg.tgz")
        with open(self.path, "wb") as f:
            f.write(b"placeholder archive")

    def test_accepts_the_file_with_that_sha512(self):
        good = hashlib.sha512(b"placeholder archive").hexdigest()
        agy_pin.verify(self.path, good)

    def test_refuses_a_file_that_differs(self):
        bad = hashlib.sha512(b"something else").hexdigest()
        with self.assertRaisesRegex(ValueError, "sha512"):
            agy_pin.verify(self.path, bad)


if __name__ == "__main__":
    unittest.main()
