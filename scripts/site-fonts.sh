#!/usr/bin/env bash
# Fetches the landing page's Gambetta files from Fontshare's official
# download into site/assets/fonts (or the folder given). The ITF Free Font
# License forbids distributing the font files from a public repository, so
# git keeps none of them: the Pages build and local previews run this.
# Each file must match the sha256 that site/assets/fonts/SOURCES.md names,
# or nothing is written and the run fails.
set -euo pipefail
cd "$(dirname "$0")/.."
dest=${1:-site/assets/fonts}
url=${SITE_FONTS_URL:-https://api.fontshare.com/v2/fonts/download/gambetta}
sources=${SITE_FONTS_SOURCES:-site/assets/fonts/SOURCES.md}
files=(Gambetta-Light.woff2 Gambetta-Semibold.woff2)

t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
case $url in
https://*) curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$t/gambetta.zip" "$url" ;;
file://*) cp "${url#file://}" "$t/gambetta.zip" ;;
*) echo "site-fonts: $url is not https" >&2; exit 1 ;;
esac

for f in "${files[@]}"; do
	want=$(grep -o "\`$f\` ([0-9]*), sha256 \`[0-9a-f]\{64\}\`" "$sources" | grep -o '[0-9a-f]\{64\}' || true)
	[ -n "$want" ] || { echo "site-fonts: $sources names no sha256 for $f" >&2; exit 1; }
	python3 -I -c 'import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))' \
		"$t/gambetta.zip" "Gambetta_Complete/Fonts/WEB/fonts/$f" >"$t/$f"
	got=$(sha256sum "$t/$f" | cut -c1-64)
	[ "$got" = "$want" ] || { echo "site-fonts: $f has sha256 $got, SOURCES.md says $want" >&2; exit 1; }
done
mkdir -p "$dest"
for f in "${files[@]}"; do mv "$t/$f" "$dest/$f"; done
echo "site-fonts: ${files[*]} in $dest"
