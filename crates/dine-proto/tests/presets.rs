use dine_proto::{Harness, PRESET_IDS, PresetInfo, PresetInstall, Request, Response, StatusMethod};

#[test]
fn stored_claude_and_codex_agents_still_decode() {
    let claude: Harness = serde_json::from_str(r#"{"kind":"claude"}"#).unwrap();
    let codex: Harness = serde_json::from_str(r#"{"kind":"codex"}"#).unwrap();
    assert_eq!((claude, codex), (Harness::Claude, Harness::Codex));
    // Old peers only know these two, so they keep their old encoding.
    assert_eq!(
        serde_json::to_string(&Harness::Claude).unwrap(),
        r#"{"kind":"claude"}"#
    );
}

#[test]
fn a_preset_travels_as_its_id() {
    let h = Harness::Preset {
        id: "gemini".into(),
    };
    let json = serde_json::to_string(&h).unwrap();
    assert_eq!(json, r#"{"kind":"preset","id":"gemini"}"#);
    assert_eq!(serde_json::from_str::<Harness>(&json).unwrap(), h);
}

#[test]
fn the_cli_maps_every_preset_id_and_keeps_anything_else_a_command() {
    assert_eq!(Harness::from_cli("claude"), Harness::Claude);
    assert_eq!(Harness::from_cli("codex"), Harness::Codex);
    for id in PRESET_IDS {
        assert_eq!(
            Harness::from_cli(id),
            Harness::Preset { id: id.to_string() }
        );
    }
    assert_eq!(
        Harness::from_cli("aider --model x"),
        Harness::Command {
            line: "aider --model x".into()
        }
    );
    assert_eq!(Harness::Claude.preset_id(), Some("claude"));
    assert_eq!(Harness::Codex.preset_id(), Some("codex"));
    assert_eq!(Harness::from_cli("ls").preset_id(), None);
}

#[test]
fn presets_request_and_reply_round_trip() {
    let req: Request = serde_json::from_str(r#"{"op":"presets"}"#).unwrap();
    assert_eq!(req, Request::Presets);
    let info = PresetInfo {
        id: "codex".into(),
        name: "Codex".into(),
        vendor: "OpenAI".into(),
        install: PresetInstall::Baked,
        warning: None,
        credential: Some("openai".into()),
        sign_ins: vec![],
        status: StatusMethod::Activity,
        browser: true,
        resume: true,
        prompt: false,
        ready: true,
        not_ready: None,
    };
    let r = Response::Presets {
        presets: vec![info],
    };
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains(r#""install":"baked""#), "{json}");
    assert!(json.contains(r#""status":"activity""#), "{json}");
    assert_eq!(serde_json::from_str::<Response>(&json).unwrap(), r);
}

#[test]
fn a_preset_from_a_peer_that_sends_fewer_fields_still_decodes() {
    let info: PresetInfo =
        serde_json::from_str(r#"{"id":"x","name":"X","vendor":"V","install":"on_demand"}"#)
            .unwrap();
    assert_eq!(info.install, PresetInstall::OnDemand);
    assert_eq!(info.status, StatusMethod::Activity);
    assert!(!info.browser && !info.resume && !info.ready);
    assert!(
        info.prompt,
        "older peers only list presets that take a prompt"
    );
    assert_eq!((info.warning, info.credential), (None, None));
}

#[test]
fn a_shell_is_a_login_bash_command_and_nothing_else_is() {
    let shell = Harness::shell();
    assert_eq!(
        shell,
        Harness::Command {
            line: "bash -l".into()
        }
    );
    assert!(shell.is_shell());
    assert!(Harness::from_cli("bash -l").is_shell());
    assert!(!Harness::from_cli("bash").is_shell());
    assert!(!Harness::from_cli("bash -l -c ls").is_shell());
    assert!(!Harness::Claude.is_shell());
}
