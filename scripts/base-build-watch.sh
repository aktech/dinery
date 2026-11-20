#!/usr/bin/env bash
# For CI logs: while dined builds the sandbox base image (minutes, with one
# line of output), prints every 10 s what the base recipe is running in the
# builder VM, so the log shows where the time goes. Ends once the builder
# has come and gone, or after 15 minutes. Run it in the background before
# the install; it only reads (msb inspect, and ps in the builder).
m=$HOME/.local/bin/msb seen=
for _ in $(seq 1 90); do
	sleep 10
	[ -x "$m" ] || continue
	if "$m" inspect dine-base-builder >/dev/null 2>&1; then
		seen=1
		now=$("$m" exec dine-base-builder -- sh -c 'ps -eo etimes=,args= --sort=start_time | grep -v -e "ps -eo" -e "sh -c ps" | tail -2' 2>/dev/null | tr '\n' ';' | cut -c1-240)
		echo "base build: ${now:-(builder not answering yet)}"
	elif [ -n "$seen" ]; then
		echo "base build: builder gone"
		exit 0
	fi
done
