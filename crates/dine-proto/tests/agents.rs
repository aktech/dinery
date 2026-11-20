use dine_proto::agents::{AgentDef, CredFacts, inbox_triage, merge_defs, visible, warnings};
use dine_proto::{Harness, Network};

#[derive(serde::Deserialize)]
struct Case {
    about: String,
    def: Def,
    creds: Vec<CredFacts>,
    expect: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Def {
    untrusted_input: bool,
    network: Network,
    credentials: Vec<String>,
    delegate: bool,
    #[serde(default)]
    browser_profiles: Vec<String>,
}

fn def(d: Def) -> AgentDef {
    AgentDef {
        untrusted_input: d.untrusted_input,
        network: d.network,
        credentials: d.credentials,
        delegate: d.delegate,
        browser_profiles: d.browser_profiles,
        ..inbox_triage()
    }
}

#[test]
fn least_privilege_warnings_match_the_cases_the_app_is_tested_against() {
    #[derive(serde::Deserialize)]
    struct File {
        cases: Vec<Case>,
    }
    let f: File =
        serde_json::from_str(include_str!("../../../web/src/agent-warning-cases.json")).unwrap();
    for c in f.cases {
        let got: Vec<String> = warnings(&def(c.def), &c.creds)
            .into_iter()
            .map(|w| w.code)
            .collect();
        assert_eq!(got, c.expect, "{}", c.about);
    }
}

#[test]
fn the_inbox_example_is_locked_down_and_waits_for_a_credential() {
    let d = inbox_triage();
    d.check().unwrap();
    assert_eq!(d.harness, Harness::Preset { id: "pi".into() });
    assert!(d.network.allowlist, "only listed hosts");
    assert!(
        d.network
            .allow
            .iter()
            .all(|h| h.ends_with(".googleapis.com"))
    );
    assert!(
        d.credentials.is_empty() && d.setup.is_some(),
        "disabled until a Google credential is attached"
    );
    assert!(!d.delegate && d.untrusted_input);
    assert_eq!(d.done_title(), "Email digest ready");
}

#[test]
fn a_saved_copy_of_a_built_in_replaces_it_and_a_deleted_one_hides_it() {
    assert_eq!(visible(&[]).len(), 1);
    let mut mine = inbox_triage();
    mine.builtin = false;
    mine.credentials = vec!["google".into()];
    mine.updated_ms = 5;
    let v = visible(std::slice::from_ref(&mine));
    assert_eq!(v, vec![mine.clone()]);
    mine.deleted = true;
    assert!(visible(&[mine]).is_empty());
}

#[test]
fn the_newest_copy_of_a_definition_wins_on_every_machine() {
    let mut a = inbox_triage();
    a.updated_ms = 10;
    let mut b = a.clone();
    b.name = "Mail".into();
    b.updated_ms = 11;
    let mut mine = vec![a.clone()];
    assert!(merge_defs(&mut mine, std::slice::from_ref(&b)));
    assert_eq!(mine[0].name, "Mail");
    assert!(
        !merge_defs(&mut mine, &[a]),
        "an older copy changes nothing"
    );
}

#[test]
fn bad_definitions_are_refused_with_a_reason() {
    let ok = inbox_triage();
    let bad = |f: &dyn Fn(&mut AgentDef)| {
        let mut d = ok.clone();
        f(&mut d);
        d.check().unwrap_err()
    };
    assert!(bad(&|d| d.id = "Has Space".into()).contains("id"));
    assert!(bad(&|d| d.name = " ".into()).contains("name"));
    assert!(bad(&|d| d.model = Some("--dangerous".into())).contains("model"));
    assert!(bad(&|d| d.model = Some("a b".into())).contains("model"));
    assert!(bad(&|d| d.repos = vec!["has space".into()]).contains("repository"));
    assert!(bad(&|d| d.harness = Harness::Command { line: " ".into() }).contains("command"));
}

#[test]
fn a_start_sends_its_own_prompt_or_the_default() {
    let d = inbox_triage();
    assert_eq!(
        d.prompt_for(Some("only work mail")).as_deref(),
        Some("only work mail")
    );
    assert_eq!(d.prompt_for(Some("  ")), Some(d.prompt.clone()));
    assert_eq!(d.prompt_for(None), Some(d.prompt.clone()));
}

#[test]
fn icons_are_lucide_names_and_stored_emoji_become_one() {
    use dine_proto::agents::icon_name;
    assert_eq!(inbox_triage().icon, "inbox");
    for (emoji, name) in [
        ("📬", "inbox"),
        ("📨", "mail"),
        ("✉️", "mail"),
        ("📅", "calendar"),
        ("🐛", "bug"),
        ("🦄", "workflow"),
    ] {
        assert_eq!(icon_name(emoji), name, "{emoji}");
    }
    assert_eq!(icon_name("inbox"), "inbox");
    assert_eq!(icon_name(""), "");
    let stored = AgentDef {
        id: "mail".into(),
        icon: "📨".into(),
        builtin: false,
        ..inbox_triage()
    };
    assert_eq!(
        visible(std::slice::from_ref(&stored))
            .iter()
            .find(|d| d.id == "mail")
            .unwrap()
            .icon,
        "mail"
    );
    assert!(stored.check().is_err(), "an emoji is not an icon name");
    assert!(
        AgentDef {
            icon: "mail".into(),
            ..stored
        }
        .check()
        .is_ok()
    );
}
