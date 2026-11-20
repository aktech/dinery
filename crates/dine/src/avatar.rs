//! A person's avatar: the picture their sign-in provider gave, else their
//! GitHub account's. dined fetches the picture and hands it to the app as a
//! `data:` URL, so the browser never contacts a third party and the CSP stays
//! as it is. With neither, the app draws the person's initials.

use dine_proto::AvatarSource;
use dine_proto::profile::valid_github_login;

const NOREPLY: &str = "@users.noreply.github.com";

/// The account a GitHub no-reply address belongs to: `alice@users.noreply...`
/// or `12345+alice@users.noreply...`.
pub fn login_from_email(email: &str) -> Option<String> {
    let email = email.trim();
    let at = email.len().checked_sub(NOREPLY.len())?;
    if !email.is_char_boundary(at) || !email[at..].eq_ignore_ascii_case(NOREPLY) {
        return None;
    }
    let local = &email[..at];
    let login = local.rsplit_once('+').map_or(local, |(_, l)| l);
    valid_github_login(login).then(|| login.to_owned())
}

/// The account to show: the person's own choice, else the account of their
/// stored GitHub credential, else the one their git email names.
pub fn resolve_login(
    chosen: Option<&str>,
    token_login: Option<&str>,
    git_email: Option<&str>,
) -> Option<String> {
    [chosen, token_login]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|l| valid_github_login(l))
        .map(str::to_owned)
        .or_else(|| git_email.and_then(login_from_email))
}

/// How long an account lookup is reused before GitHub is asked again.
const ACCOUNT_KEPT: std::time::Duration = std::time::Duration::from_secs(3600);

/// The largest picture dined passes on.
pub const MAX_IMAGE: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avatar {
    pub login: String,
    /// The picture as a `data:` URL.
    pub image: String,
}

/// An avatar and where it came from. `login` is the GitHub account, for a
/// GitHub picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub source: AvatarSource,
    pub login: Option<String>,
    pub image: String,
}

/// Fetches pictures: a sign-in provider's, from the address the profile
/// recorded (only ever on a provider's image host, see
/// `dine_proto::profile::valid_picture_url`), and GitHub's, from its API and
/// avatar hosts. Redirects are never followed and a GitHub picture's address
/// is built here from the numeric account id, never taken from a reply.
pub struct Pictures {
    http: reqwest::Client,
    gh: crate::github_api::Client,
    avatars: String,
}

#[derive(serde::Deserialize)]
struct Account {
    login: String,
    id: u64,
}

impl Pictures {
    pub fn new(http: reqwest::Client, gh: crate::github_api::Client) -> Pictures {
        Pictures::with_bases(http, gh, "https://avatars.githubusercontent.com")
    }

    pub fn with_bases(
        http: reqwest::Client,
        gh: crate::github_api::Client,
        avatars: &str,
    ) -> Pictures {
        Pictures {
            http,
            gh,
            avatars: avatars.trim_end_matches('/').to_owned(),
        }
    }

    /// The person's avatar: the sign-in picture at `signin` when it is a
    /// usable image, else the GitHub one [`Pictures::github`] finds.
    pub async fn find(
        &self,
        signin: Option<&str>,
        chosen: Option<&str>,
        token: Option<(&str, &str)>,
        git_email: Option<&str>,
    ) -> Option<Found> {
        if let Some(image) = match signin {
            Some(url) => self.image(&sized(url)).await,
            None => None,
        } {
            return Some(Found {
                source: AvatarSource::SignIn,
                login: None,
                image,
            });
        }
        let a = self.github(chosen, token, git_email).await?;
        Some(Found {
            source: AvatarSource::Github,
            login: Some(a.login),
            image: a.image,
        })
    }

    /// The avatar of the account [`resolve_login`] picks. `token` is a stored
    /// GitHub credential (its name and value); the value goes to the account
    /// lookup and nowhere else. Each lookup is kept for an hour. `None` when
    /// no account is known or its picture is unusable.
    pub async fn github(
        &self,
        chosen: Option<&str>,
        token: Option<(&str, &str)>,
        git_email: Option<&str>,
    ) -> Option<Avatar> {
        let from_token = match (chosen, token) {
            (None, Some(t)) => self.get_json("/user", Some(t)).await,
            _ => None,
        };
        let token_login = from_token.as_ref().map(|a: &Account| a.login.as_str());
        let login = resolve_login(chosen, token_login, git_email)?;
        let account = match from_token {
            Some(a) if a.login == login => a,
            _ => self.get_json(&format!("/users/{login}"), None).await?,
        };
        let image = self.of_account(account.id).await?;
        Some(Avatar {
            login: account.login,
            image,
        })
    }

    /// The picture of GitHub account number `id`, as a `data:` URL.
    pub async fn of_account(&self, id: u64) -> Option<String> {
        self.image(&format!("{}/u/{id}?s=96", self.avatars)).await
    }

    /// An account, as GitHub answered within the hour. Without a token the
    /// call counts against this machine's address, not a person's limit.
    async fn get_json(&self, path: &str, token: Option<(&str, &str)>) -> Option<Account> {
        let (cred, value) = match token {
            Some((c, v)) => (c, Some(v)),
            None => ("anonymous", None),
        };
        let r = self
            .gh
            .get_cached(
                crate::github_api::Source::Avatar,
                cred,
                value,
                path,
                ACCOUNT_KEPT,
            )
            .await
            .ok()?;
        (r.status == 200).then(|| serde_json::from_str(&r.body).ok())?
    }

    /// The picture at `url` as a `data:` URL, when it is a small raster image.
    async fn image(&self, url: &str) -> Option<String> {
        picture(&self.http, url).await
    }
}

/// The picture at `url` as a `data:` URL, when it is a small raster image
/// whose bytes match the type the server named.
pub(crate) async fn picture(http: &reqwest::Client, url: &str) -> Option<String> {
    let r = http
        .get(url)
        .header("user-agent", "dine")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let kind = r
        .headers()
        .get("content-type")?
        .to_str()
        .ok()?
        .split(';')
        .next()?
        .trim()
        .to_ascii_lowercase();
    let bytes = capped(r, MAX_IMAGE).await?;
    // The type is checked twice: the server's word and the file's own bytes.
    let ok = match kind.as_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => bytes.starts_with(b"GIF8"),
        "image/webp" => bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    };
    ok.then(|| {
        format!(
            "data:{kind};base64,{}",
            data_encoding::BASE64.encode(&bytes)
        )
    })
}

/// `url` asking for a 96 pixel picture, for Google's addresses, which end in
/// their size (`=s1024-c`). Others are fetched as they are.
pub(crate) fn sized(url: &str) -> String {
    if let Some((head, tail)) = url.rsplit_once("=s") {
        let digits = tail.strip_suffix("-c").unwrap_or(tail);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return format!("{head}=s96-c");
        }
    }
    url.to_owned()
}

/// The body, unless it is longer than `max` bytes.
pub(crate) async fn capped(mut r: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = r.chunk().await.ok()? {
        if out.len() + chunk.len() > max {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

/// The credential of `scope` that goes to GitHub's API, whose token names
/// the person's account. Never one the scope may not see.
pub fn github_credential<'a>(
    all: &'a [crate::vault::Credential],
    scope: &crate::scope::Scope,
) -> Option<&'a crate::vault::Credential> {
    all.iter()
        .filter(|c| scope.sees(&c.name) && c.hosts.iter().any(|h| h == "api.github.com"))
        .min_by_key(|c| scope.shown(&c.name) != "github")
}
