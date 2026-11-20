//! What an agent inside a sandbox may reach with `dine`, and how far it may
//! go on starting more sandboxes.

use dine::delegate::{admit, check_level, child_of, may_reach};
use dine_proto::SandboxState;
use dine_proto::delegate::{Caller, MAX_DEPTH, MAX_LIVE_CHILDREN, Parent, SandboxRequest};

const HERE: &str = "machine-a";
const THERE: &str = "machine-b";

/// A sandbox at `depth` whose owner allowed it to start agents
/// `delegate` levels down.
fn allowed(depth: u8, delegate: u8) -> Caller {
    Caller {
        machine: HERE.into(),
        workspace: "parent01".parse().unwrap(),
        depth,
        owner: None,
        delegate,
    }
}

fn caller(depth: u8) -> Caller {
    allowed(depth, MAX_DEPTH - depth)
}

fn started_by(machine: &str, workspace: &str) -> Parent {
    Parent {
        machine: machine.into(),
        agent: workspace.parse().unwrap(),
        depth: 1,
    }
}

#[test]
fn a_sandbox_reaches_itself_on_its_own_machine_only() {
    let me = caller(0);
    assert!(may_reach(&me, HERE, &me.workspace, None));
    // The same id elsewhere is some other sandbox.
    assert!(!may_reach(&me, THERE, &me.workspace, None));
}

#[test]
fn a_sandbox_reaches_the_children_it_started_on_any_machine() {
    let me = caller(0);
    let child = "child001".parse().unwrap();
    for machine in [HERE, THERE] {
        assert!(may_reach(
            &me,
            machine,
            &child,
            Some(&started_by(HERE, "parent01"))
        ));
    }
    // A child's other agents count: the parent is named by its workspace.
    assert!(may_reach(
        &me,
        THERE,
        &child,
        Some(&started_by(HERE, "parent01.2"))
    ));
}

#[test]
fn a_sandbox_never_reaches_sandboxes_it_did_not_start() {
    let me = caller(0);
    let other = "other001".parse().unwrap();
    // Started by a person.
    assert!(!may_reach(&me, HERE, &other, None));
    // Started by another sandbox.
    assert!(!may_reach(
        &me,
        HERE,
        &other,
        Some(&started_by(HERE, "sibling1"))
    ));
    // Started by a sandbox with the same id on another machine.
    assert!(!may_reach(
        &me,
        HERE,
        &other,
        Some(&started_by(THERE, "parent01"))
    ));
}

#[test]
fn grandchildren_belong_to_the_child_that_started_them() {
    let me = caller(0);
    let grandchild = "grand001".parse().unwrap();
    let parent = Parent {
        machine: HERE.into(),
        agent: "child001".parse().unwrap(),
        depth: 2,
    };
    assert!(!may_reach(&me, HERE, &grandchild, Some(&parent)));
}

#[test]
fn a_sandbox_whose_owner_did_not_allow_it_starts_nothing_and_is_answered_nothing() {
    let off = allowed(0, 0);
    let refused = child_of(&off, 0).unwrap_err();
    assert!(
        refused.contains("Allow agents to start other agents"),
        "{refused}"
    );
    for req in delegation_requests() {
        assert!(admit(&off, &req).is_err(), "{req:?}");
        assert!(admit(&allowed(0, 1), &req).is_ok(), "{req:?}");
    }
}

