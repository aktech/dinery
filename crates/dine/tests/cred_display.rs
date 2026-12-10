//! A stored credential is shown by the name its person gave it, then its
//! tags: never by an AWS access key id, an Azure or OAuth client id, a
//! token, a secret or an SSH key's fingerprint. Where an identifier has to
//! appear it is cut to its last four characters.

use crate::common;
use common::fake::World;

const KEY_ID: &str = "AKIAIOSFODNN7EXAMPLE";
const OTHER_KEY_ID: &str = "AKIAI44QH8DHBEXAMPLE";
const AWS_SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
const AZURE_CLIENT: &str = "11111111-2222-3333-4444-555555555555";
const AZURE_SECRET: &str = "azure0client0secret0value0Q8~x";
const OAUTH_CLIENT: &str = "123456789012-abcdefghijklmnop.apps.example.com";
const OAUTH_SECRET: &str = "oauth-client-secret-placeholder";
const REDIRECT: &str = "https://dine.example.com/connectors/callback";

/// An AWS access key id anywhere in `s`: `AKIA` or `ASIA` and 16 more.
fn aws_key_id(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(19)).find_map(|i| {
        let w = &b[i..i + 20];
        let ok = (w.starts_with(b"AKIA") || w.starts_with(b"ASIA"))
            && w[4..]
                .iter()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        ok.then(|| &s[i..i + 20])
    })
}

/// A whole `SHA256:` fingerprint (43 base64 characters) anywhere in `s`.
fn fingerprint(s: &str) -> bool {
    s.match_indices("SHA256:").any(|(i, _)| {
        s[i + 7..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '/')
            .count()
            >= 43
    })
}

fn shows_nothing_secret(what: &str, s: &str) {
    assert_eq!(aws_key_id(s), None, "{what} shows an AWS key id:\n{s}");
    assert!(!fingerprint(s), "{what} shows a whole fingerprint:\n{s}");
    for v in [
        AZURE_CLIENT,
        OAUTH_CLIENT,
        AWS_SECRET,
        AZURE_SECRET,
        OAUTH_SECRET,
    ] {
        assert!(!s.contains(v), "{what} shows {v}:\n{s}");
    }
}

