# CI speed

Goal: no CI job takes more than 1 minute (2 at most), with the same tests and checks. Every job has `timeout-minutes: 2` as the guard.

Measured on the public mirror (GitHub-hosted `ubuntu-24.04`, 4 vCPU), from the run's job and step timings (`/actions/runs/<id>/jobs`). Cold caches: these were the mirror's first runs, so every `actions/cache` missed.

## Before (2026-12-10)

Runs: ci 48513724858 (failed), quickstart 48513724925, pages 48513725089, all at commit bebc8cb.

### ci: 1422 s wall, failed

| Job | Total | Slow steps |
|---|---|---|
| changes | 3 s | |
| secrets | 7 s | secret scan 3 s |
| rust | 397 s, failed | free-disk 128 s, rustup (apt-get + toolchain) 23 s, clippy 125 s, bash 3.2.57 from source 114 s, then failed: "building bash 3.2.57 failed"; tests never ran |
| web | 483 s | rustup 25 s, wasm client (cargo install wasm-bindgen-cli + release wasm build) 374 s, npm ci/test/build 71 s |
| build | 1412 s | rustup 28 s, "Build once" 1356 s (wasm-bindgen-cli, wasm, web bundle, release dine, release musl guest, all from cold), cache save 14 s |
| publish | skipped | |

### quickstart: 1760 s wall

| Job | Total | Slow steps |
|---|---|---|
| quickstart | 1755 s | free-disk 106 s, rustup 29 s, build the release files 1335 s, follow docs/quickstart.md 254 s (of which the sandbox base image 222 s), cache save 15 s |

### pages: 438 s wall

| Job | Total | Slow steps |
|---|---|---|
| build | 435 s | rustup 30 s, web app (wasm-bindgen-cli, wasm, bundle, site) 383 s, docs 2 s |
| deploy | skipped | |

### macos, release, ios: never run

The mirror has no run of `macos.yml` (nightly), `release.yml` (on a `v*` tag) or `ios.yml` (by hand) yet (`gh run list` is empty for all three on 2026-12-10), so none of their jobs has a measured time. What they compile was measured on Linux in ci's `build` job above: the release `dine`, the release musl guest, the wasm client and the web bundle took 1356 s cold and 359 s with dependencies already compiled.

| Workflow | Job | Before | Did |
|---|---|---|---|
| macos | build | unmeasured | release `dine` (aarch64-apple-darwin) and release `dine-guest` (aarch64 musl), every dependency compiled from scratch, then the dined check and the tarball |
| macos | web | unmeasured | `cargo install wasm-bindgen-cli`, wasm client, web bundle, all cold |
| macos | app | unmeasured | the Tauri app with every dependency compiled from scratch, .dmg, bundle check |
| release | web | unmeasured | as macos's web, plus the serial |
| release | release | unmeasured, no timeout (6 h default) | release `dine` and x86_64 musl guest from scratch, web image |
| release | macos, macos-app | unmeasured | as macos's build and app |
| release | publish | unmeasured | checksums, signed manifest, attestation, the GitHub release |
| ios | compile | unmeasured | Xcode Debug build for the Simulator (402 lines of Swift, no dependencies), bundle checks |

## Changes

