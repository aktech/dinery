#!/usr/bin/env bash
# Finds where a logged sandbox's traffic stops (docs/notes/net-audit.md), on a
# machine with dine and msb installed, without touching dined or any of
# its sandboxes: one throwaway microVM from dine's base snapshot, made the
# way dined makes a logged one (msb's config naming a proxy, the audit's
# rules), with a separate `dine egress` of its own in a temporary
# directory. Each step prints ok or FAIL with what it saw.
#
#   scripts/net-audit-probe.sh            (run as the user dined runs as)
#
# It removes its VM and stops its proxy when it ends.
set -uo pipefail

dine=${DINE_BIN:-$(command -v dine)}
msb=${DINE_MSB:-msb}
base=${DINE_BASE:-dine-base:v10}
addr=127.77.255.254
name=dine-probe-$$
tmp=$(mktemp -d)
guest=${DINE_GUEST:-$(dirname "$(readlink -f "$dine")")/dine-guest}

say() { printf '%s\n' "$*"; }
ok() { say "ok    $*"; }
bad() { say "FAIL  $*"; }

cleanup() {
	"$msb" rm --force "$name" >/dev/null 2>&1 || true
	[ -n "${egress_pid:-}" ] && kill "$egress_pid" 2>/dev/null
	say "kept: $tmp (the probe proxy's log and audit records)"
}
trap cleanup EXIT

say "dine: $dine ($("$dine" --version 2>/dev/null || echo '?'))"
say "msb:  $("$msb" --version 2>/dev/null || echo '?')"
say "base: $base; guest binary: $guest"

# A proxy of its own, for one sandbox at $addr.
mkdir -p "$tmp/netaudit"
printf '{"sandboxes":[{"sandbox":"probe0000","owner":"owner","addr":"%s"}]}' "$addr" >"$tmp/netaudit/registry.json"
"$dine" egress --data "$tmp" </dev/null >"$tmp/egress.log" 2>&1 &
egress_pid=$!
sleep 1
if (exec 3<>"/dev/tcp/$addr/7454") 2>/dev/null; then ok "the probe proxy listens on $addr:7454"; else bad "the probe proxy does not listen on $addr:7454 (see $tmp/egress.log)"; exit 1; fi

# msb's config: its own (if any) plus the proxy, as dined writes it.
cfg=$tmp/msb.json
src=${MSB_CONFIG_PATH:-${MSB_HOME:-$HOME/.microsandbox}/config.json}
python3 - "$src" "$cfg" "$addr" <<'PY'
import json, sys
src, out, addr = sys.argv[1:]
try:
    c = json.load(open(src))
except Exception:
    c = {}
c.setdefault("sandbox_defaults", {})["outbound_proxy"] = {"protocol": "socks5", "address": f"{addr}:7454"}
json.dump(c, open(out, "w"))
PY
say "msb config: $(cat "$cfg")"

rules=(--net-default deny)
for r in deny@host deny@any:icmpv4 deny@any:icmpv6 deny@any:udp:53 deny@any:tcp:53 deny@any:tcp:853 allow@192.0.2.53:tcp:7453 allow@public; do
	rules+=(--net-rule "$r")
done
if MSB_CONFIG_PATH=$cfg "$msb" restore -q --name "$name" -c 1 -m 512M "${rules[@]}" "$base" >"$tmp/restore.log" 2>&1; then
	ok "msb restore with the audit's config and rules"
else
	bad "msb restore: $(cat "$tmp/restore.log")"
	exit 1
fi

if "$msb" inspect "$name" >"$tmp/inspect.txt" 2>&1 && grep -qi "$addr" "$tmp/inspect.txt"; then
	ok "msb holds the proxy for the sandbox: $(grep -i -m1 "$addr" "$tmp/inspect.txt")"
else
	bad "msb inspect does not name the proxy $addr: msb did not take sandbox_defaults.outbound_proxy (see $tmp/inspect.txt)"
fi

in_vm() { MSB_CONFIG_PATH=$cfg "$msb" exec "$name" -- sh -c "$1"; }

# Plain TCP out: through the proxy or not at all.
if in_vm 'curl -sS -m 10 -o /dev/null -w "%{http_code}" http://1.1.1.1/' >"$tmp/curl.txt" 2>&1; then
	ok "plain TCP from the VM: HTTP $(cat "$tmp/curl.txt")"
else
	bad "plain TCP from the VM: $(cat "$tmp/curl.txt")"
fi

# The DNS relay's own connection: TCP to 192.0.2.53:7453, answered by the proxy.
in_vm 'python3 - <<"PY"
import socket, struct
q = b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x06github\x03com\x00\x00\x01\x00\x01"
s = socket.create_connection(("192.0.2.53", 7453), timeout=10)
s.sendall(struct.pack("!H", len(q)) + q)
n = struct.unpack("!H", s.recv(2))[0]
a = s.recv(n)
print("answered", len(a), "bytes, rcode", a[3] & 15)
PY' >"$tmp/relay.txt" 2>&1
if grep -q '^answered' "$tmp/relay.txt"; then ok "DNS over TCP to the relay address: $(cat "$tmp/relay.txt")"; else bad "DNS over TCP to the relay address: $(tail -3 "$tmp/relay.txt")"; fi

# The guest's resolver: dine-guest dns on 127.0.0.53.
"$msb" cp "$guest" "$name:/usr/local/bin/dine-guest" >/dev/null 2>&1 && in_vm 'chmod 755 /usr/local/bin/dine-guest'
in_vm 'dine-guest dns </dev/null >/tmp/dns.log 2>&1 & sleep 1; printf "nameserver 127.0.0.53\n" >/etc/resolv.conf; getent hosts github.com; echo "relay log:"; cat /tmp/dns.log' >"$tmp/getent.txt" 2>&1
if grep -qE '^[0-9a-f.:]+ +github.com' "$tmp/getent.txt"; then ok "getent hosts github.com through dine-guest dns: $(head -1 "$tmp/getent.txt")"; else bad "getent hosts github.com through dine-guest dns: $(cat "$tmp/getent.txt")"; fi

if in_vm 'git ls-remote https://github.com/octocat/Hello-World HEAD' >"$tmp/git.txt" 2>&1; then ok "git ls-remote github.com: $(head -1 "$tmp/git.txt")"; else bad "git ls-remote github.com: $(tail -2 "$tmp/git.txt")"; fi

sleep 2
say "--- what the probe proxy logged ($tmp/netlog):"
cat "$tmp"/netlog/*.log 2>/dev/null | cut -d' ' -f2- | grep -v '"kind":"open","writer"' | head -40
say "--- its own log:"
cat "$tmp/egress.log"
