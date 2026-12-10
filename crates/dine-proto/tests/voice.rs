//! The voice stream's frames and settings: speech runs on the owner's own
//! network, never a cloud service.

use dine_proto::voice::{
    Control, ListenApi, ListenEngine, SpeakApi, SpeakEngine, VoiceDecoder, VoiceEvent, VoiceFrame,
    VoicePrefs, VoiceSettings, kokoro_note, local_url, voice_name,
};

#[test]
fn voice_frames_survive_arriving_in_any_pieces() {
    let frames = vec![
        VoiceFrame::Mic(vec![1, 2, 3, 4]),
        VoiceFrame::Control(Control::Speak {
            id: 7,
            text: "Tests pass.".into(),
            voice: Some("alba".into()),
        }),
        VoiceFrame::Control(Control::Hush),
        VoiceFrame::Event(VoiceEvent::Partial {
            text: "run".into(),
            tail: String::new(),
        }),
        VoiceFrame::Speech {
            id: 7,
            pcm: vec![9; 3000],
        },
    ];
    let bytes: Vec<u8> = frames.iter().flat_map(VoiceFrame::encode).collect();
    let mut d = VoiceDecoder::default();
    let mut got = Vec::new();
    for piece in bytes.chunks(5) {
        d.push(piece);
        while let Some(f) = d.next_frame().unwrap() {
            got.push(f);
        }
    }
    assert_eq!(got, frames);
}

#[test]
fn an_older_app_speaks_without_naming_a_voice() {
    let c: Control = serde_json::from_str(r#"{"do":"speak","id":1,"text":"Hi."}"#).unwrap();
    assert_eq!(
        c,
        Control::Speak {
            id: 1,
            text: "Hi.".into(),
            voice: None
        }
    );
}

#[test]
fn a_frame_of_an_unknown_kind_or_too_large_is_refused() {
    let mut d = VoiceDecoder::default();
    d.push(&[99, 0, 0, 0, 0]);
    assert!(d.next_frame().is_err());
    let mut d = VoiceDecoder::default();
    d.push(&[1, 0xff, 0xff, 0xff, 0xff]);
    assert!(d.next_frame().is_err());
}

fn settings(listen: &str, speak: &str) -> VoiceSettings {
    VoiceSettings {
        machine: "m-1".into(),
        listen: Some(ListenEngine {
            api: ListenApi::Transcriptions,
            url: listen.into(),
            model: "base.en".into(),
            language: Some("en".into()),
        }),
        speak: SpeakEngine {
            api: SpeakApi::PocketTts,
            url: speak.into(),
            model: String::new(),
            voice: "alba".into(),
        },
        end_of_turn_ms: None,
    }
}

#[test]
fn speech_servers_must_be_on_the_owners_own_network() {
    for ok in [
        "http://10.0.0.20:8095",
        "http://127.0.0.1:8080/v1",
        "http://10.0.0.5/v1",
        "http://[fd00::5]:8000/v1",
        "http://100.101.102.103:8000",
        "http://speech.lan:8000/v1",
    ] {
        assert!(settings(ok, ok).check().is_ok(), "{ok}");
    }
    for bad in [
        "https://api.openai.com/v1",
        "http://8.8.8.8/v1",
        "ftp://10.0.0.2",
        "http://user@10.0.0.2/",
    ] {
        assert!(
            local_url(bad).is_err() || bad.contains("openai"),
            "{bad} must be refused"
        );
    }
    // A name is checked where it resolves, each time dined connects.
    assert!(local_url("https://api.openai.com/v1").is_ok());
    assert!(
        settings("http://8.8.8.8/v1", "http://127.0.0.1:1")
            .check()
            .is_err()
    );
}

#[test]
fn voices_read_as_names_with_what_they_sound_like() {
    assert_eq!(voice_name("peter_yearsley"), "Peter Yearsley");
    assert_eq!(
        kokoro_note("af_bella").as_deref(),
        Some("American English, female")
    );
    assert_eq!(
        kokoro_note("bm_george").as_deref(),
        Some("British English, male")
    );
    assert_eq!(kokoro_note("alba"), None);
}

#[test]
fn an_agents_own_voice_wins_over_the_persons_default() {
    let mut p = VoicePrefs {
        default_voice: Some("alba".into()),
        ..Default::default()
    };
    p.agents.insert("ab12cd34".into(), "javert".into());
    assert_eq!(p.voice_for("ab12cd34"), Some("javert"));
    assert_eq!(p.voice_for("ffff0000"), Some("alba"));
    assert!(p.check().is_ok());
}

#[test]
fn with_no_setup_the_browser_hears_and_speaks_so_no_server_is_needed() {
    let s = VoiceSettings::default();
    assert!(s.listen.is_none());
    assert_eq!(s.speak.api, SpeakApi::Browser);
    assert!(s.check().is_ok());
    // The browser needs no address; every server does.
    let mut on_device = settings("http://10.0.0.20:8000/v1", "");
    on_device.speak.api = SpeakApi::Browser;
    on_device.speak.voice = String::new();
    assert!(on_device.check().is_ok());
    assert!(settings("http://10.0.0.20:8000/v1", "").check().is_err());
    assert_eq!(
        serde_json::to_value(SpeakApi::Browser).unwrap(),
        serde_json::json!("browser")
    );
    // Settings saved before speech-to-text was optional still read.
    let old = r#"{"machine":"m-1","speak":{"api":"pocket_tts","url":"http://127.0.0.1:8095","voice":"alba"}}"#;
    assert!(
        serde_json::from_str::<VoiceSettings>(old)
            .unwrap()
            .listen
            .is_none()
    );
}

#[test]
fn a_dictation_stream_opens_on_a_dined_from_before_dictation_as_a_plain_one() {
    // Request::VoiceStream as it was before dictation.
    #[derive(serde::Deserialize, Debug, PartialEq)]
    #[serde(tag = "op", rename_all = "snake_case")]
    enum Before {
        VoiceStream,
    }
    let asked = serde_json::to_string(&dine_proto::Request::VoiceStream { dictate: true }).unwrap();
    assert_eq!(
        serde_json::from_str::<Before>(&asked).unwrap(),
        Before::VoiceStream
    );
    // A plain stream is asked for as before.
    let plain =
        serde_json::to_string(&dine_proto::Request::VoiceStream { dictate: false }).unwrap();
    assert_eq!(plain, r#"{"op":"voice_stream"}"#);
    assert_eq!(
        serde_json::from_str::<dine_proto::Request>(&plain).unwrap(),
        dine_proto::Request::VoiceStream { dictate: false }
    );
}
