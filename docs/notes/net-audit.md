# Network audit log

Every outbound call a sandbox makes is recorded on the machine that runs it: where it went, when, how much, and with which credential, never what it carried. The owner sees every sandbox's calls; a person sees their own sandboxes'.

Status: off by default (`DINE_NET_AUDIT=1` turns it on). Turned on by default on 2026-11-29, it left every new sandbox on the fleet unable to resolve a name, so `dine new` failed at its clone; it was turned off again and stays off until a real microVM run (the e2e-fresh `net_audit` step) passes. Should DNS through the proxy fail in a new sandbox, dined turns the audit off on that machine until it restarts and makes the sandbox again without it, and the deploy gate makes a sandbox that clones from github.com before keeping a build.

## Where a sandbox's traffic leaves

A microVM sandbox has no network device of its own on the host. Its packets reach microsandbox's user-space network stack inside the host `msb` process of that VM, which opens host sockets for it:

| Path | What carries it | Logged at |
|---|---|---|
| TCP (any port), including HTTPS whose credential placeholders msb swaps | msb's TCP relay or TLS proxy, dialing through the SOCKS5 proxy msb's config names for the sandbox | the egress proxy |
| UDP other than DNS | msb's UDP relay, through the same proxy (UDP ASSOCIATE) | the egress proxy |
| DNS | `dine-guest dns` in the guest (the guest's resolver, 127.0.0.53) asks over TCP at 192.0.2.53:7453, an address no network routes; msb carries it through the proxy like any connection, and the proxy answers it | the egress proxy |
| DNS to the gateway (msb's own resolver), and to any other resolver (UDP/TCP 53, DoT 853) | msb's forwarder, straight to the host's resolvers | closed: not allowed by rule. msb takes in every DNS query whatever resolver it names, and answers one the rules deny itself, with NXDOMAIN and no records: nothing leaves, and the guest sees a name that does not exist (the e2e-fresh `net_audit` step checks this) |
| ICMP echo (ping) | msb's ICMP relay, straight out | closed: denied by rule |
| Connections to the host or its gateway address | msb, straight to the host's loopback | closed: denied by rule (`deny@host`) |
| Cloud, cluster, database, Azure/Graph/Cloudflare and cookie services | the services pipe (`msb exec --stream`) to dined's own proxies, which dial out | dined: each request as an `http` record (`via` the service, the credential by name) or a `blocked` one with the guard's or proxy's reason |
| SSH logins with a granted key (dined runs `ssh` for the sandbox) | dined | dined: an `http` record (`SSH`, the host and port, the key by name, duration) and each refused signature as `blocked` |
| A Chrome profile's sites (the cookie proxy) | dined | dined: each request (`via` `cookies`), never a cookie value |
| dine-guest's requests to dined (notify, artifacts, calls) | the services pipe; dined acts on them | not sandbox egress |

msb 0.7.15 takes no proxy or nameserver flags when it restores a sandbox from the base snapshot (`msb restore`), and nothing changes them later. It does read a default outbound proxy from its config file (`sandbox_defaults.outbound_proxy`, from `MSB_CONFIG_PATH`) when it creates one, so dined writes one config per sandbox (`netaudit/msb/<id>.json`: msb's own settings plus the sandbox's proxy) and sets `MSB_CONFIG_PATH` on every msb call for that sandbox. msb's DNS forwarder always asks the host's resolvers directly, so the sandbox's DNS goes the way above instead, and msb's own resolver is not allowed (`allow@dns` is left out). msb matches host-name rules only against what its own resolver answered, so with the audit its name rules are left out and the proxy keeps to them instead (`egress::Entry::allow`/`deny`, from the sandbox's network settings, its credentials' hosts and the LAN and minting hosts it is not given): a DNS question for a name it may not reach gets NXDOMAIN, and a connection whose name (TLS SNI, HTTP Host, else the name the sandbox looked up for its address) it may not reach gets nothing through; each is logged as `blocked`. msb keeps its IP rules (private ranges, LAN addresses) and its deny rules.

The closing rules come first (`policy::audit_rules`); `crates/dine/tests/policy.rs` checks they are there, before any allow, for every network setting.

gVisor machines (no KVM) give each sandbox a veth and NAT on the host. With the audit on, the firewall forwards nothing a sandbox sends (`gvisor::firewall_rules`): its TCP is redirected to the egress proxy on the host end of its link (port 7455; the proxy reads each connection's real destination from the redirect), its DNS (UDP and TCP 53) to the proxy's resolver there (port 7453), and the rest (other UDP, ping) is dropped. Redirected packets reach the host instead of being forwarded, so the proxy refuses the private ranges the firewall would have dropped (`egress::refused_for_gvisor`), and logs each refusal. The address of the link is the sandbox's name at the proxy, written to the registry at each boot.

## The egress proxy

`dine egress` is its own process. dined starts it and it outlives dined's restarts, as the VMs do, so a deploy cuts no connection. A new build's proxy binds every address alongside the old one (`SO_REUSEPORT`), then tells the old one to leave; the old one stops taking connections and exits when its last one ends.

Each sandbox has its own address in `127.77.0.0/16` (`Workspace::net_addr`, kept for its life because msb fixes it at boot). The address a connection arrives on is what names the sandbox; nothing the sandbox sends can change it. dined writes the addresses, sandboxes and owners to `netaudit/registry.json`; the proxy follows it.

**HTTPS with a credential.** For a host msb swaps a credential in for, msb has already ended the sandbox's TLS and opens its own to the host, through the proxy. dined makes the proxy a CA once (kept sealed, `netaudit/keys`, handed to the proxy on its stdin) and gives msb `SSL_CERT_FILE` naming the host's roots plus that CA (`netaudit/roots.pem`), so the proxy can end msb's TLS, check the host's real certificate itself, and read each request: method, path (query values replaced), status, bytes, and the credential it carried, by name. The registry names each credential by an HMAC of its value under the proxy's key, never the value; the proxy tags each header value (and Bearer, token and Basic forms) to find it. `egress::tests::https_with_a_swapped_credential_is_read_and_no_secret_reaches_the_log` sends the real value in a header and a planted secret in the query, a cookie, another header and the body, and searches every byte of the log for both. Without the host's roots dined gives msb no `SSL_CERT_FILE` and the proxy reads no HTTPS. Other HTTPS (no credential, or a sandbox with none) is relayed unread: the proxy logs its SNI and sizes.

Nothing waits on the log: the proxy reads the first bytes of each connection for its name (TLS SNI, HTTP Host) while it relays them.

## What a record holds

`dine_proto::netaudit::Record`: time, sandbox, owner, and one of

- `conn`: a TCP connection or UDP flow, at open and at close: destination IP and port, host name and where it came from (SNI, HTTP Host, the sandbox's own DNS answer), what it spoke, bytes up and down, duration, error.
- `http`: one request dine read (later slice): method, path with every query value replaced, status, bytes, duration, the name of the credential dine put in.
- `dns`: question, type, answer code, answers.
- `blocked`: what dine refused, and why.
- `loss`: records the writer could not keep.

Never: header values, bodies, cookies, query values, tokens, credential values. `egress::tests::a_planted_secret_never_reaches_the_log` sends a token in a query, headers, a cookie and a body and searches every byte of the log for it.

## Storage

`netlog/` in dined's data directory, which deploys keep. One hash chain per writer (each proxy process, dined), in hourly files of at most 64 MiB: `<hash> <json>` per line, the hash being SHA-256 of the JSON, which holds the previous line's hash. A writer's first record names the last hash of every other chain, so a removed chain shows. With the proxy's key (handed over by dined, kept sealed) the hashes are HMAC-SHA256, so a line cannot be made again by someone who can write the files but does not hold the key; `dine audit verify` checks them with it, and a line without the key is a fault. Retention (90 days by default) removes whole files and records each one's last hash. Records wait in a bounded queue for one writing thread: a full queue or a refusing disk counts the records lost and writes the count as a `loss` record as soon as it can. Written lines reach the kernel at once and the disk within a second.

## Reading it

```
dine audit net [--sandbox WS] [--user EMAIL] [--host HOST] [--cred NAME]
               [--since 2h|TIME] [--until TIME] [--blocked] [--kind conn|http|dns|blocked|loss]
               [--limit N] [--summary] [--fleet] [--json]
dine audit verify
```

`--summary` counts per hour, sandbox and host (requests, connections, DNS questions, refusals, bytes, credentials), over every record in range: which sandbox used the GitHub API this hour is `dine audit net --summary --host api.github.com --since 1h --fleet`. `--fleet` asks every machine (each answers for what the asker may see; one that does not answer is named). The API is `net_audit` and `net_verify` ([api.md](../api.md)). A signed-in person gets their own sandboxes' records only, whatever they filter on; the owner at the machine and the fleet's devices get all.

## Gaps
- The newest lines of a chain, or its newest file, can be cut off by someone who can write dined's data directory, and a restart then starts a new chain from what is left: nothing outside the machine holds the chains' heads yet. Up to the queue's worth of records still waiting to be written is lost uncounted if the process is killed (records are written within milliseconds; synced to the disk within a second).

- gVisor sandboxes: the redirect is built and its rules are unit-tested, but it has not run on a gVisor machine yet (it needs root and iptables, which no test here has).
- msb's own refusals of a destination its rules deny (ping, DNS to another resolver, a denied host) are not logged: msb writes them only at debug level. Its secret-policy refusals are.
- The base image build (dine's own install script, no agent) is not logged.
