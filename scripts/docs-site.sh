#!/bin/sh
# Builds the documentation site (site/docs/, content from docs/) with Hugo
# and the Darby theme, both downloaded at a pinned version and checked
# against a pinned SHA-256 before use.
#
#   scripts/docs-site.sh build [BASE_URL]   writes site/docs/public
#   scripts/docs-site.sh serve              live preview on 127.0.0.1:1313
#
# Linux x86_64 and arm64 download Hugo; elsewhere (a Mac) a `hugo` of the
# same version must be on PATH (the .pkg from Hugo's release page).
set -eu

HUGO_VERSION=0.170.1
HUGO_SHA256_LINUX_AMD64=841a5462853aefc9942e4de1e8a5d75584b6a5181941e6ad3f1d745190e03cd8
HUGO_SHA256_LINUX_ARM64=6f57f13bc47c000c0d36c7f5a446d6c06f7956d8e102cc2a13735e0c0225b2d2
DARBY_COMMIT=ccb2a29b3bf92f43d96a607cd6c9294f633661fd
DARBY_SHA256=da9e9b6397ee3913fa8977417420da79ef440595bf5eab297399ccc903aa6031

root=$(cd "$(dirname "$0")/.." && pwd)
site="$root/site/docs"
cache="${DINE_DOCS_CACHE:-$root/target/docs-site}"
mkdir -p "$cache"

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

fetch() { # URL FILE SHA256
	if [ ! -f "$2" ] || [ "$(sha256 "$2")" != "$3" ]; then
		curl -fsSL "$1" -o "$2.part"
		got=$(sha256 "$2.part")
		if [ "$got" != "$3" ]; then
			echo "docs-site: $1 has SHA-256 $got, expected $3" >&2
			rm -f "$2.part"
			exit 1
		fi
		mv "$2.part" "$2"
	fi
}

hugo="$cache/hugo-$HUGO_VERSION/hugo"
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) arch=amd64 sum=$HUGO_SHA256_LINUX_AMD64 ;;
Linux-aarch64 | Linux-arm64) arch=arm64 sum=$HUGO_SHA256_LINUX_ARM64 ;;
*) arch= sum= ;;
esac
if [ -n "$arch" ]; then
	tgz="$cache/hugo_extended_${HUGO_VERSION}_linux-$arch.tar.gz"
	fetch "https://github.com/gohugoio/hugo/releases/download/v$HUGO_VERSION/hugo_extended_${HUGO_VERSION}_linux-$arch.tar.gz" "$tgz" "$sum"
	if [ ! -x "$hugo" ]; then
		mkdir -p "$(dirname "$hugo")"
		tar -xzf "$tgz" -C "$(dirname "$hugo")" hugo
	fi
else
	hugo=$(command -v hugo || true)
	case "$("${hugo:-false}" version 2>/dev/null)" in
	*"v$HUGO_VERSION"*) ;;
	*)
		echo "docs-site: install Hugo $HUGO_VERSION (https://github.com/gohugoio/hugo/releases/tag/v$HUGO_VERSION) and put it on PATH" >&2
		exit 1
		;;
	esac
fi

theme="$site/themes/darby"
if [ "$(cat "$theme/.commit" 2>/dev/null)" != "$DARBY_COMMIT" ]; then
	tgz="$cache/darby-$DARBY_COMMIT.tar.gz"
	fetch "https://github.com/aktech/darby/archive/$DARBY_COMMIT.tar.gz" "$tgz" "$DARBY_SHA256"
	rm -rf "$theme"
	mkdir -p "$theme"
	tar -xzf "$tgz" -C "$theme" --strip-components=1
	echo "$DARBY_COMMIT" >"$theme/.commit"
fi

# The logo and favicon are the web app's (web/public/brand, made by web/tests/brand.mjs), not copies.
mkdir -p "$site/static/img"
for f in dine-logo.svg dine-logo-white.svg favicon.svg; do cp "$root/web/public/brand/$f" "$site/static/img/$f"; done

case "${1:-build}" in
build)
	rm -rf "$site/public"
	set -- --source "$site" --gc --minify ${2:+--baseURL "$2"}
	"$hugo" "$@"
	;;
serve)
	"$hugo" server --source "$site" --bind 127.0.0.1 --port 1313 --disableFastRender
	;;
*)
	echo "usage: scripts/docs-site.sh build [BASE_URL] | serve" >&2
	exit 2
	;;
esac
