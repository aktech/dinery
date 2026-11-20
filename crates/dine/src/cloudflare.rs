//! Cloudflare API tokens. A token carries its own permissions and reaches
//! the accounts and zones it was made for, so there is no scope to check:
//! dined asks Cloudflare whether the token is active and when it expires,
//! then lists what it reaches, and keeps that with the connection. Agents
//! are told it all in `dine-connectors` (`entry`).

use crate::vault::{Connection, Credential};
use anyhow::{anyhow, bail};
use dine_proto::connectors::{Reached, TokenProvider};
use serde_json::Value;
use std::time::Duration;

/// The most pages of a listing read, 50 a page: an account with more
/// zones than this has the rest left out, and agents list them themselves.
pub const MAX_PAGES: u32 = 20;
const PER_PAGE: u32 = 50;
/// The most accounts whose own verify endpoint is asked, for a token an
/// account owns.
const MAX_ACCOUNTS_TRIED: usize = 50;

/// The variable wrangler reads the account to work in from. A sandbox
/// gets it (and one per token, `CLOUDFLARE_ACCOUNT_ID_<NAME>`) for a token
/// that reaches exactly one account. An account id is not a secret.
pub const ACCOUNT_ENV: &str = "CLOUDFLARE_ACCOUNT_ID";

/// The id of the one account Cloudflare connection `c` reaches, if it
/// reaches exactly one.
pub fn single_account(c: &Credential) -> Option<&str> {
    let conn = c
        .connection
        .as_ref()
        .filter(|k| k.provider == "cloudflare" && k.token_scope.is_some())?;
    match conn.accounts.as_slice() {
        [a] => Some(a.id.as_str()),
        _ => None,
    }
}

/// What a token reaches, as Cloudflare said when it was connected.
#[derive(Debug, Default)]
pub struct Reach {
    pub token_id: Option<String>,
    pub accounts: Vec<Reached>,
    pub zones: Vec<Reached>,
    pub expires: Option<u64>,
}

enum Answer {
    Ok(Value),
    /// 400, 401 or 403, or `success: false`.
    Refused,
    Failed(u16),
}

struct Api<'a> {
    http: &'a reqwest::Client,
    base: &'a str,
    header: &'a str,
    value: String,
}

impl Api<'_> {
    async fn get(&self, path: &str) -> anyhow::Result<Answer> {
        let r = self
            .http
            .get(format!("{}{path}", self.base))
            .header(self.header, &self.value)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| {
                anyhow!("Cloudflare could not be reached from this machine to check the token")
            })?;
        let status = r.status().as_u16();
        let v: Value = r
            .bytes()
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        Ok(match status {
            200..=299 if v["success"] != Value::Bool(false) => Answer::Ok(v),
            200..=299 | 400 | 401 | 403 => Answer::Refused,
            s => Answer::Failed(s),
        })
    }

    /// Every item of listing `path`, page by page up to `MAX_PAGES`;
    /// `None` when the token may not list it.
    async fn list(&self, path: &str) -> anyhow::Result<Option<Vec<Value>>> {
        let mut out = Vec::new();
        for page in 1..=MAX_PAGES {
            let v = match self
                .get(&format!("{path}?page={page}&per_page={PER_PAGE}"))
                .await?
            {
                Answer::Ok(v) => v,
                Answer::Refused if page == 1 => return Ok(None),
                Answer::Refused => break,
                Answer::Failed(s) => {
                    bail!("Cloudflare answered HTTP {s} when asked what the token reaches")
                }
            };
            let items = v["result"].as_array().cloned().unwrap_or_default();
            let total = v["result_info"]["total_pages"].as_u64().unwrap_or(1);
            let done = items.is_empty() || u64::from(page) >= total;
            out.extend(items);
            if done {
                break;
            }
        }
        Ok(Some(out))
    }
}

