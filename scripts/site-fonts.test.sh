#!/usr/bin/env bash
# Runs site-fonts.sh against a stand-in Fontshare zip served from a file:// URL.
set -euo pipefail
cd "$(dirname "$0")/.."
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

# A zip laid out like Fontshare's download, and a SOURCES.md naming its files' sha256.
mkdir -p "$t/zip/Gambetta_Complete/Fonts/WEB/fonts" "$t/dest"
printf light >"$t/zip/Gambetta_Complete/Fonts/WEB/fonts/Gambetta-Light.woff2"
printf semibold >"$t/zip/Gambetta_Complete/Fonts/WEB/fonts/Gambetta-Semibold.woff2"
(cd "$t/zip" && python3 -I -m zipfile -c "$t/gambetta.zip" Gambetta_Complete)
light=$(printf light | sha256sum | cut -c1-64)
semi=$(printf semibold | sha256sum | cut -c1-64)
cat >"$t/SOURCES.md" <<MD
| Gambetta | x | \`Gambetta-Light.woff2\` (300), sha256 \`$light\`; \`Gambetta-Semibold.woff2\` (600), sha256 \`$semi\` | FFL |
MD
run() { SITE_FONTS_URL="file://$t/gambetta.zip" SITE_FONTS_SOURCES="$t/SOURCES.md" scripts/site-fonts.sh "$t/dest"; }

# Matching files land in the destination.
run >/dev/null || fail "a matching download was refused"
[ "$(cat "$t/dest/Gambetta-Light.woff2")" = light ] || fail "Gambetta-Light.woff2 not written"
[ "$(cat "$t/dest/Gambetta-Semibold.woff2")" = semibold ] || fail "Gambetta-Semibold.woff2 not written"

# A file whose sha256 differs fails the run and leaves no copy of it behind.
rm -f "$t/dest"/*
printf tampered >"$t/zip/Gambetta_Complete/Fonts/WEB/fonts/Gambetta-Semibold.woff2"
rm "$t/gambetta.zip" && (cd "$t/zip" && python3 -I -m zipfile -c "$t/gambetta.zip" Gambetta_Complete)
if run 2>"$t/err"; then fail "a mismatched download was accepted"; fi
grep -q "Gambetta-Semibold.woff2" "$t/err" || fail "the error does not name the mismatched file: $(cat "$t/err")"
[ ! -e "$t/dest/Gambetta-Semibold.woff2" ] || fail "the mismatched file was left in place"

# A SOURCES.md without a file's sha256 fails rather than skipping the check.
printf light >"$t/zip/Gambetta_Complete/Fonts/WEB/fonts/Gambetta-Semibold.woff2"
rm "$t/gambetta.zip" && (cd "$t/zip" && python3 -I -m zipfile -c "$t/gambetta.zip" Gambetta_Complete)
echo "| Gambetta | no hashes here |" >"$t/SOURCES.md"
if run 2>/dev/null; then fail "a missing sha256 was accepted"; fi

echo "site-fonts: ok"
