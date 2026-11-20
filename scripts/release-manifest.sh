#!/usr/bin/env bash
# Prints the signed description of one build, `dine-update.json`, that
# dined's self-update and scripts/web-pull.sh verify (docs/deploy.md):
#   {"manifest": "<JSON>", "signature": "<base64 DER ECDSA P-256 SHA-256 of manifest>"}
# The manifest names the build (channel, commit, serial: main's commit
# count, version) and the SHA-256 and size of its two tarballs.
#   DINE_RELEASE_SIGNING_KEY=<PEM> release-manifest.sh <edge|stable> <commit> <serial> <version> <dine.tar.gz> <web.tar.gz>
# The key is read from the environment only and never printed.
set -euo pipefail

[ $# = 6 ] || { echo "usage: release-manifest.sh <edge|stable> <commit> <serial> <version> <dine.tar.gz> <web.tar.gz>" >&2; exit 2; }
channel=$1 commit=$2 serial=$3 version=$4 dine=$5 web=$6
[[ $channel =~ ^(edge|stable)$ && $commit =~ ^[0-9a-f]{40}$ && $serial =~ ^[0-9]{1,12}$ && $version =~ ^[0-9A-Za-z.+-]{1,40}$ ]] ||
	{ echo "release-manifest: bad channel, commit, serial or version" >&2; exit 2; }
: "${DINE_RELEASE_SIGNING_KEY:?release-manifest: DINE_RELEASE_SIGNING_KEY is not set}"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077 && printf '%s\n' "$DINE_RELEASE_SIGNING_KEY" >"$work/key.pem")

asset() {
	local name
	name=$(basename "$1")
	[[ $name =~ ^[0-9A-Za-z._-]{1,100}$ ]] || { echo "release-manifest: bad file name $name" >&2; exit 2; }
	printf '{"name":"%s","sha256":"%s","size":%s}' "$name" "$(sha256sum "$1" | cut -d' ' -f1)" "$(stat -c %s "$1")"
}
manifest=$(printf '{"format":1,"channel":"%s","commit":"%s","serial":%s,"version":"%s","dine":%s,"web":%s}' \
	"$channel" "$commit" "$serial" "$version" "$(asset "$dine")" "$(asset "$web")")
printf '%s' "$manifest" >"$work/manifest"
sig=$(openssl dgst -sha256 -sign "$work/key.pem" "$work/manifest" | base64 -w0)
# Every value above is checked to hold no quote or backslash.
printf '{"manifest":"%s","signature":"%s"}\n' "${manifest//\"/\\\"}" "$sig"
