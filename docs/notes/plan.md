# dine v1 build plan

dine v1 lands as eight slices. Each slice ends in something a user can run, and each one is proven by an end-to-end test that boots real sandboxes. Slices land on `main` in order. [architecture.md](../architecture.md) explains the design.

## Dependency graph

```
0 scaffold ─▶ 1 agent in a terminal ─▶ 2 sign-in + app ──┬─▶ 3 previews
                                                          ├─▶ 4 live changes ─▶ 5 multi-project
                                                          ├─▶ 6 second machine
                                                          ├─▶ 7 web push
                                                          └─▶ 8 in-sandbox Chrome
```

Slices 3, 4, 6, 7 and 8 depend only on slice 2 and touch separate modules. Slice 5 builds on the policy code from slice 4.

## Rules for every slice

- Tests drive behavior. The failing test comes first.
- Each slice adds one end-to-end test in `tests/e2e/` that boots a real microsandbox VM. Browser tests run Playwright inside a sandbox, because the host has no browser libraries.
- Each slice adds its threat-model rows to [architecture.md](../architecture.md) before code.
- Each new or bumped dependency passes `scripts/vet-dep.py` and is pinned exactly.
- A slice is done when its unit, live and perf boxes are checked and the progress log (PROGRESS.md, now only in git history) shows it with a screenshot or transcript.

## Slice 0: scaffold

- [ ] Depends on: nothing.
- [ ] Files: `Cargo.toml`, `rust-toolchain.toml`, `crates/*`, `web/`, `scripts/`, `.github/workflows/ci.yml`, `LICENSE`, `README.md`.
- [ ] Change: a Rust workspace (`dine`, `dine-core`, `dine-proto`, `dine-guest`, `dine-web`), the web app skeleton, a build script that also builds wasm and the musl guest binary inside a sandbox, and CI.
- [ ] Result: `scripts/build.sh` produces `target/release/dine`, `dine-guest` and `web/dist`.
- [ ] Unit: `cargo test` and `npm test` run in CI.
- [ ] Live: `dine --version` prints the version.

## Slice 1: an agent in a persistent terminal

- [ ] Depends on: slice 0.
- [ ] Files: `crates/dine/src/{daemon,cli,sandbox,agents}`, `crates/dine-guest`, `crates/dine-core`.
- [ ] Change: dined with the msb backend, the Unix socket API, dine-guest PTY sessions, and `dine new`, `dine ls`, `dine attach`, `dine stop`, `dine rm`.
- [ ] Result: `dine new https://github.com/octocat/Hello-World --agent claude "explain this repo"` prints an agent id and attaches to its terminal. Detach with `Ctrl-]`. `dine attach <id>` shows the same screen with scrollback.
- [ ] Unit: harness command lines, workspace state machine, request authorization, terminal framing.
- [ ] Live: e2e boots a sandbox, runs `--agent "sh -c 'echo ready; cat'"`, attaches, types a line, sees it echoed, detaches, re-attaches and sees the scrollback. A second e2e restarts dined and re-attaches to the same running agent.
- [ ] Perf: `dine new` with a cached base image to first agent output, under 10 s. Baseline measured in this slice.

## Slice 2: sign in once, web app with every agent

- [ ] Depends on: slice 1.
- [ ] Files: `crates/dine/src/{net,fleet,signin,google}`, `crates/dine-web`, `web/src`.
- [ ] Change: the iroh endpoint, fleet log, Sign in with Google for the owner's account, `dine device add`, the wasm client, and the web app agent list with live status and an xterm.js terminal.
- [ ] Result: sign in to the app with Google (or run the `dine device add` it shows), see every agent with its status, tap one and type into its terminal.
- [ ] Unit: fleet log validation and merge, ID token checks, authorization per ALPN.
- [ ] Live: e2e signs a headless Chromium and a WebKit page in through the relay, lists agents, attaches, types, and sees output. A second e2e connects with a key that was never added and is refused.
- [ ] History: pairing links (`dine pair`) came first and were replaced by Google sign-in.
- [ ] Perf: app load to agent list on a warm cache, under 3 s through the relay.

## Slice 3: secure preview URLs

- [ ] Depends on: slice 2.
- [ ] Files: `crates/dine/src/previews`, `crates/dine-guest/src/ports.rs`, `web/src/preview`.
- [ ] Change: port discovery, `Tunnel`, `dine open`, the preview origin with grants and `Http` requests.
- [ ] Result: an agent runs `python3 -m http.server 8000`. The app shows `:8000`. Tap it and the page opens. `dine open <ws> 8000` opens it in the desktop browser.
- [ ] Unit: grant scope and expiry, port list parsing with hostile input.
- [ ] Live: e2e starts a server in a sandbox, opens it through `dine open` with curl and through the preview origin with Playwright. A request with an expired or wrong-port grant fails.

## Slice 4: change a running sandbox from outside

