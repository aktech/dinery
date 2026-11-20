//! What dined sends Vapi to place an approved call, and what it reads
//! back, against a stand-in for Vapi's API. No real call is placed.

use dine::vapi::{self, Vapi};
use dine_proto::calls::{Ask, Call, Limits, Speaker, State};
use serde_json::{Value, json};

fn approved(limits: Limits) -> Call {
    Call {
        id: "0123456789abcdef".into(),
        ask: Ask {
            to: "+442079460123".into(),
            business: "Example Bistro".into(),
            on_behalf_of: "Bob".into(),
            goal: "Book a table for 2 at 19:30 on Friday; 19:00 to 20:30 is fine.".into(),
            source: None,
        },
        state: State::Dialing,
        created_ms: 1,
        workspace: "bob00001".parse().unwrap(),
        agent: None,
        agent_title: "Dinner plans".into(),
        owner: Some("bob@example.com".into()),
        limits: Some(limits),
        decided_by: Some("bob@example.com".into()),
        decided_ms: Some(2),
        provider_id: None,
        transcript: vec![],
        outcome: None,
        ended_reason: None,
        recording_url: None,
        cost_milli_usd: None,
        started_ms: None,
        ended_ms: None,
    }
}

fn system_prompt(body: &Value) -> String {
    body["assistant"]["model"]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_voice_says_first_that_it_is_an_ai_calling_for_the_owner_and_that_it_records() {
    let body = vapi::create_body(&approved(Limits::default()), "pn-1").unwrap();
    let first = body["assistant"]["firstMessage"].as_str().unwrap();
    assert!(first.contains("AI assistant"), "{first}");
    assert!(first.contains("on behalf of Bob"), "{first}");
    assert!(first.contains("recorded"), "{first}");
    assert_eq!(
        body["assistant"]["firstMessageMode"],
        "assistant-speaks-first"
    );
    assert_eq!(body["assistant"]["artifactPlan"]["recordingEnabled"], true);
    assert_eq!(body["customer"]["number"], "+442079460123");
    assert_eq!(body["phoneNumberId"], "pn-1");
}

#[test]
fn with_recording_off_nothing_is_recorded_and_nothing_says_it_is() {
    let limits = Limits {
        record: false,
        ..Limits::default()
    };
    let body = vapi::create_body(&approved(limits), "pn-1").unwrap();
    let first = body["assistant"]["firstMessage"].as_str().unwrap();
    assert!(first.contains("AI assistant"), "{first}");
    assert!(!first.contains("recorded"), "{first}");
    // Vapi records unless told not to.
    assert_eq!(body["assistant"]["artifactPlan"]["recordingEnabled"], false);
}

#[test]
fn the_call_hangs_up_at_the_approved_time_limit() {
    let limits = Limits {
        max_minutes: 3,
        ..Limits::default()
    };
    let body = vapi::create_body(&approved(limits), "pn-1").unwrap();
    assert_eq!(body["assistant"]["maxDurationSeconds"], 180);
    // A call that was never approved has no limits and is never built.
    let mut c = approved(Limits::default());
    c.limits = None;
    assert!(vapi::create_body(&c, "pn-1").is_err());
}

#[test]
fn the_voice_never_gives_payment_details_and_keeps_to_the_goal() {
    let body = vapi::create_body(&approved(Limits::default()), "pn-1").unwrap();
    let p = system_prompt(&body);
    assert!(p.contains("Book a table for 2 at 19:30"), "{p}");
    let lower = p.to_lowercase();
    assert!(lower.contains("never give card"), "{p}");
    assert!(lower.contains("payment_requested"), "{p}");
    // It can end the call itself, and the outcome is asked for in a fixed shape.
    let tools = body["assistant"]["model"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["type"] == "endCall"));
    let plan = &body["assistant"]["analysisPlan"]["structuredDataPlan"];
    assert_eq!(plan["enabled"], true);
    for field in ["achieved", "summary", "payment_requested"] {
        assert!(plan["schema"]["properties"][field].is_object(), "{field}");
    }
    // dine can hang up from the app.
    assert_eq!(body["assistant"]["monitorPlan"]["controlEnabled"], true);
}