/// The pipe also carries what every agent may do, delegating or not.
#[test]
fn notifications_and_documents_need_no_permission_to_delegate() {
    let off = allowed(0, 0);
    let notify: SandboxRequest = serde_json::from_str(r#"{"op":"notify","text":"done"}"#).unwrap();
    assert!(admit(&off, &notify).is_ok());
    assert!(admit(&off, &SandboxRequest::ArtifactList).is_ok());
}

fn delegation_requests() -> Vec<SandboxRequest> {
    let spec = dine_proto::AgentSpec {
        harness: dine_proto::Harness::Claude,
        prompt: None,
    };
    vec![
        SandboxRequest::New {
            projects: vec![],
            agent: spec.clone(),
            machine: None,
            from: None,
        },
        SandboxRequest::List,
        SandboxRequest::AddAgent {
            workspace: "child001".parse().unwrap(),
            agent: spec,
        },
        SandboxRequest::Show {
            agent: "child001".parse().unwrap(),
            lines: 10,
        },
        SandboxRequest::Send {
            agent: "child001".parse().unwrap(),
            text: "go on".into(),
        },
    ]
}

/// A machine that does not know the setting sends no `delegate`: off.
#[test]
fn a_caller_that_does_not_say_is_not_allowed() {
    let c: Caller = serde_json::from_str(
        r#"{"machine":"machine-a","workspace":"parent01","depth":0,"owner":null}"#,
    )
    .unwrap();
    assert_eq!(c.delegate, 0);
    assert!(admit(&c, &SandboxRequest::List).is_err());
}

#[test]
fn children_do_not_inherit_the_permission_unless_grandchildren_were_allowed() {
    // Children only: the child itself may start nothing.
    let child = child_of(&allowed(0, 1), 0).unwrap();
    assert_eq!((child.depth, child.delegate), (1, 0));
    // Grandchildren allowed: the child may start children, they nothing.
    let child = child_of(&allowed(0, 2), 0).unwrap();
    assert_eq!((child.depth, child.delegate), (1, 1));
    let grandchild = child_of(&allowed(1, 1), 0).unwrap();
    assert_eq!((grandchild.depth, grandchild.delegate), (2, 0));
}

#[test]
fn the_depth_limit_holds_whatever_the_setting_says() {
    let refused = child_of(&allowed(MAX_DEPTH, 1), 0).unwrap_err();
    assert!(
        refused.contains("depth") && refused.contains(&MAX_DEPTH.to_string()),
        "{refused}"
    );
}

#[test]
fn an_owner_may_allow_only_as_many_levels_as_the_depth_limit_leaves() {
    assert!(check_level(0, 0).is_ok());
    assert!(check_level(0, MAX_DEPTH).is_ok());
    assert!(check_level(0, MAX_DEPTH + 1).is_err());
    assert!(check_level(1, 1).is_ok());
    assert!(check_level(1, 2).is_err());
    assert!(check_level(MAX_DEPTH, 0).is_ok());
}

#[test]
fn a_sandbox_may_have_only_so_many_live_children() {
    assert!(child_of(&caller(0), MAX_LIVE_CHILDREN - 1).is_ok());
    let refused = child_of(&caller(0), MAX_LIVE_CHILDREN).unwrap_err();
    assert!(
        refused.contains(&MAX_LIVE_CHILDREN.to_string()) && refused.contains("dine ls"),
        "{refused}"
    );
}

#[test]
fn only_sandboxes_that_run_or_are_on_their_way_count_as_live() {
    use dine::delegate::is_live;
    assert!(is_live(SandboxState::Creating));
    assert!(is_live(SandboxState::Running));
    assert!(is_live(SandboxState::Restarting));
    assert!(!is_live(SandboxState::Stopped));
    assert!(!is_live(SandboxState::Failed));
}

fn record(extra: &str) -> dine::model::Workspace {
    serde_json::from_str(&format!(
        r#"{{"id":"parent01","name":"app","state":"running","detail":null,"projects":[],"agents":[]{extra}}}"#
    ))
    .unwrap()
}

/// Records from before the setting are off; a custom agent whose
/// definition forbids delegating stays off whatever the level says.
#[test]
fn only_a_sandbox_allowed_to_delegate_may() {
    assert!(!record("").may_delegate());
    assert!(!record(r#","delegate":0"#).may_delegate());
    assert!(record(r#","delegate":1"#).may_delegate());
    assert!(!record(r#","delegate":1,"no_delegate":true"#).may_delegate());
}

/// An app or CLI that does not send the setting starts a sandbox with it off.
#[test]
fn a_new_sandbox_is_not_allowed_to_delegate_unless_asked() {
    let r: dine_proto::Request = serde_json::from_str(
        r#"{"op":"new","projects":[],"agent":{"harness":{"kind":"claude"},"prompt":null}}"#,
    )
    .unwrap();
    let dine_proto::Request::New { delegate, .. } = r else {
        panic!("{r:?}")
    };
    assert_eq!(delegate, 0);
}
