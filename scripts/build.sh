#!/usr/bin/env bash
# Builds dine and the static dine-guest binary it copies into sandboxes.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --locked --release -p dine
cargo build --locked --release --target x86_64-unknown-linux-musl -p dine-guest
cp target/x86_64-unknown-linux-musl/release/dine-guest target/release/dine-guest
echo "built target/release/dine and target/release/dine-guest"
