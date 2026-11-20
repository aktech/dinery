# Why work in dine was slow, and what changed

Measured on 2026-12-10 inside a dine sandbox on the fleet's big host ("Box", 24 threads), working on this repo. The sandbox had 14 vCPUs and 16 GB. Builds pinned to 4 CPUs with `taskset` stand in for the old default sandbox. Every number comes from a run noted here; scripts and raw logs were in the session's scratch directory.

## The answer in short

An agent's change took tens of minutes for four reasons. The host being idle did not help, because none of them is about the host's load:

1. **Sandboxes were too small for this repo.** A new sandbox got 4 CPUs and 4 GB. A cold build of dine and its tests needs about 4.8 GB of memory even with only 4 jobs, so agents built with `CARGO_BUILD_JOBS=1`. That advice was also written into the agents' shared memory. A cold build then took **443 s**, against **94 s** with 12 CPUs.
2. **The test suite ran one file at a time, and could not be built with the default settings.** The 182 test files were 182 test binaries, each 447 MB with debug info: about 80 GB of binaries, on a 20 GB disk. They ran one after another and spent most of their time asleep: **1078 s** at a load of about 0.2. Agents ran them with `timeout 1500`.
3. **Every switch between `cargo test` and `cargo test -p dine` rebuilt everything**, 64 to 75 s each time, because the wasm client changed the features of shared dependencies.
4. **Idle sandboxes never gave their memory back.** Agents leave things running: a `python3 -m http.server`, a Chrome, a loop polling CI, and the dine test suite's own `dine-guest services` processes. The idle pause treated each of these as work, forever, so new big sandboxes were refused.

After the fixes, a full cycle on 12 CPUs (cold build of dine and all its tests, then the whole suite) takes about **94 s + 284 s**. Before, it took **443 s + 1078 s**. A plain `cargo test --no-fail-fast` of the workspace, after a one-line change, now takes 308 s on 14 CPUs.

## Fixes, with before and after

| Change | Before | After | Commit |
|---|---|---|---|
| One integration test binary (`tests/main.rs`, `--test it`) | 182 binaries, run one after another: 1012 s summed over the files, 1078 s wall | one binary, tests run in parallel across files: 274 to 293 s | b4eb48f |
| ...its build (debug info off, 14 CPUs / 4 CPUs) | 99 s / 159 s, target/ 9.75 GB | 76 s / 95 s, target/ 4.2 GB | b4eb48f |
| Tests clean up after themselves | 3.2 GB of temp dirs and 617 stand-in VM dirs left in /tmp per run (later runs failed with a full disk); 24 `dine-guest services keep` processes left running; one test waited forever when a run failed | dirs removed when a test passes; keepers end with their test; the wait gives up after 60 s | b4eb48f, b6e6ec9 |
| dine-guest's test session servers end with their test; the hook test polls instead of sleeping | a failed test left its server running for good, holding the run's output open: `cargo test \| tail` never ended (seen: 20 min, until killed) | nothing left; 168 guest tests pass | ba16fab |
| Default sandbox size: half the machine's CPUs (4 to 16), a quarter of its memory (4 to 16 GB); `dine machine set --sandbox-cpus/--sandbox-memory` | 4 CPUs, 4 GB; cold build 443 s at jobs=1 (159 s at jobs=4, peak 4.8 GB) | Box: 12 CPUs, 16 GB; cold build 94 s (peak 4.8 GB) | eb528c3 |
| Dev profile `debug = "line-tables-only"` (built with `-p dine`, 14 CPUs) | cold 125 s, test binary 681 MB, target/ 8.5 GB, rebuild after a one-line edit 12.8 s | cold 78 s, 238 MB, 4.4 GB, 9.4 s | 077032d |
| `default-members` leaves out dine-web | switching between `cargo test` and `-p dine`: 64 to 75 s | 10 s | 077032d |
| Idle pause ends work an idle agent left behind once the sandbox has used under 0.1 CPU for 15 min (`DINE_IDLE_STRAY`) | a sandbox with a leftover server or poller was never paused; while it stayed unpaused it was also checkpointed every 5 s | paused after 2 h idle + 15 min quiet; the log names what it ended | 74a3ed7 |
| Agents are told to stop what they started in the background | nothing told them | a line in `/etc/claude-code/CLAUDE.md` | 8b94de1 |

## Measurements

### The sandbox itself

