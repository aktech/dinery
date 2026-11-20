#!/bin/sh
# A stand-in for `systemd-run --user --scope ... -- CMD...`: logs the
# command to $FAKE_MSB/events as "scope CMD..." and runs it in place, as
# systemd-run does for a scope.
while [ $# -gt 0 ] && [ "$1" != -- ]; do shift; done
shift
[ -n "${FAKE_MSB:-}" ] && [ "$1" != true ] && echo "scope $*" >>"$FAKE_MSB/events"
exec "$@"
