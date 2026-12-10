//! Whose account a stored credential is, asked of stand-ins for GitHub and
//! Anthropic that answer like the real services.

use dine::identity::Checker;
use dine::vault::Credential;
use dine_proto::{IdentityKind, IdentityStatus};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-pretend-pixels";

/// One canned reply: status, extra headers, body.
type Reply = (u16, Vec<(&'static str, &'static str)>, Vec<u8>);

/// A server answering each request with `answer(path, headers)`; every
/// request is recorded as its head.
async fn fake(
    answer: impl Fn(&str, &str) -> Reply + Send + Sync + 'static,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let (log, answer) = (log.clone(), answer.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).await.unwrap();
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                log.lock().unwrap().push(head.clone());
                let (status, headers, body) = answer(&path, &head.to_ascii_lowercase());
                let mut out = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n",
                    body.len()
                );
                for (k, v) in headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                let _ = s.write_all(out.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    (base, seen)
}

fn cred(env: &str, hosts: &[&str], value: &str) -> Credential {
    Credential {
        name: "x".into(),
        env: env.into(),
        hosts: hosts.iter().map(|h| h.to_string()).collect(),
        value: value.into(),
        ..Default::default()
    }
}

fn github(value: &str) -> Credential {
    cred("GH_TOKEN", &["github.com", "api.github.com"], value)
}

fn checker(base: &str) -> Checker {
    let http = dine::push::http_client().unwrap();
    let gh = dine::github_api::Client::with_base(http.clone(), base);
    Checker::with_bases(http, gh, base, base)
}

const OCTOCAT: &str =
    r#"{"login":"octocat","id":583231,"name":"The Octocat","avatar_url":"https://example.com/x"}"#;

#[tokio::test]
async fn a_github_token_names_its_account_with_picture_scopes_and_expiry() {
    let (base, seen) = fake(|path, head| match path {
        "/user" if head.contains("authorization: bearer ghp_secret1234") => (
            200,
            vec![
                ("content-type", "application/json"),
                ("x-oauth-scopes", "repo, read:org"),
                (
                    "github-authentication-token-expiration",
                    "2027-01-31 00:00:00 UTC",
                ),
            ],
            OCTOCAT.into(),
        ),
        "/u/583231?s=96" => (200, vec![("content-type", "image/png")], PNG.into()),
        _ => (404, vec![], vec![]),
    })
    .await;
    let id = checker(&base).check(&github("ghp_secret1234"), 1000).await;
    assert_eq!(id.kind, IdentityKind::Github);
    assert_eq!(id.status, IdentityStatus::Ok);
    assert_eq!(id.checked, 1000);
    assert_eq!(id.login.as_deref(), Some("octocat"));
    assert_eq!(id.name.as_deref(), Some("The Octocat"));
    assert_eq!(id.scopes.as_deref(), Some("repo, read:org"));
    assert_eq!(id.expires.as_deref(), Some("2027-01-31 00:00:00 UTC"));
    assert_eq!(id.ending.as_deref(), Some("1234"));
    assert!(id.avatar.unwrap().starts_with("data:image/png;base64,"));
    // The picture is fetched by account id, never from the address GitHub gave.
    let heads = seen.lock().unwrap();
    assert!(!heads.iter().any(|h| h.contains("example.com/x")));
    // The token goes only to the account lookup.
    let with_token: Vec<_> = heads
        .iter()
        .filter(|h| h.to_ascii_lowercase().contains("ghp_secret1234"))
        .collect();
    assert_eq!(with_token.len(), 1);
    assert!(with_token[0].starts_with("GET /user "));
}

/// The hourly check asks with the ETag of the last answer: an unchanged
/// account costs nothing of the token's hourly limit, and still checks it.
#[tokio::test]
async fn checking_again_asks_with_the_etag_and_an_unchanged_answer_keeps_the_account() {
    let (base, seen) = fake(|path, head| match path {
        "/user" if head.contains("if-none-match: \"a1\"") => {
            (304, vec![("etag", "\"a1\"")], vec![])
        }
        "/user" => (
            200,
            vec![("etag", "\"a1\""), ("x-oauth-scopes", "repo")],
            OCTOCAT.into(),
        ),
        _ => (404, vec![], vec![]),
    })
    .await;
    let c = checker(&base);
    let first = c.check(&github("ghp_secret1234"), 1000).await;
    let again = c.check(&github("ghp_secret1234"), 2000).await;
    assert_eq!(again.status, IdentityStatus::Ok);
    assert_eq!(again.checked, 2000);
    assert_eq!((again.login, again.scopes), (first.login, first.scopes));
    let users: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|h| h.starts_with("GET /user "))
        .map(|h| h.to_ascii_lowercase())
        .collect();
    assert_eq!(users.len(), 2);
    assert!(users[1].contains("if-none-match: \"a1\""), "{}", users[1]);
}

