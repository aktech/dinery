#!/usr/bin/env bash
# Builds the iPhone app (ios/) on a Mac with Xcode 16 or later. docs/ios.md.
#   scripts/build-ios.sh check      compile for the Simulator, unsigned (CI)
#   scripts/build-ios.sh simulator  build, install and start it in a Simulator
#   scripts/build-ios.sh device     build signed, install on the connected iPhone
# Environment:
#   DINE_WEB_DIR=<dir>         the built web app: `dine web-export <dir>` on a
#                              machine of the fleet, copied here (docs/ios.md).
#                              Default web/dist, which scripts/build-web.sh
#                              makes when it is missing and microsandbox is
#                              installed. check bundles a placeholder instead.
#   DINE_WEB_CONFIG=<file>     config.json from `dine web-config`, bundled
#                              into the app so it knows your machines
#   DINE_IOS_TEAM=<team id>    device: your Apple team id (Xcode, Settings,
#                              Accounts; a free personal team works)
#   DINE_IOS_BUNDLE_ID=<id>    device: an id no one else uses, e.g.
#                              com.<you>.dine; default io.github.aktech.dine.ios
#   DINE_IOS_DEVICE=<udid>     device: which iPhone, when several are connected
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-}
case $mode in check | simulator | device) ;; *) sed -n '2,19p' "$0" >&2; exit 2 ;; esac
[ "$(uname)" = Darwin ] || { echo "build-ios: needs macOS with Xcode; this is $(uname)" >&2; exit 2; }
command -v xcodebuild >/dev/null || { echo "build-ios: install Xcode from the App Store, then: sudo xcode-select -s /Applications/Xcode.app" >&2; exit 2; }

export_hint() {
	echo "Export the web app your fleet runs, and point DINE_WEB_DIR at it (docs/ios.md):" >&2
	echo "  ssh <machine> 'rm -rf ~/dine-web && dine web-export ~/dine-web && dine web-config > ~/dine-web/config.json'" >&2
	echo "  rm -rf ~/dine-web && scp -r <machine>:dine-web ~/dine-web" >&2
	echo "  DINE_WEB_DIR=~/dine-web scripts/build-ios.sh $mode" >&2
}

# The built app has its icon, home-screen name and launch screen.
inspect() {
	local app=$1 plist=/usr/libexec/PlistBuddy
	xcrun assetutil --info "$app/Assets.car" | grep -q '"Name" *: *"AppIcon"' ||
		{ echo "build-ios: $app/Assets.car has no AppIcon" >&2; exit 1; }
	[ "$("$plist" -c 'Print :CFBundleIcons:CFBundlePrimaryIcon:CFBundleIconName' "$app/Info.plist")" = AppIcon ] ||
		{ echo "build-ios: Info.plist names no AppIcon" >&2; exit 1; }
	[ "$("$plist" -c 'Print :CFBundleDisplayName' "$app/Info.plist")" = dinery ] ||
		{ echo "build-ios: the home-screen name is not dinery" >&2; exit 1; }
	[ "$("$plist" -c 'Print :UILaunchScreen:UIColorName' "$app/Info.plist")" = LaunchBackground ] ||
		{ echo "build-ios: the launch screen has no LaunchBackground colour" >&2; exit 1; }
	# Without it iOS (and WebKit, before asking) refuses the microphone: voice hears nothing.
	[ -n "$("$plist" -c 'Print :NSMicrophoneUsageDescription' "$app/Info.plist" 2>/dev/null)" ] ||
		{ echo "build-ios: Info.plist has no NSMicrophoneUsageDescription: voice cannot use the microphone" >&2; exit 1; }
	[ "$("$plist" -c 'Print :CFBundleURLTypes:0:CFBundleURLSchemes:0' "$app/Info.plist")" = dinery ] ||
		{ echo "build-ios: the app does not open dinery:// links (Add a device)" >&2; exit 1; }
	echo "build-ios: $app has its icon, the name dinery, the launch colour, the microphone text and dinery:// links"
}

if [ "$mode" != check ]; then
	if [ -z "${DINE_WEB_DIR:-}" ]; then
		DINE_WEB_DIR=$PWD/web/dist
		if [ ! -f "$DINE_WEB_DIR/index.html" ]; then
			command -v msb >/dev/null || { echo "build-ios: no built web app in web/dist." >&2; export_hint; exit 1; }
			scripts/build-web.sh
		fi
	fi
	DINE_WEB_DIR=$(cd "$DINE_WEB_DIR" && pwd)
	export DINE_WEB_DIR
	ios/check-web.sh "$DINE_WEB_DIR" || { export_hint; exit 1; }
fi
if [ -n "${DINE_WEB_CONFIG:-}" ]; then
	DINE_WEB_CONFIG=$(cd "$(dirname "$DINE_WEB_CONFIG")" && pwd)/$(basename "$DINE_WEB_CONFIG")
	export DINE_WEB_CONFIG
fi
out=$PWD/ios/build
build() { xcodebuild -project ios/Dine.xcodeproj -target Dine -configuration Debug SYMROOT="$out" "$@"; }

case $mode in
check)
	build -sdk iphonesimulator CODE_SIGNING_ALLOWED=NO build
	inspect "$out/Debug-iphonesimulator/Dine.app"
	;;
simulator)
	build -sdk iphonesimulator build
	app=$out/Debug-iphonesimulator/Dine.app
	sim=$(xcrun simctl list devices available -j | jq -r '[.devices[][] | select(.name | startswith("iPhone"))][0].udid')
	[ "$sim" != null ] || { echo "build-ios: no iPhone Simulator; add one in Xcode, Settings, Components" >&2; exit 1; }
	xcrun simctl boot "$sim" 2>/dev/null || true
	open -a Simulator
	xcrun simctl install "$sim" "$app"
	xcrun simctl launch "$sim" "$(defaults read "$app/Info" CFBundleIdentifier)"
	;;
device)
	: "${DINE_IOS_TEAM:?set DINE_IOS_TEAM to your team id (Xcode, Settings, Accounts)}"
	build -sdk iphoneos -allowProvisioningUpdates DEVELOPMENT_TEAM="$DINE_IOS_TEAM" \
		PRODUCT_BUNDLE_IDENTIFIER="${DINE_IOS_BUNDLE_ID:-io.github.aktech.dine.ios}" build
	devices=$(mktemp)
	trap 'rm -f "$devices"' EXIT
	xcrun devicectl list devices --json-output "$devices" >/dev/null
	phone=${DINE_IOS_DEVICE:-$(jq -r '[.result.devices[] | select(.hardwareProperties.platform == "iOS" and .connectionProperties.pairingState == "paired")][0].hardwareProperties.udid' "$devices")}
	[ "$phone" != null ] || { echo "build-ios: no paired iPhone; connect it by cable and tap Trust" >&2; exit 1; }
	xcrun devicectl device install app --device "$phone" "$out/Debug-iphoneos/Dine.app"
	echo "Installed. On the iPhone: Settings, General, VPN & Device Management, trust your Apple ID; then open dine."
	;;
esac
