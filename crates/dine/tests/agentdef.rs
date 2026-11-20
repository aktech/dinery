//! A custom agent's start asks for exactly its definition's settings.

use dine::agentdef::launch;
use dine_proto::agents::{AgentDef, inbox_triage};
use dine_proto::{Harness, Network, ProjectSource};

fn ready() -> AgentDef {
    AgentDef {
        credentials: vec!["google".into()],
        model: Some("local/model-a".into()),
        machine: Some("machine-1".into()),
        repos: vec!["https://github.com/example/notes".into()],
        setup: None,
        builtin: false,
        ..inbox_triage()
    }
}

#[test]
fn a_start_gets_exactly_the_definitions_harness_model_credentials_and_network() {
    let d = ready();
    let l = launch(&d, None).unwrap();
    assert_eq!(l.spec.harness, Harness::Preset { id: "pi".into() });
    assert_eq!(l.model.as_deref(), Some("local/model-a"));
    assert_eq!(l.credentials, vec!["google"]);
    assert_eq!(l.network, d.network);
    assert!(l.network.allowlist, "only the listed hosts");
    assert_eq!(
        l.spec.prompt.as_deref(),
        Some(d.prompt.as_str()),
        "the default prompt"
    );
    assert_eq!(l.instructions.as_deref(), Some(d.instructions.trim()));
    assert!(
        l.no_delegate,
        "starting other agents is off unless the definition allows it"
    );
    assert_eq!(
        l.projects,
        vec![ProjectSource::Git {
            url: "https://github.com/example/notes".into(),
            branch: None
        }]
    );
}

#[test]
fn a_starters_prompt_changes_the_prompt_and_nothing_else() {
    let d = ready();
    let mine = launch(&d, Some("only the work inbox")).unwrap();
    let default = launch(&d, None).unwrap();
    assert_eq!(mine.spec.prompt.as_deref(), Some("only the work inbox"));
    assert_eq!(
        crate_launch_without_prompt(mine),
        crate_launch_without_prompt(default)
    );
}

fn crate_launch_without_prompt(mut l: dine::agentdef::Launch) -> dine::agentdef::Launch {
    l.spec.prompt = None;
    l
}

#[test]
fn no_credentials_means_none_not_the_machines_defaults() {
    let d = AgentDef {
        credentials: vec![],
        ..ready()
    };
    assert!(launch(&d, None).unwrap().credentials.is_empty());
}

#[test]
fn an_open_network_stays_open_and_delegating_is_kept_when_allowed() {
    let d = AgentDef {
        network: Network::default(),
        delegate: true,
        untrusted_input: false,
        ..ready()
    };
    let l = launch(&d, None).unwrap();
    assert_eq!(l.network, Network::default());
    assert!(!l.no_delegate);
}

#[test]
fn a_definition_that_needs_setting_up_or_was_deleted_does_not_start() {
    let e = launch(&inbox_triage(), None).unwrap_err();
    assert!(
        e.contains("cannot start yet") && e.contains("Settings > Connectors"),
        "{e}"
    );
    let gone = AgentDef {
        deleted: true,
        ..ready()
    };
    assert!(launch(&gone, None).unwrap_err().contains("deleted"));
}
