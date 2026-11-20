//! The web bundle a build carries, named the way the app names its own
//! (web/src/app-version.ts): the content hashes in the names of the files its
//! index.html loads (`/assets/app-<hash>.js`, `.css`, `/assets/theme-<hash>.js`),
//! sorted and joined with dots. Empty for a page without hashed names.
//! build.rs includes this file, so the binary and its tests agree.

pub fn bundle_of(page: &str) -> String {
    let mut hashes = Vec::new();
    for attr in ["src=\"/assets/", "href=\"/assets/"] {
        for (at, _) in page.match_indices(attr) {
            let rest = &page[at + attr.len()..];
            let Some(name) = rest.split('"').next() else {
                continue;
            };
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            let hash = ["app-", "theme-"]
                .iter()
                .find_map(|p| stem.strip_prefix(p))
                .filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric()));
            if let (Some(h), "js" | "css") = (hash, ext) {
                hashes.push(h.to_owned());
            }
        }
    }
    hashes.sort();
    hashes.join(".")
}

#[cfg(test)]
mod tests {
    use super::bundle_of;

    #[test]
    fn names_the_bundle_as_the_app_does() {
        // The same page as web/src/app-version.test.ts.
        let page = r#"<script src="/assets/theme-T1.js"></script><link rel="stylesheet" href="/assets/app-C1.css"><script type="module" src="/assets/app-J1.js"></script>"#;
        assert_eq!(bundle_of(page), "C1.J1.T1");
        assert_eq!(
            bundle_of(r#"<script src="/theme.js"></script><script src="/app.js"></script>"#),
            ""
        );
        assert_eq!(
            bundle_of(r#"<link href="/assets/FiraSans-Regular-4EEUODOF.woff2">"#),
            ""
        );
    }
}