#[test]
fn a_finished_call_gives_its_transcript_outcome_recording_and_cost() {
    let got = json!({
        "id": "call-1",
        "status": "ended",
        "endedReason": "assistant-ended-call",
        "cost": 0.4237,
        "startedAt": "2026-11-27T18:00:00.000Z",
        "endedAt": "2026-11-27T18:02:30.000Z",
        "monitor": { "controlUrl": "https://phone.vapi.example/control/1" },
        "artifact": {
            "messages": [
                { "role": "system", "message": "rules" },
                { "role": "bot", "message": "Hi, I'm an AI assistant calling on behalf of Bob." },
                { "role": "user", "message": "Hello, Example Bistro." },
                { "role": "tool_calls", "message": "" }
            ],
            "recording": { "mono": { "combinedUrl": "https://storage.vapi.example/rec.wav" } }
        },
        "analysis": { "structuredData": {
            "achieved": true,
            "summary": "Booked for 2 at 19:30 on Friday.",
            "confirmed_time": "Friday 19:30",
            "reference": "B-42",
            "payment_requested": false
        }}
    });
    let p = vapi::progress(&got);
    assert_eq!(p.state, State::Ended);
    assert_eq!(p.transcript.len(), 2);
    assert_eq!(p.transcript[0].who, Speaker::Assistant);
    assert_eq!(p.transcript[1].who, Speaker::Callee);
    assert_eq!(p.transcript[1].text, "Hello, Example Bistro.");
    assert_eq!(p.cost_milli_usd, Some(424));
    assert_eq!(
        p.recording_url.as_deref(),
        Some("https://storage.vapi.example/rec.wav")
    );
    assert_eq!(p.ended_reason.as_deref(), Some("assistant-ended-call"));
    assert_eq!(
        p.control_url.as_deref(),
        Some("https://phone.vapi.example/control/1")
    );
    let o = p.outcome.unwrap();
    assert!(o.achieved);
    assert_eq!(o.reference.as_deref(), Some("B-42"));
    assert_eq!(p.ended_ms.unwrap() - p.started_ms.unwrap(), 150_000);
}

#[test]
fn a_call_that_broke_off_is_failed_and_a_live_one_says_where_it_is() {
    for (status, reason, want) in [
        ("queued", None, State::Dialing),
        ("ringing", None, State::Ringing),
        ("in-progress", None, State::InProgress),
        ("ended", Some("customer-did-not-answer"), State::Failed),
        ("ended", Some("customer-busy"), State::Failed),
        (
            "ended",
            Some("call.start.error-get-transport"),
            State::Failed,
        ),
        ("ended", Some("customer-ended-call"), State::Ended),
        ("ended", Some("exceeded-max-duration"), State::Ended),
    ] {
        let got = json!({ "id": "c", "status": status, "endedReason": reason });
        assert_eq!(vapi::progress(&got).state, want, "{status} {reason:?}");
    }
}

/// One answer per connection; returns each request's head and body.
async fn fake_vapi(answers: Vec<(u16, Value)>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let h = tokio::spawn(async move {
        let mut got = vec![];
        for (code, body) in answers {
            let (mut s, _) = l.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                let n = s.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if rest.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let b = body.to_string();
            let reply = format!(
                "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}",
                b.len()
            );
            s.write_all(reply.as_bytes()).await.unwrap();
            got.push(String::from_utf8_lossy(&req).into_owned());
        }
        got
    });
    (base, h)
}

