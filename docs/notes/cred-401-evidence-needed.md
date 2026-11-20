# Claude "401 Invalid bearer token" in one sandbox: evidence and what to collect

## What is known

- Anthropic answers `Invalid bearer token` only when the bearer value does
  not start with `sk-ant-oat01-` (checked with curl: the bare msb
  placeholder `$MSB_DINE_SECRET_...` gets it; a wrong `sk-ant-oat01-...`
  token gets `OAuth access token is invalid.`). So the failing requests
  left the sandbox with the placeholder: msb did not swap the token in.
- msb (v0.7.15) swaps a secret in only on a connection whose address its
  own DNS answer bound to the secret's host, until that answer's TTL runs
  out (`crates/network/lib/engine/secrets/handler.rs`, `secret_host_allowed`;
  `netstack/shared.rs`, `cache_resolved_hostname`). It decides once, when
  the connection opens (`SecretsHandler::new_inner`).
- api.anthropic.com's A record has a short TTL (seen 23 to 217 s through
  msb's resolver). Claude Code is a Bun binary; Bun keeps a lookup 30 s
  whatever its TTL (`src/bun.js/api/bun/dns.zig`,
  `getMaxDNSTimeToLiveSeconds`, `BUN_CONFIG_DNS_TIME_TO_LIVE_SECONDS`).
- Reproduced in a real dine sandbox with `scripts/msb-dns-binding-probe.py`:
  resolve, call `/v1/models` at that address: 200; wait past the TTL
  without a new lookup, call again: 401; look up again, call: 200.
- The 643d5437 to 65f548d3 rules swap is not a cause: 643d5437 is the
  fingerprint of no rules at all (the base snapshot), and agents start only
  after `msb modify --restart` applied the real ones. The checkpoint warning
  is the home-state tar failing, which changes nothing in msb.

Fix: every program dined runs in a sandbox gets
`BUN_CONFIG_DNS_TIME_TO_LIVE_SECONDS=0` (`sandbox::BUN_DNS_TTL`). Programs
launched before the deploy keep the old environment until their next start.

## To confirm on the sandbox still showing it (read-only, nothing restarted)

Run as the dine user on the worker machine:

1. `msb exec dine-<id> -- ss -tnpo state established '( dport = :443 )'`
   Expect a long-lived connection of the `claude` process to an
   api.anthropic.com address (160.79.104.x or 2607:6bc0::x).
2. `msb exec dine-<id> -- sh -c 'curl -s -o /dev/null -w "%{http_code}\n" https://api.anthropic.com/v1/models -H "Authorization: Bearer $CLAUDE_CODE_OAUTH_TOKEN" -H "anthropic-version: 2023-06-01" -H "anthropic-beta: oauth-2025-04-20"'`
   Expect 200: a new connection, after a fresh lookup, is swapped. This
   shows msb still holds the right rule and only the old connection is bad.
3. `msb exec dine-<id> -- cat /proc/$(pgrep -o claude)/environ | tr '\0' '\n' | grep -c BUN_CONFIG_DNS`
   Expect 0 (started before the fix).
