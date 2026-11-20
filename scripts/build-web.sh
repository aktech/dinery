#!/usr/bin/env bash
# Builds the web app: the dine-web wasm client inside a builder sandbox
# (ring needs clang for wasm, and nothing gets installed on the host),
# then the TypeScript bundle with esbuild.
set -euo pipefail
cd "$(dirname "$0")/.."
repo="$PWD"
. scripts/sandbox.sh
builder=$(sandbox_name dine-wasm-builder)
image="rust:1.100.0-bookworm@sha256:198cd28b4ba92b20fe849d5d8b119ace1bd28423d9e82e9c4de5ee1300d453a0"

state=$(sandbox_state "$builder" "$repo")
if [ "$state" = missing ]; then
	msb create -q --name "$builder" -m 1536M -c 2 --root-disk 12G -v "$repo:/src" -w /src "$image"
elif [ "$state" != Running ]; then
	msb start -q "$builder"
fi
# A setup cut short (full disk, reboot) leaves a builder without its tools, so check every time.
msb exec "$builder" -- bash -c 'set -e
	command -v clang >/dev/null || { apt-get update -qq && apt-get install -y -qq clang >/dev/null; }
	rustup target list --installed | grep -qx wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown
	[ "$(wasm-bindgen --version 2>/dev/null)" = "wasm-bindgen 0.2.130" ] || cargo install -j2 --locked --force wasm-bindgen-cli --version 0.2.130'
msb exec "$builder" -- bash -c 'set -e
	export CARGO_TARGET_DIR=/root/target
	cargo build -j2 --locked --release -p dine-web --target wasm32-unknown-unknown
	rm -rf /src/web/pkg
	wasm-bindgen --target web --out-dir /src/web/pkg /root/target/wasm32-unknown-unknown/release/dine_web.wasm'
msb stop -q "$builder"

cd web
npm ci --ignore-scripts --no-audit --no-fund
npm run build
# Files written in the builder sandbox come back owner-only; a static host
# serving dist as another user must be able to read them.
chmod -R a+rX dist
echo "built web/dist"