| What | Measured |
|---|---|
| CPUs | `nproc` 14 (the kernel's command line has `maxcpus=14`), AMD EPYC. Steal 0 to 1% (vmstat). No `cpu.max` or `memory.max` inside the guest |
| Memory | 16 GB, no swap. The balloon has free page reporting on (`page_reporting_order` 9). `virtio_mem` hot-plugs memory (`memhp_default_state=online_movable`). THP: `madvise` |
| Touching memory | the first touch after boot costs **5.3 s/GB**; memory touched again costs 0.28 s/GB. With `MADV_HUGEPAGE`: 2.3 and 0.09 s/GB. The first cold build after boot spent 3 min 44 s of CPU in the kernel against 5 min 11 s of user time; later builds spent 1 min 6 s to 1 min 33 s against 5 min. Asking rustc's jemalloc and glibc's malloc for huge pages (`_RJEM_MALLOC_CONF=thp:always`, `GLIBC_TUNABLES=glibc.malloc.hugetlb=1`) made no measurable difference (86 and 94 s plain, 97 and 91 s with them) |
| Root disk and /workspace | the same overlay, whose upper layer is virtio-blk `vdb` (20 GB, sparse). Sequential write of 1 GiB with fsync: **131 MB/s** on first writes after boot, then 0.95 to 1.1 GB/s. fsync of 4 KiB: p50 3.7 ms, p99 5.6 ms. Creating 20,000 small files: 0.64 s |
| Network | no registry cache, no proxy setting. TLS goes through msb's interception (`/.msb/tls/ca.pem`). `cargo fetch` (744 MB unpacked): 20 s, 18 s of it system time unpacking. `npm ci` cold (75 MB): 7.7 s; warm cache: 5.9 s |

### Rust loops (14 vCPUs unless noted)

- `cargo build`, cold, full debug, first build after boot: **127 s**. The dine lib alone takes 82 s, compiled on one core; nothing else runs for the last 90 s of the build.
- Building one test binary in the old layout: 16.7 s each, of which 70 s was system time (linking 447 MB with lld). Rust 1.100 already links with lld, so mold would not change much.
- Cold build of every test, old layout, jobs=1 on 4 CPUs (the old agent setting): **443 s**, peak 2.2 GB.
- After the changes: `cargo clippy --all-targets` cold 51 s, again with nothing changed 6.4 s, after a one-line change in the dine lib 35 s (it checks the lib and the test crate again). `cargo build` cold 57 s, after a one-line change 6.5 s.
- The suite now: 1309 tests, 274 to 293 s. Its long poles: `control_plane` (272 s summed over its tests, the longest one 121 s), `update::dined_installs…` (87 s), and 10 to 25 s for each of `relay_host`, `device_pairing` (an idle timeout), `github_usage_daemon` and `units`. With `--test-threads 32` it takes 216 s, but 2 to 3 timing-sensitive tests fail, so the default stays.
- Known failures in a sandbox: 24 tests need sshd or PostgreSQL, which the sandbox lacks, or depend on the environment (`pg_proxy` ×10, `db_sandbox` ×3, `ssh_*` ×3, `databases`, `egress_paths`, `people`, `pause`, `relay_daemon`, `agent_defs`, `handoff_http`, `update`). They fail the same way before and after these changes.

### Web loops (from a run in the same sandbox)

| Step | Time |
|---|---|
| `npm test` (1175 tests) | 4.5 s |
| `tsc` | 0.85 s |
| esbuild bundle | 0.75 s |
| `readme-shots.mjs` (14 shots) | 35 s |
| `drawer.mjs` | 8.2 s |
| Chromium launch | 0.1 to 0.5 s |

Most Playwright time is spent in fixed sleeps:

- readme-shots waits 500 ms per shot (7 s, 20% of the run);
- drawer's `settle()` waits 400 ms 16 times (6.4 s of 8 s);
- design-shots waits 600 ms before each of its 94 screenshots per variant, which adds up to about 226 s from the code alone;
- `networkidle` waits cost 9 s over 14 loads.

The web loop is not where agents lose minutes. The Playwright sleeps are the next thing to cut: wait for `document.getAnimations()` to finish instead.

### dine's own overhead (from the code; this sandbox cannot start or time other sandboxes)

- **A new sandbox boots twice.** `msb restore`, then `msb modify --root-disk --max-cpus --max-memory --secret … --restart` (`sandbox.rs:266`, `lifecycle.rs:663`), because the base snapshot's disk is 8 GB and new disks are 20 GB.
- **About 45 guest round trips before the agent starts, all one after another.** Each `msb exec` first runs `msb ls` (`MsbCli::up`, `sandbox.rs:710`), so that is about 90 to 100 msb processes. About 20 of them write one preset file each. `write_files` and `prepare_projects` run twice. On resume, all of it runs again.
- **Polls of each running sandbox.** Ports every 2 s and branches every 4 s, each an `msb ls` plus a new process in the guest. Health every 15 s through the watchdog. In steady state that is about 3 msb processes per second per sandbox.
- **Message delivery** waits up to 1 s for the messages loop, 1 s for the agent to settle, then 0.5 s between paste and Enter.

`scripts/perf-host.sh` measures the host side on a fleet machine: CPUs, pressure, each sandbox unit's limits, write speed where sandbox disks live, and `msb ls` and `msb exec` latency. It could not run from inside a sandbox.

## Decided against, for now

- **A shared build cache across sandboxes** (sccache, or a shared target/). The crate that dominates every build, dine itself (40 to 80 s), changes with every commit, so it would always miss. Dependencies are about 25 s of a cold build. A cache one sandbox writes and another reads would let a hostile sandbox plant code in another's build. Not worth that risk for 25 s.
- **A shared cargo registry** would save the 20 s `cargo fetch` once per sandbox. Unpacked sources in `registry/src` are not checked again after download, so it would have to be read-only to every sandbox and filled by the host. That is worth doing when new sandboxes are frequent; it is not among the big causes.
- **mold**: lld is already the linker.
- **Splitting the dine crate** (113k lines, 82 s on one core) would make cold builds faster still. It is a large refactor, left for later.

## Still open

- **Host-side numbers.** Run `scripts/perf-host.sh` on Box: the sandbox cannot reach the host.
- **Two boots and the serial round trips for each new sandbox.** These are the next thing to fix. Pass the boot maxima and disk size at restore, or build the base with a 20 GB disk. Batch the preset files into one copy.
- **Memory first-touch cost** (5.3 s/GB once per boot or resume). This is libkrun's balloon and host faulting. dine cannot change it from inside the guest; measure it on the host.
