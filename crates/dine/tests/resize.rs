//! Working out a resize before it is applied: live, restart or next start,
//! and what the machine has room for.

use dine::resize::{Facts, cgroup_memory, meminfo, plan, size, vm_stat};
use dine::sandbox::{Host, Kind};
use dine_proto::{Capacity, Resize, ResizeHow, Resources, SandboxState};

const GB: u32 = 1024;

fn capacity() -> Capacity {
    Capacity {
        cpus: 12,
        memory_mib: 16 * GB,
        memory_free_mib: 10 * GB,
        memory_limit_mib: 16 * GB,
        cpus_limit: 48,
        disk_free_mib: 20 * 1024,
        disk_floor_mib: 0,
        others: 2,
        others_cpus: 4,
        others_memory_mib: 6 * GB,
    }
}

/// A running microVM with 2 CPUs and 2 GB that booted with room for the
/// whole machine.
fn running() -> Facts<'static> {
    Facts {
        machine: "lab",
        host: Host::Linux { kvm: true },
        kind: Kind::Msb,
        state: SandboxState::Running,
        current: Resources {
            cpus: 2,
            memory_mib: 2 * GB,
            disk_mib: Some(4 * GB),
        },
        boot_max: Some((12, 16 * GB)),
        memory_used_mib: Some(700),
        capacity: capacity(),
    }
}

fn cpus(n: u32) -> Resize {
    Resize {
        cpus: Some(n),
        ..Resize::default()
    }
}

fn memory(mib: u32) -> Resize {
    Resize {
        memory_mib: Some(mib),
        ..Resize::default()
    }
}

fn disk(mib: u32) -> Resize {
    Resize {
        disk_mib: Some(mib),
        ..Resize::default()
    }
}

#[test]
fn within_what_the_vm_booted_with_it_applies_live() {
    let p = plan(
        &running(),
        &Resize {
            cpus: Some(6),
            memory_mib: Some(4 * GB),
            disk_mib: Some(8 * GB),
        },
    );
    assert_eq!(p.how, ResizeHow::Live, "{p:?}");
    assert_eq!(p.refused, None);
    assert_eq!(p.why, None);
    assert_eq!(
        p.target,
        Resources {
            cpus: 6,
            memory_mib: 4 * GB,
            disk_mib: Some(8 * GB)
        }
    );
    assert_eq!(p.current, running().current);
}

#[test]
fn past_the_boot_limits_it_restarts_and_says_why() {
    let mut f = running();
    f.boot_max = Some((2, 2 * GB));
    let p = plan(&f, &cpus(4));
    assert_eq!(p.how, ResizeHow::Restart);
    let why = p.why.expect("a restart says why");
    assert!(why.contains("2 CPUs"), "{why}");
    let p = plan(&f, &memory(3 * GB));
    assert_eq!(p.how, ResizeHow::Restart);
    assert!(p.why.unwrap().contains("2 GB"));
    // Less is always live: the VM can give CPUs and memory back.
    assert_eq!(plan(&f, &cpus(1)).how, ResizeHow::Live);
    // The app draws where live ends on each slider.
    let p = plan(&f, &Resize::default());
    assert_eq!(
        p.live_max,
        Some(Resources {
            cpus: 2,
            memory_mib: 2 * GB,
            disk_mib: None
        })
    );
    let mut stopped = f.clone();
    stopped.state = SandboxState::Stopped;
    assert_eq!(plan(&stopped, &Resize::default()).live_max, None);
}

#[test]
fn sizes_read_exactly_or_rounded_when_long() {
    assert_eq!(size(512), "512 MB");
    assert_eq!(size(2048), "2 GB");
    assert_eq!(size(1536), "1.5 GB");
    assert_eq!(size(1792), "1.75 GB");
    assert_eq!(size(29871), "29.2 GB");
}

#[test]
fn a_stopped_sandbox_takes_it_on_its_next_start() {
    let mut f = running();
    f.state = SandboxState::Stopped;
    f.memory_used_mib = None;
    assert_eq!(plan(&f, &cpus(8)).how, ResizeHow::NextStart);
}

#[test]
fn the_same_sizes_change_nothing() {
    let p = plan(&running(), &cpus(2));
    assert_eq!(p.how, ResizeHow::Unchanged);
    assert_eq!(p.refused, None);
}

#[test]
fn never_more_cpus_than_the_machine_has() {
    let p = plan(&running(), &cpus(13));
    let why = p.refused.expect("refused");
    assert!(why.contains("lab has 12 CPUs"), "{why}");
}

