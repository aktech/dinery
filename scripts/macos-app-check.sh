#!/bin/bash
# Checks a built Mac app (scripts/build-macos-app.sh) and stops at the first
# failure with the reason. Runs on a Mac.
#   scripts/macos-app-check.sh [dine.app]         the bundle: plist, binary, signature, icon
#   scripts/macos-app-check.sh --run [dine.app]   also starts it: the fleet, the
#                                                 Keychain key, one copy only, Quit
# What only a person can see (the window, menus, sign-in) is listed in
# docs/desktop.md under "Checking the Mac app".
set -euo pipefail
cd "$(dirname "$0")/.."
run=
[ "${1:-}" = --run ] && { run=1; shift; }
app=${1:-target/desktop/dine.app}
fail() { echo "FAIL  $*" >&2; exit 1; }
ok() { echo "ok    $*"; }

[ -d "$app" ] || fail "$app does not exist: run scripts/build-macos-app.sh"
plist=$app/Contents/Info.plist
key() { /usr/libexec/PlistBuddy -c "Print :$1" "$plist" 2>/dev/null; }
[ "$(key CFBundleIdentifier)" = io.github.aktech.dine ] || fail "bundle identifier is $(key CFBundleIdentifier)"
[ "$(key CFBundleShortVersionString)" = "$(sed -n 's/^version = "\(.*\)"/\1/p' desktop/Cargo.toml | head -1)" ] || fail "version $(key CFBundleShortVersionString) is not desktop/Cargo.toml's"
[ -n "$(key NSMicrophoneUsageDescription)" ] || fail "no NSMicrophoneUsageDescription: macOS would end the app when voice asks for the microphone"
ok "Info.plist: io.github.aktech.dine $(key CFBundleShortVersionString), microphone reason set"

exe=$app/Contents/MacOS/$(key CFBundleExecutable)
[ -x "$exe" ] || fail "no executable at $exe"
lipo -archs "$exe" | grep -qx arm64 || fail "$exe is $(lipo -archs "$exe"), not arm64"
ok "executable is arm64"

[ -s "$app/Contents/Resources/$(key CFBundleIconFile).icns" ] || fail "no icon"
ok "icon present"

codesign --verify --strict "$app" || fail "signature does not verify"
sig=$(codesign -dv "$app" 2>&1)
if grep -q 'Signature=adhoc' <<<"$sig"; then ok "signed ad hoc"; else ok "signed: $(grep '^Authority=' <<<"$sig" | head -1)"; fi

[ -n "$run" ] || exit 0

# The fleet: with no config.json, the app asks this Mac's dine.
if [ -f "$HOME/Library/Application Support/dine-desktop/config.json" ]; then
	ok "fleet from ~/Library/Application Support/dine-desktop/config.json"
elif [ -x "$HOME/.local/bin/dine" ] && "$HOME/.local/bin/dine" web-config >/dev/null 2>&1; then
	ok "fleet from dine web-config on this Mac"
else
	echo "note  no config.json and dine web-config does not answer here: the app will show its no-machine screen"
fi

# One copy only: a second start brings the first forward and exits.
pgrep -f "$exe" >/dev/null && fail "dine is already running; quit it first"
open -n "$app"
for _ in $(seq 1 30); do pgrep -f "$exe" >/dev/null && break; sleep 0.5; done
pgrep -f "$exe" >/dev/null || fail "the app did not start; Console.app has its log"
ok "the app starts"
# The page makes a device key on its first start and keeps it in the
# Keychain (attributes only are read here: no secret is printed).
for _ in $(seq 1 30); do security find-generic-password -s io.github.aktech.dine -a device-key >/dev/null 2>&1 && break; sleep 0.5; done
security find-generic-password -s io.github.aktech.dine -a device-key >/dev/null 2>&1 || fail "no device key in the Keychain (service io.github.aktech.dine): the page did not start, or could not reach the Keychain"
ok "the device key is in the Keychain"
"$exe" &
second=$!
for _ in $(seq 1 20); do kill -0 "$second" 2>/dev/null || break; sleep 0.5; done
kill -0 "$second" 2>/dev/null && { kill "$second"; fail "a second copy kept running"; }
[ "$(pgrep -f "$exe" | wc -l | tr -d ' ')" = 1 ] || fail "more than one copy runs"
ok "a second start leaves one copy running"
osascript -e 'tell application id "io.github.aktech.dine" to quit' >/dev/null
for _ in $(seq 1 20); do pgrep -f "$exe" >/dev/null || break; sleep 0.5; done
pgrep -f "$exe" >/dev/null && fail "the app did not quit when asked"
ok "the app quits when asked"
