#!/usr/bin/env bash
# Builds a release: dist/dine-<version>-x86_64-linux.tar.gz, SHA256SUMS,
# and install.sh with the version and checksum written in.
#   --prebuilt   package target/release/dine and dine-guest as they are
#                (CI builds them, and the web app, itself)
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "${1:-}" != --prebuilt ]; then
	scripts/build-web.sh >/dev/null
	scripts/build.sh >/dev/null
fi
rm -rf dist && mkdir -p dist/stage
cp target/release/dine target/release/dine-guest dist/stage/
tarball="dine-$version-x86_64-linux.tar.gz"
tar -C dist/stage -czf "dist/$tarball" --owner=0 --group=0 --mtime=@0 dine dine-guest
rm -rf dist/stage
sum=$(sha256sum "dist/$tarball" | cut -d' ' -f1)
# No macOS build here: the installer says so on a Mac (the macos workflow
# makes an installer that has one).
sed -e "s/@VERSION@/$version/g" -e "s/@DINE_SHA256@/$sum/" -e "s/@DINE_MACOS_SHA256@//" scripts/install.sh.in >dist/install.sh
chmod +x dist/install.sh
(cd dist && sha256sum "$tarball" install.sh >SHA256SUMS)
echo "dist/ ready for v$version"
cat dist/SHA256SUMS