#[tokio::test]
async fn dined_places_the_call_with_the_key_and_reads_it_back() {
    let (base, server) = fake_vapi(vec![
        (200, json!([{ "id": "pn-us", "number": "+14155550100" }, { "id": "pn-uk", "number": "+442079460000" }])),
        (201, json!({ "id": "call-1", "status": "queued" })),
        (200, json!({ "id": "call-1", "status": "ringing" })),
    ])
    .await;
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let numbers = v.numbers().await.unwrap();
    assert_eq!(numbers.len(), 2);
    // A UK call goes out from the UK number.
    let from = vapi::pick_number(&numbers, "+442079460123").unwrap();
    assert_eq!(from.id, "pn-uk");
    let body = vapi::create_body(&approved(Limits::default()), &from.id).unwrap();
    let id = v.start(&body).await.unwrap();
    assert_eq!(id, "call-1");
    assert_eq!(
        vapi::progress(&v.get(&id).await.unwrap()).state,
        State::Ringing
    );
    let reqs = server.await.unwrap();
    assert!(reqs[0].starts_with("GET /phone-number "), "{}", reqs[0]);
    assert!(reqs[1].starts_with("POST /call "), "{}", reqs[1]);
    assert!(
        reqs[1].contains("\"phoneNumberId\":\"pn-uk\""),
        "{}",
        reqs[1]
    );
    assert!(reqs[2].starts_with("GET /call/call-1 "), "{}", reqs[2]);
    for r in &reqs {
        assert!(
            r.to_ascii_lowercase()
                .contains("authorization: bearer the-key"),
            "{r}"
        );
    }
}

#[tokio::test]
async fn a_refused_key_or_call_says_vapis_reason_without_the_key() {
    let (base, _server) = fake_vapi(vec![(401, json!({ "message": "Invalid Key. Hot tip, you may be using the private key instead of the public key, or vice versa." }))]).await;
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let e = v.numbers().await.unwrap_err().to_string();
    assert!(e.contains("Invalid Key"), "{e}");
    assert!(!e.contains("the-key"), "{e}");
}

#[test]
fn a_call_to_a_country_with_no_matching_number_uses_the_first() {
    let numbers = vec![
        vapi::Number {
            id: "pn-us".into(),
            number: "+14155550100".into(),
        },
        vapi::Number {
            id: "pn-uk".into(),
            number: "+442079460000".into(),
        },
    ];
    assert_eq!(
        vapi::pick_number(&numbers, "+33123456789").unwrap().id,
        "pn-us"
    );
    assert_eq!(
        vapi::pick_number(&numbers, "+14155550111").unwrap().id,
        "pn-us"
    );
    assert!(vapi::pick_number(&[], "+33123456789").is_none());
}

fn requester() -> dine::calls::Requester {
    dine::calls::Requester {
        workspace: "bob00001".parse().unwrap(),
        agent: None,
        agent_title: "Dinner plans".into(),
        owner: Some("bob@example.com".into()),
    }
}

