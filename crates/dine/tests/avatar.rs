//! Which GitHub account a person's avatar comes from.

use dine::avatar::{login_from_email, resolve_login};

#[test]
fn a_github_noreply_email_names_the_account() {
    assert_eq!(
        login_from_email("alice@users.noreply.github.com").as_deref(),
        Some("alice")
    );
    // The form with the numeric id in front.
    assert_eq!(
        login_from_email("12345+Alice-Dev@Users.NoReply.GitHub.com").as_deref(),
        Some("Alice-Dev")
    );
    for not in [
        "alice@example.com",
        "alice@users.noreply.github.com.example.com",
        "@users.noreply.github.com",
        "a b@users.noreply.github.com",
        "-x@users.noreply.github.com",
        "alice@noreply.github.com",
    ] {
        assert_eq!(login_from_email(not), None, "{not}");
    }
}

#[test]
fn the_persons_choice_beats_the_credentials_account_which_beats_the_email() {
    let email = Some("carol@users.noreply.github.com");
    assert_eq!(
        resolve_login(Some("alice"), Some("bob"), email).as_deref(),
        Some("alice")
    );
    assert_eq!(
        resolve_login(None, Some("bob"), email).as_deref(),
        Some("bob")
    );
    assert_eq!(resolve_login(None, None, email).as_deref(), Some("carol"));
    // A choice that is not a GitHub username is ignored, not trusted.
    assert_eq!(
        resolve_login(Some("../x"), Some("bob"), None).as_deref(),
        Some("bob")
    );
    // Nothing known: no avatar, the app shows the initial.
    assert_eq!(resolve_login(None, None, Some("alice@example.com")), None);
    assert_eq!(resolve_login(None, None, None), None);
}

mod fetch {
    use dine::avatar::{Avatar, Found, MAX_IMAGE, Pictures};
    use dine_proto::AvatarSource;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-pretend-pixels";
    const JPEG: &[u8] = b"\xff\xd8\xff-pretend-photo";

