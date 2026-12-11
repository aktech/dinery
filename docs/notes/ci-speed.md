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
| e2e-fresh shards | `e2e-fresh.yml`: a `build` job (the runner self-test, the shard check, `.github/actions/dist`), then the steps in 10 shards at once (`scripts/e2e-fresh/shards`), each on a fresh runner that installs dine and builds the base image itself; steps sharing state (net_audit, admission, guest_rollout) share a shard. `shards.py` fails the run when a step is in no shard or lacks a step it needs. The source steps' cargo restores ci's `test-dine` target with sccache | one job of about an hour (build 1021 s, suite 997 s on the origin's run 47855776082) to: a build job, shards of base image (about 250 s) plus their own steps |

## After

Measured on aktech/dine (same GitHub-hosted `ubuntu-24.04` runners), warm caches unless noted.

### ci on aktech/dinery: a dependency bump, every job under 2 minutes

Three green runs. The http bump (run 48574512174, commit b235e76) came before the last two changes; the hashbrown bump (run 48578963130, commit 0558190) after them. Both bumps change Cargo.lock only, and each recompiles the bumped crate and everything above it (http: 15 crates, hashbrown: 16, among them hyper, h2 and iroh), and dine from scratch in every job that builds it. The middle run (48577598885, commit b7b6542) is an ordinary commit with every unit fresh (it changed Cargo.toml, so each dependency cache was saved again under its new key).

| Job | http bump, before | ordinary commit | hashbrown bump, after |
|---|---|---|---|
| wasm | 187 s (target cache evicted: every crate built) | 79 s | 74 s |
| test-build (dine-it) | 131 s | 47 s | 82 s |
| release-dine | 122 s | 69 s | 104 s |
| test-build (dine-bins) | 103 s | 55 s | 90 s |
| test-build (dine-lib) | 102 s | 44 s | 96 s |
| test (12 shards) | 43 to 95 s | 49 to 87 s | 47 to 92 s |
| web (2 shards) | 35 s / 75 s | 30 s / 82 s | 28 s / 87 s |
| clippy (workspace / dine-web) | 74 s / 39 s | 40 s / 35 s | 64 s / 26 s |
| test-build (others) | 56 s | 71 s | 48 s |
| guest | 41 s | 34 s | 56 s |
| scripts / bundle / desktop | 21 s / 26 s / 26 s | 20 s / 27 s / 26 s | 37 s / 28 s / 13 s |
| audit / fmt / secrets / changes | 17 / 10 / 11 / 8 s | 16 / 15 / 12 / 9 s | 15 / 14 / 7 / 7 s |
| rust / publish | 3 s / 5 s | 3 s / 4 s | 6 s / 5 s |
| Wall clock (first job start to last job end) | 358 s | 234 s | 302 s |

What it took, in order (each its own commit):

- Pruning: after a dependency changes, rustc starts a new incremental folder for every workspace crate above it and leaves the old one, so the saved caches doubled (dine's unit tests 550 MB to 1 GB). target-restore records what it restored and `scripts/ci/prune-target.py` drops a recorded folder whose crate got a new one and the build did not write to.
- dine's unit tests (`--lib`) and its bin with the doc tests build in two jobs (dine-lib, dine-bins); the dine jobs share one dependencies' cache.
- Cache quota: the repository's caches stood at 14 GB against GitHub's 10 GB, so whatever a run did not read was evicted (each push saved about 3.7 GB). clippy now uses the split caches (it saved its whole 1 GB target dir per commit); the debug guest the tests start builds in target/debug instead of a target dir of its own (400 of the others job's 440 MB). A push now saves about 2 GB.
- wasm: its target cache was only read when web/pkg missed, so it was evicted by the next lockfile change, which then compiled every crate (187 s). Every run now looks it up, and a miss builds under sccache.
- The web bundle builds once, in a job of its own (bundle), for release-dine and publish; web (1) keeps the audit.
- free-disk no longer runs in the test builds and release-dine: its background `rm -rf` of the SDKs ran during the restore and the compile, and these jobs leave about 85 GB of the runner's 145 GB free.
- sccache caches this workspace's incremental crates too (`SCCACHE_ALLOW_INCREMENTAL=cache`; `1` passed them through uncached), and test-build-it runs after test-build: dine-bins compiles the dine library into sccache, and dine-it takes it from there (3 hits, 0 misses) and compiles only the `it` binary. Before, dine-it compiled the library and `it` one after the other, 92 s of compiling after a lockfile change.
- The edge profile is not incremental and release-dine keeps only its dependencies' cache: kept incremental state made an edge build no faster than one from scratch (37 to 61 s against 48 to 53 s). dine compiles its own commit into itself (DINE_BUILD_COMMIT), so its crates never go to sccache there (the sccache action's `dependencies-only`, which release.yml uses too).

The cost: test-build-it waits for test-build, so the test shards start later (75 s after the first job on a warm run before, 135 s on the ordinary commit above). A warm run went from about 178 s to about 234 s of wall clock. Without the wait, dine-it is over 2 minutes whenever nothing of dine's can be reused (a lockfile, toolchain or Cargo.toml change, or an evicted cache), as dine's library and `it` take about 90 s of compiling one after the other on the 4-CPU runner.

Not yet seen: a run that hits the wasm package cache since the wasm target cache exists, to confirm the lookup keeps it from eviction.

### A test that raced on a busy runner, and the shard report

Run 48580621581 (commit ac31dc7) failed in test (4): `guest_rollout::a_new_dine_guest_reaches_running_sandboxes_and_their_idle_agents_on_their_own` counted one launch of the idle agent where it expected two. dined never writes a session's `.guest` file: the test's fake sandbox (`crates/dine/tests/fake-msb.sh`) does, in the one call that is the relaunch, and logs the launch right after. The test waited for `.guest` to show the new build and then read the launch log at once, so on a busy runner it could read between the two writes. The rollout's order is right; the test was wrong. Both tests in `guest_rollout.rs` now wait until the new build and the logged relaunch are both there, then check there was exactly one relaunch. With a 1 s pause put between the fake's two writes (not committed), the second test failed this way every time before the change and both passed after; then 50 runs with all 8 CPUs of the machine kept busy passed. Commit fa89297; GitHub started no run for its push (it answered with server errors), so 229f349 started one: run 48587257312, every job green.

The same failure showed a fault in `scripts/ci/test-shard.sh`: once one test binary failed, every later binary in the shard was annotated "a test failed" though it passed. Each binary's own exit status decides now (commit ef2d858), checked by `scripts/ci/test_shard_test.py` in the scripts job.

### pages (run 48523453727, commit 13e1568)

| Job | Before | After |
|---|---|---|
| wasm | (in build) | 17 s (cache hit); 109 s on a miss |
| build | 435 s | 31 s |

### chaos (run 48528079579 on aktech/dinery, and 48527009743 on aktech/dine)

| Job | Before | After | Note |
|---|---|---|---|
| chaos (one job) | not run on GitHub's runners before (the 2026-11-25 report: 45 scenario runs in three rounds) | split | |
| build | (in chaos) | 60 s (dinery), 147 s (dine) | the `it` binary compiles from ci's `test-dine` target and sccache: 13 s with ci's build of the same commit, 147 s from an older commit's; seconds when the binary itself is cached. Timeout 10 min |
| round (3 at once) | (in chaos) | 41 to 49 s | 14 tests plus the deploy test each, 15 of 15 passed per round. Timeout 2 min |
| report | (in chaos) | 9 to 14 s | Timeout 2 min |

### quickstart (run 48528057905 on aktech/dinery, commit 084b0a5)

| Job | Before | After | Note |
|---|---|---|---|
| build | (in quickstart) | 6 s (cache hit); 493 s on a miss with a cold `dist-target` (1103 s on aktech/dine, cold) | a miss compiles release dine, which alone takes minutes; timeout 30 min |
| quickstart | 1755 s | 184 s | the guide check 159 s, of which dined's base image 123 s (msb create 10 s, the recipe in a 2 vCPU, 1 GiB VM about 80 s, msb snapshot about 30 s). Over 2 minutes: the base image is built by dined on every fresh machine, which is what the check checks. Timeout 10 min |

### e2e-fresh (run 48529449140 on aktech/dinery, commit c037d1c)

| Job | Before | After | Note |
|---|---|---|---|
| fresh (one job) | about 36 min on aktech/dine run 47855776082 (build 1021 s, suite 997 s) | split | |
| build | (in fresh) | 465 s (dist cache miss), seconds on a hit | timeout 30 min |
| basics | (in fresh) | 20 s | no base image; timeout 2 min |
| agents | (in fresh) | 184 s | base image 123 s |
| harness-1, -2, -3 | (in fresh) | 162, 187, 164 s | base image 115 to 125 s; without API keys each harness only starts |
| lifecycle | (in fresh) | 210 s | base image 152 s |
| audit-rollout | (in fresh) | 360 s | base image 122 s, guest_rollout 189 s (waits for dined to roll the new guest out); net_audit failed: "DNS to 8.8.8.8 left the sandbox", as on the one-job run of 2026-12-07 |
| source | (in fresh) | 375 s | base image 160 s, signin_relay 48 s, relay_self_hosted 76 s, sharing 51 s (failed: `people::a_documents_images_are_served_to_whom_may_see_it_as_images_that_run_nothing`, a test failure, as sharing also failed on the 2026-12-07 run). Now three shards: signin, relay, sharing |
| signin, relay, sharing (run 48532172280, after the split) | (in source) | 250, 122, 80 s | signin: base image and signin_relay; relay: no base image, relay_self_hosted compiles the tests from ci's cache; sharing: nothing installed, the same people:: test failed. The other shards' times held (build 15 s on a cache hit, basics 27 s, the rest 165 to 386 s) |

Every shard that needs the base image is over 2 minutes: dined builds it on the fresh runner (115 to 160 s) before the shard's own steps start, and building it there is what `setup` checks.

## The ideas in "How we made our CI 3x faster" (glass.ramp.com, 2026-12-07)

Each idea of the article, mapped to dinery's ci. Measured on run 48597189747 (commit e66fa30, an ordinary commit, 235 s): the critical path was changes, then test-build (dine-bins, 64 s), then test-build-it (66 s, waiting for test-build), then the test shards (up to 81 s), then rust and publish. Waiting (queue) was 2 to 3 s per job; setup (checkout, toolchain and target caches) was most of each build job: dine-bins compiled for 16 s of its 64 s, test-build-it for 14 s of its 66 s.

| Idea | Applies? | Why, and what was done |
|---|---|---|
| The full suite before main; no retries, wider timeouts or skips; never check less | Yes | Kept: every change below runs the same jobs, tests and checks. There is no merge queue: each push to main runs the whole suite (only docs-only changes skip it, as before) |
| Audit first: waiting, setup, running per job | Yes | Done, above and in the table at the end of this section |
| Waiting under 5 s; cancel a superseded run | Already | Jobs wait 2 to 3 s for a runner. Pull requests cancel superseded runs; main finishes each run on purpose (ci.yml, concurrency) |
| Setup under 15 s: toolchain baked into the runner image | No | Needs a custom runner image (larger runners, a paid plan): for the owner to decide. The toolchain already comes from the Actions cache in 5 to 9 s |
| Setup under 15 s: no package installs per job | Yes | Since the credential plug-in tests need Redis (commit ecfbc97), every test shard ran apt-get update and install, 20 to 40 s (a shard took 125 s). test-env now installs the image's missing packages from .deb files kept in the Actions cache under the image's version, with apt-get only when they do not install |
| Setup: caches seeded from main, above 95 % hits | Already | Caches are saved on pushes to main only and read everywhere |
| Setup: cache node_modules itself | No | `npm ci` from npm's cache takes 5 s, in jobs off the critical path; that is the most it could save |
| Setup: blobless clone | No | Checkout already fetches one commit (depth 1, about 1 s); a blobless clone needs the same blobs |
| No job waits on another | Yes | test-build-it runs side by side with the other test builds unless the dependencies changed (then it still waits, as dine's library and `it` built together take over 2 minutes, but for dine's bin build alone, test-build-bins, not for every test build); publish needs the Rust checks themselves instead of the `rust` job that sums them up |
| One fast tool instead of four (Bun for format, lint, type check, tests) | No | It is JavaScript tooling. dinery's web checks are tsc and node's test runner; Bun's test runner and linter are pre-release builds, a new runtime dependency, and the web jobs are not on the critical path |
| Find what the tests spend CPU on (jsdom styles, an app built per test, a slow TRUNCATE, telemetry at exit) | Checked, nothing to cut here | Not profiled again: dine's test binaries exit within 0.1 s of their last test (no wait at exit), and the longest shard is one test's own minute of waiting (see "Slowest tests") |
| Shards balanced by recorded time; split the slowest file | No gain here | The Rust shards end with their slowest test (67 to 70 s, `a_disk_full_for_a_minute...`, kept whole: shorter would check less); balancing the others by time would not end the shards sooner. The web tests: `src/demo.test.ts` is 53 s of the suite's 66 s (23 tests that wait on the demo's real typing delays), so web (2), the shard that holds it, cannot end sooner by balancing. Splitting it would need its last tests' count of model downloads, kept since the file's start, repeated in each part; web (2) ends before the test shards, so it was left whole |
| Buy cores before shards | No | Larger runners are paid: for the owner to decide |
| Fewer tests, on evidence | No | Needs two weeks of logged failures, and must not check less |
| Fold the small checks into one job | No | It frees runners, which helps only when jobs wait for one: they waited 1 to 3 s in the runs below. fmt, audit, desktop and scripts end long before the test shards |
| Run only the tests the diff can reach | Already, coarsely | The changes job picks the Rust or web suites by path. Every Rust test is in one crate that any change rebuilds; there are no pull requests here to narrow |
| Pre-push hook running the checks | No | Speeds no CI run |
| Keep it fast: fail a job over its budget; audit for drift | Partly | Jobs do not fail for running long (commit e0284c7: cold caches run long by design). The rust job writes every finished job's time to the run's summary and warns for each over 2 minutes (`scripts/ci/job-times.py`) |

### ci after these changes

Every job and the wall clock (first job's start to last job's end), from GitHub's job timings. Ordinary commit: before run 48597189747 (e66fa30, a test change), after run 48609512629 (74d2cfd, a web and dined change). Dependency change: before run 48578963130 (0558190, a Cargo.lock bump), after run 48606330090 (68a1341: Cargo.toml changes since the last green run, so `deps` was set; not a lockfile bump, and the dependencies' caches were warm). All four green. Between the before and after runs other commits added tests (the shards' range grew) and Redis to the shards' setup.

| Job | Ordinary, before | Ordinary, after | Dependency change, before | Dependency change, after |
|---|---|---|---|---|
| changes / secrets / fmt / audit / desktop | 3 / 13 / 24 / 19 / 18 s | 6 / 11 / 11 / 19 / 15 s | 7 / 7 / 14 / 15 / 13 s | 5 / 12 / 10 / 24 / 13 s |
| clippy (workspace / dine-web) | 37 / 27 s | 53 / 18 s | 64 / 26 s | 51 / 36 s |
| test-build (dine-lib / others) | 43 / 48 s | 44 / 34 s | 96 / 48 s | 85 / 65 s |
| test-build dine-bins (test-build-bins after) | 64 s | 61 s | 90 s | 96 s |
| test-build-it (test-build-it-deps on a dependency change) | 66 s, started at 73 s | 47 s, started at 9 s | 82 s, started at 108 s | 58 s, started at 106 s |
| test (12 shards) | 47 to 81 s, from 141 s | 54 to 96 s, from 73 s | 47 to 92 s, from 193 s | 47 to 87 s, from 166 s |
| guest / scripts | 44 / 27 s | 66 / 42 s | 56 / 37 s | 62 / 59 s |
| wasm / bundle / web (1) / web (2) | 10 / 26 / 31 / 87 s | 8 / 30 / 36 / 70 s | 74 / 28 / 28 / 87 s | 8 / 21 / 42 / 90 s |
| release-dine | 80 s | 60 s | 104 s | 60 s |
| rust / publish | 4 / 4 s, publish after rust | 5 / 4 s, side by side | 6 / 5 s, publish after rust | 6 / 4 s, side by side |
| Wall clock | 235 s | 176 s | 302 s | 263 s |

The commit that made test-build-it parallel alone, on an ordinary commit (run 48600730474, 07d02ee): 164 s, test-build-it 64 s started at 6 s, the shards from 72 s.

Seen, not changed:
- A cache upload can stall: the wasm job's target save sat at 69 % for 70 s (run 48602039236), and the job's 152 s held back web, bundle and release-dine.
- Every checkout gives the sources new modification times, so cargo rebuilds this workspace's crates in every test build even when nothing changed (sccache and the incremental state make it seconds).
- test-env's cached Redis packages install in 4 to 24 s: dpkg starts the redis-server service and runs triggers, which the tests do not need (they start their own redis-server).

### e2e-fresh: the base image, the release files and the test binary made once

Before: run 48606016482 (5d55c0a). After: run 48628326262 (a10267c), every cache warm; run 48618691738 is the same workflow with the base image built (its cache had been evicted) and the release files built here (ci had not yet passed on that commit). All green.

| Job | Before | After (warm) | After, base and release files built |
|---|---|---|---|
| build (release files) | 520 s | 11 s | 551 s (no passed ci run of the commit yet) |
| it (new: the `it` test binary, once) | (in each source shard) | 48 s | 69 s |
| base (new: the base image, once) | (in each shard with setup) | 12 s | 177 s |
| audit-rollout | 384 s | 186 s | 153 s |
| lifecycle | 212 s | 172 s | 141 s |
| harness-2 | 188 s | 166 s | 174 s |
| harness-1 | 174 s | 159 s | 174 s |
| harness-3 | 253 s | 154 s | 153 s |
| agents | 180 s | 120 s | 161 s |
| signin | 208 s | 108 s | 110 s |
| relay | 176 s | 70 s | 72 s |
| sharing | 124 s | 47 s | 37 s |
| basics | 18 s | 17 s | 20 s |
| Wall clock | 906 s | 238 s | 909 s |

What changed, each its own commit: the base job builds the base image once (the suite's own install and setup steps, so dined builds it as on any new machine) and keeps the `msb snapshot export --with-image` archive in the Actions cache under its recipe's hash, and the shards import it; guest_rollout sets `DINE_GUEST_ROLLOUT_MS` to 30 s (dined waited 180 s before rolling out; the step took 189 s, now 39 to 47 s); the it job builds the `it` test binary and the debug guest once, and the source steps run it (`E2E_IT`, `DINE_TEST_GUEST_BIN`); the release files are packaged from the dine and dine-guest ci built for the commit (its edge build, the build main publishes; ci now keeps those two artifacts 8 days), with the old release-profile build when no passed ci run has them; the shards no longer run free-disk, whose two minutes of deleting ran during the import.

Not under 2 minutes yet, and why:
- Every shard with setup: the 2.4 GB archive restores in 16 to 55 s and `msb snapshot import` writes about 7 GB (5.7 GB of snapshot, 1.2 GB of image) in 35 to 77 s, about 36 s on some runners and 61 to 77 s on others. That is 55 to 130 s before the shard's own steps (16 to 70 s). Building the image in the shard took 120 to 200 s.
- base, when its archive is not cached: building the image is about 2 minutes on the runner (msb create, the recipe in a 2 vCPU, 1 GiB VM, msb snapshot), then the export (47 s) and the save. The repository's caches stand over their 10 GB (11.1 GB on 2026-12-10), so the archive was evicted within the hour once. Kept as a 30-day artifact instead, it downloaded in 91 to 232 s per shard (run 48626275579), so it went back to the cache.
- build, when no passed ci run of the commit keeps dine and dine-guest: the release-profile build, minutes.
- net_audit took 229 s once (run 48622671688) against 25 to 27 s in the other runs.

### e2e-fresh: every job under 2 minutes

The shards over 2 minutes above split, and what each shard repeats got cheaper. Run 48637559907 (6f9adf4), green, with the base image's store taken from an earlier run's artifact (its cache entry deleted first, as eviction does); run 48636284861, green, is the same workflow building the base image for a recipe no run had built.

| Job | 906 s run (before) | 238 s run (above) | Run 48637559907 | Run 48636284861 (base built) |
|---|---|---|---|---|
| build | 520 s | 11 s | 12 s | 11 s |
| it | (in each source shard) | 48 s | 65 s | 43 s |
| base | (in each shard) | 12 s | 48 s (from the artifact) | 178 s (built) |
| audit (net_audit, admission) | 384 s (with guest_rollout) | 186 s | 90 s | 93 s |
| rollout (guest_rollout) | (in audit-rollout) | (in audit-rollout) | 95 s | 87 s |
| lifecycle (pause_resume_rm) | 212 s (with reinstall, cred_swap) | 172 s | 84 s | 122 s |
| reinstall | (in lifecycle) | (in lifecycle) | 76 s | 77 s |
| cred-swap | (in lifecycle) | (in lifecycle) | 110 s | 72 s |
| harness-claude, -codex | 174 s (harness-1) | 159 s | 83 s, 78 s | 75 s, 106 s |
| harness-gemini, -opencode | 188 s (harness-2) | 166 s | 97 s, 96 s | 106 s, 118 s |
| harness-pi, -antigravity | 253 s (harness-3) | 154 s | 79 s, 85 s | 87 s, 118 s |
| agent-shell | 180 s (agents) | 120 s | 85 s | 126 s |
| agents (connector_github, workflows, schedules) | (in agents) | (in agents) | 83 s | 102 s |
| signin | 208 s | 108 s | 57 s | 116 s |
| relay | 176 s | 70 s | 76 s | 85 s |
| sharing | 124 s | 47 s | 32 s | 35 s |
| basics | 18 s | 17 s | 33 s | 18 s |
| Wall clock | 906 s | 238 s | 179 s | 320 s |

What changed, each its own commit:
- The shards restore msb's store (`~/.microsandbox`: the snapshot, its image, msb's index) as the base job's setup step left it, instead of an `msb snapshot export` they then imported: the import wrote about 7 GB in 35 to 77 s after the download. The store is packed with `tar -S` and zstd, so its holes stay holes (8.1 GB of snapshot files hold 5.7 GB): download 16 to 49 s, unpack 16 to 32 s.
- The cache evicts the 2.4 GB store within hours (the repository's caches stand over their 10 GB), so a run that builds it also keeps it 30 days as an artifact, and a base job whose cache misses takes it from there (28 s to download, 15 s to save to the cache) instead of building (131 s plus saving and keeping). Downloading that artifact in every shard instead took 91 to 232 s.
- Shards of one step each, or two when one needs the other's state (net_audit turns the audit on and admission runs under it): 17 shards for 10. guest_rollout used to run after them with the audit on, only turning it off for later steps; on its own it runs with it off.
- guest_rollout has dined roll out 10 s after its restart instead of 30 s (it was 180 s).
- net_audit took 229 s once (run 48622671688): its 50 MB download from speed.cloudflare.com through the audit proxy ran at 0.2 MB/s for 204 s, against 139.8 MB/s without the audit seconds before on the same runner and 73 to 186 MB/s through the proxy in five other runs. dined logged nothing meanwhile and the proxy relays that connection with a plain copy; one sample does not say whether the proxy, msb's network or the far end was slow. The step waited without limit on a download whose speed it only prints: the probe now stops after 15 s and reports what arrived, and the step warns when the audited speed is under a tenth of the plain one.

Still over 2 minutes:
- base, when no run has built the store for the current recipe yet (a change to base.rs, presets.rs or the installer): 178 s, of which dined's build of the image is 131 s on this runner.
- In run 48636284861, agent-shell (126 s) and lifecycle (122 s), each with a 47 s download of the store; in run 48637559907 every shard was under 2 minutes. The store's download time varies between runs and runners (16 to 49 s).

### e2e-fresh: the base job on a recipe change, and the store's download

Where the base job's build goes, now that dined logs each part of the recipe (runs 48645831520 and 48648626286): msb create 7 s; the recipe 108 s and 89 s (apt 27/22, npm 28/21, archives 3/3, tools 9/7, toolchains 16/12, clouds 23/23, files 2/1); stopping the builder and `msb snapshot create` 45 s and 42 s. Then packing the store 13 to 16 s and saving it to the cache 15 to 17 s. The upload of the 30-day artifact (17 to 27 s) moved to a keep job beside the shards. The base job on a recipe change: 178 s before, 181 s in run 48648626286 (keep: 34 s, in parallel).

Why it stays over 2 minutes: the recipe runs as one exec in one 2 vCPU, 1 GiB VM, and msb's snapshot of the 5.6 GB disk is 42 to 45 s. Running the recipe's parts at once (apt with the az package, npm with the archives, the downloads of the tools, toolchains, AWS CLI and gcloud) could bring it near its longest part, about 40 s, but with the snapshot (42 to 45 s), dine's install and msb create (10 s), packing and saving (28 to 33 s) and the job's own setup, the job would be about 130 to 150 s. Cached layers (a recipe change rebuilding only its own part onward) need the previous store restored first (30 to 80 s) and still pay the snapshot and the save. Neither was done: both change how every machine builds its base image, and neither reaches 2 minutes here. What would: a snapshot faster than msb 0.7.15's, or fewer bytes in the image.

Why the store's download is sometimes slow: the runner's region. The same 2.4 GB cache restore, by region, over three runs: us-east-1 15 to 17 s, eastus 15 to 32 s, centralus 17 to 64 s, westus2 23 to 65 s, us-west-2 37 to 80 s. Every shard over 2 minutes had a us-west-2 runner. Not a cache miss (each restore hit) and not the size alone. Runners' regions cannot be chosen, so the fix would be fewer bytes: the recipe deletes what it downloads, and `fstrim -a` after its cleanup was tried to give those blocks back, but the VM's disk takes no discards (the store stayed 5.6 GB, its archive 2.3 GB) and it was reverted. Downloading the store once per run and handing it on is what the cache already does; the artifact store, tried earlier, was slower (91 to 232 s per shard).

| Job | Run 48648626286 (base built) |
|---|---|
| build / it | 22 / 41 s |
| base | 181 s |
| keep | 34 s (beside the shards) |
| agent-shell | 120 s |
| harness-opencode / claude / antigravity | 116 / 112 / 98 s |
| agents / audit / reinstall | 99 / 96 / 91 s |
| rollout / harness-codex / harness-gemini / relay | 80 / 78 / 76 / 75 s |
| cred-swap / lifecycle / harness-pi / signin | 72 / 70 / 65 / 56 s |
| sharing / basics | 33 / 19 s |
| Wall clock | 328 s |

## Waste cut at its cause, every workflow (2026-12-11)

Each workflow step by step from real runs, looking for work done twice, downloads that could be skipped, image bytes nobody uses, setup repeated per job and waits; no extra jobs, shards or larger runners. One commit each:

| Commit | Waste | Change | Before | After |
|---|---|---|---|---|
| c7aebd3 | quickstart rebuilt the release files ci had just built for the same commit | the dist action packages ci's dine and guest (this run's, else a finished ci run's of the commit) and builds only when neither has them; ci calls quickstart.yml after its release builds when the guides, the installer or the check change | quickstart's build job 339 s | 7 to 24 s |
| 2772b4a | the base snapshot's 8 GiB ext4 disk held 1.1 GB of free blocks with what the recipe downloaded and deleted (the builder VM's disk takes no discards) | scripts/e2e-fresh/trim-store.py makes every free block range dumpe2fs lists a hole before the store is packed (e2fsck clean, files unchanged) | store 5.7 GB, archive 2.5 GB, packed in 13 s | 4.6 GB, 1.6 GB, 10 s |
| 7180f62, 4ac387a | e2e-fresh's it job rebuilt the it test binary and debug guest ci had built for the commit | the shards download ci's tests-dine-it and tests-others (ci-run action); a finished ci run counts, as its jobs upload only after building | it job 41 to 65 s | 5 to 6 s |
| 1d6175f | test-env ran dpkg on Redis's packages; their maintainer scripts waited on the newly booted runner's systemd (2 s on one runner, 16 s on another) | the cached .deb files are unpacked with dpkg-deb into a folder on PATH; the tests run only redis-server and redis-cli | 11.8 s per test shard on average (141 s per run) | 3.5 s (42 s) |
| c034fba | fmt and audit each checked out and restored the toolchain | the audit runs in the fmt job (also when the format check fails) | 21 s + 27 s, two jobs | 17 to 20 s, one job |
| 370b216 | dpkg fsynced each of the Azure CLI's 26,164 files inside a builder VM that is stopped cleanly before its snapshot | force-unsafe-io while the base builds, removed before the snapshot | az 13 s | 6 s (every machine's first base build too) |