fn refused() -> anyhow::Error {
    anyhow!("Cloudflare refused the token: it may be revoked, expired or mistyped")
}

/// A Cloudflare id as it may go in a variable and a command: 32 hex
/// characters today; letters, digits, `-` and `_` are let through.
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An account or zone of a Cloudflare answer, if its id and name are sane.
fn reached(v: &Value, account: Option<&str>) -> Option<Reached> {
    let id = v["id"].as_str().filter(|s| valid_id(s))?;
    let name = v["name"].as_str()?.trim();
    if name.is_empty() || name.chars().count() > 253 || name.contains(char::is_control) {
        return None;
    }
    Some(Reached {
        id: id.to_owned(),
        name: name.to_owned(),
        account: account.filter(|a| valid_id(a)).map(str::to_owned),
    })
}

/// Checks pasted `token` with Cloudflare at `p.base_url` and lists what
/// it reaches. A token that is not active, or expired by `now`, is refused
/// with the reason.
pub async fn reach(
    http: &reqwest::Client,
    p: &TokenProvider,
    token: &str,
    now: u64,
) -> anyhow::Result<Reach> {
    let api = Api {
        http,
        base: p.base_url.trim_end_matches('/'),
        header: &p.header,
        value: p.format.replace("{token}", token),
    };
    let mut listed = None;
    let verified = match api.get("/user/tokens/verify").await? {
        Answer::Ok(v) => v,
        // A token an account owns is verified by that account.
        Answer::Refused => {
            let accounts = api.list("/accounts").await?.ok_or_else(refused)?;
            let mut found = None;
            for id in accounts
                .iter()
                .filter_map(|a| a["id"].as_str().filter(|s| valid_id(s)))
                .take(MAX_ACCOUNTS_TRIED)
            {
                if let Answer::Ok(v) = api.get(&format!("/accounts/{id}/tokens/verify")).await? {
                    found = Some(v);
                    break;
                }
            }
            listed = Some(accounts);
            found.ok_or_else(refused)?
        }
        Answer::Failed(s) => bail!("Cloudflare answered HTTP {s} when asked about the token"),
    };
    let result = &verified["result"];
    let expires = result["expires_on"]
        .as_str()
        .and_then(|s| s.parse::<jiff::Timestamp>().ok())
        .and_then(|t| u64::try_from(t.as_second()).ok());
    match result["status"].as_str().unwrap_or("") {
        "active" if expires.is_some_and(|e| e <= now) => {
            bail!("this Cloudflare token has expired: make a new one in Cloudflare and connect it")
        }
        "active" => {}
        "expired" => {
            bail!("this Cloudflare token has expired: make a new one in Cloudflare and connect it")
        }
        "disabled" => bail!(
            "this Cloudflare token is disabled: enable it again in Cloudflare's API Tokens page, or make a new one"
        ),
        _ => bail!("Cloudflare says this token is not active: make a new one and connect it"),
    }
    let accounts = match listed {
        Some(a) => a,
        None => api.list("/accounts").await?.unwrap_or_default(),
    };
    let zones = api.list("/zones").await?.unwrap_or_default();
    Ok(Reach {
        token_id: result["id"]
            .as_str()
            .filter(|s| valid_id(s))
            .map(str::to_owned),
        accounts: accounts.iter().filter_map(|a| reached(a, None)).collect(),
        zones: zones
            .iter()
            .filter_map(|z| reached(z, z["account"]["id"].as_str()))
            .collect(),
        expires,
    })
}

