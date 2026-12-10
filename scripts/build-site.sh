#!/usr/bin/env bash
# Puts the built web app (web/dist, from scripts/build-web.sh) under site/app,
# where the landing page runs it in demo mode (app/?demo=agents). The app
# finds its own folder at run time; its page names its files from the site's
# root, so they are made relative here. The demo agent's model worker and
# its runtime (web/dist-llm) go beside the app's own assets.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -f web/dist/index.html ] || { echo "build-site: web/dist is missing; run scripts/build-web.sh first" >&2; exit 1; }
[ -d web/dist-llm/assets ] || { echo "build-site: web/dist-llm is missing; run scripts/build-web.sh first" >&2; exit 1; }
rm -rf site/app
cp -R web/dist site/app
# The demo agent's model and its runtime: only the site's demo loads them, so web/dist (embedded in dine) has none.
cp -R web/dist-llm/assets/. site/app/assets/
sed -E -i.bak 's#(src|href)="/#\1="#g' site/app/index.html
rm site/app/index.html.bak
if grep -Eq '(src|href)="/' site/app/index.html; then
	echo "build-site: site/app/index.html still names a file from the root" >&2
	exit 1
fi
echo "built site/app"
