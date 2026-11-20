//! Admission counts what running sandboxes really hold (their measured
//! working set plus headroom, never past their limit), not their full
//! size, and a refusal says which sandboxes hold the memory.

use dine::admission::{Budget, Holder};
use dine::memory::reserved;

const GIB: u32 = 1024;

/// The live case: 64.8 GiB host, 8 sandboxes of 4 GiB and 2 of 8 GiB, which
/// at full size hold about 53 GiB, while together they use about 29 GiB.
fn the_full_machine() -> (Budget, Vec<Holder>) {
    let budget = Budget::new(66355, None);
    let mut holders = vec![];
    for i in 0..8 {
        holders.push(Holder {
            sandbox: format!("s{i}"),
            name: format!("repo-{i}"),
            reserved_mib: reserved(Budget::cost(4 * GIB), Some(2600)),
            used_mib: Some(2600),
            idle: i < 4,
        });
    }
    for i in 8..10 {
        holders.push(Holder {
            sandbox: format!("s{i}"),
            name: format!("repo-{i}"),
            reserved_mib: reserved(Budget::cost(8 * GIB), Some(4200)),
            used_mib: Some(4200),
            idle: false,
        });
    }
    (budget, holders)
}

#[test]
fn a_machine_with_more_sandboxes_than_fit_at_full_size_admits_by_working_set() {
    let (budget, holders) = the_full_machine();
    let full = 8 * Budget::cost(4 * GIB) + 2 * Budget::cost(8 * GIB);
    // Three more 4 GiB sandboxes would not fit at full size...
    assert!(full + 3 * Budget::cost(4 * GIB) > budget.available_mib());
    // ...but they fit next to what the ten really hold.
    let mut all = holders;
    for i in 0..3 {
        budget
            .admit("machine-a", &all, 4 * GIB)
            .unwrap_or_else(|e| panic!("sandbox {i} refused: {e}"));
        all.push(Holder {
            sandbox: format!("new{i}"),
            name: "new".into(),
            reserved_mib: reserved(Budget::cost(4 * GIB), None),
            used_mib: None,
            idle: false,
        });
    }
}

#[test]
fn a_sandbox_not_measured_yet_holds_its_full_limit() {
    assert_eq!(reserved(4608, None), 4608);
}

#[test]
fn a_measured_sandbox_holds_its_working_set_and_headroom_never_past_its_limit() {
    let r = reserved(4608, Some(1000));
    assert!(r > 1000 && r < 4608, "{r}");
    assert_eq!(reserved(4608, Some(4500)), 4608);
}

#[test]
fn a_refusal_names_the_sandboxes_holding_memory_and_offers_to_pause_idle_ones() {
    let (budget, holders) = the_full_machine();
    let err = budget.admit("machine-a", &holders, 48 * GIB).unwrap_err();
    assert!(err.contains("cannot back"), "{err}");
    for h in &holders {
        assert!(err.contains(&h.sandbox), "{} missing: {err}", h.sandbox);
    }
    assert!(err.contains("dine pause"), "{err}");
    // The idle ones are the ones offered.
    assert!(err.contains("s0") && err.contains("idle"), "{err}");
}