| Slice | What changed | Effect |
|---|---|---|
| bash 3.2.57 | `scripts/macos-sh.sh` no longer compiles bison and bash: it takes bash 3.2.57 from Docker's official `bash:3.2.57` image, two layers downloaded by pinned digest and checked against it, run through the image's own musl loader | 114 s (and failing) to 1.2 s cold, 0 s from the cache; the same parse check and install test pass in the same three shells |
| chaos rounds | `chaos.yml`: the `it` test binary is built once and cached by the hash of its sources (Cargo files, toolchain, `crates/**`); each `--soak` round runs it on a runner of its own, all at once (`scripts/chaos/run.sh` with `DINE_CHAOS_IT`); a last job joins the rounds' report. Same scenarios, same deploy test, same rounds | one job running build plus three rounds in a row, to: a build job (seconds when cached), round jobs of about one round each |
| apt-get and free-disk | the rustup action runs apt-get only when a build tool is missing (GitHub's image has them all); free-disk deletes the unused SDKs in the background | rustup 23 to 30 s to the toolchain install alone; free-disk 106 to 128 s to 0 s |
| toolchain cache | the rustup action restores the pinned toolchain (with `update-hashes`, so rustup does not download it again) from the Actions cache and saves it right after installing | 15 s download and unpack to a cache restore |
| pages | `.github/actions/web-pkg`: `web/pkg` comes from a cache keyed on everything it is built from (Cargo files, toolchain, `crates/dine-web`, `crates/dine-proto`); a miss builds it with a cached target and wasm-bindgen 0.2.130's release binary (pinned SHA-256) instead of `cargo install`; it runs in its own `wasm` job and hands `web/pkg` to the site job. Caches are saved right after the build, not at the end of the job, so a failed or timed-out job still keeps them | site job: 435 s cold / 71 s+24 s warm to (pending measurement); wasm job on a miss: 83 s of compiling dine-proto and dine-web |
| ci split | the `rust` job becomes parallel jobs: `fmt`, `clippy` (workspace, dine-web), `test-build` (nextest archives of dine and of dine-proto + dine-guest, doc tests, the debug guest the tests run), `test` (8 shards of both archives, nextest count partition), `guest` (release musl guest), `desktop`, `audit` (cargo-audit 0.23.0 release binary, pinned SHA-256, instead of `cargo install`), `scripts`; `rust` now only joins their results. Build jobs restore target/ from the newest build (incremental on, keys end in the commit) and save it right after building; sccache 0.20.1 holds dependencies. The edge build is built once: `release-dine`, the `guest` job's binary and the `web` job's bundle, joined by `publish`. Every job: `timeout-minutes: 2` | pending measurement |
| quickstart build once | New `.github/actions/dist`: this commit's release files (`dist/`) are kept in the Actions cache under the hash of everything they are built from (Cargo files, toolchain, `crates/**`, `web/**`, `scripts/package.sh`, `scripts/install.sh.in`); a miss builds them with web-pkg's wasm client, a cached target of their own and npm's cache. `quickstart.yml` splits into a `build` job (that action) and the `quickstart` job, which restores the same files, uploads them as before and follows the guide; it no longer installs Rust. The check's log now shows, every 10 s, what the base image recipe is running | the guide check no longer waits for a 1335 s build; the build job is seconds when the files are cached |
| macos | `build` splits into `dine` (build, then the dined check) and `guest`, side by side on `macos-15`, and a Linux `package` job that makes the same tarball, `install.sh` and `SHA256SUMS` from their binaries. New `.github/actions/rustup-macos`: checksummed rustup, the pinned toolchain from the Actions cache. New `.github/actions/cargo-deps`: target dir and registry keyed on the toolchain, then the lockfile (a miss restores the newest entry for the same toolchain), saved right after the build with this repository's crates (`dine*`) removed, so only compiled third-party crates are cached and dine is built every run. `app` does the same for `desktop/`'s Tauri dependencies; `web` uses web-pkg and npm's cache. Same builds, same checks, same three artifacts | pending measurement. `package`, `web`: `timeout-minutes: 2`. `dine`: 30, a release build of the dine crate (162,000 lines, thin LTO) is not expected under 2 minutes: on Linux, ci's `build` step compiled the release `dine` and guest with every dependency already compiled (plus the wasm client and web bundle) in 359 s. `guest`: 15, `app`: 30, because a cache miss (new toolchain or lockfile, or an evicted entry) compiles every dependency again, and a job that times out before its save never warms the cache |
| release | Provenance: every crate of this repository and the web app compile from the tag in the run, never from a cache (web-pkg's cached `web/pkg` is not used). Compiled third-party crates may come from caches written on main: `macos` and `macos-app` restore (never save) macos.yml's cargo-deps caches; the Linux binaries use sccache through a wrapper that sends only non-`dine*` crates (and their C compiles) to it, warm from ci's `release-dine` and `guest` jobs. `web`: wasm-bindgen 0.2.130's release binary (pinned SHA-256) instead of `cargo install`, npm's cache, `npm ci` while cargo compiles. Mac jobs share rustup-macos and get a read-only token | pending measurement. `publish`: `timeout-minutes: 2`. `web` 10, `release` 60 (was the 6 h default), `macos` 60, `macos-app` 45: these compile first-party code from scratch by design, and the release dine crate alone is minutes |
| ios | `timeout-minutes: 2` (was 20); nothing to cache: a Debug Simulator build of 402 lines of Swift with no dependencies | pending measurement |
| e2e-fresh shards | `e2e-fresh.yml`: a `build` job (the runner self-test, the shard check, `.github/actions/dist`), then the steps in 8 shards at once (`scripts/e2e-fresh/shards`), each on a fresh runner that installs dine and builds the base image itself; steps sharing state (net_audit, admission, guest_rollout) share a shard. `shards.py` fails the run when a step is in no shard or lacks a step it needs. The source steps' cargo restores ci's `test-dine` target with sccache | one job of about an hour (build 1021 s, suite 997 s on the origin's run 47855776082) to: a build job, shards of base image (about 250 s) plus their own steps |

## After

Measured on aktech/dine (same GitHub-hosted `ubuntu-24.04` runners), warm caches unless noted.

### ci on aktech/dinery (run 48529241289, commit c037d1c, warm caches)

| Job | Before (run 48513724858) | After | Note |
|---|---|---|---|
| changes | 3 s | 6 s | |
| secrets | 7 s | 13 s | |
| fmt | (in rust) | 11 s | |
| clippy (workspace) | 125 s step (in rust) | 50 s | incremental target restored from the newest build |
| clippy (dine-web) | (in rust) | 19 s | |
| test-build (dine-unit) | (in rust) | 86 s | the lib's unit tests, the bin, doc tests; 190 s from a cold cache |
| test-build (dine-it) | (in rust) | 78 s | the `it` binary; 192 s from a cold cache |
| test-build (others) | (in rust) | 49 s | dine-proto, dine-guest, the debug guest the tests start |
| test (8 shards) | (in rust: 935 s on a later run, failed) | 69 to 120 s | 9 tests fail on the runner (the 8 known ones and control_plane::a_worker_fetches_a_refreshed_access_token_it_was_never_told_of); 10 shards dealt evenly from 1723057, not yet measured |
| guest (release musl) | (in rust and build) | 43 s | |
| desktop | (in rust) | 18 s | |
| audit | (in rust) | 11 s, fails | 4 real advisories: curve25519-dalek 5.0.0 (RUSTSEC-2026-0620), serde_json 1.0.154 (RUSTSEC-2026-0649, -0650, -0659) |
| scripts | (in rust) | 22 s | |
| web (2 shards) | 483 s | 32 s and 31 s | |
| release-dine | (in build: 1412 s cold, 546 s on a later run) | 359 s | over 2 minutes: the release dine crate (opt-level 3, thin LTO) is one compile; limit 20 minutes |
| rust (joins the results) | 397 s, failed | 4 s | |

Wall clock for the workflow: about 4 minutes (changes, then test-build, then the shards), with release-dine running beside them for 6 minutes.

### pages (run 48523453727, commit 13e1568)

| Job | Before | After |
|---|---|---|
| wasm | (in build) | 17 s (cache hit); 109 s on a miss |
| build | 435 s | 31 s |
