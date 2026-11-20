//! Files dropped into the app land in the sandbox, whole, under a safe
//! name, and a new agent's prompt lists them.

use crate::common;
use common::{Dine, SHELL};
use data_encoding::BASE64;
use dine_proto::files::{Attachment, CHUNK};
use dine_proto::{AgentSpec, Harness, Request, Response};

/// Sends `body` with `FileUpload`, a piece per request.
async fn upload(d: &Dine, name: &str, body: &[u8]) -> Attachment {
    let sha256 = dine_proto::profile::FileRef::of(body).sha256;
    let mut offset = 0;
    loop {
        let piece = &body[offset..(offset + CHUNK).min(body.len())];
        let r = d
            .request(Request::FileUpload {
                sha256: sha256.clone(),
                size: body.len() as u64,
                offset: offset as u64,
                data: BASE64.encode(piece),
            })
            .await;
        assert_eq!(r, Response::Ok);
        offset += piece.len();
        if offset == body.len() {
            break;
        }
    }
    Attachment {
        name: name.into(),
        sha256,
        size: body.len() as u64,
    }
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn dropped_files_land_whole_under_a_safe_name_and_a_new_agents_prompt_lists_them() {
    let d = Dine::start();
    let big: Vec<u8> = (0..CHUNK * 2 + 17).map(|i| (i % 251) as u8).collect();
    let pic = upload(&d, "../../my shot.png", &big).await;

    let agent = match d
        .request(Request::New {
            bare: None,
            projects: vec![],
            agent: AgentSpec {
                harness: Harness::Command { line: SHELL.into() },
                prompt: Some("look".into()),
            },
            credentials: Some(vec![]),
            files: vec![pic.clone()],
            network: None,
            delegate: 0,
            browser_profiles: vec![],
            tune: Default::default(),
        })
        .await
    {
        Response::Created { agent, .. } => agent,
        other => panic!("{other:?}"),
    };
    d.wait_started(&agent).await;
    let (_, info) = d.agent(&agent).await;
    let prompt = info.prompt.unwrap();
    let path = prompt.lines().last().unwrap().to_owned();
    assert!(prompt.starts_with("look\n\nAttached files:\n"), "{prompt}");
    assert!(
        path.starts_with("/workspace/.dine/uploads/") && path.ends_with("-my-shot.png"),
        "{path}"
    );
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let sum = t.run(&format!("sha256sum {path}")).await;
    assert!(sum.contains(&pic.sha256), "{sum}");
    assert!(t.run(&format!("stat -c %U {path}")).await.contains("dine"));

    // Into the running sandbox: the same name twice gets two files.
    let note = upload(&d, "note.txt", b"hello").await;
    let paths = match d
        .request(Request::FilePlace {
            workspace: agent.workspace.clone(),
            files: vec![note.clone(), note.clone()],
        })
        .await
    {
        Response::Placed { paths } => paths,
        other => panic!("{other:?}"),
    };
    assert_eq!(paths.len(), 2);
    assert_ne!(paths[0], paths[1]);
    assert!(t.run(&format!("cat {}", paths[1])).await.contains("hello"));

    // A file never uploaded is refused with its name.
    let ghost = Attachment {
        name: "ghost.txt".into(),
        sha256: "0".repeat(64),
        size: 1,
    };
    match d
        .request(Request::FilePlace {
            workspace: agent.workspace.clone(),
            files: vec![ghost],
        })
        .await
    {
        Response::Error { message } => assert!(message.contains("ghost.txt"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn a_file_over_the_limit_is_refused_on_its_first_piece() {
    let d = Dine::start();
    let r = d
        .request(Request::FileUpload {
            sha256: "1".repeat(64),
            size: 51 * 1024 * 1024,
            offset: 0,
            data: BASE64.encode(b"x"),
        })
        .await;
    match r {
        Response::Error { message } => assert!(message.contains("up to 50 MB"), "{message}"),
        other => panic!("{other:?}"),
    }
}