#[test]
fn memory_other_sandboxes_hold_is_never_promised_twice() {
    // 16 GB in all, 6 GB held by the others: 10 GB at most for this one.
    assert_eq!(plan(&running(), &memory(10 * GB)).refused, None);
    let why = plan(&running(), &memory(11 * GB)).refused.expect("refused");
    assert!(why.contains("6 GB"), "{why}");
    assert!(why.contains("10 GB"), "{why}");
    assert_eq!(running_max().memory_mib, 10 * GB);
}

fn running_max() -> Resources {
    plan(&running(), &Resize::default()).max
}

#[test]
fn cpus_shared_with_other_sandboxes_are_a_warning_not_a_refusal() {
    // The others hold 4 of 12: 10 more makes 14.
    let p = plan(&running(), &cpus(10));
    assert_eq!(p.refused, None);
    assert_eq!(p.how, ResizeHow::Live);
    assert!(
        p.warnings.iter().any(|w| w.contains("14 CPUs")),
        "{:?}",
        p.warnings
    );
    assert!(plan(&running(), &cpus(8)).warnings.is_empty());
}

#[test]
fn a_live_shrink_never_takes_memory_programs_are_using() {
    // 700 MB in use: Linux would kill programs to fit in 768 MB.
    let p = plan(&running(), &memory(768));
    let why = p.refused.expect("refused");
    assert!(why.contains("700 MB"), "{why}");
    assert_eq!(
        p.min.memory_mib, 1024,
        "the slider stops above what is used"
    );
    assert_eq!(plan(&running(), &memory(GB)).refused, None);
    // A restart frees everything, so the same size is fine after one.
    let mut f = running();
    f.boot_max = Some((2, 2 * GB));
    let p = plan(
        &f,
        &Resize {
            cpus: Some(4),
            memory_mib: Some(768),
            disk_mib: None,
        },
    );
    assert_eq!((p.how, p.refused), (ResizeHow::Restart, None));
}

#[test]
fn a_disk_only_grows_and_only_into_free_space() {
    let p = plan(&running(), &disk(2 * GB));
    assert!(p.refused.unwrap().contains("only grows"));
    let p = plan(&running(), &disk(30 * GB));
    let why = p.refused.expect("refused");
    assert!(why.contains("20 GB"), "{why}");
    let p = plan(&running(), &disk(10 * GB));
    assert_eq!((p.how, p.refused), (ResizeHow::Live, None));
    let r = running_max();
    assert_eq!(
        r.disk_mib,
        Some(24 * GB),
        "the disk can take all free space"
    );
    assert_eq!(
        plan(&running(), &Resize::default()).min.disk_mib,
        Some(4 * GB)
    );
}

/// A disk never grows into the space dine keeps free for running agents.
#[test]
fn a_disk_never_grows_into_the_floor_kept_free() {
    let mut f = running();
    f.capacity.disk_floor_mib = 8 * 1024;
    // 20 GB free, 8 GB kept: 12 GB of room, a 4 GB disk grows to 16 GB.
    let why = plan(&f, &disk(18 * GB)).refused.expect("refused");
    assert!(why.contains("8 GB") && why.contains("16 GB"), "{why}");
    assert_eq!(plan(&f, &disk(16 * GB)).refused, None);
    let mut f = running();
    f.capacity.disk_free_mib = 2 * 1024;
    f.capacity.disk_floor_mib = 8 * 1024;
    let why = plan(&f, &disk(5 * GB))
        .refused
        .expect("refused under the floor");
    assert!(why.contains("keeps"), "{why}");
}

#[test]
fn gvisor_sandboxes_restart_for_new_limits_and_have_no_disk_size() {
    let mut f = running();
    f.kind = Kind::Gvisor;
    f.boot_max = None;
    f.current.disk_mib = None;
    assert_eq!(plan(&f, &cpus(1)).how, ResizeHow::Restart);
    let why = plan(&f, &disk(8 * GB)).refused.expect("refused");
    assert!(why.contains("gVisor"), "{why}");
    assert_eq!(plan(&f, &Resize::default()).max.disk_mib, None);
}

#[test]
fn a_sandbox_that_is_busy_or_failed_is_not_resized() {
    for state in [
        SandboxState::Creating,
        SandboxState::Restarting,
        SandboxState::Failed,
    ] {
        let mut f = running();
        f.state = state;
        assert!(plan(&f, &cpus(4)).refused.is_some(), "{state:?}");
    }
}

