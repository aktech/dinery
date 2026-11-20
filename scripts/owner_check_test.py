#!/usr/bin/env python3
"""Tests for scripts/owner-check.py, with made-up patterns only.
Run: python3 -I scripts/owner_check_test.py"""
import contextlib
import importlib.util
import io
import os
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "owner_check", os.path.join(os.path.dirname(os.path.abspath(__file__)), "owner-check.py")
)
owner_check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(owner_check)

PATTERNS = """# made-up names for the tests
animal (?i)\\bquokka\\b
domain wombat\\.example
# a rule whose pattern has a space in it
phrase numbat lodge
"""


class Repo:
    """A throwaway git repository with the given files tracked, plus an
    allowlist and a patterns file outside it."""

    def __init__(self, files, allow="", patterns=PATTERNS):
        self.dir = tempfile.TemporaryDirectory()
        root = self.root = os.path.join(self.dir.name, "repo")
        for path, text in files.items():
            os.makedirs(os.path.join(root, os.path.dirname(path)), exist_ok=True)
            with open(os.path.join(root, path), "w") as f:
                f.write(text)
        os.makedirs(os.path.join(root, "scripts"), exist_ok=True)
        with open(os.path.join(root, "scripts", "owner-check.allow"), "w") as f:
            f.write(allow)
        self.patterns = os.path.join(self.dir.name, "private-patterns")
        with open(self.patterns, "w") as f:
            f.write(patterns)
        subprocess.run(["git", "init", "-q", root], check=True)
        subprocess.run(["git", "-C", root, "add", "."], check=True)

    def hits(self):
        rules = owner_check.load_patterns(self.patterns)
        allow = owner_check.load_allow(os.path.join(self.root, "scripts", "owner-check.allow"))
        return [(h.path, h.rule) for h in owner_check.scan(self.root, rules, allow)]

    def run(self, patterns_env):
        out, code = io.StringIO(), 0
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            try:
                owner_check.main(self.root, {"DINE_PRIVATE_PATTERNS": patterns_env, "HOME": self.dir.name})
            except SystemExit as e:
                code = e.code or 0
        return code, out.getvalue()

    def __del__(self):
        self.dir.cleanup()


class Scan(unittest.TestCase):
    def test_flags_each_pattern_from_the_file(self):
        r = Repo({
            "docs/a.md": "On Quokka run it.\nsee https://relay.wombat.example/\n",
            "b.ts": "meet at the numbat lodge\nquokkas are fine, so is a numbat\n",
        })
        self.assertEqual(r.hits(), [("b.ts", "phrase"), ("docs/a.md", "animal"), ("docs/a.md", "domain")])

    def test_allowlist_names_a_rule_and_a_path_glob(self):
        r = Repo({"crates/x/zoo.rs": "// quokka\n", "docs/y.md": "quokka\n"}, allow="# why\nanimal crates/*/zoo.rs  # the zoo's own animal\n")
        self.assertEqual(r.hits(), [("docs/y.md", "animal")])

    def test_binary_files_are_skipped(self):
        r = Repo({"img.png": "\x00quokka"})
        self.assertEqual(r.hits(), [])

    def test_a_bad_pattern_names_its_line(self):
        r = Repo({}, patterns="animal (unclosed\n")
        with self.assertRaises(SystemExit) as e:
            owner_check.load_patterns(r.patterns)
        self.assertIn(":1:", str(e.exception.code))


class Main(unittest.TestCase):
    def test_without_a_patterns_file_it_says_so_and_passes(self):
        r = Repo({"a.md": "quokka\n"})
        code, out = r.run(os.path.join(r.dir.name, "missing"))
        self.assertEqual(code, 0)
        self.assertIn("no patterns file", out)

    def test_with_the_file_named_by_the_variable_a_hit_fails(self):
        r = Repo({"a.md": "quokka\n"})
        code, out = r.run(r.patterns)
        self.assertEqual(code, 1)
        self.assertIn("a.md:1: animal: quokka", out)

    def test_the_default_file_is_in_the_home_config(self):
        r = Repo({"a.md": "fine\n"})
        self.assertEqual(
            owner_check.patterns_path({"HOME": "/home/alice"}),
            "/home/alice/.config/dine/private-patterns",
        )
        self.assertEqual(owner_check.patterns_path({"DINE_PRIVATE_PATTERNS": "/x", "HOME": "/h"}), "/x")
        self.assertEqual(r.run(r.patterns)[0], 0)


if __name__ == "__main__":
    unittest.main()
