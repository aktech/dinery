#!/usr/bin/env bash
# Runs ios/check-web.sh on built, stub and tampered web apps.
set -euo pipefail
cd "$(dirname "$0")/.."
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
sums() { (cd "$1" && find . -type f ! -name SHA256SUMS | sed 's|^\./||' | sort | while read -r f; do
	printf '%s  %s\n' "$( (command -v sha256sum >/dev/null && sha256sum "$f" || shasum -a 256 "$f") | cut -d' ' -f1)" "$f"
done >SHA256SUMS); }
# A web app with a wasm client of the right shape: the header, then 300 KiB.
app() {
	mkdir -p "$1/assets"
	echo '<!doctype html>' >"$1/index.html"
	{ printf '\0asm\1\0\0\0'; head -c 307200 /dev/zero; } >"$1/assets/dine_web_bg-0123456789ab.wasm"
}
refused() { # dir pattern
	local out
	if out=$(ios/check-web.sh "$1" 2>&1); then fail "$1 was accepted"; fi
	grep -q "$2" <<<"$out" || fail "$1: expected '$2' in: $out"
}

app "$t/built"
ios/check-web.sh "$t/built" >/dev/null || fail "a built app was refused"
sums "$t/built"
ios/check-web.sh "$t/built" >/dev/null || fail "a built app with its checksums was refused"

app "$t/stub"
printf '\0asm\1\0\0\0' >"$t/stub/assets/dine_web_bg-0123456789ab.wasm"
refused "$t/stub" "placeholder"

app "$t/nowasm"
rm "$t/nowasm/assets/"*.wasm
refused "$t/nowasm" "no wasm client"

app "$t/text"
head -c 307200 /dev/zero | tr '\0' x >"$t/text/assets/dine_web_bg-0123456789ab.wasm"
refused "$t/text" "not a WebAssembly file"

app "$t/tampered"
sums "$t/tampered"
echo changed >>"$t/tampered/index.html"
refused "$t/tampered" "checksum"

refused "$t/missing" "no built web app"
echo "check-web: all passed"