Tried and dropped, measured: leaving Redis's service stopped (policy-rc.d, f0806ef: 11.8 s to 13.4 s on average) and dpkg's --force-unsafe-io in test-env (b656dd7: 12.7 s); the slow shards were the runners that started late, whose whole dpkg run was slow. Reverted in 0203361 and ec6bd3f.

The base image build, part by part (dined logs them since 283f536), in the e2e run that rebuilt it (48741307184): msb create about 7 s, apt lists 1 s, apt 20 s, npm 21 s, archives 3 s, tools 8 s, toolchains 12 s, AWS CLI 3 s, gcloud 6 s, Azure CLI 6 s, files 0 s, stop 0 s, msb snapshot 27 s; built in 120 s, against 149 s before (run 48648626286). apt and npm are downloads; the snapshot is msb copying the disk.

### Per job, before and after

ci with a Rust change: before 48649094782, after 48742689943 (its failing tests are the release key's, 03b7653; macos-check was added in b92f9aa; quickstart runs only when its files change, here because main had no passed run to compare with).

| Job | Before | After |
|---|---|---|
| test (1 to 12) | 51 to 93 s, 863 s in all | 40 to 87 s, 734 s in all |
| web (1) / web (2) | 80 / 42 s | 85 / 32 s |
| release-dine / guest | 69 / 43 s | 63 / 45 s |
| test-build-it / test-build-bins / test-build dine-lib / others | 63 / 65 / 46 / 30 s | 66 / 45 / 43 / 30 s |
| clippy workspace / dine-web | 47 / 21 s | 32 / 20 s |
| fmt / audit | 21 / 27 s | 17 s (both) |
| scripts / bundle / wasm / desktop | 23 / 18 / 13 / 13 s | 30 / 24 / 16 / 16 s |
| secrets / changes / rust / publish | 8 / 5 / 4 / 4 s | 7 / 5 / 4 / skipped |
| macos-check (new, b92f9aa) | none | 81 s |
| quickstart / build, quickstart / quickstart | its own workflow: 339 s, 212 s | 7 s, 169 s |
| Runner time, the same jobs (no macos-check, no quickstart) | 1505 s (25.1 min) | 1314 s (21.9 min) |

e2e-fresh: before 48648626286 (base rebuilt) and 48637559907 (base reused); after 48741307184 (rebuilt) and 48742312683 (reused).

| Job | Before, rebuilt | After, rebuilt | Before, reused | After, reused |
|---|---|---|---|---|
| build | 22 s | 19 s | 12 s | 10 s |
| it | 41 s | 5 s | 65 s | 6 s |
| base | 181 s | 160 s | 48 s | 8 s |
| keep | 34 s | 52 s | none | none |
| agent-shell | 120 s | 91 s | 85 s | 90 s |
| harness-opencode / claude / antigravity | 116 / 112 / 98 s | 93 / 89 / 71 s | 96 / 83 / 85 s | 87 / 79 / 77 s |
| agents / audit / reinstall | 99 / 96 / 91 s | 91 / 82 / 79 s | 83 / 90 / 76 s | 88 / 79 / 85 s |
| rollout / codex / gemini / relay | 80 / 78 / 76 / 75 s | 83 / 71 / 74 / 75 s | 95 / 78 / 97 / 76 s | 75 / 81 / 78 / 69 s |
| cred-swap / lifecycle / pi / signin | 72 / 70 / 65 / 56 s | 81 / 90 / 83 / 69 s | 110 / 84 / 79 / 57 s | 63 / 71 / 67 / 70 s |
| sharing / basics | 33 / 19 s | 42 / 17 s | 32 / 33 s | 31 / 20 s |
| Runner time | 1634 s (27.2 min) | 1517 s (25.3 min) | 1464 s (24.4 min) | 1234 s (20.6 min) |
| Wall clock | 328 s | 329 s (audit queued 65 s behind other runs) | 179 s | 119 s |

The shards' store: download 10 to 31 s and unpacking 19 to 29 s after, against 14 to 40 s and 15 to 38 s before; the download still depends on the runner's region (above).

pages (75 s of runner time), chaos (198 s) and ios (80 s) had nothing cut: no step repeats another's work, and each job's time is its check. macos and release were not measured after: macos failed on dine's compile for macOS (cred_plugin.rs, rustix flags macOS lacks; reported) and release runs only on a tag. In release.yml's web job the wasm client and its third-party crates compile from scratch (99 s); its third-party crates could come from sccache as the Linux binaries' do (the provenance rule allows that), unmeasured, so not changed.

Still over 2 minutes: the base job on a recipe change (160 s), the quickstart job (169 s; it builds the base image as a new machine does, 120 s of it), and the macOS release builds.

## The base image build and the release web job (2026-12-11)

Timed in a msb VM on default runners (a temporary manual workflow, since removed), one runner per line unless noted:

| Part of the base build | Time |
|---|---|
| msb create (image pull, boot) | 5 to 8 s |
| apt: download / install | 2 s / 16 s |
| npm: as built / the same packages from npm's own cache | 23 s / 7 s for three of the four packages; codex's 404 MB native package alone unpacks in 10 s |
| every curl download together (tools, toolchains, clouds) | 5 s |
| 4 vCPUs and 4 GB instead of 2 and 1 GB | no gain (83 s against 79 to 88 s) |
| downloads on a tmpfs instead of the disk | no gain in the recipe (79 s); the disk holds 4.89 GB instead of 5.85 |
| the guest's fsync | 2 ms; 1 GB written in 3.9 s (about 250 MB/s) |
| msb snapshot | the time of copying and syncing the disk at the runner's disk speed: 11 to 27 s for the same 4.78 GB on different runners |

What changed:

| Commit | Cause | Fix | Before | After |
|---|---|---|---|---|
| df897e9 | the builder's disk kept 1 GB of blocks the recipe had freed (msb's VM disk takes no discards), which msb's snapshot copied and synced and every machine kept | dine makes the free block ranges holes before the snapshot (it replaces e2e-fresh's trim-store.py) | snapshot 27 s, disk 5.85 GB | 22 s, 4.78 GB |
| 0f909aa | the release web job compiled the wasm client's 223 third-party crates from scratch | taken from sccache, as the Linux binaries' are; dine-web and dine-proto still compile from the tag | 86 s (from scratch) | 64 s (223 hits); 141 s when sccache holds none of them |