#[tokio::test]
async fn a_refused_github_token_is_invalid_but_still_shows_whose_it_was() {
    let (base, _) = fake(|_, _| (401, vec![], br#"{"message":"Bad credentials"}"#.to_vec())).await;
    let now = checker(&base)
        .check(&github("ghp_revoked12345"), 2000)
        .await;
    assert_eq!(now.status, IdentityStatus::Invalid);
    assert!(now.error.as_deref().unwrap().contains("refused"));
    let before = dine_proto::CredIdentity {
        kind: IdentityKind::Github,
        status: IdentityStatus::Ok,
        checked: 1000,
        login: Some("octocat".into()),
        ..Default::default()
    };
    let shown = dine::identity::merged(Some(&before), now);
    assert_eq!(shown.status, IdentityStatus::Invalid);
    assert_eq!(shown.checked, 2000);
    assert_eq!(shown.login.as_deref(), Some("octocat"));
}

#[tokio::test]
async fn github_being_down_is_not_a_bad_token() {
    let (base, _) = fake(|_, _| (503, vec![], vec![])).await;
    let id = checker(&base).check(&github("ghp_secret1234"), 1).await;
    assert_eq!(id.status, IdentityStatus::Error);
    assert!(id.error.as_deref().unwrap().contains("503"));
}

fn claude(value: &str) -> Credential {
    cred("CLAUDE_CODE_OAUTH_TOKEN", &["api.anthropic.com"], value)
}

/// A `claude setup-token` token has only the `user:inference` scope, so
/// nothing names its account; but listing the models (`GET /v1/models`,
/// no model call) is refused for a bad one, which is enough to know it
/// works before an agent gets it.
fn models(path: &str, head: &str, good: &str) -> Reply {
    let auth = format!("authorization: bearer {good}");
    match path {
        "/v1/models" if head.starts_with("get ") && head.contains("anthropic-beta: oauth-") => {
            match head.contains(&auth) {
                true => (200, vec![], br#"{"data":[],"has_more":false}"#.to_vec()),
                false => (
                    401,
                    vec![],
                    br#"{"type":"error","error":{"type":"authentication_error"}}"#.to_vec(),
                ),
            }
        }
        _ => (404, vec![], vec![]),
    }
}

#[tokio::test]
async fn a_claude_setup_token_is_checked_by_listing_the_models() {
    let (base, seen) = fake(|path, head| models(path, head, "sk-ant-oat01-secret9876")).await;
    let id = checker(&base)
        .check(&claude("sk-ant-oat01-secret9876"), 5)
        .await;
    assert_eq!(id.kind, IdentityKind::Claude);
    assert_eq!(id.status, IdentityStatus::Ok, "{:?}", id.error);
    assert_eq!(id.ending.as_deref(), Some("9876"));
    assert_eq!(id.email, None);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "one call, and no model call: {seen:?}");
    assert!(seen[0].starts_with("GET /v1/models "), "{}", seen[0]);
}

#[tokio::test]
async fn a_refused_claude_token_is_invalid_and_claude_being_down_is_not() {
    let (base, _) = fake(|path, head| models(path, head, "sk-ant-oat01-other0000")).await;
    let id = checker(&base)
        .check(&claude("sk-ant-oat01-secret9876"), 5)
        .await;
    assert_eq!(id.status, IdentityStatus::Invalid);
    assert!(id.error.as_deref().unwrap().contains("refused"));
    let (base, _) = fake(|_, _| (529, vec![], vec![])).await;
    let id = checker(&base)
        .check(&claude("sk-ant-oat01-secret9876"), 5)
        .await;
    assert_eq!(id.status, IdentityStatus::Error);
}

#[tokio::test]
async fn an_anthropic_api_key_names_its_organization_only() {
    let (base, seen) = fake(|path, head| match path {
        "/v1/organizations/me" if head.contains("x-api-key: sk-ant-api03-secret4321") => (
            200,
            vec![],
            br#"{"id":"12345678-1234-5678-1234-567812345678","name":"Example Org","type":"organization"}"#.to_vec(),
        ),
        _ => (404, vec![], vec![]),
    })
    .await;
    let key = cred(
        "ANTHROPIC_API_KEY",
        &["api.anthropic.com"],
        "sk-ant-api03-secret4321",
    );
    let id = checker(&base).check(&key, 5).await;
    assert_eq!(id.kind, IdentityKind::AnthropicKey);
    assert_eq!(id.status, IdentityStatus::Ok);
    assert_eq!(id.org.as_deref(), Some("Example Org"));
    assert_eq!(id.email, None);
    assert_eq!(id.ending.as_deref(), Some("4321"));
    assert!(seen.lock().unwrap()[0].contains("anthropic-version: 2023-06-01"));
}

#[tokio::test]
async fn other_keys_are_never_sent_anywhere_and_show_their_ending() {
    let (base, seen) = fake(|_, _| (200, vec![], vec![])).await;
    let key = cred("OPENAI_API_KEY", &["api.openai.com"], "sk-proj-secretabcd");
    let id = checker(&base).check(&key, 5).await;
    assert_eq!(id.kind, IdentityKind::Key);
    assert_eq!(id.status, IdentityStatus::Unchecked);
    assert_eq!(id.ending.as_deref(), Some("abcd"));
    // A short value would give too much of itself away.
    let short = cred("OPENAI_API_KEY", &["api.openai.com"], "abcdefgh");
    assert_eq!(checker(&base).check(&short, 5).await.ending, None);
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn the_cli_names_each_account_in_a_few_characters() {
    use dine::identity::account;
    use dine_proto::CredIdentity;
    let id = |kind, status, f: fn(&mut CredIdentity)| {
        let mut i = CredIdentity {
            kind,
            status,
            ending: Some("1234".into()),
            ..Default::default()
        };
        f(&mut i);
        Some(i)
    };
    assert_eq!(
        account(
            id(IdentityKind::Github, IdentityStatus::Ok, |i| i.login =
                Some("octocat".into()))
            .as_ref()
        ),
        "@octocat"
    );
    assert_eq!(
        account(id(IdentityKind::Claude, IdentityStatus::Unchecked, |_| {}).as_ref()),
        "token …1234"
    );
    assert_eq!(
        account(
            id(IdentityKind::AnthropicKey, IdentityStatus::Ok, |i| i.org =
                Some("Example Org".into()))
            .as_ref()
        ),
        "Example Org, key …1234"
    );
    assert_eq!(
        account(id(IdentityKind::Key, IdentityStatus::Unchecked, |_| {}).as_ref()),
        "key …1234"
    );
    assert_eq!(
        account(
            id(IdentityKind::Github, IdentityStatus::Invalid, |i| i.login =
                Some("octocat".into()))
            .as_ref()
        ),
        "@octocat INVALID"
    );
    assert_eq!(account(None), "-");
}

#[test]
fn the_cli_calls_a_credential_by_its_account_never_by_its_id() {
    use dine::identity::label;
    use dine_proto::{CredIdentity, CredentialInfo, OauthInfo};
    let cred = |name: &str| CredentialInfo {
        name: name.into(),
        id: name.into(),
        added: 0,
        env: "X".into(),
        hosts: vec!["api.example.com".into()],
        headers: vec![],
        grant_by_default: false,
        identity: None,
        oauth: None,
        connection: None,
        tags: vec![],
        label: None,
        ssh: None,
        kube: None,
        db: None,
        plugin: None,
        cloud: None,
    };
    let mut gh = cred("github");
    gh.identity = Some(CredIdentity {
        kind: IdentityKind::Github,
        status: IdentityStatus::Ok,
        login: Some("octocat".into()),
        ..Default::default()
    });
    assert_eq!(label(&gh), "GitHub @octocat");
    let mut claude = cred("claude");
    claude.identity = Some(CredIdentity {
        kind: IdentityKind::Claude,
        ending: Some("1234".into()),
        ..Default::default()
    });
    assert_eq!(label(&claude), "Claude token …1234");
    let mut google = cred("google-22ed8b1f");
    google.oauth = Some(OauthInfo {
        scopes: vec![],
        expires: 0,
        renewed: None,
        error: None,
        refused: false,
    });
    assert_eq!(label(&google), "Google sign-in");
    // A key of no known kind, never checked, keeps the name its person gave it.
    assert_eq!(label(&cred("wiki-read")), "wiki-read");
    // An SSH key by its label.
    let mut ssh = cred("lab");
    ssh.ssh = Some(dine_proto::ssh::SshKeyInfo {
        label: "Lab".into(),
        ..Default::default()
    });
    assert_eq!(label(&ssh), "SSH key Lab");
}
