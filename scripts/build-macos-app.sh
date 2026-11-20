#!/bin/bash
# Builds the Mac app (desktop/, Tauri 2) on an Apple-silicon Mac:
# target/desktop/dine.app and target/desktop/dine-<version>-arm64.dmg.
# docs/desktop.md says how to install it and what to check.
#
# Needs the Xcode command line tools (xcode-select --install) and rustup;
# rust-toolchain.toml picks the toolchain. The web app comes from, in order:
#   DINE_WEB_DIST=<dir>  a built web app (the macos workflow builds it on Linux)
#   web/dist             already built in this checkout
#   otherwise it is built here, which needs npm and a clang that targets
#   wasm32 (Apple's does not; Homebrew's llvm does, or set DINE_WASM_CC).
#
# Signing: ad hoc unless DINE_MACOS_SIGN_IDENTITY names a "Developer ID
# Application" certificate in the keychain; then the app and the .dmg are
# signed with it and the hardened runtime. DINE_MACOS_NOTARY_PROFILE (a
# `xcrun notarytool store-credentials` profile) then also notarizes and
# staples the .dmg.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
[ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] || { echo "build-macos-app.sh runs on an Apple-silicon Mac" >&2; exit 1; }
for c in cargo rustup codesign hdiutil sips iconutil plutil python3; do
	command -v "$c" >/dev/null || { echo "build-macos-app.sh needs $c" >&2; exit 1; }
done
version=$(sed -n 's/^version = "\(.*\)"/\1/p' desktop/Cargo.toml | head -1)
out=$repo/target/desktop
work=$repo/target/desktop-macos
identity=${DINE_MACOS_SIGN_IDENTITY:-}
notary=${DINE_MACOS_NOTARY_PROFILE:-}
[ -z "$notary" ] || [ -n "$identity" ] || { echo "DINE_MACOS_NOTARY_PROFILE needs DINE_MACOS_SIGN_IDENTITY: Apple notarizes Developer ID builds only" >&2; exit 1; }

build_web() {
	local cc="${DINE_WASM_CC:-}"
	if [ -z "$cc" ]; then
		for c in "$(brew --prefix llvm 2>/dev/null)/bin/clang" /opt/homebrew/opt/llvm/bin/clang clang; do
			if command -v "$c" >/dev/null && "$c" --print-targets 2>/dev/null | grep -q wasm32; then cc=$c; break; fi
		done
	fi
	[ -n "$cc" ] || { echo "No web/dist and no clang that targets wasm32. Set DINE_WEB_DIST to a built web app, or DINE_WASM_CC to such a clang (Homebrew's llvm)." >&2; exit 1; }
	command -v npm >/dev/null || { echo "building the web app needs npm" >&2; exit 1; }
	local tools=$repo/target/tools
	[ "$("$tools/bin/wasm-bindgen" --version 2>/dev/null)" = "wasm-bindgen 0.2.130" ] ||
		cargo install --locked --root "$tools" wasm-bindgen-cli --version 0.2.130
	rustup target add wasm32-unknown-unknown
	CC_wasm32_unknown_unknown=$cc AR_wasm32_unknown_unknown="$(dirname "$cc")/llvm-ar" \
		cargo build --locked --release -p dine-web --target wasm32-unknown-unknown
	rm -rf web/pkg
	"$tools/bin/wasm-bindgen" --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/dine_web.wasm
	(cd web && npm ci --ignore-scripts --no-audit --no-fund && npm run build)
}

web=${DINE_WEB_DIST:-web/dist}
if [ ! -f "$web/index.html" ]; then
	[ -z "${DINE_WEB_DIST:-}" ] || { echo "DINE_WEB_DIST=$web has no index.html" >&2; exit 1; }
	build_web
fi
desktop/stage-web.sh "$web"

rustup target add aarch64-apple-darwin
(cd desktop && CARGO_TARGET_DIR=$work/cargo cargo build --locked --release --target aarch64-apple-darwin)
bin=$work/cargo/aarch64-apple-darwin/release/dine-desktop

rm -rf "$work/stage" "$out/dine.app"
mkdir -p "$out" "$work/stage"
app=$work/stage/dine.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/dine-desktop"
sed "s/@VERSION@/$version/g" desktop/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null

# The icon: the brand mark on Apple's icon grid, in every size an .icns holds.
iconset=$work/dine.iconset
rm -rf "$iconset"
mkdir -p "$iconset"
python3 -I scripts/macos-icon.py "$work/icon-1024.png"
for s in 16 32 128 256 512; do
	sips -z $s $s "$work/icon-1024.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
	sips -z $((s * 2)) $((s * 2)) "$work/icon-1024.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/dine.icns"

if [ -n "$identity" ]; then
	codesign --force --options runtime --timestamp --entitlements desktop/macos/entitlements.plist --sign "$identity" "$app"
else
	codesign --force --sign - "$app"
fi
codesign --verify --strict --verbose=2 "$app"
cp -R "$app" "$out/"

# The disk image: the app and a link to /Applications to drag it onto.
dmg=$out/dine-$version-arm64.dmg
ln -s /Applications "$work/stage/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname dine -srcfolder "$work/stage" -fs HFS+ -format UDZO -ov "$dmg"
if [ -n "$identity" ]; then
	codesign --force --timestamp --sign "$identity" "$dmg"
fi
if [ -n "$notary" ]; then
	xcrun notarytool submit "$dmg" --keychain-profile "$notary" --wait
	xcrun stapler staple "$dmg"
	spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi
(cd "$out" && shasum -a 256 "$(basename "$dmg")" | tee "$(basename "$dmg").sha256")
echo "built $out/dine.app and $dmg ($([ -n "$identity" ] && echo "signed by $identity" || echo "ad hoc signed"))"