Not done, measured: caching apt's and npm's downloads. They are 2 s and about 6 to 10 s of the 80 s recipe; the builder VM would need a host folder for them, restored from the Actions cache at about the cost of downloading them, and quickstart must download them anyway.

| e2e-fresh, base rebuilt | 48741307184 | 48758214271 |
|---|---|---|
| base | 160 s | 145 s |
| base image built in | 120 s | 116 s |
| runner time | 1517 s | 1391 s |
| wall clock | 334 s | 265 s |

quickstart (48758219843, its build job 6 s): 188 s, on a runner where apt took 28 s and npm 29 s (19 s and 21 s on the e2e-fresh runner the same minute); its snapshot 22 s, 27 s before. Still over 2 minutes: base on a recipe change (145 s) and quickstart (169 to 188 s): what is left is installing about 5 GB in a 2 vCPU VM and copying it once.

## Slowest tests

Each test's own time, measured with cargo-nextest (one process per test, so the time is the test's own) on `cargo nextest run --no-fail-fast` over the default members (dine-web left out), in a dine sandbox with 8 CPUs and 6 GB, `CARGO_BUILD_JOBS=4`. CI runs the plain test binaries instead (`scripts/ci/test-shard.sh`); each test does the same work there. The tests on the fixed LAN-open port (`lan_open::*`, `lan_proxy::*`) ran one at a time, as the binary's `common::lan_port` lock keeps them under `cargo test`.

