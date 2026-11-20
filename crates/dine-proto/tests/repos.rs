use dine_proto::{RepoInfo, Request, Response};

#[test]
fn repo_list_request_and_reply_round_trip() {
    let req: Request = serde_json::from_str(r#"{"op":"github_repos"}"#).unwrap();
    assert_eq!(
        req,
        Request::GithubRepos {
            credential: None,
            refresh: false,
            name: None,
        }
    );
    let req: Request =
        serde_json::from_str(r#"{"op":"github_repos","name":"acme/new-name"}"#).unwrap();
    assert!(
        matches!(&req, Request::GithubRepos { name: Some(n), .. } if n == "acme/new-name"),
        "{req:?}"
    );
    let r = Response::Repos {
        repos: vec![RepoInfo {
            name: "example-org/api".into(),
            private: true,
            fork: false,
            archived: false,
            pushed: "2025-01-02T03:04:05Z".into(),
            avatar: "https://avatars.githubusercontent.com/u/1001?v=4".into(),
        }],
        loading: true,
    };
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains(r#""result":"repos""#), "{json}");
    assert_eq!(serde_json::from_str::<Response>(&json).unwrap(), r);
}
