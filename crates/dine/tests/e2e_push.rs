//! dined sends Web Push itself when an agent needs input.

use crate::common;
use common::Dine;
use dine_proto::{Request, Response};
use std::time::{Duration, Instant};

async fn subscriptions(d: &Dine) -> usize {
    match d.request(Request::PushKey).await {
        Response::PushKey { subscriptions, .. } => subscriptions,
        other => panic!("{other:?}"),
    }
}

/// The subscription points at Mozilla's real push service but names no real
/// browser, so the service answers 404. dined must have sent the request
/// and then forget the dead subscription. Delivery to a real phone is not
/// covered here: headless browsers cannot receive pushes.
#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn an_agent_needing_input_sends_a_push_and_dead_subscriptions_are_dropped() {
    let d = Dine::start();
    let sub = Request::PushSubscribe {
        endpoint: "https://updates.push.services.mozilla.com/wpush/v2/gAAAAABpZGluZS10ZXN0LWludmFsaWQ".into(),
        p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
        auth: "BTBZMqHH6r4Tts7J_aSIgg".into(),
    };
    assert_eq!(d.request(sub).await, Response::Ok);
    assert_eq!(subscriptions(&d).await, 1);
    let bad = Request::PushSubscribe {
        endpoint: "https://10.0.0.1/x".into(),
        p256dh: "x".into(),
        auth: "y".into(),
    };
    assert!(
        matches!(d.request(bad).await, Response::Error { .. }),
        "only push services are accepted"
    );

    let agent = d.new_agent(&[
        "--agent",
        "sh -c 'sleep 1; dine-guest hook needs_input; cat'",
    ]);
    d.wait_started(&agent).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    while subscriptions(&d).await != 0 {
        assert!(Instant::now() < deadline, "no push was sent:\n{}", d.log());
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let (_, a) = d.agent(&agent).await;
    assert_eq!(a.status, dine_proto::AgentStatus::NeedsInput);
}