cargo-nextest 0.9.152, prebuilt, for measuring:

- URL: https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.152/cargo-nextest-0.9.152-x86_64-unknown-linux-gnu.tar.gz
- SHA-256: `d039b43c3e0958441b6ad0a39c8884d018b3d2e8fb9928f209074b1100b5e17a` (matches the release's `.sha256` asset and GitHub's asset digest)
- OSV (`crates.io`, `cargo-nextest` 0.9.152): no advisories (`{}`); published 2026-11-13 from github.com/nextest-rs/nextest

"(failed)" marks tests that fail in this sandbox for its environment (no PostgreSQL or sshd, TLS interception; see docs/notes/perf.md), so their time is up to the failure. `update::dined_installs...` failed here before (its health check makes a real sandbox) and was measured after with `DINE_DEPLOY_SMOKE=0`. The two `antigravity_session` tests failed now and then in both runs ("no working connection to daily-cloudcode-pa.googleapis.com from the guest" after 60 s) with 8 tests at once, and passed alone.

| | Before (996814a) | After (fef99a1, before 41e70c1) |
|---|---|---|
| Tests | 1775 | 1786 |
| Wall time, 8 at once | 452 s | 323 s |
| Summed test time | 3032 s | 1983 s |
| Passing tests over 60 s | 9 | 1 |

