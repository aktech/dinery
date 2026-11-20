//! Where a link goes: the window only ever shows the bundled app. Previews,
//! LAN preview links and other web pages open in the system browser.

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// The bundled app itself.
    App,
    /// Handed to the system browser.
    Browser,
    /// Neither: file, script and unknown schemes go nowhere.
    Drop,
}

pub fn route(url: &str) -> Route {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Route::Drop;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    match (scheme.to_ascii_lowercase().as_str(), host) {
        ("tauri", "localhost") => Route::App,
        ("http" | "https", h) if !h.is_empty() => Route::Browser,
        _ => Route::Drop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_app_stays_in_the_window() {
        assert_eq!(route("tauri://localhost/index.html"), Route::App);
        assert_eq!(route("tauri://localhost/#agent=abc"), Route::App);
    }

    #[test]
    fn web_pages_and_previews_open_in_the_browser() {
        for url in [
            "https://github.com/octocat/Hello-World",
            "http://10.0.0.20:41237/__dine/lan?t=00ff",
            "https://preview.example.net/__dine/open.html#eyJ9",
            "HTTPS://example.com/",
        ] {
            assert_eq!(route(url), Route::Browser, "{url}");
        }
    }

    #[test]
    fn other_schemes_and_look_alike_hosts_go_nowhere() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "about:blank",
            "ftp://example.com/",
            "tauri://localhost.example.com/",
            "tauri://evil/",
            "https:no-slashes",
            "http://",
        ] {
            assert_eq!(route(url), Route::Drop, "{url}");
        }
    }
}