#[test]
fn vm_stat_gives_a_macs_total_and_available() {
    // `sysctl -n hw.memsize` (16 GiB) and `vm_stat` on an M-series Mac.
    let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                               65536.
Pages active:                            300000.
Pages inactive:                          131072.
Pages speculative:                        16384.
Pages throttled:                              0.
Pages wired down:                        200000.
Pages purgeable:                          10000.
";
    // Available: free, inactive and speculative pages of 16 KiB:
    // 1024 + 2048 + 256 MiB.
    assert_eq!(vm_stat("17179869184\n", vm), Some((16384, 3328)));
    assert_eq!(vm_stat("17179869184\n", "nonsense"), None);
    assert_eq!(vm_stat("", vm), None);
}

#[test]
fn meminfo_gives_total_and_available() {
    let text =
        "MemTotal:       32864256 kB\nMemFree:         3515392 kB\nMemAvailable:   14814208 kB\n";
    assert_eq!(meminfo(text), Some((32094, 14467)));
    assert_eq!(meminfo("nonsense"), None);
}

#[test]
fn memory_moves_in_whole_hotplug_blocks() {
    // microsandbox plugs memory in 128 MiB blocks: 700 MB would become 768.
    let why = plan(&running(), &memory(2 * GB + 700))
        .refused
        .expect("refused");
    assert!(why.contains("128 MB"), "{why}");
    assert_eq!(plan(&running(), &memory(2 * GB + 640)).refused, None);
}

#[test]
fn the_tightest_cgroup_memory_limit_on_the_way_up_counts() {
    let root = std::env::temp_dir().join(format!("dine-cgroup-{}", std::process::id()));
    let leaf = root.join("user.slice/user-1.slice/app.service");
    std::fs::create_dir_all(&leaf).unwrap();
    let put = |dir: &std::path::Path, max: &str, current: &str| {
        std::fs::write(dir.join("memory.max"), max).unwrap();
        std::fs::write(dir.join("memory.current"), current).unwrap();
    };
    put(&leaf, "max\n", "100\n");
    put(
        &root.join("user.slice/user-1.slice"),
        "3221225472\n",
        "1073741824\n",
    );
    put(&root.join("user.slice"), "max\n", "5\n");
    // 3 GiB allowed, 1 GiB used: 3072 MiB in all, 2048 free.
    assert_eq!(
        cgroup_memory(&root, "0::/user.slice/user-1.slice/app.service\n"),
        Some((3072, 2048))
    );
    assert_eq!(cgroup_memory(&root, "0::/elsewhere\n"), None);
    std::fs::remove_dir_all(&root).unwrap();
}

/// A machine with a 28 GB memory cap and 8 CPUs that promises four times
/// its CPUs, can back 56 GB of sandbox memory (as if it had that much), and
/// whose other sandboxes hold 29 GB and 20 CPUs.
fn crowded() -> Facts<'static> {
    let mut f = running();
    f.capacity = Capacity {
        cpus: 8,
        memory_mib: 28 * GB,
        memory_free_mib: 20 * GB,
        memory_limit_mib: 56 * GB,
        cpus_limit: 32,
        others: 12,
        others_cpus: 20,
        others_memory_mib: 29 * GB,
        disk_free_mib: 20 * 1024,
        disk_floor_mib: 0,
    };
    f.boot_max = Some((8, 28 * GB));
    f
}

#[test]
fn the_memory_limit_refuses_and_says_so() {
    let mut f = crowded();
    f.capacity.memory_free_mib = 40 * GB;
    // 56 GB in all, 29 GB held: 27 GB at most.
    let why = plan(&f, &memory(28 * GB)).refused.expect("refused");
    assert!(why.contains("56 GB") && why.contains("27 GB"), "{why}");
}

#[test]
fn memory_is_never_granted_beyond_what_is_free_right_now() {
    let mut f = crowded();
    f.capacity.memory_free_mib = 3 * GB;
    // 2 GB now, 3 GB free: at most 5 GB can be backed this moment.
    assert_eq!(plan(&f, &memory(5 * GB)).refused, None);
    let p = plan(&f, &memory(6 * GB));
    let why = p.refused.expect("refused");
    assert!(why.contains("3 GB free") && why.contains("5 GB"), "{why}");
    assert_eq!(p.max.memory_mib, 5 * GB);
}

#[test]
fn cpus_are_promised_up_to_the_cpu_ratio() {
    // 32 promised in all, 20 held: 12 at most, though the machine has 8.
    let f = crowded();
    assert_eq!(plan(&f, &cpus(8)).refused, None);
    let mut f = crowded();
    f.capacity.others_cpus = 28;
    let why = plan(&f, &cpus(8)).refused.expect("refused");
    assert!(why.contains("32 CPUs") && why.contains("28 CPUs"), "{why}");
    assert_eq!(plan(&f, &cpus(4)).refused, None);
}

