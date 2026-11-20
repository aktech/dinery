//! Who may sign in through the LAN-open WebSocket when the saved profile,
//! which lists the people and their roles, cannot be read.

use crate::common;
use common::fake::World;
use dine::state::{Db, Key, KeySource};

fn db(home: &std::path::Path) -> Db {
    let key = Key::load(&KeySource {
        credentials_dir: None,
        file: home.join("db.key"),
        data_dir: home.join("data"),
    })
    .unwrap();
    Db::open(&home.join("data/state.db"), key).unwrap()
}

/// A profile that cannot be read lets nobody in: before, it counted as an
/// empty list, so the next person the proxy named became the owner, and
/// with no name given anyone got a device's rights.
#[tokio::test]
async fn an_unreadable_profile_lets_nobody_in_and_is_not_overwritten() {
    let mut w = World::start_activated();
    w.d.signal(rustix::process::Signal::TERM);
    let broken = serde_json::json!({ "users": 5 });
    db(&w.d.home).doc_put("profile", &broken).unwrap();
    w.d.come_back();
    // Wait for dined to answer on its socket.
    let _ = w.d.request(dine_proto::Request::Fleet).await;

    for who in [Some("mallory@example.com"), None] {
        match common::ws::request_with(w.d.lan_addr(), who, dine_proto::Request::Fleet).await {
            dine_proto::Response::Error { message } => {
                assert!(message.contains("cannot be read"), "{message}")
            }
            other => panic!("{who:?} got in: {other:?}\n{}", w.d.log()),
        }
    }
    let kept: serde_json::Value = db(&w.d.home).doc_get("profile").unwrap().unwrap();
    assert_eq!(kept, broken, "the profile was written over");
}