    /// A GitHub stand-in: alice is account 7 (and what the token "tok-a"
    /// belongs to), the picture of account 7 is a PNG, account 8's is not an
    /// image and account 9's is too large. Every request is recorded as
    /// "path|authorization header".
    async fn fake() -> (String, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let log = log.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = s.read(&mut buf).await.unwrap();
                    let head = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                    let auth = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("authorization: ")
                                .map(str::to_owned)
                        })
                        .unwrap_or_default();
                    log.lock().unwrap().push(format!("{path}|{auth}"));
                    let path = path.split('?').next().unwrap();
                    let (status, ctype, body): (&str, &str, Vec<u8>) = match path {
                        "/user" if auth == "bearer tok-a" => (
                            "200 OK",
                            "application/json",
                            br#"{"login":"alice","id":7}"#.to_vec(),
                        ),
                        "/user" => ("401 Unauthorized", "application/json", b"{}".to_vec()),
                        "/users/alice" => (
                            "200 OK",
                            "application/json",
                            br#"{"login":"alice","id":7}"#.to_vec(),
                        ),
                        "/users/mallory" => (
                            "200 OK",
                            "application/json",
                            br#"{"login":"mallory","id":8}"#.to_vec(),
                        ),
                        "/users/hog" => (
                            "200 OK",
                            "application/json",
                            br#"{"login":"hog","id":9}"#.to_vec(),
                        ),
                        "/a/pic=s96-c" => ("200 OK", "image/jpeg", JPEG.to_vec()),
                        "/a/svg" => (
                            "200 OK",
                            "image/svg+xml",
                            b"<svg onload=alert(1)/>".to_vec(),
                        ),
                        "/u/7" => ("200 OK", "image/png", PNG.to_vec()),
                        "/u/8" => (
                            "200 OK",
                            "image/svg+xml",
                            b"<svg onload=alert(1)/>".to_vec(),
                        ),
                        "/u/9" => ("200 OK", "image/png", [PNG, &vec![0u8; MAX_IMAGE]].concat()),
                        _ => ("404 Not Found", "application/json", b"{}".to_vec()),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                });
            }
        });
        (base, seen)
    }

    fn client(base: &str) -> Pictures {
        let http = dine::push::http_client().unwrap();
        let gh = dine::github_api::Client::with_base(http.clone(), base);
        Pictures::with_bases(http, gh, base)
    }

    /// The app asks for avatars on every load; GitHub's account lookup is
    /// asked once an hour, however often.
    #[tokio::test]
    async fn the_account_is_asked_of_github_once_however_often_the_picture_is_wanted() {
        let (base, seen) = fake().await;
        let p = client(&base);
        for _ in 0..5 {
            p.github(None, Some(("github", "tok-a")), None)
                .await
                .unwrap();
            p.github(Some("alice"), None, None).await.unwrap();
        }
        let seen = seen.lock().unwrap();
        let asked = |path: &str| seen.iter().filter(|r| r.starts_with(path)).count();
        assert_eq!(
            (asked("/user|"), asked("/users/alice|")),
            (1, 1),
            "{seen:?}"
        );
    }

    #[tokio::test]
    async fn the_token_names_the_account_and_the_picture_comes_back_as_a_data_url() {
        let (base, seen) = fake().await;
        let a = client(&base)
            .github(None, Some(("github", "tok-a")), None)
            .await
            .expect("an avatar");
        assert_eq!(a.login, "alice");
        let b64 = a
            .image
            .strip_prefix("data:image/png;base64,")
            .expect("png data url");
        assert_eq!(data_encoding::BASE64.decode(b64.as_bytes()).unwrap(), PNG);
        // The token went to the account lookup only, never to the picture.
        for r in seen.lock().unwrap().iter() {
            assert_eq!(r.contains("tok-a"), r.starts_with("/user|"), "{r}");
        }
    }

    #[tokio::test]
    async fn a_rejected_token_falls_back_to_the_git_email_and_nothing_known_gives_none() {
        let (base, _) = fake().await;
        let g = client(&base);
        let a = g
            .github(
                None,
                Some(("github", "stale")),
                Some("alice@users.noreply.github.com"),
            )
            .await
            .expect("an avatar");
        assert_eq!(a.login, "alice");
        assert_eq!(
            g.github(None, Some(("github", "stale")), Some("alice@example.com"))
                .await,
            None::<Avatar>
        );
        // An account GitHub does not know has no avatar.
        assert_eq!(g.github(Some("nobody"), None, None).await, None);
    }

    #[tokio::test]
    async fn only_small_real_images_are_passed_on() {
        let (base, _) = fake().await;
        let g = client(&base);
        assert!(g.github(Some("alice"), None, None).await.is_some());
        assert_eq!(
            g.github(Some("mallory"), None, None).await,
            None,
            "svg is not accepted"
        );
        assert_eq!(g.github(Some("hog"), None, None).await, None, "too large");
    }

    #[tokio::test]
    async fn the_sign_in_picture_comes_first_then_github_then_nothing() {
        let (base, seen) = fake().await;
        let p = client(&base);
        // The provider's picture, asked for at 96 pixels; GitHub is not asked at all.
        let signin = format!("{base}/a/pic=s1024-c");
        let f = p
            .find(Some(&signin), None, Some(("github", "tok-a")), None)
            .await
            .expect("an avatar");
        assert_eq!(f.source, AvatarSource::SignIn);
        assert_eq!(f.login, None);
        let b64 = f
            .image
            .strip_prefix("data:image/jpeg;base64,")
            .expect("jpeg");
        assert_eq!(data_encoding::BASE64.decode(b64.as_bytes()).unwrap(), JPEG);
        assert_eq!(
            seen.lock().unwrap().clone(),
            vec!["/a/pic=s96-c|".to_owned()],
            "only the picture was fetched"
        );
        // A sign-in picture that is unusable (or none) gives the GitHub one.
        for broken in [
            Some(format!("{base}/a/svg")),
            Some(format!("{base}/a/gone")),
            None,
        ] {
            let f = p
                .find(broken.as_deref(), None, Some(("github", "tok-a")), None)
                .await
                .expect("the GitHub avatar");
            assert_eq!(
                (f.source, f.login.as_deref()),
                (AvatarSource::Github, Some("alice")),
                "{broken:?}"
            );
        }
        // Neither: nothing, and the app draws the initials.
        assert_eq!(
            p.find(
                Some(&format!("{base}/a/gone")),
                None,
                None,
                Some("alice@example.com")
            )
            .await,
            None::<Found>
        );
    }
}

mod credential {
    use dine::authz::Principal;
    use dine::avatar::github_credential;
    use dine::scope::Scope;
    use dine::vault::Credential;
    use dine_proto::profile::Role;

    fn cred(name: &str, hosts: &[&str], value: &str) -> Credential {
        Credential {
            name: name.into(),
            env: "GH_TOKEN".into(),
            hosts: hosts.iter().map(|h| h.to_string()).collect(),
            value: value.into(),
            headers: vec![],
            grant_by_default: None,
            ..Default::default()
        }
    }

    fn person(email: &str) -> Scope {
        Scope::of(&Principal::User {
            email: email.into(),
            role: Role::Member,
        })
    }

    #[test]
    fn a_person_uses_only_their_own_github_credential() {
        let alice = person("alice@example.com");
        let bob = person("bob@example.com");
        let all = vec![
            cred(
                &bob.stored_name("github").unwrap(),
                &["api.github.com"],
                "bobs",
            ),
            cred(
                &alice.stored_name("other").unwrap(),
                &["example.com"],
                "not-github",
            ),
            cred(
                &alice.stored_name("gh").unwrap(),
                &["github.com", "api.github.com"],
                "alices",
            ),
        ];
        assert_eq!(
            github_credential(&all, &alice).map(|c| c.value.as_str()),
            Some("alices")
        );
        assert_eq!(
            github_credential(&all, &bob).map(|c| c.value.as_str()),
            Some("bobs")
        );
        assert!(github_credential(&all, &person("carol@example.com")).is_none());
        // A device never sees a person's credential, only the machine's own.
        let device = Scope::of(&Principal::Owner);
        assert!(github_credential(&all, &device).is_none());
        let mut with_machine = all.clone();
        with_machine.push(cred("github", &["api.github.com"], "machines"));
        assert_eq!(
            github_credential(&with_machine, &device).map(|c| c.value.as_str()),
            Some("machines")
        );
    }
}