### What made them slow, and what changed

| Commit | Cause | Change | Effect |
|---|---|---|---|
| 78c99cd | A two-machine test (`common::fleet::Fleet`) dropped its control plane before its worker, so each `dine rm` the worker ran on teardown waited 50 s for the stopped control plane | The worker is dropped first | 20 `control_plane` tests and the other fleet tests: about 52 s each to 1 to 12 s |
| fef99a1 | A worker dials an unreachable control plane for 10 s, twice, on each request; a broken self-update build is waited for 60 s | `DINE_CP_CONNECT_MS` and `DINE_UPDATE_COME_UP_MS` (defaults unchanged); the tests that cut the control plane off or install a broken build set 2 s and 10 s, with the same assertions | control plane down: 112 s to 48 s; control plane unreachable: 154 s to 34 s alone (47 s with 8 at once); broken build: 60 s less waiting |
| 41e70c1 | `common::device::send` unwrapped the stream on a connection the worker had just closed with "not a member" (it did not know the new device yet), so `device::add` panicked instead of trying again | That close is an error answer, which `add` waits out | `control_plane::a_worker_fetches_a_refreshed_access_token_it_was_never_told_of` no longer fails when the close wins the race (seen on a GitHub runner) |

### Still long

- `restart_invariants::a_disk_full_for_a_minute_across_restarts_leaves_every_agent_undisturbed`, 69 to 71 s: 60 s of it is the test itself, watching the agents for 20 s after each of three restarts while the disk stays full ("for about a minute"). Shorter windows, or one restart kind per test, would check less, so it stays; it needs a shard to itself, or to start first.
- `handoff_http::an_agent_approved_without_credentials_is_signed_in_to_its_model` stops at its own 60 s wait here (environment).
- `control_plane::with_the_control_plane_down_new_agents_fail_naming_it_and_running_agents_go_on`, 48 s: `dine new` on the worker still waits about 15 s for the dead control plane's kept connection to time out (QUIC idle timeout) before dialling again.
- Seen while measuring, not changed: a worker cut off by an emptied peers file did not reach its control plane again after the file was written back (`restarts_while_the_control_plane_is_unreachable...`: every later request said "no answer"); `dine rm` on a worker whose control plane is down takes 20 s per sandbox.