- [ ] Depends on: slice 2.
- [ ] Files: `crates/dine-core/src/policy.rs`, `crates/dine/src/{vault,sandbox}`, `web/src/settings`.
- [ ] Change: `dine cred`, `dine net`, `dine mount`, `dine port`, `dine set` and the matching app screen, the policy diff, and restart with resume.
- [ ] Result: `dine cred add github` then `dine cred grant <ws> github`. `git push` from the agent works and `env` in the sandbox shows only a placeholder. `dine net deny <ws> example.com` blocks it.
- [ ] Unit: policy diff classification for every field.
- [ ] Live: e2e checks that a placeholder reaches an allowed echo server as the real value and is blocked toward a disallowed host. The agent's terminal resumes after the restart. From inside the guest, no command can change the policy.

## Slice 5: multi-project workspaces

- [ ] Depends on: slice 4.
- [ ] Files: `crates/dine-core/src/workspace.rs`, `crates/dine/src/agents`, `web/src`.
- [ ] Change: `dine new <repo> <repo> ...`, `dine project add` and `dine project rm` on a running workspace, more agents per workspace.
- [ ] Result: two repos side by side in `/workspace`, one agent working across both, a third repo added while it runs.
- [ ] Live: e2e adds a project to a running workspace and the running agent sees it without a restart.

## Slice 6: a second machine joins

- [ ] Depends on: slice 2.
- [ ] Files: `crates/dine/src/fleet`, `web/src/machines`.
- [ ] Change: `dine invite`, `dine join`, machine-to-machine fleet sync, and the machine picker in the app.
- [ ] Result: run `dine invite` on machine A and `dine join <code>` on machine B. The app shows B's agents without signing in again.
- [ ] Live: e2e runs two dined instances with separate state directories, joins them, and a client added only on A lists agents on B. Revoking the client on A blocks it on B.

## Slice 7: Web Push

- [ ] Depends on: slice 2.
- [ ] Files: `crates/dine/src/push`, `web/src/sw.ts`.
- [ ] Change: VAPID keys shared in the fleet, subscription storage, RFC 8291 encryption, push on `NeedsInput` and `Exited`.
- [ ] Live: e2e subscribes a Chromium page, makes an agent need input, and receives the notification through the push service.

## Slice 8: in-sandbox Chrome

- [ ] Depends on: slice 3.
- [ ] Files: `crates/dine/src/browser`, `web/src/browser`.
- [ ] Change: headful Chromium in the sandbox, Playwright MCP wired to it, `Page.startScreencast` relayed to the app, input sent back over CDP.
- [ ] Live: e2e opens a page in the sandbox Chrome, sees frames in the app and clicks a button that changes the page.

# Phase 2

In order, each a vertical slice tested end to end and pushed when green.

## Slice 9: previews on phones

- [x] Change: the preview origin comes from `config.json` (`dine app --preview-origin`, or a file next to a static host). Without it the app no longer guesses. A LAN fallback: dined opens a listener on its private network address, a one-time token in the URL becomes an HttpOnly cookie, and every connection must carry it before bytes reach the sandbox port.
- [x] Live: the gate logic over in-memory streams (token exchange, single use, wrong cookie, oversized head, raw relay), the TCP path where the host allows loopback TCP, and the browser e2e with a configured origin.

## Slice 10: run anywhere

- [x] gVisor fallback for Linux without KVM ([architecture.md](../internals.md#linux-without-kvm-the-gvisor-backend)), tested in a microsandbox VM as the machine without KVM (`scripts/e2e-gvisor.sh`). Credentials, mounts and per-host network rules are refused there until dine has its own intercepting proxy.
- Skipped for now: macOS and Windows (Linux only), and a run on a real machine without KVM (none available).
- What a gVisor backend has to replace, because microsandbox provides it today: booting from a base snapshot and snapshotting a sandbox's disk for rebuilds; credential placeholders with TLS interception (gVisor has none, so dine would run its own intercepting proxy; this is the security-critical part); per-host network rules; `exec --stream` for terminals, tunnels and port polling; CPU and memory limits; host folder mounts.
- Shape: a `Backend` enum in `sandbox.rs` with msb and runsc implementations, chosen at startup by whether `/dev/kvm` is usable, and the same e2e suite run against both.

## Slice 11: one agent profile on every machine

- [x] The owner's git name and email, instruction files (CLAUDE.md, AGENTS.md), skills and memory, synced from a dine-managed profile into every sandbox.

## Slice 12: diffs and commits in the app

- [x] Per agent: changed files, diff, git log, push status.

## Slice 13: real-world checks

- [ ] Resume after a real host reboot, any-command agents (opencode, aider, gemini), and Claude status hooks with the stored claude credential.
- [ ] Blocked on the owner: a reboot of the host, a real claude token, and approval to install agent CLIs whose dependency checks were not clean (see PROGRESS.md in git history).

## Slice 14: native shells

- [x] Tauri 2 desktop on Linux: `desktop/`, a `.deb` and an AppImage from `scripts/build-desktop.sh`, driven end to end by `scripts/e2e-desktop.sh` ([desktop.md](../desktop.md)).
- [ ] macOS and Windows desktop, then iOS and Android.

## Open items

- Hosting for the phone app and the preview origin needs two HTTPS origins. GitHub Pages gives one. The second needs a domain or a second Pages site.
- Real Claude Code and Codex runs need the user's long-lived tokens. e2e tests use a scripted agent and check that the presets build the right command lines.
