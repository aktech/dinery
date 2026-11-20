//! A sandbox keeps the msb secret rules it was made with. dined reads what
//! msb holds (`msb inspect`) and changes it only where it differs from what
//! dine generates now. The msb here prints JSON in msb 0.7.15's shape.

use dine::policy::{apply, secret_args, secret_rules};
use dine::sandbox::MsbCli;
use dine::vault::Credential;
use dine_proto::{Policy, PolicyChange};
use serde_json::{Value, json};

fn cred(name: &str, env: &str, hosts: &[&str], headers: &[&str]) -> Credential {
    Credential {
        name: name.into(),
        env: env.into(),
        hosts: hosts.iter().map(|h| h.to_string()).collect(),
        value: format!("value-of-{name}"),
        headers: headers.iter().map(|h| h.to_string()).collect(),
        ..Default::default()
    }
}

fn granted(names: &[&str]) -> Policy {
    let mut p = Policy::default();
    for c in names {
        p = apply(
            &p,
            &PolicyChange::Grant {
                credential: c.to_string(),
            },
        )
        .unwrap();
    }
    p
}

fn vault() -> Vec<Credential> {
    vec![
        cred("gh", "GH_TOKEN", &["github.com", "api.github.com"], &[]),
        cred(
            "anthropic",
            "ANTHROPIC_API_KEY",
            &["api.anthropic.com"],
            &["x-api-key"],
        ),
    ]
}

/// The msb secret name dine gives `var` and the guest variable's value.
fn names(p: &Policy, vault: &[Credential]) -> Vec<(String, String, String)> {
    let (args, _) = secret_args(p, vault).unwrap();
    let mut out = vec![];
    for pair in args.chunks(2).filter(|a| a[0] == "--env") {
        let (var, value) = pair[1].split_once('=').unwrap();
        let name = value.strip_prefix("$MSB_").unwrap();
        out.push((var.to_owned(), name.to_owned(), value.to_owned()));
    }
    out
}

/// One secret entry as msb 0.7.15 stores it.
fn entry(name: &str, hosts: &[&str], headers: &[&str], passthrough: Value) -> Value {
    let mut sub = json!({"headers": true, "query": false, "body": false});
    if !headers.is_empty() {
        sub["header_fields"] = json!(headers);
    }
    json!({
        "env_var": name,
        "value": "",
        "source": {"kind": "env", "var": name},
        "placeholder": format!("$MSB_{name}"),
        "allowed_hosts": hosts.iter().map(|h| json!({"exact": h})).collect::<Vec<_>>(),
        "substitution": sub,
        "passthrough_hosts": passthrough,
        "require_tls_identity": true,
    })
}

fn config(secrets: Vec<Value>, env: Vec<(&str, &str)>) -> Value {
    json!({
        "resources": {"cpus": 2, "max_cpus": 4, "memory_mib": 1024, "max_memory_mib": 4096},
        "env": env.iter().map(|(k, v)| json!({"key": k, "value": v})).collect::<Vec<_>>(),
        "network": {"enabled": true, "secrets": {"secrets": secrets, "violation_action": "block"}},
    })
}