### After: top 40

| # | Test | Before | After |
|---|---|---|---|
| 1 | `antigravity_session::an_antigravity_agent_keeps_its_sign_in_across_renewals_restarts_and_rollouts` | 28.2 s | 72.8 s (failed) |
| 2 | `restart_invariants::a_disk_full_for_a_minute_across_restarts_leaves_every_agent_undisturbed` | 73.2 s | 70.7 s |
| 3 | `handoff_http::an_agent_approved_without_credentials_is_signed_in_to_its_model` | 60.2 s (failed) | 60.1 s (failed) |
| 4 | `restart_invariants::twenty_restarts_of_every_kind_leave_every_agent_undisturbed` | 55.2 s | 55.5 s |
| 5 | `control_plane::with_the_control_plane_down_new_agents_fail_naming_it_and_running_agents_go_on` | 112.2 s | 48.2 s |
| 6 | `pause::a_sandbox_paused_for_memory_with_unfinished_work_resumes_once_there_is_room` | 46.9 s | 47.0 s |
| 7 | `restart_invariants::restarts_while_the_control_plane_is_unreachable_leave_every_agent_undisturbed` | 153.9 s | 46.6 s |
| 8 | `update::an_update_under_which_an_agents_program_ended_is_put_back_and_the_owner_told` | 48.3 s | 44.8 s |
| 9 | `restart_model_calls::model_calls_keep_the_real_token_across_restarts_while_the_control_plane_is_away` | 93.0 s | 43.4 s |
| 10 | `update::dined_installs_a_newer_signed_build_and_puts_back_one_that_does_not_come_up` | 22.5 s (failed) | 38.0 s |
| 11 | `control_plane::moving_the_control_plane_keeps_every_credential_schedule_workflow_and_profile_file` | 34.8 s | 35.2 s |
| 12 | `pause::a_memory_spike_in_one_sandbox_takes_down_nothing_else` | 34.9 s | 34.9 s |
| 13 | `control_plane::a_handover_that_cannot_read_the_old_database_deletes_nothing_and_says_so` | 34.3 s | 33.9 s |
| 14 | `isolation::a_worker_that_has_not_heard_the_list_of_people_shows_nobody_anything` | 31.2 s | 31.0 s |
| 15 | `control_plane::with_the_control_plane_down_a_restarted_worker_still_serves_its_sandboxes` | 30.2 s | 30.5 s |
| 16 | `restart_invariants::restarts_while_the_control_plane_is_slow_leave_every_agent_undisturbed` | 134.2 s | 27.0 s |
| 17 | `github_usage_daemon::a_session_in_the_app_asks_github_once_for_each_thing_and_says_so` | 25.5 s | 25.5 s |
| 18 | `isolation::a_removed_persons_schedule_starts_nothing_as_them` | 20.6 s | 20.5 s |
| 19 | `device_pairing::an_idle_pair_connection_is_closed` | 20.2 s | 20.2 s |
| 20 | `pause::work_left_in_a_quiet_sandbox_no_longer_keeps_it_from_pausing` | 20.0 s | 20.1 s |
| 21 | `pause::memory_near_the_cap_pauses_the_least_recently_active_idle_sandbox` | 17.9 s | 17.8 s |
| 22 | `units::memory_pressure_warns_then_refuses_new_sandboxes_until_it_eases` | 16.3 s | 16.3 s |
| 23 | `pause::memory_pressure_never_pauses_an_agent_that_has_not_answered_its_message` | 15.6 s | 15.7 s |
| 24 | `isolation::the_watchdog_tells_only_the_sandboxs_owner_what_is_wrong_with_it` | 13.5 s | 13.5 s |
| 25 | `people::a_schedule_is_its_owners_until_shared_to_run_or_edit` | 13.2 s | 13.3 s |
| 26 | `control_plane::a_worker_sandboxs_cluster_calls_never_fail_while_the_workers_dined_restarts` | 63.4 s | 13.0 s |
| 27 | `antigravity_session::an_agent_whose_call_google_refused_refreshes_through_dine_and_carries_on` | 77.9 s (failed) | 12.8 s |
| 28 | `aws_access_key::an_access_key_account_reaches_iam_from_a_sandbox_on_a_worker` | 67.6 s | 12.7 s |
| 29 | `gcp_connect_daemon::one_consent_connects_a_project_that_a_sandbox_then_reaches_with_only_placeholders` | 12.6 s | 12.2 s |
| 30 | `api_guard_sandbox::a_sandboxs_cloudflare_calls_go_through_dines_guard` | 17.3 s | 12.1 s |
| 31 | `control_plane::a_worker_fetches_a_refreshed_access_token_it_was_never_told_of` | 61.7 s | 11.7 s |
| 32 | `aws_access_key::an_access_key_account_reaches_iam_from_a_sandbox_on_the_control_plane` | 16.2 s | 11.4 s |
| 33 | `update::a_build_marked_bad_on_another_machine_is_not_installed` | 14.9 s | 10.8 s |
| 34 | `aws_connect_daemon::a_report_made_while_dined_is_down_connects_once_dined_is_back` | 10.4 s | 10.6 s |
| 35 | `pause::a_working_or_waiting_agent_or_an_attached_terminal_is_never_paused` | 10.5 s | 10.5 s |
| 36 | `control_plane::the_control_plane_imports_both_machines_old_state_and_keeps_both_sides_of_a_conflict` | 15.5 s | 10.4 s |
| 37 | `pause::tight_memory_takes_idle_sandboxes_cache_back_at_once` | 10.2 s | 10.2 s |
| 38 | `finish_work::unpushed_work_is_a_notice_and_nothing_is_typed_into_a_waiting_agent` | 10.1 s | 10.1 s |
| 39 | `recovery::a_stalled_agent_shows_as_stalled_and_rings_the_bell_but_is_left_running` | (new test) | 10.0 s |
| 40 | `recovery::an_agent_dined_cannot_see_is_unknown_never_a_crash` | 9.7 s | 9.9 s |

