#!/usr/bin/env bash
# Registers the fleet's Entra app for Connect Azure, once: a multi-tenant
# app with no client secret, whose only credential is dine's certificate
# (the key stays on the control plane), then sets it on the fleet.
#
# Usage: scripts/azure-app.sh https://YOUR-DINE/connectors/callback [LABEL]
# Needs: the az CLI signed in to the directory that will own the app
# (az login), and dine on a machine of the fleet.
#
# The app asks for nothing in your own directory. Each person who connects
# an account consents, at sign-in, to let it act as them on Azure Resource
# Manager for that sign-in only; dine then gives the app's identity in
# their directory the one role they pick.
set -euo pipefail
redirect="${1:?usage: scripts/azure-app.sh https://YOUR-DINE/connectors/callback [LABEL]}"
label="${2:-dine}"
case "$redirect" in
https://*/connectors/callback) ;;
*) echo "the address must be https://.../connectors/callback" >&2; exit 2 ;;
esac

app=$(az ad app create --display-name "dine ($label)" \
	--sign-in-audience AzureADMultipleOrgs \
	--web-redirect-uris "$redirect" \
	--query appId --output tsv)
echo "made the Entra app $app"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
dine connect azure-app add "$app" --label "$label" --redirect-uri "$redirect" --cert-out "$dir/dine-azure.pem"
az ad app credential reset --id "$app" --cert "@$dir/dine-azure.pem" --append --output none
echo "Connect Azure is ready: Settings > Connectors > Azure, or dine connect azure"
