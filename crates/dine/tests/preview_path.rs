//! Each machine tells the app how its previews open, so the app can say so:
//! at their own HTTPS address under the preview domain, or on the home
//! network, or not at all.

use crate::common;
use common::fake::World;
use dine::wire::{read_frame, write_frame};
use dine_proto::{Event, PreviewPath, Request, Response};
use tokio::net::UnixStream;

/// The first event of a watch.
async fn first_event(w: &World) -> Event {
    let mut s = UnixStream::connect(w.d.home.join("dined.sock"))
        .await
        .unwrap();
    write_frame(&mut s, &Request::Watch { usage: false })
        .await
        .unwrap();
    let ok: Response = read_frame(&mut s).await.unwrap();
    assert!(matches!(ok, Response::Ok), "{ok:?}");
    read_frame(&mut s).await.unwrap()
}

/// What the first event of a watch says about previews.
async fn first_previews(w: &World) -> Option<PreviewPath> {
    match first_event(w).await {
        Event::Workspaces { previews, .. } => previews,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_machine_names_its_operating_system_on_connecting() {
    let w = World::start_with(vec![]);
    let Event::Workspaces { os: Some(os), .. } = first_event(&w).await else {
        panic!("no os on the first event");
    };
    assert_eq!(os.arch, std::env::consts::ARCH);
    let want = match std::fs::read_to_string("/etc/os-release") {
        Ok(text) if cfg!(target_os = "linux") => {
            dine_proto::HostOs::from_os_release(&text, std::env::consts::ARCH)
        }
        _ => return assert_eq!(os.id, "macos"),
    };
    assert_eq!(os, want);
}

#[tokio::test]
async fn a_machine_with_a_preview_domain_says_its_pages_open_there() {
    let w = World::start_with(vec![(
        "DINE_PREVIEW_DOMAIN".into(),
        "preview.example.net".into(),
    )]);
    assert_eq!(
        first_previews(&w).await,
        Some(PreviewPath::Domain {
            domain: "preview.example.net".into()
        })
    );
}

#[tokio::test]
async fn a_machine_on_the_home_network_says_so_and_one_with_neither_says_none() {
    let w = World::start_with(vec![("DINE_LAN_ADDR".into(), "10.0.0.10".into())]);
    assert_eq!(first_previews(&w).await, Some(PreviewPath::Lan));
    let w = World::start_with(vec![("DINE_LAN_ADDR".into(), "off".into())]);
    assert_eq!(first_previews(&w).await, Some(PreviewPath::Unavailable));
}