### Before: top 40

| # | Test | Time |
|---|---|---|
| 1 | `restart_invariants::restarts_while_the_control_plane_is_unreachable_leave_every_agent_undisturbed` | 153.9 s |
| 2 | `restart_invariants::restarts_while_the_control_plane_is_slow_leave_every_agent_undisturbed` | 134.2 s |
| 3 | `control_plane::with_the_control_plane_down_new_agents_fail_naming_it_and_running_agents_go_on` | 112.2 s |
| 4 | `restart_model_calls::model_calls_keep_the_real_token_across_restarts_while_the_control_plane_is_away` | 93.0 s |
| 5 | `antigravity_session::an_agent_whose_call_google_refused_refreshes_through_dine_and_carries_on` | 77.9 s (failed) |
| 6 | `restart_invariants::a_disk_full_for_a_minute_across_restarts_leaves_every_agent_undisturbed` | 73.2 s |
| 7 | `aws_access_key::an_access_key_account_reaches_iam_from_a_sandbox_on_a_worker` | 67.6 s |
| 8 | `preview_fleet::a_preview_of_a_sandbox_on_another_machine_opens_through_the_proxys_machine` | 66.4 s |
| 9 | `control_plane::a_worker_sandboxs_cluster_calls_never_fail_while_the_workers_dined_restarts` | 63.4 s |
| 10 | `control_plane::a_worker_fetches_a_refreshed_access_token_it_was_never_told_of` | 61.7 s |
| 11 | `handoff_http::an_agent_approved_without_credentials_is_signed_in_to_its_model` | 60.2 s (failed) |
| 12 | `control_plane::the_cli_acts_on_another_machine_as_its_own_device` | 56.1 s |
| 13 | `restart_invariants::twenty_restarts_of_every_kind_leave_every_agent_undisturbed` | 55.2 s |
| 14 | `control_plane::a_persons_own_credential_is_refused_for_a_device_started_sandbox_which_keeps_starting` | 55.2 s |
| 15 | `preview_fleet::the_signed_in_owner_opens_a_cli_started_sandbox_on_the_worker_by_its_plain_address` | 53.6 s |
| 16 | `dangling_secrets::a_sandbox_whose_credential_was_removed_while_it_was_stopped_starts_without_it` | 53.0 s |
| 17 | `control_plane::a_refused_proof_does_not_withhold_what_the_sandbox_already_holds` | 52.6 s |
| 18 | `control_plane::a_credential_added_on_a_worker_is_kept_on_the_control_plane_and_reaches_its_sandbox` | 52.5 s |
| 19 | `control_plane::a_worker_cannot_fetch_a_credential_no_sandbox_on_it_holds` | 52.5 s |
| 20 | `control_plane::a_signed_start_with_only_the_sign_in_gets_it_on_a_worker` | 52.3 s |
| 21 | `control_plane::a_worker_starts_chrome_on_a_profile_from_the_control_plane_and_hands_it_back` | 52.2 s |
| 22 | `control_plane::a_run_started_on_a_worker_holds_its_credentials_and_the_worker_cannot_import_grants` | 50.9 s |
| 23 | `update::an_update_under_which_an_agents_program_ended_is_put_back_and_the_owner_told` | 48.3 s |
| 24 | `pause::a_sandbox_paused_for_memory_with_unfinished_work_resumes_once_there_is_room` | 46.9 s |
| 25 | `pause::a_memory_spike_in_one_sandbox_takes_down_nothing_else` | 34.9 s |
| 26 | `control_plane::moving_the_control_plane_keeps_every_credential_schedule_workflow_and_profile_file` | 34.8 s |
| 27 | `control_plane::a_handover_that_cannot_read_the_old_database_deletes_nothing_and_says_so` | 34.3 s |
| 28 | `isolation::a_worker_that_has_not_heard_the_list_of_people_shows_nobody_anything` | 31.2 s |
| 29 | `control_plane::with_the_control_plane_down_a_restarted_worker_still_serves_its_sandboxes` | 30.2 s |
| 30 | `antigravity_session::an_antigravity_agent_keeps_its_sign_in_across_renewals_restarts_and_rollouts` | 28.2 s |
| 31 | `github_usage_daemon::a_session_in_the_app_asks_github_once_for_each_thing_and_says_so` | 25.5 s |
| 32 | `update::dined_installs_a_newer_signed_build_and_puts_back_one_that_does_not_come_up` | 22.5 s (failed) |
| 33 | `isolation::a_removed_persons_schedule_starts_nothing_as_them` | 20.6 s |
| 34 | `device_pairing::an_idle_pair_connection_is_closed` | 20.2 s |
| 35 | `pause::work_left_in_a_quiet_sandbox_no_longer_keeps_it_from_pausing` | 20.0 s |
| 36 | `pause::memory_near_the_cap_pauses_the_least_recently_active_idle_sandbox` | 17.9 s |
| 37 | `api_guard_sandbox::a_sandboxs_cloudflare_calls_go_through_dines_guard` | 17.3 s |
| 38 | `units::memory_pressure_warns_then_refuses_new_sandboxes_until_it_eases` | 16.3 s |
| 39 | `aws_access_key::an_access_key_account_reaches_iam_from_a_sandbox_on_the_control_plane` | 16.2 s |
| 40 | `pause::memory_pressure_never_pauses_an_agent_that_has_not_answered_its_message` | 15.6 s |
