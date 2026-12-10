# Sandboxes outlive dined

Agents are independent of dined. dined is the controller and the UI's server; a dined crash, `kill -9`, restart, deploy or OOM kill never stops, restarts or interrupts a sandbox or an agent.

## What went wrong before

microsandbox boots a VM by forking `msb machine` from the `msb` command that started it (`msb restore`, `msb start`, `msb modify --restart`), and gVisor forks its sandbox from `runsc run`. A forked process stays in its parent's cgroup, so every VM dined started lived in `dined.service`'s cgroup. With many sandboxes the cgroup reached its memory limit, the kernel OOM-killed one VM, systemd marked `dined.service` failed (`OOMPolicy=stop`, the default) and stopped the whole unit, killing every VM in it. `Restart=on-failure` brought dined back, and dined resumed every agent with `claude --resume`, which showed each session as interrupted.

## How it works now

- **One unit per sandbox.** Every backend command that can boot a VM runs as `systemd-run --user --scope --slice=dine-sandboxes.slice --unit=<sandbox>-<ms>-<n>.scope -p MemoryMax=… -p MemoryHigh=… -- msb …` (`crates/dine/src/units.rs`). The VM it forks is born in that scope, never in `dined.service`. Each boot gets a new scope name, because `msb modify --restart` boots the new VM while the old one may still hold the previous scope. Run as root (gVisor hosts), the same goes to the system manager.
- **Limits from the sandbox's size.** `MemoryMax` is the guest memory plus 512 MiB for the VM's own memory (the VMM, the network stack and TLS proxy in `msb machine`); `MemoryHigh` is 128 MiB below it, so the kernel throttles and reclaims page cache before it kills. An OOM in one sandbox kills only that sandbox. A live memory resize moves the scope's limits with `systemctl --user set-property --runtime` (raised before the guest grows, lowered after it shrinks).
- **Agents live in the sandbox.** An agent and its terminal are a `dine-guest session` inside the VM, started as an msb runtime job. `msb exec --stream … dine-guest session attach` processes on the host are disposable viewers that stay in `dined.service`; they end with dined and nothing in the sandbox notices.
- **dined restarting.** For each workspace it finds Running or Restarting whose VM still runs, dined moves the VM into a scope of its own if it is not in one, sets the record to Running and watches it again. It never boots, restarts or resumes it, and never resumes an agent in it; it only clones projects whose clone never finished and launches agents that were saved but never launched. The one exception: a rebuild cut short after the VM was restored from its snapshot (`recovery` set), which holds no agent yet; it is finished so the snapshot is never restored over newer work. Only a sandbox whose VM is not running (a host reboot, a VM that crashed) is booted again and its agents resumed.
- **Secrets.** msb's TLS proxy, which swaps placeholders for real values, runs inside `msb machine`, so it lives in the sandbox's scope with the real values it read from its environment at boot. dined restarting never touches it. A creation cut short (dined gone between `msb restore` and the `msb modify --secret … --restart` that follows) is booted again from the base when it resumes, so it always gets its secrets ([deploy.md](../deploy.md#restarts-keep-sandboxes-and-agents-running)).
- **Admission and overcommit.** Sandboxes are admitted by what they use, not by their limits, with safeguards so a sandbox that grows never takes down the machine: see [Memory overcommit](#memory-overcommit). CPUs are still promised up to `DINE_CPU_OVERCOMMIT` (default 4) times the machine's: sharing CPUs slows sandboxes, it never kills them.
- **Without systemd** (a container, a test host) dined says at start that sandboxes share its fate, and boots them where it runs. `DINE_SANDBOX_UNITS=systemd|inline` forces either; by default dined makes and ends one empty test scope at start and uses systemd when that works.

## Memory overcommit

Most agents use a fraction of their size: on one fleet machine, running sandboxes counted at their limits held 64.75 GB of the 64.8 GB it gives them while their scopes used 15.7 GB together (each idle agent 0.7 to 0.9 GB, the busiest 4 GB), so `dine new` was refused with some 50 GB unused. So dine admits by measured use and keeps limits as ceilings, the way Kubernetes schedules by requests and lets pods burst to their limits [k8s-reserve], and the way Firecracker hosts run at up to 10x memory oversubscription [firecracker]. Overcommit is a statistical bet: it is safe only with the safeguards below, each of which works alone.

### What a sandbox counts as

Every 5 s dined reads each sandbox's working set: its scope's `memory.current` less `inactive_file` (file cache the kernel drops first), the same signal kubelet evicts on [k8s-eviction]. Scopes sit in `dine.slice/dine-sandboxes.slice` (systemd nests a slice whose name has a dash in the slice named by what comes before it, systemd.slice(5)). Admission counts a sandbox at its peak over the last 30 minutes plus a quarter (at least 512 MiB) of headroom, never past its limit. A sandbox whose VM booted less than 10 minutes ago (`DINE_MEMORY_WARMUP`) counts at its full limit, because it has not grown yet. The boot time comes from the scope's name (`<sandbox>-<ms>-<n>.scope`), so a dined restart or deploy does not reset it. The sum may not pass what the machine gives sandboxes: its memory, or the cgroup limit dined runs under when lower, less a reserve for dined and the host (a tenth, at least 1 GiB; `DINE_MEMORY_RESERVE=4096M`). A new sandbox, a start and a boot that would pass it are refused before anything boots, naming every holder with what it holds and uses, under one lock so two never take the last room together.

Before 2026-11-27 dined looked for `dine-sandboxes.slice` next to its own unit instead of inside `dine.slice`, measured nothing, and counted every sandbox at its full limit ("not measured yet"). `the_sandbox_slice_is_found_nested_in_its_parent_slice` and the admission tests now use systemd's real layout.

### Safeguards, from the first line to the last

1. **Each sandbox is capped and throttled on its own.** Its scope's `MemoryMax` (cgroup `memory.max`) is its size plus 512 MiB for the VM itself. Past it the kernel OOM-kills that scope only, never another. `MemoryHigh` (`memory.high`) is 128 MiB below it: past that the kernel throttles the sandbox and reclaims its cache first, and never kills for it [cgroup-v2]. Kubernetes' MemoryQoS uses `memory.high` the same way [k8s-memqos].
2. **dined and the relay are protected.** On every start under systemd dined sets, at runtime, `MemoryMin=1G` on `dined.service` and `MemoryMin=256M` on `dine-relay.service`, plus `ManagedOOMPreference=avoid` on both, whoever wrote the unit files (`units::PROTECTED`). `memory.min` is memory the kernel never reclaims from them to make room for a sibling [cgroup-v2]. Protection only holds within an ancestor's own: it guards against reclaim inside the user manager (a `MemoryMax` on `user@.service`), and against reclaim for the whole machine only as far as the user slice is protected. `avoid` means systemd-oomd takes them only when nothing else is left [systemd-oomd]. Meta protects its main workload with `memory.min`/`memory.low` the same way [fbtax2].
3. **The kernel's OOM killer takes a sandbox first.** Every process in a sandbox's scope gets `oom_score_adj` 500, raised on each sample, so VMs booted, adopted or left by an older dined all get it. dined, the relay and the host's services stay at 0, so when the whole machine runs out the kernel kills a VM, never one of them. A user may raise its processes' scores but not lower them, so dine raises the sandboxes' scores rather than lowering dined's. Kubernetes does the same for pods that may use more than they asked for (BestEffort 1000, Burstable up to 999) [k8s-qos].
4. **Pressure is detected before anything is killed.** Each sample also reads PSI (`memory.pressure`) of the cgroup of the service manager that holds dined and every sandbox (`user@<uid>.service`). Its `some avg10` is the share of the last 10 s in which some task waited for memory, and `full avg10` the share in which every task waited at once [psi]. dined turns that and the working sets into a level:
   - **ok**;
   - **tight**: sandboxes use 80% of what the machine gives them, or `some avg10` is 20% or more. `dine ls` and the app warn. Every sandbox with no agent working or starting drops its guest's page cache at once instead of after 10 quiet minutes (`DINE_IDLE_RECLAIM`), and its balloon device reports the freed pages to the host ([pause.md](../pause.md#idle-pause));
   - **high**: sandboxes use all but a twentieth (at least 256 MiB) of what the machine gives them, or `full avg10` is 10% or more. No sandbox boots (a new one, a start, a wake), with "under memory pressure" and the numbers. A sandbox that must come back (it crashed, or dined found it down) waits, Restarting, and tries every 5 s instead of failing. Each sample pauses one more pausable sandbox, least recently active first and one serving a port last ([pause.md](../pause.md#idle-pause)).
   Thresholds sit well below systemd-oomd's default kill point (`full` 60% over 30 s) [oomd-conf], so dine acts long before oomd or the kernel would.
5. **Last resort: pause, never kill, never lose work.** A pause saves a checkpoint of the sandbox's projects, then stops its VM and keeps its disk; it starts again on its own when anything needs it, its agents in their own conversations. It never touches a sandbox whose agent is working, waiting for input, starting or stalled, or with a terminal attached, a request or a scheduled run in progress ([pause.md](../pause.md#when-a-sandbox-may-be-paused)). When nothing can be paused, the sandboxes' own `memory.max` and the OOM scores above still keep any kill inside the sandbox that grew.

### Numbers people see

`dine ls` prints each sandbox's HELD (what admission counts it as holding), USED (its working set) and LIMIT, then the machine, for example "Memory: sandboxes hold 18 GB and use 15.7 GB of the 64.8 GB this machine gives them (72 GB of memory, less 7.2 GB kept for the host).", followed by a warning line when the level is tight or high. `Request::List` carries the same as `MachineMemory`, and the usage stream as `memory.reserved_mib`, `sandboxes_used_mib`, `limit_mib` and `pressure` ([usage.md](../usage.md)). The app's memory card and sidebar meter show them and turn amber when tight and red under pressure, with what dine does about it.

### What dine does not do, and why

- **No inflating balloon.** microsandbox's VMM, libkrun, has virtio-balloon free page reporting only (the guest tells the host which pages are free, and the host drops them with `MADV_DONTNEED`), no inflate or deflate [libkrun]. Reporting is what dine relies on: idle reclaim frees guest page cache so it can be reported. Firecracker and Cloud Hypervisor offer an inflating balloon too [fc-balloon] [ch-balloon], but the guest driver is untrusted, so a host must still assume each VM may use its full size, which `memory.max` enforces here.
- **No KSM.** Merging identical pages across VMs saves memory but leaks, through copy-on-write timing, what another tenant's VM runs [ksm] [ksm-attack], and the Firecracker paper recommends turning it off on multi-tenant hosts [firecracker]. Sandboxes hold different owners' code and credentials, so dine leaves KSM off (systemd's `MemoryKSM=` stays unset).
- **No swap or zswap set up by dine.** Swap and zswap would let a host overcommit further (Meta's TMO saves 20 to 32% of memory with PSI-driven offload [tmo]), but they belong to the host's operator, not to dine: a sandbox scope is only limited by `memory.swap.max` if the host has swap at all.
- **No systemd-oomd dependence.** dined acts on PSI itself, earlier than oomd's defaults, and only by pausing. Where oomd runs, `ManagedOOMPreference=avoid` keeps it off dined and the relay.

### Sources

- [cgroup-v2] Linux kernel, Control Group v2, memory controller: https://docs.kernel.org/admin-guide/cgroup-v2.html
- [psi] Linux kernel, PSI, Pressure Stall Information: https://docs.kernel.org/accounting/psi.html
- [systemd-oomd] https://www.freedesktop.org/software/systemd/man/latest/systemd-oomd.service.html and systemd.resource-control(5): https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html
- [oomd-conf] oomd.conf(5), `DefaultMemoryPressureLimit=60%`, `DefaultMemoryPressureDurationSec=30s`: https://www.freedesktop.org/software/systemd/man/latest/oomd.conf.html
- [k8s-reserve] Kubernetes, Reserve Compute Resources for System Daemons: https://kubernetes.io/docs/tasks/administer-cluster/reserve-compute-resources/
- [k8s-qos] Kubernetes, Pod Quality of Service Classes: https://kubernetes.io/docs/concepts/workloads/pods/pod-qos/
- [k8s-eviction] Kubernetes, Node-pressure Eviction: https://kubernetes.io/docs/concepts/scheduling-eviction/node-pressure-eviction/
- [k8s-memqos] Kubernetes blog, Quality-of-Service for Memory Resources: https://kubernetes.io/blog/2023/05/05/qos-memory-resources/
- [fbtax2] Meta, cgroup2 resource control results (fbtax2): https://facebookmicrosites.github.io/cgroup2/docs/fbtax-results.html
- [tmo] Weiner et al., TMO: Transparent Memory Offloading in Datacenters, ASPLOS 2022: https://dl.acm.org/doi/10.1145/3503222.3507731
- [firecracker] Agache et al., Firecracker: Lightweight Virtualization for Serverless Applications, NSDI 2020: https://www.usenix.org/system/files/nsdi20-paper-agache.pdf
- [fc-balloon] Firecracker, ballooning: https://github.com/firecracker-microvm/firecracker/blob/main/docs/ballooning.md
- [ch-balloon] Cloud Hypervisor, balloon: https://github.com/cloud-hypervisor/cloud-hypervisor/blob/main/docs/balloon.md
- [libkrun] libkrun README (virtio-balloon, free-page reporting only): https://github.com/containers/libkrun
- [ksm] Linux kernel, Kernel Samepage Merging: https://docs.kernel.org/admin-guide/mm/ksm.html
- [ksm-attack] Irazoqui et al., Wait a minute! A fast, Cross-VM Attack on AES: https://eprint.iacr.org/2014/435.pdf

### Tested how

- `crates/dine/tests/units.rs`: the slice is found where systemd nests it; more sandboxes than fit at full size are admitted by working set, and `dine ls` shows HELD, USED and LIMIT; after a dined restart a sandbox booted an hour ago counts by its working set at once and one booted now at its full limit; sandbox processes get `oom_score_adj` 500 and dined and the relay `MemoryMin` and `avoid`; PSI warns (tight), then refuses a start (high), then lets it start once it eases.
- `crates/dine/tests/pause.rs`: memory near the cap pauses the least recently active idle sandbox; tight memory drops an idle sandbox's page cache at once; and the stress case `a_memory_spike_in_one_sandbox_takes_down_nothing_else` (below).
- The stress case: seven sandboxes, one with a working agent whose working set climbs to its limit while PSI reports thrashing, another working agent, one with a terminal attached and four idle. Checked all along: dined answers, and the other working and the attached sandboxes keep running, are never paused and never rebooted. Every idle sandbox is paused for memory, each checkpointed first, its agent still idle. `dine new` is refused "under memory pressure". The kernel then kills the spiking VM: nothing else changes, and once pressure eases it comes back on its own. The machine's kernel behaviour itself (that `memory.max` kills only inside the scope, and that `oom_score_adj` steers the global OOM killer) is the kernel's documented contract [cgroup-v2]; the tests run against stand-ins for msb and the cgroup tree, because the build machine has neither KVM nor systemd.

## Moving existing sandboxes

Nothing to do. The first dined with this change moves every running VM it finds outside `dine-sandboxes.slice` into a new scope of its own with systemd's `StartTransientUnit` (`busctl --user call … PIDs au …`), with limits from the sandbox's size. The VM keeps running and its agents never notice. A VM that cannot be moved (for example no user D-Bus) stays in `dined.service`, dined logs why, and the VM moves at its next boot, which goes through `systemd-run`. gVisor sandboxes move at their next boot.

Admission never stops a running sandbox. A host that was overcommitted before (say 22 sandboxes of 4 GB under a 48 GB user slice) keeps all of them running; new sandboxes and starts are refused until enough of them stop to fit. Until then the user slice's own limit can still be reached, but its OOM kill now takes one sandbox's scope, never dined or the others' units.

Check it on a host: `systemctl --user status dine-sandboxes.slice` lists one scope per running sandbox, and `systemctl --user status dined.service` lists only dined and viewer processes.

## dined.service

`install.sh` writes it with `KillMode=process` (a stop or restart signals only dined itself) and `OOMPolicy=continue` (a helper dined runs, such as `git` or an attach, being OOM-killed does not stop dined). `Restart=on-failure` stays: a restarted dined finds every sandbox where it was.

## What a deploy must never do

The deploy (here `scripts/deploy-receive.sh`; the host playbook lives in another repository) may restart `dined.service` as often as it likes. It must never:

- stop, restart or kill `dine-sandboxes.slice` or any `dine-*.scope` (that stops sandboxes and their agents);
- change `dined.service` to `KillMode=control-group` or `mixed` before every VM has left it (check `systemctl --user status dined.service`); after that it is harmless, but `process` is what `install.sh` writes;
- set a `MemoryMax` on `dined.service` meant for sandboxes, or move sandboxes back into it;
- end the user's systemd manager: `loginctl terminate-user`, disabling lingering, or `systemctl --user exit` stop every scope with it.

## Tested how

`crates/dine/tests/units.rs` runs the real `dine daemon` and `MsbCli` against stand-ins for `msb`, `systemd-run`, `systemctl` and `busctl`, because the machine this was built on has neither KVM nor systemd. The stand-ins model cgroup membership: a process belongs to the unit in its inherited `FAKE_UNIT` variable or the unit `busctl` moved it to, and otherwise to `dined.service`; killing a unit kills every process in it, as systemd does. A test that boots a VM without a unit shows it dies with `dined.service`, so the model tells the two apart. The tests check:

- a VM booted through `MsbCli` is in its own scope under `dine-sandboxes.slice` with `MemoryMax` from its size, and survives killing `dined.service`;
- a VM already in `dined.service` is adopted into its own scope without being restarted;
- `kill -9` of dined plus killing everything left in `dined.service` leaves VMs and agent sessions running, and the dined that comes back starts, restarts, resumes, copies into and stops nothing (Running and Restarting records both);
- an OOM kill of one sandbox's unit leaves the other sandbox, its agent and dined running, and each unit's limit follows its own size;
- a live memory change moves the unit's limits;
- a new sandbox and a start that the host cannot back are refused with "cannot back" before anything boots;

Not run yet: the same on a host with KVM and systemd. To do it there: start a sandbox, then `systemctl --user kill -s KILL dined.service; systemctl --user stop dined.service`; `msb ls` must still show the sandbox running and `dine attach` (after `systemctl --user start dined.service`) the agent where it was, with no `--resume` in `journalctl --user -u dined`.
