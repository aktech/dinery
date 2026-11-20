#!/bin/sh
# A stand-in for `journalctl --user -u UNIT ...`: one line naming the unit,
# as the journal of a scope systemd started would.
unit=
while [ $# -gt 0 ]; do
	[ "$1" = -u ] && unit=$2
	shift
done
echo "systemd[1]: Started $unit - dine sandbox."
