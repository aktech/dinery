//! dined reports the build it runs on the first event of each watch, and
//! apps and dineds of other builds keep understanding each other.
use dine_proto::update::Build;
use dine_proto::{Event, ServedBuild};
use serde::Deserialize;

fn build() -> ServedBuild {
    ServedBuild {
        build: Build {
            commit: "0123abc".into(),
            serial: 812,
            version: "0.1.3".into(),
        },
        web: "C1.J1.T1".into(),
        api: dine_proto::API_LEVEL,
    }
}

#[test]
fn the_first_event_names_the_build_and_reads_back() {
    let e = Event::Workspaces {
        workspaces: vec![],
        build: Some(build()),
        previews: Some(dine_proto::PreviewPath::Domain {
            domain: "preview.example.net".into(),
        }),
        os: None,
    };
    let json = serde_json::to_string(&e).unwrap();
    // As web/src/types.ts reads it.
    assert!(
        json.contains(r#""previews":{"path":"domain","domain":"preview.example.net"}"#),
        "{json}"
    );
    // Flat, as the app reads it: { commit, serial, version, web, api }.
    let flat = format!(
        r#""build":{{"commit":"0123abc","serial":812,"version":"0.1.3","web":"C1.J1.T1","api":{}}}"#,
        dine_proto::API_LEVEL
    );
    assert!(json.contains(&flat), "{json}");
    assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), e);
}

#[test]
fn an_older_dined_sends_no_build_and_later_events_carry_none() {
    let e: Event = serde_json::from_str(r#"{"event":"workspaces","workspaces":[]}"#).unwrap();
    assert_eq!(
        e,
        Event::Workspaces {
            workspaces: vec![],
            build: None,
            previews: None,
            os: None,
        }
    );
    let later = serde_json::to_string(&e).unwrap();
    assert!(!later.contains("build"), "{later}");
}

/// The event as an app built before the report knew it.
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
#[allow(dead_code)]
enum OldEvent {
    Workspaces { workspaces: Vec<serde_json::Value> },
    Usage { usage: serde_json::Value },
}

#[test]
fn an_older_app_still_reads_the_event_that_carries_the_build() {
    let json = serde_json::to_string(&Event::Workspaces {
        workspaces: vec![],
        build: Some(build()),
        previews: Some(dine_proto::PreviewPath::Lan),
        os: None,
    })
    .unwrap();
    assert!(matches!(
        serde_json::from_str::<OldEvent>(&json).unwrap(),
        OldEvent::Workspaces { .. }
    ));
}

#[test]
fn a_dined_from_before_api_levels_reports_level_zero() {
    // An open page reloads on its own only for a higher level than its own, so
    // such a machine never forces one.
    let e: Event = serde_json::from_str(
        r#"{"event":"workspaces","workspaces":[],"build":{"commit":"c","serial":1,"version":"0","web":"W"}}"#,
    )
    .unwrap();
    let Event::Workspaces { build: Some(b), .. } = e else {
        panic!("no build")
    };
    assert_eq!(b.api, 0);
}

#[test]
fn the_web_app_speaks_the_level_dined_reports() {
    let page: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../web/src/api-level.json"
    )))
    .unwrap();
    assert_eq!(
        page["api"],
        dine_proto::API_LEVEL,
        "raise web/src/api-level.json with dine_proto::API_LEVEL"
    );
}
