#!/usr/bin/env bash
# Makes the release signing key for self-update (docs/deploy.md), once, or
# to rotate it. The private key goes straight into the repository's
# DINE_RELEASE_SIGNING_KEY Actions secret through a pipe: it is never
# written to disk or printed. The public key is added to
# crates/dine/release-key.pem, committed and pushed, so the next build
# trusts it. Needs gh signed in with admin rights on the repository.
#   scripts/release-key.sh
# Rotating: run it again. Keep the old public key in release-key.pem until
# every machine runs a build that trusts the new one, then remove it.
set -euo pipefail

cd "$(dirname "$0")/.."
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
pub=$(mktemp)
trap 'rm -f "$pub"' EXIT
# ec_param_enc:named_curve: macOS's LibreSSL otherwise writes the curve's parameters out in full,
# which dine's key parser (the p256 crate) rejects, and every build would trust no key.
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -pkeyopt ec_param_enc:named_curve 2>/dev/null |
	tee >(openssl pkey -pubout >"$pub") |
	gh secret set DINE_RELEASE_SIGNING_KEY --repo "$repo"
# Wait for the public half from the process substitution.
for _ in $(seq 50); do grep -q 'END PUBLIC KEY' "$pub" && break; sleep 0.1; done
grep -q 'END PUBLIC KEY' "$pub" || { echo "release-key: no public key was made" >&2; exit 1; }
openssl pkey -pubin -in "$pub" -text -noout 2>/dev/null | grep -q 'ASN1 OID: prime256v1' ||
	{ echo "release-key: the key does not name its curve (P-256); dine could not read it" >&2; exit 1; }
cat "$pub" >>crates/dine/release-key.pem
git add crates/dine/release-key.pem
git commit -q -m "feat: builds trust the release signing key for self-update"
git pull -q --rebase
git push -q
echo "DINE_RELEASE_SIGNING_KEY is set on $repo and its public key is pushed:"
cat "$pub"
