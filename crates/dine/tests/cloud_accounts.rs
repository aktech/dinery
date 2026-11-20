//! Cloud accounts through a real dined and `dine cloud`: an AWS access key
//! (with a role to assume), a GCP service account key file and an Azure
//! service principal, kept sealed on the control plane, listed with what
//! they allow, and removed. No secret is in any file dined keeps, any
//! answer or its log.

use crate::common;
use common::fake::World;
use dine_proto::cloud::CloudSpec;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::Path;

async fn clouds(w: &World) -> Vec<CredentialInfo> {
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => credentials
            .into_iter()
            .filter(|c| c.cloud.is_some())
            .collect(),
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

fn anywhere(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            anywhere(&p, needle)
        } else {
            std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
        }
    })
}

fn ok(o: &std::process::Output) -> String {
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

const AWS_SECRET: &str = "wJalrXUtnFEMIK7MDENGbPxRfiCYzz0SECRET0aws";
const AZURE_SECRET: &str = "azure0client0secret0value0Q8~x";
const GCP_KEY_BODY: &str = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC0GCP0PRIVATE0KEY";

#[tokio::test]
async fn each_cloud_is_added_sealed_listed_and_removed() {
    let w = World::start();
    ok(&w.d.run(
        &[
            "cloud",
            "add",
            "aws",
            "--access-key-id",
            "AKIAIOSFODNN7EXAMPLE",
            "--role-arn",
            "arn:aws:iam::123456789012:role/agents",
            "--service",
            "s3",
            "--service",
            "ec2",
            "--region",
            "eu-west-1",
        ],
        &format!("{AWS_SECRET}\n"),
    ));
    let key = w.d.home.join("sa.json");
    std::fs::write(
        &key,
        serde_json::json!({
            "type": "service_account",
            "project_id": "demo-project",
            "private_key_id": "0123abcd",
            "private_key": format!("-----BEGIN PRIVATE KEY-----\n{GCP_KEY_BODY}\n-----END PRIVATE KEY-----\n"),
            "client_email": "agents@demo-project.iam.gserviceaccount.com",
            "token_uri": "https://oauth2.googleapis.com/token",
        })
        .to_string(),
    )
    .unwrap();
    ok(&w.d.cli(&[
        "cloud",
        "add",
        "gcp",
        "--key-file",
        &key.display().to_string(),
    ]));
    ok(&w.d.run(
        &[
            "cloud",
            "add",
            "azure",
            "--tenant-id",
            "00000000-0000-0000-0000-000000000001",
            "--client-id",
            "00000000-0000-0000-0000-000000000002",
            "--subscription-id",
            "00000000-0000-0000-0000-000000000003",
        ],
        &format!("{AZURE_SECRET}\n"),
    ));

    let cs = clouds(&w).await;
    assert_eq!(cs.len(), 3, "{cs:?}");
    let by = |id: &str| {
        cs.iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("no {id} in {cs:?}"))
    };
    let aws = by("aws-123456789012");
    match aws.cloud.as_ref().unwrap() {
        CloudSpec::Aws {
            access_key_id,
            role_arn,
            services,
            regions,
            ..
        } => {
            assert_eq!(access_key_id, "AKIAIOSFODNN7EXAMPLE");
            assert_eq!(
                role_arn.as_deref(),
                Some("arn:aws:iam::123456789012:role/agents")
            );
            assert_eq!(services, &["s3", "ec2"]);
            assert_eq!(regions, &["eu-west-1"]);
        }
        other => panic!("{other:?}"),
    }
    assert!(!aws.grant_by_default && aws.hosts.is_empty());
    match by("gcp-demo-project").cloud.as_ref().unwrap() {
        CloudSpec::Gcp {
            project_id,
            client_email,
            ..
        } => {
            assert_eq!(project_id, "demo-project");
            assert_eq!(client_email, "agents@demo-project.iam.gserviceaccount.com");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        by("azure-00000000").cloud,
        Some(CloudSpec::Azure { .. })
    ));

    let ls = ok(&w.d.cli(&["cloud", "ls"]));
    for fact in [
        "aws-123456789012",
        "arn:aws:iam::123456789012:role/agents",
        "s3, ec2",
        "gcp-demo-project",
        "agents@demo-project.iam.gserviceaccount.com",
        "azure-00000000",
    ] {
        assert!(ls.contains(fact), "{fact} not in\n{ls}");
    }

    let data = w.d.home.join("data");
    for secret in [AWS_SECRET, AZURE_SECRET, GCP_KEY_BODY] {
        assert!(!anywhere(&data, secret.as_bytes()), "{secret} in a file");
        assert!(!w.d.log().contains(secret));
        assert!(
            !serde_json::to_string(&clouds(&w).await)
                .unwrap()
                .contains(secret)
        );
    }

    ok(&w.d.cli(&["cloud", "rm", "gcp-demo-project"]));
    assert_eq!(clouds(&w).await.len(), 2);
}

#[tokio::test]
async fn what_dine_cannot_keep_safe_is_refused_with_the_reason() {
    let w = World::start();
    let bad = w.d.run(
        &["cloud", "add", "aws", "--access-key-id", "not a key"],
        "x\n",
    );
    assert!(!bad.status.success());
    let key = w.d.home.join("user.json");
    std::fs::write(&key, r#"{"type":"authorized_user","refresh_token":"r"}"#).unwrap();
    let out = w.d.run(
        &[
            "cloud",
            "add",
            "gcp",
            "--key-file",
            &key.display().to_string(),
        ],
        "",
    );
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("service account"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(clouds(&w).await.is_empty());
}

#[tokio::test]
async fn an_account_reached_without_a_key_cannot_be_added_by_hand() {
    // Only Connect Google Cloud makes one: its value is dine's own signing
    // key, which a client never supplies.
    let w = World::start();
    let spec = CloudSpec::Gcp {
        project_id: "demo-project".into(),
        client_email: "dine-a1b2c3@demo-project.iam.gserviceaccount.com".into(),
        scopes: vec![],
        federation: Some(dine_proto::cloud::GcpFederation {
            project_number: "123456789012".into(),
            pool: "dine-a1b2c3".into(),
            provider: "dine".into(),
            issuer: "https://dine.invalid/gcp/a1b2c3".into(),
            subject: "dine:a1b2c3".into(),
            roles: vec![],
            act_as: None,
        }),
    };
    let r =
        w.d.request(Request::CloudAdd {
            name: None,
            spec,
            secret: "dine-es256:AAAA".into(),
        })
        .await;
    match r {
        Response::Error { message } => {
            assert!(message.contains("Connect Google Cloud"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert!(clouds(&w).await.is_empty());
}
