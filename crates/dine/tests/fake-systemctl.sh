#!/bin/sh
# A stand-in for `systemctl --user <start|stop|restart|reset-failed> dined.service`, for
# the self-update tests: dined runs from $HOME/.local/bin/dine as it does
# under install.sh's unit, its pid in $DINE_HOME/dined.pid. A stop sends
# SIGTERM and waits for dined to exit, as systemd does.
[ "$1" = --user ] && shift
stop() {
	pid=$(cat "$DINE_HOME/dined.pid" 2>/dev/null || true)
	if [ -n "$pid" ]; then
		kill -TERM "$pid" 2>/dev/null || true
		while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
	fi
	rm -f "$DINE_HOME/dined.pid" "$DINE_HOME/dined.sock"
}
start() {
	"$HOME/.local/bin/dine" daemon >>"$DINE_HOME/dined.log" 2>&1 </dev/null &
	echo $! >"$DINE_HOME/dined.pid"
}
case "$1" in
stop) stop ;;
start) start ;;
restart) stop; start ;;
reset-failed) ;;
*) echo "fake systemctl: $*" >&2; exit 1 ;;
esac