fn msb_reporting(test: &str, inspect: &Value) -> MsbCli {
    let dir = std::env::temp_dir().join(format!("dine-rules-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let json = dir.join("inspect.json");
    std::fs::write(&json, inspect.to_string()).unwrap();
    let bin = dir.join("msb");
    let script = format!("#!/bin/sh\ncat '{}'\n", json.display());
    let ok = std::process::Command::new("sh")
        .args([
            "-c",
            "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
            "sh",
        ])
        .arg(&script)
        .arg(&bin)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    MsbCli::with_bin(bin)
}

/// The secrets of the policy, as msb holds them when dine made them with
/// `passthrough` for every secret.
fn held_as_made(p: &Policy, vault: &[Credential], passthrough: Value) -> Value {
    let mut secrets = vec![];
    let mut env = vec![];
    for (var, name, value) in names(p, vault) {
        let c = vault
            .iter()
            .find(|c| c.env == var || format!("REST_OF_{}", c.env) == var)
            .unwrap();
        let hosts: Vec<&str> = c.hosts.iter().map(String::as_str).collect();
        // The headers dine gives the rule, which may be its kind's.
        let rules = secret_rules(p, vault).unwrap();
        let rule = rules.secrets.iter().find(|s| s.name == name).unwrap();
        let headers: Vec<&str> = rule.headers.iter().map(String::as_str).collect();
        secrets.push(entry(&name, &hosts, &headers, passthrough.clone()));
        env.push((var, value));
    }
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    json!({"status": "Running", "config": config(secrets.clone(), env.clone()), "active_config": config(secrets, env)})
}

fn has_flag(args: &[String], flag: &str, prefix: &str) -> bool {
    args.chunks(2)
        .any(|a| a[0] == flag && a[1].starts_with(prefix))
}

#[tokio::test]
async fn a_sandbox_made_before_placeholder_passthrough_gets_the_new_rules() {
    let (p, v) = (granted(&["gh", "anthropic"]), vault());
    let msb = msb_reporting("old", &held_as_made(&p, &v, json!([])));
    let held = msb.secret_rules("dine-x").await.unwrap();
    let want = secret_rules(&p, &v).unwrap();
    let running = held.active.expect("a running VM reports its active rules");
    assert_ne!(want.fingerprint(), running.fingerprint());
    let args = want.sync_args(&running).expect("the rules differ");
    for (_, name, _) in names(&p, &v) {
        let secret = args
            .chunks(2)
            .find(|a| a[0] == "--secret" && a[1].starts_with(&format!("{name}:")))
            .unwrap_or_else(|| panic!("no rule for {name}: {args:?}"));
        assert!(secret[1].contains("passthrough=*"), "{secret:?}");
    }
    assert!(!args.iter().any(|a| a == "--secret-rm"), "{args:?}");
}

#[tokio::test]
async fn a_sandbox_that_has_the_current_rules_is_left_alone() {
    let (p, v) = (granted(&["gh", "anthropic"]), vault());
    let msb = msb_reporting("same", &held_as_made(&p, &v, json!(["any"])));
    let held = msb.secret_rules("dine-x").await.unwrap();
    let want = secret_rules(&p, &v).unwrap();
    assert_eq!(want.fingerprint(), held.saved.fingerprint());
    assert_eq!(want.sync_args(&held.saved), None);
    assert_eq!(want.sync_args(&held.active.unwrap()), None);
}

// Before secrets had names of their own, each was named after its variable,
// which msb then set to the placeholder by itself.
#[tokio::test]
async fn secrets_named_after_their_variable_are_replaced_by_the_current_names() {
    let (p, v) = (granted(&["gh"]), vault());
    let old = entry(
        "GH_TOKEN",
        &["github.com", "api.github.com"],
        &[],
        json!([]),
    );
    let msb = msb_reporting(
        "renamed",
        &json!({"status": "Stopped", "config": config(vec![old], vec![]), "active_config": null}),
    );
    let held = msb.secret_rules("dine-x").await.unwrap();
    assert!(held.active.is_none(), "a stopped VM has no active rules");
    let args = secret_rules(&p, &v)
        .unwrap()
        .sync_args(&held.saved)
        .unwrap();
    let (_, name, _) = &names(&p, &v)[0];
    assert!(has_flag(&args, "--secret", &format!("{name}:")), "{args:?}");
    assert!(has_flag(&args, "--env", "GH_TOKEN=$MSB_"), "{args:?}");
    assert!(has_flag(&args, "--secret-rm", "GH_TOKEN"), "{args:?}");
}

#[tokio::test]
async fn a_secret_dine_no_longer_grants_is_removed_with_its_variable() {
    let v = vault();
    let msb = msb_reporting(
        "revoked",
        &held_as_made(&granted(&["gh", "anthropic"]), &v, json!(["any"])),
    );
    let held = msb.secret_rules("dine-x").await.unwrap();
    let p = granted(&["anthropic"]);
    let args = secret_rules(&p, &v)
        .unwrap()
        .sync_args(&held.saved)
        .unwrap();
    let gh = names(&granted(&["gh"]), &v)[0].1.clone();
    assert!(has_flag(&args, "--secret-rm", &gh), "{args:?}");
    assert!(has_flag(&args, "--env-rm", "GH_TOKEN"), "{args:?}");
    assert!(
        !has_flag(&args, "--env-rm", "ANTHROPIC_API_KEY"),
        "{args:?}"
    );
}

// msb keeps a secret's substitution when a modify names none, so a rule
// whose headers changed says its new ones.
#[tokio::test]
async fn a_credential_whose_headers_changed_gets_its_new_headers() {
    let (p, v) = (granted(&["gh"]), vault());
    let (_, name, value) = &names(&p, &v)[0];
    let narrowed = entry(
        name,
        &["github.com", "api.github.com"],
        &["x-other"],
        json!(["any"]),
    );
    let msb = msb_reporting(
        "headers",
        &json!({"status": "Stopped", "config": config(vec![narrowed], vec![("GH_TOKEN", value)]), "active_config": null}),
    );
    let held = msb.secret_rules("dine-x").await.unwrap();
    let args = secret_rules(&p, &v)
        .unwrap()
        .sync_args(&held.saved)
        .unwrap();
    assert!(
        has_flag(
            &args,
            "--secret",
            &format!("{name}:headers=[Authorization],passthrough=*@")
        ),
        "{args:?}"
    );
}

#[tokio::test]
async fn the_running_rules_and_the_saved_ones_are_told_apart() {
    let (p, v) = (granted(&["gh"]), vault());
    let mut held = held_as_made(&p, &v, json!(["any"]));
    // Saved for the next start, not yet booted with.
    held["active_config"] = held_as_made(&p, &v, json!([]))["active_config"].clone();
    let msb = msb_reporting("pending", &held);
    let held = msb.secret_rules("dine-x").await.unwrap();
    let want = secret_rules(&p, &v).unwrap();
    assert_eq!(want.sync_args(&held.saved), None);
    assert!(want.sync_args(&held.active.unwrap()).is_some());
}

// Some variables dine sets hold a plain value, not a placeholder: a
// Cloudflare token's account id. msb holds them beside variables of its
// own (the image's PATH).
fn cloudflare_token(name: &str, account: &str) -> Credential {
    Credential {
        connection: Some(dine::vault::Connection {
            provider: "cloudflare".into(),
            account: "Example Co".into(),
            token_scope: Some("token".into()),
            accounts: vec![dine_proto::connectors::Reached {
                id: account.into(),
                name: "Example Co".into(),
                account: None,
            }],
            ..Default::default()
        }),
        ..cred(
            name,
            "CLOUDFLARE_API_TOKEN",
            &["api.cloudflare.com"],
            &["Authorization"],
        )
    }
}

/// What msb holds after dine made the sandbox with `want`, and `extra`.
fn held_from(want: &dine::policy::SecretRules, extra: &[(&str, &str)]) -> Value {
    let secrets: Vec<Value> = want
        .secrets
        .iter()
        .map(|s| {
            let hosts: Vec<&str> = s.hosts.iter().map(String::as_str).collect();
            let headers: Vec<&str> = s.headers.iter().map(String::as_str).collect();
            entry(&s.name, &hosts, &headers, json!(["any"]))
        })
        .collect();
    let mut env: Vec<(&str, &str)> = want
        .env
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    env.extend(extra);
    json!({"status": "Running", "config": config(secrets.clone(), env.clone()), "active_config": config(secrets, env)})
}

#[tokio::test]
async fn a_sandbox_holding_dines_plain_variables_is_left_alone() {
    let v = vec![cloudflare_token("cf", "acc1")];
    let want = secret_rules(&granted(&["cf"]), &v).unwrap();
    assert!(
        want.env
            .iter()
            .any(|(k, x)| k == "CLOUDFLARE_ACCOUNT_ID" && x == "acc1")
    );
    let msb = msb_reporting("plain", &held_from(&want, &[("PATH", "/usr/bin")]));
    let held = msb.secret_rules("dine-x").await.unwrap();
    assert_eq!(want.sync_args(&held.saved), None);
    assert!(want.holds(&held.active.unwrap()), "no restart for it");
}

#[tokio::test]
async fn a_plain_variable_is_set_changed_and_removed_like_the_others() {
    let v = vec![
        cloudflare_token("cf", "acc1"),
        cloudflare_token("cf2", "acc2"),
    ];
    let want = secret_rules(&granted(&["cf"]), &v).unwrap();
    // Made before the token reached one account: no account variable.
    let mut before = want.clone();
    before
        .env
        .retain(|(k, _)| !k.starts_with("CLOUDFLARE_ACCOUNT_ID"));
    let msb = msb_reporting("missing", &held_from(&before, &[("PATH", "/usr/bin")]));
    let held = msb.secret_rules("dine-x").await.unwrap();
    assert!(!want.holds(held.active.as_ref().unwrap()));
    let args = want
        .sync_args(&held.saved)
        .expect("it lacks the account id");
    assert!(
        has_flag(&args, "--env", "CLOUDFLARE_ACCOUNT_ID=acc1"),
        "{args:?}"
    );
    // Granted another token instead: the old account variables go.
    let other = secret_rules(&granted(&["cf2"]), &v).unwrap();
    let msb = msb_reporting("removed", &held_from(&want, &[("PATH", "/usr/bin")]));
    let held = msb.secret_rules("dine-x").await.unwrap();
    let args = other.sync_args(&held.saved).unwrap();
    assert!(
        has_flag(&args, "--env", "CLOUDFLARE_ACCOUNT_ID=acc2"),
        "{args:?}"
    );
    let removed: Vec<&str> = args
        .chunks(2)
        .filter(|a| a[0] == "--env-rm")
        .map(|a| a[1].as_str())
        .collect();
    assert!(removed.contains(&"CLOUDFLARE_ACCOUNT_ID_CF"), "{args:?}");
    assert!(
        !removed.contains(&"CLOUDFLARE_ACCOUNT_ID"),
        "set anew: {args:?}"
    );
    assert!(!removed.contains(&"PATH"), "msb's own stay: {args:?}");
}
