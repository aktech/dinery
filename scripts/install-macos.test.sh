#!/usr/bin/env bash
# Runs install.sh's Apple-silicon Mac branch on this (Linux) machine:
# uname, sw_vers and launchctl are stand-ins, everything else is real.
# Checks the launchd agent it writes, what it asks launchd to do, that an
# upgrade keeps the settings, and what it refuses.
# Usage: scripts/install-macos.test.sh [install.sh.in]   (each shell in
# DINE_TEST_SHELLS, colon separated, runs it; sh when unset)
set -euo pipefail
cd "$(dirname "$0")/.."
template=${1:-scripts/install.sh.in}
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
sum() { sha256sum "$1" | cut -d' ' -f1; }

# Release files, as scripts/package.sh and the macos workflow make them.
mkdir -p "$t/dist" "$t/stage" "$t/msb"
cat >"$t/stage/dine" <<'SH'
#!/bin/sh
# Stand-in dine: dined answers `dine ls` at once.
exit 0
SH
chmod +x "$t/stage/dine"
echo guest >"$t/stage/dine-guest"
tar -C "$t/stage" -czf "$t/dist/dine-9.9.9-aarch64-macos.tar.gz" dine dine-guest
printf '#!/bin/sh\necho "msb 0.7.15"\n' >"$t/msb/msb"
chmod +x "$t/msb/msb"
echo lib >"$t/msb/libkrunfw.5.dylib"
tar -C "$t/msb" -czf "$t/dist/microsandbox.tar.gz" msb libkrunfw.5.dylib
# The real script pins microsandbox's own tarball; this one pins the stand-in.
sed -e "s/@VERSION@/9.9.9/g" -e "s/@DINE_SHA256@/unused/" \
	-e "s/@DINE_MACOS_SHA256@/$(sum "$t/dist/dine-9.9.9-aarch64-macos.tar.gz")/" \
	-e "s/^MSB_MACOS_SHA256=.*/MSB_MACOS_SHA256=$(sum "$t/dist/microsandbox.tar.gz")/" \
	"$template" >"$t/dist/install.sh"

# Stand-ins for what only a Mac has.
mkdir -p "$t/fake"
cat >"$t/fake/uname" <<SH
#!/bin/sh
case "\$1" in -s) echo Darwin ;; -m) echo "\${FAKE_ARCH:-arm64}" ;; *) echo Darwin ;; esac
SH
printf '#!/bin/sh\necho "${FAKE_MACOS:-14.5}"\n' >"$t/fake/sw_vers"
cat >"$t/fake/launchctl" <<SH
#!/bin/sh
echo "\$*" >>"$t/launchctl.log"
SH
chmod +x "$t/fake/"*

shells=${DINE_TEST_SHELLS:-sh}
IFS=: read -r -a shells <<<"$shells"
for shell in "${shells[@]}"; do
	home=$t/home-$(basename "$shell")
	mkdir -p "$home"
	: >"$t/launchctl.log"
	install() {
		env HOME="$home" PATH="$t/fake:/usr/bin:/bin" DINE_FROM="$t/dist" DINE_NO_SETUP=1 "$@" \
			"$shell" "$t/dist/install.sh" >"$t/out" 2>&1
	}
	plist=$home/Library/LaunchAgents/io.github.aktech.dine.dined.plist

	# A first install, with an app URL that needs escaping in XML.
	url='https://dine.example.com/?a=1&b=<2>'
	install DINE_APP_URL="$url" DINE_LAN_OPEN=1 || { cat "$t/out"; fail "$shell: install failed"; }
	[ -f "$plist" ] || fail "$shell: no launchd agent at $plist"
	python3 -I -c '
