#!/usr/bin/env bash
# Checks that <dir> is a built web app the iPhone app can bundle: index.html,
# one built wasm iroh client (not a placeholder, the rule of
# web/src/wasm-file.ts), and, when SHA256SUMS is there (dine web-export
# writes it), every file matching it. Runs on macOS and Linux.
set -euo pipefail
dir=${1:?usage: check-web.sh <dir>}
min=262144 # web/src/wasm-file.ts MIN_WASM_BYTES
refuse() { echo "check-web: $dir: $*" >&2; exit 1; }

[ -f "$dir/index.html" ] || refuse "no built web app (no index.html)"
if [ -f "$dir/SHA256SUMS" ]; then
	if command -v sha256sum >/dev/null; then check=(sha256sum --quiet -c SHA256SUMS); else check=(shasum -a 256 --quiet -c SHA256SUMS); fi
	(cd "$dir" && "${check[@]}" >&2) || refuse "a file does not match its checksum in SHA256SUMS; export and copy it again"
fi
wasm=$(find "$dir/assets" -maxdepth 1 -name 'dine_web_bg-*.wasm' 2>/dev/null)
[ -n "$wasm" ] || refuse "no wasm client (assets/dine_web_bg-*.wasm)"
[ "$(printf '%s\n' "$wasm" | wc -l)" -eq 1 ] || refuse "more than one wasm client in assets/; use a fresh directory"
[ "$(head -c 4 "$wasm" | od -An -tx1 | tr -d ' \n')" = 0061736d ] || refuse "$(basename "$wasm") is not a WebAssembly file"
size=$(wc -c <"$wasm" | tr -d ' ')
[ "$size" -ge "$min" ] || refuse "$(basename "$wasm") is $size bytes, a placeholder, not the built client: the app would load and never connect"
echo "check-web: $dir is a built web app"
