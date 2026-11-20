//! The cookies of a Chrome profile as dine holds them for a sandbox, on
//! the host: which ones a request gets, by the rules a browser follows
//! (RFC 6265bis: domain, path, Secure, expiry, SameSite), and what a
//! response's Set-Cookie keeps. The sandbox's Chrome never holds them;
//! dine's cookie proxy (`crate::cookie_proxy`) adds them to each request
//! and keeps what each response sets.

use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    Unspecified,
    None,
    Lax,
    Strict,
}

/// One cookie. `host` is Chrome's `host_key`: `.example.com` for a domain
/// cookie (that host and every host under it), `www.example.com` for one
/// host only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cookie {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// Unix seconds; none: until the browser closes (kept while dine holds it).
    pub expires: Option<i64>,
    pub same_site: SameSite,
}

/// How a request was made, from what Chrome says of it (`Sec-Fetch-*`).
#[derive(Debug, Clone)]
pub struct Sent {
    pub https: bool,
    /// `Sec-Fetch-Site`: `same-origin`, `same-site`, `cross-site` or `none`.
    pub site: Option<String>,
    /// `Sec-Fetch-Mode`: `navigate` for a page load.
    pub mode: Option<String>,
    /// GET, HEAD, OPTIONS or TRACE.
    pub safe: bool,
}

impl Sent {
    fn cross_site(&self) -> bool {
        self.site.as_deref() == Some("cross-site")
    }
    fn top_level(&self) -> bool {
        self.mode.as_deref() == Some("navigate") && self.safe
    }
}

/// Values shorter than this are not masked out of answers: a `1` or `en`
/// would mask half the page, and no credential is that short.
const MASKED: usize = 12;

pub struct Jar {
    cookies: Mutex<Vec<Cookie>>,
}

fn domain_match(host: &str, cookie_host: &str) -> bool {
    match cookie_host.strip_prefix('.') {
        Some(d) => host == d || host.strip_suffix(d).is_some_and(|h| h.ends_with('.')),
        None => host == cookie_host,
    }
}

fn path_match(path: &str, cookie_path: &str) -> bool {
    path == cookie_path
        || path.starts_with(cookie_path)
            && (cookie_path.ends_with('/') || path[cookie_path.len()..].starts_with('/'))
}

/// RFC 6265's default path: the request path up to its last `/`.
fn default_path(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => path[..i].into(),
    }
}

impl Jar {
    pub fn new(cookies: Vec<Cookie>) -> Jar {
        Jar {
            cookies: Mutex::new(cookies),
        }
    }

    /// Every cookie held, in order.
    pub fn all(&self) -> Vec<Cookie> {
        self.cookies.lock().unwrap().clone()
    }

    /// The (name, value) pairs a request to `host` for `path` gets at unix
    /// time `now`: the longest paths first, then in the order kept.
    pub fn for_request(
        &self,
        host: &str,
        path: &str,
        how: &Sent,
        now: i64,
    ) -> Vec<(String, String)> {
        let host = host.to_ascii_lowercase();
        let all = self.cookies.lock().unwrap();
        let mut out: Vec<&Cookie> = all
            .iter()
            .filter(|c| domain_match(&host, &c.host.to_ascii_lowercase()))
            .filter(|c| path_match(path, &c.path))
            .filter(|c| how.https || !c.secure)
            .filter(|c| c.expires.is_none_or(|e| e > now))
            .filter(|c| match c.same_site {
                _ if !how.cross_site() => true,
                SameSite::None => true,
                SameSite::Strict => false,
                SameSite::Lax | SameSite::Unspecified => how.top_level(),
            })
            .collect();
        // Stable: the order kept stands among equal paths.
        out.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        out.into_iter()
            .map(|c| (c.name.clone(), c.value.clone()))
            .collect()
    }

    /// Keeps what one `Set-Cookie` header from `host`, answering a request
    /// for `path`, sets; one for another site is ignored, and one already
    /// expired removes the cookie.
    pub fn set_cookie(&self, host: &str, path: &str, header: &str, now: i64) {
        let host = host.to_ascii_lowercase();
        let mut parts = header.split(';');
        let Some((name, value)) = parts.next().and_then(|nv| nv.split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() {
            return;
        }
        let mut c = Cookie {
            host: host.clone(),
            name: name.into(),
            value: value.into(),
            path: default_path(path),
            secure: false,
            http_only: false,
            expires: None,
            same_site: SameSite::Unspecified,
        };
        let mut max_age = None;
        let mut expires = None;
        for attr in parts {
            let (k, v) = attr.split_once('=').unwrap_or((attr, ""));
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            match k.as_str() {
                "domain" if !v.is_empty() => {
                    let d = v.trim_start_matches('.').to_ascii_lowercase();
                    if !domain_match(&host, &format!(".{d}")) {
                        return;
                    }
                    c.host = format!(".{d}");
                }
                "path" if v.starts_with('/') => c.path = v.into(),
                "secure" => c.secure = true,
                "httponly" => c.http_only = true,
                "samesite" => {
                    c.same_site = match v.to_ascii_lowercase().as_str() {
                        "strict" => SameSite::Strict,
                        "lax" => SameSite::Lax,
                        "none" => SameSite::None,
                        _ => SameSite::Unspecified,
                    }
                }
                "max-age" => max_age = v.parse::<i64>().ok(),
                "expires" => {
                    expires = jiff::fmt::rfc2822::parse(v)
                        .ok()
                        .map(|z| z.timestamp().as_second())
                        .or_else(|| {
                            // `Wed, 21-Oct-2015 07:28:00 GMT`, as many sites write it.
                            jiff::fmt::strtime::parse("%a, %d-%b-%Y %H:%M:%S GMT", v)
                                .ok()
                                .and_then(|t| t.to_timestamp().ok())
                                .map(|t| t.as_second())
                        })
                }
                _ => {}
            }
        }
        c.expires = match max_age {
            Some(s) => Some(now.saturating_add(s)),
            None => expires,
        };
        let mut all = self.cookies.lock().unwrap();
        let same = |o: &Cookie| o.name == c.name && o.host == c.host && o.path == c.path;
        if c.expires.is_some_and(|e| e <= now) {
            all.retain(|o| !same(o));
            return;
        }
        match all.iter_mut().find(|o| same(o)) {
            Some(o) => *o = c,
            None => all.push(c),
        }
    }

    /// The values long enough to be masked out of what a sandbox is sent.
    pub fn secrets(&self) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = self
            .cookies
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.value.len() >= MASKED)
            .map(|c| c.value.as_bytes().to_vec())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// The sites the cookies are for, without a leading dot.
    pub fn sites(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .cookies
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.host.trim_start_matches('.').to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        v.sort();
        v.dedup();
        v
    }
}