/// A call approved in a fresh store, ready to dial.
fn approved_in_store(limits: Limits) -> (dine::calls::Store, String) {
    let dir = std::env::temp_dir().join(format!(
        "dine-call-place-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let s = dine::calls::Store::new(dir);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let c = s
        .ask(&requester(), approved(limits.clone()).ask, now)
        .unwrap();
    s.decide(
        &dine::authz::Principal::Owner,
        &Default::default(),
        &c.id,
        true,
        &limits,
        now,
    )
    .unwrap();
    (s, c.id)
}

#[tokio::test]
async fn an_approved_call_is_placed_followed_live_and_kept_with_its_outcome() {
    let (base, server) = fake_vapi(vec![
        (200, json!([{ "id": "pn-uk", "number": "+442079460000" }])),
        (201, json!({ "id": "call-1", "status": "queued" })),
        (200, json!({ "id": "call-1", "status": "ringing" })),
        (200, json!({ "id": "call-1", "status": "in-progress",
            "artifact": { "messages": [{ "role": "bot", "message": "Hello, I'm an AI assistant calling on behalf of Bob." }] } })),
        (200, json!({ "id": "call-1", "status": "ended", "endedReason": "assistant-ended-call", "cost": 0.21,
            "artifact": { "messages": [
                { "role": "bot", "message": "Hello, I'm an AI assistant calling on behalf of Bob." },
                { "role": "user", "message": "Yes, 19:30 Friday is fine." }
            ], "recording": { "mono": { "combinedUrl": "https://storage.vapi.example/rec.wav" } } },
            "analysis": { "structuredData": { "achieved": true, "summary": "Booked.", "payment_requested": false } } })),
    ])
    .await;
    let (store, id) = approved_in_store(Limits::default());
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let seen = std::sync::Mutex::new(Vec::new());
    let done = dine::calls::place(&store, &v, &id, std::time::Duration::from_millis(5), |c| {
        seen.lock().unwrap().push((c.state, c.transcript.len()))
    })
    .await
    .unwrap();
    assert_eq!(done.state, State::Ended);
    assert_eq!(done.provider_id.as_deref(), Some("call-1"));
    assert_eq!(done.transcript.len(), 2);
    assert!(done.outcome.unwrap().achieved);
    assert_eq!(done.cost_milli_usd, Some(210));
    assert_eq!(
        done.recording_url.as_deref(),
        Some("https://storage.vapi.example/rec.wav")
    );
    // Each change was told as it happened: ringing, then the first words.
    let seen = seen.into_inner().unwrap();
    assert!(seen.contains(&(State::Ringing, 0)), "{seen:?}");
    assert!(seen.contains(&(State::InProgress, 1)), "{seen:?}");
    assert_eq!(seen.last(), Some(&(State::Ended, 2)));
    // What was kept is what came back.
    let kept = store
        .get(&dine::authz::Principal::Owner, &Default::default(), &id)
        .unwrap();
    assert_eq!(kept.state, State::Ended);
    assert_eq!(server.await.unwrap().len(), 5);
}

#[tokio::test]
async fn a_call_vapi_refuses_to_place_is_failed_with_its_reason() {
    let (base, _server) = fake_vapi(vec![
        (200, json!([{ "id": "pn-uk", "number": "+442079460000" }])),
        (400, json!({ "message": ["Couldn't Get Phone Number. Need Either `phoneNumberId` Or `phoneNumber`."] })),
    ])
    .await;
    let (store, id) = approved_in_store(Limits::default());
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let done = dine::calls::place(&store, &v, &id, std::time::Duration::from_millis(5), |_| {})
        .await
        .unwrap();
    assert_eq!(done.state, State::Failed);
    assert!(
        done.ended_reason
            .unwrap()
            .contains("Couldn't Get Phone Number")
    );
}

#[tokio::test]
async fn an_account_without_a_number_fails_the_call_and_says_what_to_do() {
    let (base, _server) = fake_vapi(vec![(200, json!([]))]).await;
    let (store, id) = approved_in_store(Limits::default());
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let done = dine::calls::place(&store, &v, &id, std::time::Duration::from_millis(5), |_| {})
        .await
        .unwrap();
    assert_eq!(done.state, State::Failed);
    assert!(done.ended_reason.unwrap().contains("phone number"));
}

#[tokio::test]
async fn a_call_that_was_not_approved_is_never_placed() {
    // Nothing answers: any request to Vapi would hang the test.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let dir = std::env::temp_dir().join(format!("dine-call-unapproved-{}", std::process::id()));
    let store = dine::calls::Store::new(dir);
    let c = store
        .ask(&requester(), approved(Limits::default()).ask, 1)
        .unwrap();
    let v = Vapi::new(reqwest::Client::new(), base, "the-key".into());
    let after = dine::calls::place(
        &store,
        &v,
        &c.id,
        std::time::Duration::from_millis(5),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(after.state, State::AwaitingApproval);
    assert!(after.provider_id.is_none());
}
