use dine::push::{VapidKey, encrypt, valid_endpoint, vapid_header};

fn b64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD
        .decode(s.replace([' ', '\n'], "").as_bytes())
        .unwrap()
}

/// RFC 8291 section 5 and appendix A.
#[test]
fn encryption_matches_the_rfc_8291_example() {
    let plaintext = b64("V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24");
    let as_private = b64("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw");
    let ua_public = b64(
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
    );
    let salt = b64("DGv6ra1nlYgDCS1FRnbzlw");
    let auth = b64("BTBZMqHH6r4Tts7J_aSIgg");
    let expected = [
        b64("DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"),
        b64("8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ"),
    ]
    .concat();
    let body = encrypt(
        &plaintext,
        &ua_public,
        &auth,
        &as_private,
        &salt.try_into().unwrap(),
    )
    .unwrap();
    assert_eq!(body, expected);
}

#[test]
fn bad_subscription_keys_are_errors() {
    assert!(encrypt(b"x", &[4u8; 10], &[0u8; 16], &[1u8; 32], &[0u8; 16]).is_err());
    assert!(encrypt(b"x", &b64("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"), &[0u8; 3], &[1u8; 32], &[0u8; 16]).is_err());
}

#[test]
fn the_vapid_header_carries_a_verifiable_es256_token() {
    use p256::ecdsa::signature::Verifier;
    let key = VapidKey::generate();
    let header = vapid_header(&key, "https://fcm.googleapis.com/fcm/send/abc", 1_000_000).unwrap();
    let rest = header.strip_prefix("vapid t=").unwrap();
    let (jwt, k) = rest.split_once(", k=").unwrap();
    assert_eq!(k, key.public_b64());
    let (signed, sig) = jwt.rsplit_once('.').unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&b64(signed.split('.').nth(1).unwrap())).unwrap();
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    assert_eq!(claims["exp"], 1_000_000 + 12 * 3600);
    assert!(claims["sub"].as_str().unwrap().starts_with("https://"));
    let vk = p256::ecdsa::VerifyingKey::from_sec1_bytes(&b64(k)).unwrap();
    let sig = p256::ecdsa::Signature::from_slice(&b64(sig)).unwrap();
    vk.verify(signed.as_bytes(), &sig)
        .expect("signature verifies");
}

#[test]
fn only_known_push_services_are_contacted() {
    for ok in [
        "https://fcm.googleapis.com/fcm/send/abc",
        "https://web.push.apple.com/QGuQ",
        "https://updates.push.services.mozilla.com/wpush/v2/gAAA",
        "https://wns2-par02p.notify.windows.com/w/?token=x",
    ] {
        assert!(valid_endpoint(ok), "{ok}");
    }
    for bad in [
        "http://fcm.googleapis.com/fcm/send/abc",
        "https://10.0.0.1/",
        "https://localhost/",
        "https://fcm.googleapis.com.evil.example/x",
        "https://evil.example/?fcm.googleapis.com",
        "https://user@fcm.googleapis.com/x",
        "https://fcm.googleapis.com:8443/x",
        "file:///etc/passwd",
    ] {
        assert!(!valid_endpoint(bad), "{bad}");
    }
}

#[test]
fn only_meaningful_status_changes_notify() {
    use dine::daemon::notify::announcement;
    use dine_proto::AgentStatus::*;
    use dine_proto::notify::EventKind;
    assert_eq!(
        announcement(Working, NeedsInput),
        Some(EventKind::NeedsInput)
    );
    assert_eq!(announcement(Working, Idle), Some(EventKind::Finished));
    assert_eq!(
        announcement(Working, Exited { code: 1 }),
        Some(EventKind::AgentFailed)
    );
    assert_eq!(
        announcement(Idle, Exited { code: 0 }),
        Some(EventKind::Finished)
    );
    assert_eq!(announcement(Starting, Working), None);
    assert_eq!(announcement(Idle, Working), None);
    assert_eq!(
        announcement(Starting, Idle),
        None,
        "a quiet start is not a finish"
    );
    assert_eq!(announcement(NeedsInput, NeedsInput), None);
}

#[test]
fn urls_that_parse_differently_are_refused() {
    for bad in [
        "https://evil.example\\.fcm.googleapis.com/x",
        "https://evil.example\\@fcm.googleapis.com/x",
        "https://fcm.googleapis.com\\x",
        "https://FCM.googleapis.com.:443/x",
        "https:fcm.googleapis.com/x",
    ] {
        assert!(!valid_endpoint(bad), "{bad}");
    }
}

#[test]
fn a_rate_limit_lets_bursts_through_up_to_its_cap_per_key() {
    use dine::daemon::notify::RateLimit;
    use std::time::{Duration, Instant};
    let mut r = RateLimit::new(3, Duration::from_secs(60));
    let t = Instant::now();
    assert!(r.allow("a", t) && r.allow("a", t) && r.allow("a", t));
    assert!(
        !r.allow("a", t + Duration::from_secs(1)),
        "fourth in the window"
    );
    assert!(r.allow("b", t), "keys are independent");
    assert!(
        r.allow("a", t + Duration::from_secs(61)),
        "the window moved on"
    );
}

#[test]
fn a_shell_never_notifies_but_an_agent_running_bash_in_a_script_does() {
    use dine::daemon::notify::announcement_for;
    use dine_proto::AgentStatus::*;
    use dine_proto::Harness;
    let shell = Harness::shell();
    assert_eq!(announcement_for(&shell, Working, Idle), None);
    assert_eq!(announcement_for(&shell, Working, Exited { code: 1 }), None);
    assert_eq!(announcement_for(&shell, Idle, NeedsInput), None);
    assert_eq!(
        announcement_for(&Harness::Claude, Working, Idle),
        Some(dine_proto::notify::EventKind::Finished)
    );
    let other = Harness::from_cli("bash script.sh");
    assert_eq!(
        announcement_for(&other, Working, Idle),
        Some(dine_proto::notify::EventKind::Finished)
    );
}
