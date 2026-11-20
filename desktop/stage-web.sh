#!/bin/sh
# Copies the built web app into desktop/dist, the copy the desktop app
# bundles. Tauri's IPC is a fetch to ipc://localhost, which the page's policy
# has to allow; browsers never see this copy. Portable (GNU and BSD tools),
# for the Linux and the Mac build. Usage: desktop/stage-web.sh <web/dist>
set -eu
src=${1:?usage: desktop/stage-web.sh <built web app>}
[ -f "$src/index.html" ] || { echo "$src has no built web app: run scripts/build-web.sh first" >&2; exit 1; }
dest=$(cd "$(dirname "$0")" && pwd)/dist
rm -rf "$dest"
cp -R "$src" "$dest"
sed "s|connect-src 'self' https: wss:|connect-src 'self' ipc: http://ipc.localhost https: wss:|" "$dest/index.html" >"$dest/index.html.new"
mv "$dest/index.html.new" "$dest/index.html"
grep -q "connect-src 'self' ipc:" "$dest/index.html" || { echo "could not allow IPC in $dest/index.html" >&2; exit 1; }