fn names(l: &[Reached]) -> String {
    l.iter()
        .map(|r| format!("{} ({})", r.name, r.id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A Cloudflare token in `dine-connectors`: what it reaches, by name and
/// id, when it expires, its variable, and the commands to deploy and to
/// change DNS. `first`: it is the default token, in `$CLOUDFLARE_API_TOKEN`.
pub fn entry(c: &Credential, conn: &Connection, p: &TokenProvider, first: bool) -> String {
    let own = crate::policy::account_var(c).unwrap_or_else(|| c.env.clone());
    let var = match first {
        true => c.env.clone(),
        false => own.clone(),
    };
    let mut e = format!(
        "- A Cloudflare API token ({}), which can do what its own permissions allow.\n",
        conn.label.as_deref().unwrap_or(&conn.account)
    );
    e.push_str(&match first {
        true => format!(
            "- Token: `${}`, the default: `wrangler` reads it itself. Its own variable is `${own}`.\n",
            c.env
        ),
        false => format!(
            "- Token: `${own}`. `${}` holds another token: name this one for each command, as below.\n",
            c.env
        ),
    });
    e.push_str(&match conn.accounts.as_slice() {
        [] => "- Accounts: none it may list (it lacks Account > Account Settings > Read).\n".into(),
        a => format!("- Accounts: {}.\n", names(a)),
    });
    e.push_str(&match conn.zones.as_slice() {
        [] => "- Zones: none it may list (it lacks Zone > Zone > Read, or was given no zones).\n"
            .into(),
        z => format!("- Zones (domains): {}.\n", names(z)),
    });
    e.push_str(&match conn.expires {
        Some(t) => format!(
            "- Expires: {}. After that it stops working until the owner connects a new one.\n",
            crate::connect::date(t)
        ),
        None => "- Expires: never (it has no end date).\n".into(),
    });
    let one = match conn.accounts.as_slice() {
        [a] => Some(a.id.as_str()),
        _ => None,
    };
    let account = one.unwrap_or("<account_id>");
    let account_var = format!(
        "CLOUDFLARE_ACCOUNT_ID_{}",
        crate::policy::var_suffix(&c.name)
    );
    match (first, one) {
        (true, Some(id)) => e.push_str(&format!(
            "- Workers: `wrangler whoami` shows who it is; `wrangler deploy` deploys to account {id}, which `CLOUDFLARE_ACCOUNT_ID` holds (and `{account_var}`).\n"
        )),
        (true, None) => e.push_str(
            "- Workers: `wrangler whoami` shows who it is and its accounts; deploy with the account named: `CLOUDFLARE_ACCOUNT_ID=<account_id> wrangler deploy`.\n",
        ),
        (false, _) => {
            let held = match one {
                Some(_) => format!(" (`${account_var}` holds the account id)"),
                None => String::new(),
            };
            e.push_str(&format!(
                "- Workers: `CLOUDFLARE_API_TOKEN=\"${own}\" wrangler whoami` shows who it is; deploy with `CLOUDFLARE_API_TOKEN=\"${own}\" CLOUDFLARE_ACCOUNT_ID={account} wrangler deploy`{held}.\n"
            ));
        }
    }
    let zone = conn.zones.first().map_or("<zone_id>", |z| z.id.as_str());
    let example = conn
        .zones
        .first()
        .map_or("example.com", |z| z.name.as_str());
    let base = &p.base_url;
    let auth = format!(
        "-H \"{}: {}\"",
        p.header,
        p.format.replace("{token}", &format!("${var}"))
    );
    e.push_str(&format!(
        "- DNS records, with a zone's id from the list above:\n  - list: `curl -fsS {auth} {base}/zones/{zone}/dns_records`\n  - add: `curl -fsS -X POST {auth} -H \"Content-Type: application/json\" --data '{{\"type\":\"A\",\"name\":\"www.{example}\",\"content\":\"192.0.2.1\",\"ttl\":1,\"proxied\":false}}' {base}/zones/{zone}/dns_records`\n  - remove: `curl -fsS -X DELETE {auth} {base}/zones/{zone}/dns_records/<record_id>` (the record's id is in the list).\n"
    ));
    e.push_str(&format!(
        "- Send it only in the `{}` header, to {base}. How to use it and its rules: the `dine-{}` skill.\n",
        p.header, p.id
    ));
    e
}