// A new sandbox gets a real share of the machine for builds and tests: half
// its CPUs (4 at least, 16 at most) and a quarter of its memory (4 GB at
// least, 16 GB at most), never past what the machine can give one sandbox.
#[test]
fn a_new_sandbox_gets_a_share_of_the_machine_but_never_past_it() {
    use dine::resize::default_size;
    let none = (None, None);
    // The fleet's big host: 24 threads, 94 GB.
    assert_eq!(default_size(80 * GB, 24, 94 * GB, none), (12, 16 * GB));
    // A 16 GB laptop with 8 threads.
    assert_eq!(default_size(14 * GB, 8, 16 * GB, none), (4, 4 * GB));
    // A 32-core, 64 GB workstation.
    assert_eq!(default_size(56 * GB, 32, 64 * GB, none), (16, 16 * GB));
    // A small machine: its CPUs, what one sandbox can have.
    assert_eq!(default_size(2 * GB + 100, 1, 4 * GB, none), (1, 2 * GB));
    assert_eq!(default_size(3 * GB, 2, 4 * GB, none), (2, 3 * GB));
}

// `dine machine set --sandbox-cpus/--sandbox-memory` replaces the share,
// still within the machine.
#[test]
fn a_machines_own_new_sandbox_size_wins_within_the_machine() {
    use dine::resize::default_size;
    assert_eq!(
        default_size(80 * GB, 24, 94 * GB, (Some(20), Some(32 * GB))),
        (20, 32 * GB)
    );
    assert_eq!(
        default_size(80 * GB, 24, 94 * GB, (Some(2), None)),
        (2, 16 * GB)
    );
    assert_eq!(
        default_size(10 * GB, 8, 16 * GB, (Some(64), Some(32 * GB))),
        (8, 10 * GB)
    );
}

#[test]
fn overcommit_ratios_come_from_the_environment_or_fall_back() {
    use dine::resize::ratio;
    assert_eq!(ratio(Some("3.5"), 2.0), 3.5);
    assert_eq!(ratio(None, 2.0), 2.0);
    assert_eq!(ratio(Some("fast"), 2.0), 2.0);
    assert_eq!(
        ratio(Some("0.5"), 2.0),
        1.0,
        "never promise less than the machine has"
    );
}

#[test]
fn a_macs_boot_maximum_stays_where_hypervisor_framework_can_map_it() {
    use dine::resize::{Machine, boot_max};
    let machine = |gb: u32| Machine {
        cpus: 16,
        memory_mib: gb * GB,
        memory_free_mib: gb * GB,
        disk_free_mib: 0,
    };
    // A 64 GB Mac: the whole machine (64 GB) failed to map; 61 GB is the most.
    assert_eq!(
        boot_max(Host::MacOs, &machine(64), 4, 8 * GB),
        (16, 61 * GB)
    );
    assert_eq!(
        boot_max(Host::MacOs, &machine(128), 4, 8 * GB),
        (16, 61 * GB)
    );
    // A smaller Mac still gets the whole machine.
    assert_eq!(
        boot_max(Host::MacOs, &machine(16), 4, 8 * GB),
        (16, 16 * GB)
    );
    // Linux is unchanged: the whole machine, or the sandbox's own size if larger.
    assert_eq!(
        boot_max(Host::Linux { kvm: true }, &machine(64), 4, 8 * GB),
        (16, 64 * GB)
    );
    assert_eq!(
        boot_max(Host::Linux { kvm: true }, &machine(8), 32, 12 * GB),
        (32, 12 * GB)
    );
}

#[test]
fn a_mac_refuses_to_grow_a_sandbox_past_what_its_hypervisor_maps() {
    let big = Capacity {
        cpus: 16,
        memory_mib: 128 * GB,
        memory_free_mib: 120 * GB,
        memory_limit_mib: 115 * GB,
        cpus_limit: 64,
        others: 0,
        others_cpus: 0,
        others_memory_mib: 0,
        ..capacity()
    };
    let on = |host| Facts {
        host,
        capacity: big,
        ..running()
    };
    assert_eq!(plan(&on(Host::MacOs), &memory(61 * GB)).refused, None);
    let why = plan(&on(Host::MacOs), &memory(64 * GB))
        .refused
        .expect("refused");
    assert!(why.contains("61 GB"), "{why}");
    assert_eq!(
        plan(&on(Host::Linux { kvm: true }), &memory(64 * GB)).refused,
        None
    );
}
