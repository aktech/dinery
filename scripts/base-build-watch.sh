#!/usr/bin/env bash
# For CI logs: while dined builds the sandbox base image (minutes, with one
# line of output), prints every 10 s the msb commands dined is running for
# it (pull, create, exec of the recipe, stop, snapshot) and how long each
# has run, so the log shows where the time goes. Only reads this
# machine's process list: an `msb exec` into the builder to look inside
# started it again while dined was stopping it, and the build failed.
# Ends 30 s after the last builder command, or after 15 minutes.
seen= quiet=0
for _ in $(seq 1 90); do
	sleep 10
	# The names come in through the environment: quickstart-check.sh fails
	# on any process whose command line names dine.
	now=$(ps -u "$(id -u)" -o etimes=,args= | WHAT='dine-base-builder|dine-base:|node:22' awk '$2 ~ /(^|\/)msb$/ && $0 ~ ENVIRON["WHAT"] { $1 = $1 "s"; print }' | cut -c1-200)
	if [ -n "$now" ]; then
		seen=1 quiet=0
		printf 'base build: %s\n' "$now"
	elif [ -n "$seen" ]; then
		quiet=$((quiet + 1))
		[ "$quiet" -lt 3 ] || { echo "base build: no builder command for 30 s"; exit 0; }
	fi
done
