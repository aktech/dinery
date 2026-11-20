//! The cookie jar dine holds for a sandbox's Chrome on a profile: which
//! cookies a request gets, by the rules a browser follows (RFC 6265bis),
//! and what a response's Set-Cookie keeps.

use dine::cookie_jar::{Cookie, Jar, SameSite, Sent};

fn c(host: &str, name: &str, value: &str) -> Cookie {
    Cookie {
        host: host.into(),
        name: name.into(),
        value: value.into(),
        path: "/".into(),
        secure: false,
        http_only: true,
        expires: None,
        same_site: SameSite::Unspecified,
    }
}

fn navigate() -> Sent {
    Sent {
        https: true,
        site: Some("none".into()),
        mode: Some("navigate".into()),
        safe: true,
    }
}

fn names(jar: &Jar, host: &str, path: &str, how: &Sent) -> Vec<String> {
    jar.for_request(host, path, how, 1_000)
        .into_iter()
        .map(|(n, _)| n)
        .collect()
}

#[test]
fn a_request_gets_the_cookies_of_its_host_and_path() {
    let jar = Jar::new(vec![
        c(".example.com", "any", "1"),
        c("www.example.com", "host_only", "2"),
        Cookie {
            path: "/app".into(),
            ..c(".example.com", "app", "3")
        },
        c(".other.com", "other", "4"),
        Cookie {
            expires: Some(10),
            ..c(".example.com", "old", "5")
        },
        Cookie {
            secure: true,
            ..c(".example.com", "secure", "6")
        },
    ]);
    assert_eq!(
        names(&jar, "www.example.com", "/", &navigate()),
        ["any", "host_only", "secure"]
    );
    assert_eq!(
        names(&jar, "api.example.com", "/app/x", &navigate()),
        ["app", "any", "secure"]
    );
    assert_eq!(
        names(&jar, "example.com", "/application", &navigate()),
        ["any", "secure"]
    );
    let plain = Sent {
        https: false,
        ..navigate()
    };
    assert_eq!(names(&jar, "example.com", "/", &plain), ["any"]);
    assert!(names(&jar, "badexample.com", "/", &navigate()).is_empty());
}

#[test]
fn same_site_follows_where_the_request_comes_from() {
    let jar = Jar::new(vec![
        Cookie {
            same_site: SameSite::Strict,
            ..c(".example.com", "strict", "1")
        },
        Cookie {
            same_site: SameSite::Lax,
            ..c(".example.com", "lax", "2")
        },
        Cookie {
            same_site: SameSite::None,
            secure: true,
            ..c(".example.com", "none", "3")
        },
        c(".example.com", "unspecified", "4"),
    ]);
    let from = |site: &str, mode: &str, safe: bool| Sent {
        https: true,
        site: Some(site.into()),
        mode: Some(mode.into()),
        safe,
    };
    let all = ["strict", "lax", "none", "unspecified"];
    assert_eq!(
        names(
            &jar,
            "example.com",
            "/",
            &from("same-origin", "cors", false)
        ),
        all
    );
    assert_eq!(
        names(
            &jar,
            "example.com",
            "/",
            &from("same-site", "no-cors", true)
        ),
        all
    );
    // A link from another site: Lax goes, Strict does not.
    assert_eq!(
        names(
            &jar,
            "example.com",
            "/",
            &from("cross-site", "navigate", true)
        ),
        ["lax", "none", "unspecified"]
    );
    // An image or a POST from another site: only None.
    assert_eq!(
        names(
            &jar,
            "example.com",
            "/",
            &from("cross-site", "no-cors", true)
        ),
        ["none"]
    );
    assert_eq!(
        names(
            &jar,
            "example.com",
            "/",
            &from("cross-site", "navigate", false)
        ),
        ["none"]
    );
}

#[test]
fn set_cookie_is_kept_replaced_and_removed_as_a_browser_does() {
    let jar = Jar::new(vec![c(".example.com", "sid", "old")]);
    jar.set_cookie(
        "www.example.com",
        "/a/b",
        "sid=new; Domain=example.com; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=60",
        1_000,
    );
    jar.set_cookie("www.example.com", "/a/b", "pref=dark", 1_000);
    // Not for this host: ignored.
    jar.set_cookie("www.example.com", "/", "evil=1; Domain=other.com", 1_000);
    let got = jar.for_request("www.example.com", "/a/c", &navigate(), 1_000);
    assert_eq!(
        got,
        [
            ("pref".to_owned(), "dark".to_owned()),
            ("sid".to_owned(), "new".to_owned())
        ]
    );
    let all = jar.all();
    let sid = all.iter().find(|c| c.name == "sid").unwrap();
    assert_eq!(
        (sid.host.as_str(), sid.secure, sid.http_only, sid.same_site),
        (".example.com", true, true, SameSite::Lax)
    );
    assert_eq!(sid.expires, Some(1_060));
    let pref = all.iter().find(|c| c.name == "pref").unwrap();
    assert_eq!(
        (pref.host.as_str(), pref.path.as_str()),
        ("www.example.com", "/a")
    );
    // Expired: gone.
    jar.set_cookie(
        "www.example.com",
        "/",
        "sid=x; Domain=example.com; Path=/; Max-Age=0",
        1_000,
    );
    assert!(jar.all().iter().all(|c| c.name != "sid"));
}

#[test]
fn the_values_to_mask_are_the_long_ones() {
    let jar = Jar::new(vec![
        c(".example.com", "sid", "a-long-session-secret"),
        c(".example.com", "n", "1"),
    ]);
    assert_eq!(jar.secrets(), [b"a-long-session-secret".to_vec()]);
}
