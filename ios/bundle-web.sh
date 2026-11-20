#!/bin/sh
# Xcode build phase: copies the built web app into the app bundle as web/,
# with config.json (the output of `dine web-config`) beside it.
#   DINE_WEB_DIR     the built web app, default ../web/dist
#   DINE_WEB_CONFIG  config.json to bundle; without it the app asks for none
#                    and shows its "no machine" screen
# Without a built web app (a compile check) it bundles a page that says so.
set -eu
src=${DINE_WEB_DIR:-$SRCROOT/../web/dist}
dest="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/web"
rm -rf "$dest"
mkdir -p "$dest"
if [ -f "$src/index.html" ]; then
	cp -R "$src/." "$dest/"
else
	echo "warning: $src has no built web app; bundling a placeholder (scripts/build-ios.sh)"
	printf '<!doctype html><meta name="viewport" content="width=device-width"><p>This build has no web app. Build it with scripts/build-ios.sh.</p>\n' > "$dest/index.html"
fi
if [ -n "${DINE_WEB_CONFIG:-}" ]; then
	cp "$DINE_WEB_CONFIG" "$dest/config.json"
fi
