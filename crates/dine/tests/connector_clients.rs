//! The owner's OAuth clients per provider, as the control plane keeps them:
//! several per provider, each with its own label, and the single client an
//! older dine kept becomes the first of the list without losing anything.

use crate::common;
use dine::connect::Clients;
use dine_proto::connectors::provider;
use std::sync::Arc;

const REDIRECT: &str = "https://dine.example.com/connectors/callback";

fn db() -> Arc<dine::state::Db> {
    let dir = std::env::temp_dir().join(format!(
        "dine-clients-{}-{}",
        std::process::id(),
        common::unique()
    ));
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let key = dine::state::Key::load(&dine::state::KeySource {
        credentials_dir: None,
        file: dir.join("db.key"),
        data_dir: data.clone(),
    })
    .unwrap();
    Arc::new(dine::state::Db::open(&data.join("state.db"), key).unwrap())
}

#[test]
fn the_single_client_an_older_dine_kept_becomes_the_default_of_a_list_with_its_secret() {
    let db = db();
    db.secret_put(
        dine::connect::CLIENTS_SECRET,
        &format!(
            r#"{{"google":{{"client_id":"client-1.apps.example","client_secret":"placeholder-client-secret","redirect_uri":"{REDIRECT}"}}}}"#
        ),
    )
    .unwrap();
    let clients = Clients::on(db.clone());
    let list = clients.list("google");
    assert_eq!(list.len(), 1);
    let c = &list[0];
    assert_eq!(
        (
            c.label.as_str(),
            c.client_id.as_str(),
            c.client_secret.as_str(),
            c.redirect_uri.as_str()
        ),
        (
            "Default",
            "client-1.apps.example",
            "placeholder-client-secret",
            REDIRECT
        )
    );
    assert!(!c.id.is_empty());
    assert_eq!(clients.get("google", None).as_ref(), Some(c));
    assert_eq!(clients.get("google", Some(&c.id)).as_ref(), Some(c));
}

#[test]
fn a_second_client_is_added_under_its_own_label_and_the_first_stays_the_default() {
    let clients = Clients::on(db());
    let google = provider("google").unwrap();
    let personal = clients
        .add(
            google,
            Some("Personal".into()),
            "client-1.apps.example".into(),
            "placeholder-secret-1".into(),
            REDIRECT.into(),
        )
        .unwrap();
    let work = clients
        .add(
            google,
            Some("Work".into()),
            "client-2.apps.example".into(),
            "placeholder-secret-2".into(),
            REDIRECT.into(),
        )
        .unwrap();
    assert_ne!(personal.id, work.id);
    let labels: Vec<String> = clients
        .list("google")
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert_eq!(labels, ["Personal", "Work"]);
    assert_eq!(clients.get("google", None).unwrap().id, personal.id);
    assert_eq!(
        clients.get("google", Some(&work.id)).unwrap().client_secret,
        "placeholder-secret-2"
    );

    // A label is the person's way to tell them apart: never two alike.
    let e = clients
        .add(
            google,
            Some("work".into()),
            "client-3.apps.example".into(),
            "placeholder-secret-3".into(),
            REDIRECT.into(),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("Work"), "{e}");
    // A second client needs a label.
    let e = clients
        .add(
            google,
            None,
            "client-3.apps.example".into(),
            "placeholder-secret-3".into(),
            REDIRECT.into(),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("label"), "{e}");

    clients
        .rename("google", &work.id, "Work Workspace")
        .unwrap();
    assert_eq!(
        clients.get("google", Some(&work.id)).unwrap().label,
        "Work Workspace"
    );
    clients.remove("google", &personal.id).unwrap();
    assert_eq!(clients.get("google", None).unwrap().id, work.id);
}