fn text(o: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(o: std::process::Output) -> String {
    assert!(o.status.success(), "{}", text(&o));
    text(&o)
}

#[tokio::test]
async fn the_cli_and_dined_show_credentials_by_their_names_never_their_ids() {
    let w = World::start();
    let mut seen = Vec::new();
    seen.push((
        "cloud add aws",
        ok(w.d.run(
            &[
                "cloud",
                "add",
                "aws",
                "--access-key-id",
                KEY_ID,
                "--name",
                "acme-dev",
            ],
            &format!("{AWS_SECRET}\n"),
        )),
    ));
    // Unnamed, it is not named after its key.
    seen.push((
        "cloud add aws unnamed",
        ok(w.d.run(
            &["cloud", "add", "aws", "--access-key-id", OTHER_KEY_ID],
            &format!("{AWS_SECRET}\n"),
        )),
    ));
    seen.push((
        "cloud add azure",
        ok(w.d.run(
            &[
                "cloud",
                "add",
                "azure",
                "--tenant-id",
                "00000000-0000-0000-0000-000000000001",
                "--client-id",
                AZURE_CLIENT,
                "--name",
                "azure-ops",
            ],
            &format!("{AZURE_SECRET}\n"),
        )),
    ));
    // A key mistyped is named in the refusal only by its ending.
    let bad = w.d.run(
        &[
            "cloud",
            "add",
            "aws",
            "--access-key-id",
            "AKIAIOSFODNN7EXAMPLE!",
        ],
        "x\n",
    );
    assert!(!bad.status.success());
    seen.push(("a refused key", text(&bad)));
    let bad = w.d.run(
        &[
            "cloud",
            "add",
            "azure",
            "--tenant-id",
            "nope",
            "--client-id",
            AZURE_CLIENT,
        ],
        "x\n",
    );
    assert!(!bad.status.success());
    seen.push(("a refused tenant", text(&bad)));
    ok(w.d.cli(&["cred", "tag", "acme-dev", "work"]));
    seen.push((
        "ssh-key gen",
        ok(w.d.cli(&["ssh-key", "gen", "lab", "--label", "Lab"]))
            .lines()
            .filter(|l| !l.starts_with("ssh-ed25519 "))
            .collect::<Vec<_>>()
            .join("\n"),
    ));
    seen.push((
        "connect client add",
        ok(w.d.run(
            &[
                "connect",
                "client",
                "add",
                "google",
                "--label",
                "Work",
                "--client-id",
                OAUTH_CLIENT,
                "--redirect-uri",
                REDIRECT,
            ],
            &format!("{OAUTH_SECRET}\n"),
        )),
    ));

    let cloud_ls = ok(w.d.cli(&["cloud", "ls"]));
    assert!(cloud_ls.contains("acme-dev [work]"), "{cloud_ls}");
    assert!(cloud_ls.contains("azure-ops"), "{cloud_ls}");
    assert!(cloud_ls.contains("…5555"), "{cloud_ls}");
    let cred_ls = ok(w.d.cli(&["cred", "ls"]));
    assert!(cred_ls.contains("acme-dev"), "{cred_ls}");
    let ssh_ls = ok(w.d.cli(&["ssh-key", "ls"]));
    assert!(ssh_ls.contains("Lab"), "{ssh_ls}");
    let client_ls = ok(w.d.cli(&["connect", "client", "ls"]));
    assert!(
        client_ls.contains("Work") && client_ls.contains("….com"),
        "{client_ls}"
    );
    seen.extend([
        ("cloud ls", cloud_ls),
        ("cred ls", cred_ls),
        ("ssh-key ls", ssh_ls),
        ("connect client ls", client_ls),
        ("dined's log", w.d.log()),
    ]);
    for (what, s) in &seen {
        shows_nothing_secret(what, s);
    }
}

#[test]
fn a_masked_identifier_keeps_only_its_last_four_characters() {
    assert_eq!(dine_proto::masked(KEY_ID), "…MPLE");
    assert_eq!(dine_proto::masked("abc"), "…");
}

#[test]
fn an_oauth_client_is_logged_without_its_client_id() {
    let c = dine::connect::Client {
        id: "work".into(),
        label: "Work".into(),
        client_id: OAUTH_CLIENT.into(),
        client_secret: OAUTH_SECRET.into(),
        redirect_uri: REDIRECT.into(),
    };
    shows_nothing_secret("a client's Debug", &format!("{c:?}"));
}

#[test]
fn a_sandbox_is_told_of_an_aws_account_by_its_name_not_its_key() {
    use dine_proto::cloud::CloudSpec;
    let c = dine::vault::Credential {
        name: "acme-dev".into(),
        env: "AWS_ACCESS_KEY_ID".into(),
        value: AWS_SECRET.into(),
        cloud: Some(CloudSpec::Aws {
            access_key_id: KEY_ID.into(),
            role_arn: None,
            external_id: None,
            session_policy: None,
            services: vec![],
            regions: vec![],
            actions: Vec::new(),
            roles_anywhere: None,
        }),
        ..Default::default()
    };
    let skills = dine::connect::agent_skills(&["acme-dev".into()], &[c], &Default::default());
    let (_, body) = skills.iter().find(|(n, _)| n == "dine-connectors").unwrap();
    assert!(body.contains("\n## AWS acme-dev\n"), "{body}");
    assert_eq!(aws_key_id(body), None, "{body}");
}

#[test]
fn the_cli_calls_a_cloud_account_by_its_name() {
    use dine_proto::cloud::CloudSpec;
    let c = dine_proto::CredentialInfo {
        name: "acme-dev".into(),
        id: "acme-dev".into(),
        added: 0,
        env: "AWS_ACCESS_KEY_ID".into(),
        hosts: vec![],
        headers: vec![],
        grant_by_default: false,
        identity: None,
        oauth: None,
        connection: None,
        tags: vec!["work".into()],
        label: None,
        ssh: None,
        kube: None,
        db: None,
        plugin: None,
        cloud: Some(CloudSpec::Aws {
            access_key_id: KEY_ID.into(),
            role_arn: None,
            external_id: None,
            session_policy: None,
            services: vec![],
            regions: vec![],
            actions: Vec::new(),
            roles_anywhere: None,
        }),
    };
    assert_eq!(dine::identity::label(&c), "acme-dev");
    assert_eq!(dine::identity::tagged(&c), "acme-dev [work]");
}
