#!/usr/bin/env bash
# Runner side of the deploy: packs the build once, sends it to every fleet
# host and the web server in parallel over ssh (each host's own log streams
# into this one), then checks that what runs and what is served are this
# build. Needs, from the environment:
#   DEPLOY_FLEET_HOSTS  user@host, space separated
#   DEPLOY_WEB_HOST     user@host of the web server
#   DEPLOY_WEB_URL      where the web app is served, e.g. https://dine.example.org
#   DEPLOY_ID           this build's id (the commit)
#   DEPLOY_RELEASE_DIR  dir holding dine and dine-guest (default target/release)
#   DEPLOY_DIST_DIR     the built web app (default web/dist)
#   DEPLOY_SSH          ssh command (default ssh)
#   DEPLOY_HOST_TIMEOUT seconds a host may take in all (default 240, under
#                       the CI job's 5 minutes, so a hung host is named)
set -euo pipefail
cd "$(dirname "$0")/.."
release=${DEPLOY_RELEASE_DIR:-target/release}
dist=${DEPLOY_DIST_DIR:-web/dist}
ssh_cmd=${DEPLOY_SSH:-ssh}
host_timeout=${DEPLOY_HOST_TIMEOUT:-240}
id=${DEPLOY_ID:?DEPLOY_ID}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sha() { sha256sum "$1" | cut -d' ' -f1; }

pack() { tar -C "$1" -czf "$2" --owner=0 --group=0 --mtime=@0 "${@:3}"; }
pack "$release" "$work/fleet.tar.gz" dine dine-guest
pack "$dist" "$work/web.tar.gz" .

# A connection that goes dead (the host or the path to it gone) is noticed
# by ssh's keepalives within a minute; a host that stays connected but
# never finishes is cut off at host_timeout. Either way the host is named.
send() { # kind target tarball -> receiver output, prefixed with the host
	local kind=$1 target=$2 tarball=$3 status
	if timeout -k 10 "$host_timeout" $ssh_cmd -o BatchMode=yes -o ConnectTimeout=15 \
		-o ServerAliveInterval=15 -o ServerAliveCountMax=4 \
		"$target" "$kind $id $(sha "$tarball")" <"$tarball" 2>&1 |
		sed -u "s|^|${target#*@}: |"; then
		return 0
	else
		status=${PIPESTATUS[0]}
	fi
	case $status in
	124 | 137) echo "${target#*@}: no answer in ${host_timeout}s; gave up on it" ;;
	255) echo "${target#*@}: the ssh connection failed or went dead" ;;
	esac
	return "$status"
}

pids=()
for h in $DEPLOY_FLEET_HOSTS; do
	send fleet "$h" "$work/fleet.tar.gz" >"$work/log.${h#*@}" & pids+=($!)
done
send web "$DEPLOY_WEB_HOST" "$work/web.tar.gz" >"$work/log.web" & pids+=($!)
status=0
for p in "${pids[@]}"; do wait "$p" || status=1; done
cat "$work"/log.*
[ $status = 0 ] || { echo "deploy: a host failed, see its log above" >&2; exit 1; }

want=$(sha "$release/dine")
for h in $DEPLOY_FLEET_HOSTS; do
	got=$(sed -n "s|^${h#*@}: dined-sha256 ||p" "$work/log.${h#*@}")
	[ "$got" = "$want" ] || { echo "deploy: ${h#*@}: dined runs $got, the build is $want" >&2; exit 1; }
	echo "${h#*@}: dined matches the build ($id)"
done
# index.html names the build's files by their content hashes: the served one is this build's or not.
curl -fsSL --retry 3 --retry-delay 1 -o "$work/served.html" "${DEPLOY_WEB_URL%/}/index.html"
[ "$(sha "$work/served.html")" = "$(sha "$dist/index.html")" ] ||
	{ echo "deploy: ${DEPLOY_WEB_URL%/}/index.html is not this build's index.html" >&2; exit 1; }
echo "web: served index.html matches the build ($id)"
