#!/bin/sh
# Runs a command until the job's deadline (JOB_DEADLINE, seconds since the
# epoch), then stops it cleanly and fails. A build job's cache is saved by
# the step after this one, so a build cut short still keeps what it
# finished for the next run, instead of the whole job being killed at its
# timeout mid-write (which left a half-written target/ that tar refused to
# save). Without JOB_DEADLINE the command just runs.
# Usage: scripts/ci/in-time.sh <command> [args...]
set -eu
[ -n "${JOB_DEADLINE:-}" ] || exec "$@"
left=$((JOB_DEADLINE - $(date +%s)))
[ "$left" -gt 0 ] || { echo "in-time: no time left before the job's deadline" >&2; exit 124; }
status=0
timeout --signal=INT --kill-after=5 "$left" "$@" || status=$?
if [ "$status" = 124 ]; then
  echo "::error::Stopped at the job's deadline after ${left} s; what was built is saved to the cache for the next run" >&2
fi
exit "$status"
