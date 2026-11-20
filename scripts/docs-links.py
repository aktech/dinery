#!/usr/bin/env python3
"""Checks the built documentation site for broken links: every link, image
and stylesheet that points inside the site must name a file that exists,
every #anchor must name an id on its page, and no link may still end in .md
(a GitHub-style link the site did not resolve to a page).

Links to SOURCE_URL (the repository on GitHub, for files the site does not
publish) must name a file that exists in the repository at REPO.

Usage: python3 -I scripts/docs-links.py SITE_DIR BASE_PATH [REPO SOURCE_URL]
  e.g. scripts/docs-site.sh build http://127.0.0.1:1313/docs/ &&
       python3 -I scripts/docs-links.py site/docs/public /docs/ . https://github.com/aktech/dinery/blob/main/
Exits 1 and lists each problem when there is one."""
import html.parser
import os
import posixpath
import sys
import urllib.parse


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.refs = []

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if a.get("id"):
            self.ids.add(a["id"])
        if tag == "a" and a.get("name"):
            self.ids.add(a["name"])
        for key in ("href", "src"):
            if a.get(key) and tag in ("a", "img", "link", "script", "source"):
                self.refs.append(a[key])


def parse(path):
    p = Page()
    with open(path, encoding="utf-8", errors="replace") as f:
        p.feed(f.read())
    return p


def check(root, base, repo=None, source_url=None):
    """Returns a list of problems, one string each."""
    base = "/" + base.strip("/") + "/"
    pages = {}
    for dirpath, _, names in os.walk(root):
        for name in names:
            if name.endswith(".html"):
                full = os.path.join(dirpath, name)
                pages[full] = parse(full)

    def target_file(url_path):
        rel = url_path[len(base):]
        full = os.path.join(root, *[p for p in rel.split("/") if p])
        if os.path.isdir(full):
            full = os.path.join(full, "index.html")
        return full

    problems = []
    for full, page in sorted(pages.items()):
        rel = os.path.relpath(full, root).replace(os.sep, "/")
        here = base + posixpath.dirname(rel)
        if not here.endswith("/"):
            here += "/"
        for ref in page.refs:
            u = urllib.parse.urlsplit(ref)
            if repo and source_url and ref.startswith(source_url):
                rpath = urllib.parse.unquote(u.path[len(urllib.parse.urlsplit(source_url).path):])
                if not os.path.exists(os.path.join(repo, *rpath.split("/"))):
                    problems.append(f"{rel}: {ref}: no {rpath} in the repository")
                continue
            if u.scheme or ref.startswith("//"):
                continue
            path = urllib.parse.unquote(u.path)
            if path == "":
                target = full
            else:
                path = posixpath.normpath(posixpath.join(here, path)) + ("/" if path.endswith("/") else "")
                if path.endswith(".md"):
                    problems.append(f"{rel}: {ref}: a Markdown link the site did not resolve to a page")
                    continue
                if not (path + "/").startswith(base):
                    continue
                target = target_file(path)
                if not os.path.isfile(target):
                    problems.append(f"{rel}: {ref}: no such page or file")
                    continue
            if u.fragment and target.endswith(".html"):
                ids = pages[target].ids if target in pages else parse(target).ids
                if urllib.parse.unquote(u.fragment) not in ids:
                    problems.append(f"{rel}: {ref}: no #{u.fragment} on that page")
    return problems


def main():
    if len(sys.argv) not in (3, 5):
        sys.exit(__doc__)
    problems = check(*sys.argv[1:])
    for p in problems:
        print(p)
    if problems:
        print(f"docs-links: {len(problems)} broken link(s)", file=sys.stderr)
        sys.exit(1)
    print("docs-links: every link resolves")


if __name__ == "__main__":
    main()