import plistlib, sys
p = plistlib.load(open(sys.argv[1], "rb"))
home = sys.argv[2]
assert p["Label"] == "io.github.aktech.dine.dined", p["Label"]
assert p["ProgramArguments"] == [home + "/.local/bin/dine", "daemon", "--lan-open"], p["ProgramArguments"]
assert p["EnvironmentVariables"]["DINE_APP_URL"] == sys.argv[3], p["EnvironmentVariables"]
assert p["EnvironmentVariables"]["PATH"].startswith(home + "/.local/bin:"), p["EnvironmentVariables"]
assert p["RunAtLoad"] is True and p["AbandonProcessGroup"] is True
assert p["KeepAlive"] == {"SuccessfulExit": False}, p["KeepAlive"]
assert p["StandardErrorPath"] == home + "/Library/Logs/dine/dined.log"
' "$plist" "$home" "$url" || fail "$shell: the launchd agent is wrong"
	grep -qx "bootstrap gui/$(id -u) $plist" "$t/launchctl.log" || { cat "$t/launchctl.log"; fail "$shell: launchd was not asked to start dined"; }
	[ "$(readlink "$home/.local/bin/msb")" = "$home/.local/lib/microsandbox-0.7.15/msb" ] || fail "$shell: msb not linked"
	[ "$(readlink "$home/.local/lib/microsandbox-0.7.15/libkrunfw.dylib")" = libkrunfw.5.dylib ] || fail "$shell: libkrunfw.dylib not linked"
	[ -x "$home/.local/lib/dine-9.9.9/dine" ] || fail "$shell: dine not unpacked"

	# An upgrade with no settings given keeps the ones the Mac has.
	install || { cat "$t/out"; fail "$shell: upgrade failed"; }
	python3 -I -c '
import plistlib, sys
p = plistlib.load(open(sys.argv[1], "rb"))
assert p["EnvironmentVariables"]["DINE_APP_URL"] == sys.argv[2], p["EnvironmentVariables"]
assert p["ProgramArguments"][-1] == "--lan-open", p["ProgramArguments"]
' "$plist" "$url" || fail "$shell: the upgrade lost a setting"
	grep -q "^bootout gui/$(id -u)/io.github.aktech.dine.dined" "$t/launchctl.log" || fail "$shell: the upgrade did not stop the old dined"

	# What it refuses.
	! install FAKE_ARCH=x86_64 || fail "$shell: installed on an Intel Mac"
	grep -q "Apple-silicon Macs only" "$t/out" || { cat "$t/out"; fail "$shell: no reason for refusing an Intel Mac"; }
	! install FAKE_MACOS=13.6 || fail "$shell: installed on macOS 13"
	grep -q "macOS 14" "$t/out" || { cat "$t/out"; fail "$shell: no reason for refusing macOS 13"; }
	sed 's/^DINE_MACOS_SHA256=.*/DINE_MACOS_SHA256=/' "$t/dist/install.sh" >"$t/dist/no-mac.sh"
	! env HOME="$home" PATH="$t/fake:/usr/bin:/bin" DINE_FROM="$t/dist" "$shell" "$t/dist/no-mac.sh" >"$t/out" 2>&1 || fail "$shell: installed from a release with no macOS build"
	grep -q "no macOS build" "$t/out" || { cat "$t/out"; fail "$shell: no reason for refusing a release without a macOS build"; }
	# An msb elsewhere on PATH (say Homebrew's) is not the one dined runs:
	# the pinned one is still linked into ~/.local/bin.
	rm -rf "$home/.local/bin/msb" "$home/.local/lib/microsandbox-0.7.15"
	cp "$t/msb/msb" "$t/fake/msb"
	install || { cat "$t/out"; fail "$shell: install with another msb on PATH failed"; }
	rm "$t/fake/msb"
	[ -x "$home/.local/bin/msb" ] || fail "$shell: msb on PATH kept the pinned msb from being linked"

	# A sum shorter than the algorithm's (shasum would pick SHA-1 by its
	# length) is refused, not checked with another algorithm.
	sha1=$(sha1sum "$t/dist/dine-9.9.9-aarch64-macos.tar.gz" | cut -d' ' -f1)
	sed "s/^DINE_MACOS_SHA256=.*/DINE_MACOS_SHA256=$sha1/" "$t/dist/install.sh" >"$t/dist/short.sh"
	! env HOME="$home" PATH="$t/fake:/usr/bin:/bin" DINE_FROM="$t/dist" DINE_NO_SETUP=1 "$shell" "$t/dist/short.sh" >"$t/out" 2>&1 ||
		fail "$shell: a SHA-1 sum passed as the pinned SHA-256"
	grep -q "does not match its pinned checksum" "$t/out" || { cat "$t/out"; fail "$shell: no reason for refusing a short sum"; }
	echo "ok: $shell"
done
