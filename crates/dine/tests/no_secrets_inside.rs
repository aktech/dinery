//! Nothing credential-like ever enters a sandbox: for every kind of
//! credential dine gives agents, a sandbox granted it holds only a
//! placeholder. Each test grants one kind (`common::secrets`), with real
//! values made fresh for the test, then searches everything the stand-in
//! msb (tests/fake-msb.sh) kept of the sandbox: its variables, every file
//! dine wrote into it and every command line dine ran in it. The real
//! value, a refresh token, a client secret and any part of a split value
//! must appear nowhere. `e2e_no_secrets.rs` does the same in a real
//! microVM, its processes' memory included.

use crate::common;
use common::fake::World;
use common::secrets::{Scanner, case, msb_store, place_machine};
use std::path::Path;

/// Every file under `dir` holding one of `needles`, with the needle, but
/// msb's own store of the values its proxy swaps in.
fn found_in(dir: &Path, needles: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(p),
                Ok(t) if t.is_file() && !msb_store(&p) => {
                    let mut s = Scanner::default();
                    s.push(&std::fs::read(&p).unwrap_or_default(), needles);
                    hits.extend(
                        s.found
                            .iter()
                            .map(|i| format!("{} holds {}", p.display(), needles[*i])),
                    );
                }
                _ => {}
            }
        }
    }
    hits
}

async fn only_placeholders_inside(kind: &str) {
    let (c, secrets) = case(kind);
    let w = World::start();
    w.add_credential();
    place_machine(&w.d, &c).await;
    // A cloud account's variable (GOOGLE_CLOUD_PROJECT) names its project,
    // which is no secret: the search below is what counts for it.
    let (name, env, brokered) = (
        c.name.clone(),
        c.env.clone(),
        c.brokered() && c.cloud.is_none(),
    );
    dine::vault::Vault::on(common::state_db(&w.d.home))
        .add(c)
        .unwrap();
    let mut args = vec!["--agent", "claude", "--cred", "anthropic"];
    if name != "anthropic" {
        args.extend(["--cred", &name]);
    }
    args.push("hello");
    let id = w.d.new_agent(&args);
    w.wait_running(&id).await;
    // The variable is there, holding a placeholder: the search below
    // looks where the value would be. An SSH key or a cluster has
    // neither: dined makes its logins and its requests.
    let vm = w.msb.join("vms").join(id.workspace.sandbox_name());
    let vars = std::fs::read_to_string(vm.join("active")).unwrap();
    let line = vars.lines().find(|l| l.starts_with(&format!("E\t{env}\t")));
    match (brokered, line) {
        (true, line) => assert_eq!(line, None, "{env} became a variable"),
        (false, Some(line)) => assert!(
            line.contains("$MSB_DINE_SECRET_") || env == "GOOGLE_CLOUD_PROJECT",
            "{line}"
        ),
        // AWS and Azure accounts name no variable of their own.
        (false, None) if env.starts_with("AWS_") || env.starts_with("AZURE_") => {}
        (false, None) => panic!("{env} was not given to the sandbox:\n{vars}"),
    }
    if env == dine::vault::DB_ENV {
        // The sandbox's profile names dined's proxy, with a placeholder.
        let e = std::fs::read_to_string(vm.join("fs/etc/profile.d/dine-databases.sh")).unwrap();
        assert!(
            e.contains("@127.0.0.1:7484/") && e.contains("dine-pg-"),
            "{e}"
        );
    }
    if env == dine::vault::KUBE_ENV {
        // The sandbox's kubeconfig names dined's proxy, with a placeholder.
        let k = std::fs::read_to_string(vm.join("fs/home/dine/.kube/config")).unwrap();
        assert!(
            k.contains("https://127.0.0.1:7480") && k.contains("dine-kube-"),
            "{k}"
        );
    }
    // The whole stand-in: every VM's variables and files, and every msb
    // command dine ran, commands inside the sandbox among them.
    let hits = found_in(&w.msb, &secrets);
    assert!(hits.is_empty(), "{hits:#?}");
}

macro_rules! cases {
    ($($test:ident: $kind:literal;)*) => {
        $(
            #[tokio::test]
            async fn $test() {
                only_placeholders_inside($kind).await;
            }
        )*
        // A new kind in `common::secrets::CASES` gets its test here too.
        #[test]
        fn every_kind_has_its_test() {
            assert_eq!(common::secrets::CASES, [$($kind),*]);
            // And every kind dine knows is a case: each credential preset,
            // OAuth provider and API token connector.
            let known = dine::presets::CREDENTIALS
                .iter()
                .map(|p| p.name.to_owned())
                .chain(dine_proto::connectors::providers().iter().map(|p| p.id.clone()))
                .chain(dine_proto::connectors::token_providers().into_iter().map(|p| p.id.clone()));
            for k in known {
                assert!(common::secrets::CASES.contains(&k.as_str()), "no scan case for {k}");
            }
        }
    };
}

cases! {
    github: "github";
    anthropic_key: "anthropic";
    claude_token_and_its_rest: "claude";
    openai: "openai";
    gemini: "gemini";
    amp: "amp";
    copilot: "copilot";
    cursor: "cursor";
    grafana: "grafana";
    huggingface: "huggingface";
    openrouter: "openrouter";
    cloudflare: "cloudflare";
    google_access_refresh_and_client_secret: "google";
    antigravity_access_refresh_and_client_secret: "antigravity";
    cloudflare_oauth_access_refresh_and_client_secret: "cloudflare-oauth";
    token_connector: "wiki";
    cloudflare_connection: "cloudflare-connection";
    custom: "custom";
    ssh_key: "ssh";
    kubernetes_token: "kubernetes";
    kubernetes_client_key: "kubernetes-cert";
    aws_key_and_session: "aws";
    gcp_key_and_token: "gcp";
    azure_secret_and_token: "azure";
    postgres_password: "postgres";
}
