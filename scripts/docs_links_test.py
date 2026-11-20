#!/usr/bin/env python3
"""Tests for scripts/docs-links.py on small made-up sites.
Run: python3 -I scripts/docs_links_test.py"""
import importlib.util
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "docs_links", os.path.join(os.path.dirname(os.path.abspath(__file__)), "docs-links.py")
)
docs_links = importlib.util.module_from_spec(spec)
spec.loader.exec_module(docs_links)


def site(files):
    root = tempfile.mkdtemp()
    for path, body in files.items():
        full = os.path.join(root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write(body)
    return root


def page(body, ids=()):
    anchors = "".join(f'<h2 id="{i}">x</h2>' for i in ids)
    return f"<html><body>{anchors}{body}</body></html>"


class DocsLinks(unittest.TestCase):
    def check(self, files):
        return docs_links.check(site(files), "/docs/")

    def test_links_to_existing_pages_and_anchors_pass(self):
        problems = self.check({
            "index.html": page('<a href="/docs/start/install/#upgrade">i</a><a href="start/">s</a>'),
            "start/index.html": page('<a href="../start/install/">i</a><a href="#top">t</a>', ids=["top"]),
            "start/install/index.html": page("", ids=["upgrade"]),
        })
        self.assertEqual(problems, [])

    def test_a_missing_page_is_reported_with_where_it_was_linked(self):
        problems = self.check({
            "index.html": page('<a href="/docs/guides/nowhere/">x</a>'),
        })
        self.assertEqual(len(problems), 1)
        self.assertIn("index.html", problems[0])
        self.assertIn("/docs/guides/nowhere/", problems[0])

    def test_a_missing_anchor_is_reported(self):
        problems = self.check({
            "index.html": page('<a href="/docs/a/#gone">x</a>'),
            "a/index.html": page("", ids=["here"]),
        })
        self.assertEqual(len(problems), 1)
        self.assertIn("#gone", problems[0])

    def test_a_raw_markdown_link_left_on_the_site_is_reported(self):
        # A GitHub-style link the site did not resolve still ends in .md.
        problems = self.check({
            "index.html": page('<a href="install.md">x</a>'),
            "install.md": "the file happens to exist",
        })
        self.assertEqual(len(problems), 1)
        self.assertIn("install.md", problems[0])

    def test_external_mail_and_github_markdown_links_are_not_checked(self):
        problems = self.check({
            "index.html": page(
                '<a href="https://github.com/o/r/blob/main/SECURITY.md">s</a>'
                '<a href="mailto:a@example.com">m</a><a href="//example.com/x">e</a>'
            ),
        })
        self.assertEqual(problems, [])

    def test_a_github_link_to_a_repository_file_must_name_a_file_that_exists(self):
        # Pages link files the site does not publish to GitHub; a file that
        # was moved or deleted would 404 there.
        repo = site({"SECURITY.md": "", "docs/notes/a.md": ""})
        src = "https://github.com/o/r/blob/main/"
        problems = docs_links.check(site({
            "index.html": page(
                f'<a href="{src}SECURITY.md">s</a><a href="{src}docs/notes/a.md#x">a</a>'
                f'<a href="{src}docs/net-audit.md">gone</a>'
            ),
        }), "/docs/", repo=repo, source_url=src)
        self.assertEqual(len(problems), 1)
        self.assertIn("docs/net-audit.md", problems[0])

    def test_links_outside_the_docs_base_are_not_checked(self):
        # The landing page at the site root is not part of this build.
        problems = self.check({"index.html": page('<a href="../">home</a><a href="/">root</a>')})
        self.assertEqual(problems, [])

    def test_images_and_stylesheets_must_exist(self):
        problems = self.check({
            "index.html": page('<img src="/docs/images/a.webp"><link href="/docs/css/x.css" rel="stylesheet">'),
            "images/a.webp": "",
        })
        self.assertEqual(len(problems), 1)
        self.assertIn("/docs/css/x.css", problems[0])


if __name__ == "__main__":
    unittest.main()
