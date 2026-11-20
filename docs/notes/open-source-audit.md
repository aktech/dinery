# Open-source audit of the git history

## Summary

**Decision: the owner squashes the history before publishing.** Every finding below that exists only in history (old file versions, deleted images, the earlier versions of the owner-check files) is gone once the repository is published as a single squashed commit of the current tree. The tables stay as the record of what that squash removes.

Checked: every commit reachable from any ref (`git log --all`: 231 commits, 3,556 unique file versions, 600 image versions), every commit message, files deleted over time, and every image ever committed. The only ref on the remote is `main`; the rest (`refs/dine/checkpoints/*`, `worktree-agent-*` branches) exist only locally and were scanned too.

Tools: gitleaks 8.30.1 (linux_x64 release asset, SHA-256 matched the release's checksums file and the pin in `.github/workflows/ci.yml`; release published 2026-03-21), run over `--log-opts="--all"` once with `.gitleaks.toml` and once with the default rules and no ignore file. Identifier search: regular expressions over every unique blob (names and handles, emails, domains, private and public IPs, machine names, home paths, employer and project names, cloud account ids, GUIDs, GitHub repos, phone numbers, Slack and Telegram ids).

Counts: gitleaks with the repo config 2 findings, default config 24; all are made-up test or demo values or published test vectors. No real credential was found. No private email address (all commits are authored with a GitHub noreply address), no LAN or tailnet address of a real machine, no cloud account id, no phone number outside reserved ranges.

Bottom line: no secret forces a rewrite. A squash (or a history rewrite) is needed before publishing only to remove personal identifiers that deleting files from the current tree cannot remove:

1. `scripts/owner-check.py`, `scripts/owner-check.allow` and `scripts/owner_check_test.py` (added in 77ec8f3) listed the owner's personal domains, a hostname under one of them, the owner's surname-style handle, an employer name, a company name and the owner's GitHub organisation. **Fixed in the tree:** the check is now a generic tool that reads the forbidden patterns from a file outside the repository (`DINE_PRIVATE_PATTERNS`, default `~/.config/dine/private-patterns`; in CI the optional `DINE_PRIVATE_PATTERNS` secret), and its tests use made-up patterns only. The earlier versions stay readable in history until the squash.
2. Older commits name the owner's two real machines and a macOS home directory path with Claude Code scratchpad paths (removed from the tree in c327e06 and 4bc6562, still in history).

Everything else found is low risk (public project names, a hosting provider, the owner's public GitHub handle).

## Secrets (gitleaks)

| Commit | File | What it flagged (redacted) | Still in tree? | Suggested action |
|---|---|---|---|---|
| 667f10e, 5dac76e | `web/src/demo.ts` | `generic-api-key`: a 64-hex-digit device pairing key in demo data; made-up (sequential pattern) | yes | None, or add the value to `.gitleaks.toml` so CI with full-history scans stays quiet |
| ad45d54 | `web/src/demo.ts` | `deviceKey` demo value; already in the `.gitleaks.toml` allowlist | yes | None |
| ad45d54, daa1dcb, b8b7477, b54969b | `crates/dine/tests/common/ws.rs`, `lan_open.rs`, `lan_proxy.rs`, `preview_host.rs`, `preview_fleet.rs`, `web/src/browser/ws.test.ts` | `Sec-WebSocket-Key`: the RFC 6455 sample key | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/e2e_push.rs` | RFC 8291 example push auth secret | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/aws_proxy.rs` | AWS SigV4 test-suite session token | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/notify_email.rs` | `github-pat`: a made-up `ghp_` token used to test scrubbing | yes | None (allowlisted) |
| ad45d54, d9648d6 | `crates/dine/tests/policy.rs`, `restart_invariants.rs` | Google access tokens of the form `ya29.minted-...` (made up) | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/notify_daemon.rs` | a made-up password | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/work_pack.rs` (5 lines) | made-up API key, token, refresh token, Azure account key and bearer token fed to the masking tests | yes | None (allowlisted) |
| ad45d54 | `crates/dine/tests/fixtures/github-app-test-key.pem` | an RSA private key; listed in `.gitleaksignore` as made for tests | yes | Confirm it was never registered with a real GitHub App |

## Identifiers in file contents

| Commit | File | What leaks (redacted) | Still in tree? | Suggested action |
|---|---|---|---|---|
| 77ec8f32543cebfd7245abfa288220bb5a89e809 and later | `scripts/owner-check.py` | regexes naming two personal domains, the owner's surname-style handle, an employer, a company name, the owner's GitHub organisation, a home machine name, a deploy tool | no (patterns now outside the repository) | Squash to drop it from history, or keep such a check outside the public repo |
| 77ec8f3 and later | `scripts/owner_check_test.py` | the full hostname of the owner's live app under a personal domain, a real machine name | yes | Same as above |
| 77ec8f3 and later | `scripts/owner-check.allow` | the same names as allowlist entries | no | Squash |
| ad45d54 to c327e06 | `docs/macos.md`, `scripts/macos-verify.sh`, `PROGRESS.md` | the owner's two real machine names (a city and a generic noun), as fleet members | no (replaced in c327e06) | History only: squash or rewrite if the names are private |
| e383961 to 4bc6562 | `.impeccable/mocks/hero/BRIEF.md`, `chassis/BRIEF.md`, `stack/BRIEF.md`, `v6/BRIEF.md` | a macOS home directory path (`/Users/<owner's handle>/dev/dine`), Claude Code scratchpad paths with a session id, and a rule naming the two real machines | no (replaced in 4bc6562) | History only: squash or rewrite |
| e383961 to 4bc6562 | `.impeccable/mocks/decision/map.html`, about 290 mock files | the two real machine names as labels in mock-ups | no | History only |
| 4a9ab7f to 690eedd | `site/index.html` | one real machine name as a map label | no | History only |
| current | `crates/dine/tests/preview_host.rs` | variables and a comment named after the two real machines (lowercase) | no (machine-a, machine-b) | Squash |
| ad45d54 to c327e06 | `PROGRESS.md`, `SPEC.md`, `docs/architecture.md`, `scripts/install.sh.in` | a named cloud hosting provider as where the owner runs dine | no | Low; history only |
| current | `crates/dine/tests/gvisor.rs` | that provider's public DNS resolver addresses as a test fixture | no (192.0.2.x) | Squash |
| ad45d54 and later | `web/src/styles.css`, `web/src/fold.tsx`, `web/src/ui.tsx` | design taken from a repo of the owner's employer's open-source org (public; since renamed) | yes | Low; keep the credit or reword |
| ad45d54 and later | `crates/dine/tests/common/fake.rs`, `chaos.rs`, `update/gate.rs` and others | a test fixture named after that public project | yes | Low |
| ad45d54 and later | `PROGRESS.md`, `web/src/cred-*.test.ts`, `connectors-view.test.ts` | a private project's name used as the sample token provider; all hosts are `example.com` | no (a neutral "Wiki" service) | Squash |
| before the move to GitHub-hosted runners | `.cirun.yml`, `.github/workflows/*.yml` | the public cirun brand for CI runners; no internal component names | yes | None; `.cirun.yml` is removed and the workflows name GitHub-hosted runners |
| current | bundle id `io.github.<owner>.dine`, `github.com/<owner>/dine` | the owner's public GitHub handle, as the project's namespace | yes | None |

No hits for: personal or work email addresses, addresses in the owner's home LAN range, tailnet (100.64/10) addresses of real machines, AWS account numbers, GCP project ids, Azure tenant or subscription ids, Slack or Telegram ids, real phone numbers (all are UK drama, 555 or Twilio test numbers). The private addresses present are documentation examples (192.168.1.x, 10.0.0.x) or sandbox-internal addresses (172.16.0.x, 198.18.x).

## Commit messages

| Commit | Message | What leaks | Still in tree? | Suggested action |
|---|---|---|---|---|
| all 225 on `main` | author and committer | the owner's real name with a GitHub noreply address | n/a | None if the name is meant to be public |

No commit message names a machine, domain, address, employer, customer or person. Messages mention "the owner's Mac" and Mac hardware generically.

## Files that exist only in history

| Commit removed | File | What it held | Suggested action |
|---|---|---|---|
| 690eedd | `site/assets/img/{agents,host,phone,terminal}-dark.webp` | demo screenshots; identical copies are still in `docs/images/` | None |
| 5dac76e | `web/src/pair-prompt.tsx`, `web/src/pair-prompt.css` | UI code (device pairing prompt) | None |

Local-only refs also hold `docs/quickstart.md`, `.github/workflows/quickstart.yml`, `scripts/e2e-phone-terminal.sh`, `web/tests/phone-terminal.mjs` and three `propose-local-*.json` fixtures (in `worktree-agent-*` branches and checkpoints, not on the remote), plus gitlinks to `.claude/worktrees/*` in the `refs/dine/checkpoints/*` commits. None of these is pushed; do not push those refs.

No certificate, `.env` file or note was ever deleted. `crates/dine/release-key.pem` holds public keys and `crates/dine/src/rds-global-bundle.pem` the public AWS RDS CA bundle.

## Images

Every image version ever committed (600, all on `main`) is identical to a file in the current tree, so history holds no screenshot the tree does not. Opened and checked: `docs/images/agents-dark.webp`, `docs/images/terminal-dark.webp`, `.impeccable/review/desktop.png`, `.impeccable/review/.png`, `.impeccable/review/c1.png`, `.impeccable/mocks/decision/phone.png`. They show demo data (repos `acme/*` and `octocat/Hello-World`, an "A" avatar) and no real repo, email or avatar, but not only generic machine names: the old `docs/images/*.webp` (and their copies under `site/assets/img/`) show the owner's hosting provider as a machine name, and the `.impeccable/review/*.png` and `.impeccable/mocks/**/*.png` renders show the owner's two real machine names and a third private machine name; most mock renders embed the old screenshots too.

Since this audit, the tree replaced every `docs/images/*.webp` with new screenshots of placeholder demo data and deleted all `.impeccable` mocks, renders and review shots (commits 0c291f3, 33426c9, 6abf6cc). Every old version stays in history, so these images are a reason for the squash too.

## Not checked

- Images were sampled, not all opened (about 590 mock and review images not viewed).
- Real person names in test data were searched only for a short list of common surnames.
- Whether the GitHub App test key was ever registered, could not be confirmed from the repo.
- GitHub-side data (issues, pull requests, Actions logs, release notes) was not part of this audit.
