//! The agent profile: every sandbox on every machine gets the same git
//! identity and agent files, and changes reach running sandboxes.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::profile::{FileRef, Profile, ProfileChange};
use dine_proto::{Request, Response};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

async fn update(d: &Dine, change: ProfileChange) -> Profile {
    match d.request(Request::ProfileUpdate { change }).await {
        Response::Profile { profile, .. } => *profile,
        other => panic!("{other:?}"),
    }
}

async fn get(d: &Dine) -> Profile {
    match d.request(Request::ProfileGet).await {
        Response::Profile { profile, .. } => *profile,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn every_sandbox_gets_the_profile_and_running_ones_follow_changes() {
    let d = Dine::start();
    update(
        &d,
        ProfileChange::Git {
            name: "Alice Example".into(),
            email: "alice@example.com".into(),
        },
    )
    .await;
    update(
        &d,
        ProfileChange::PutFiles {
            files: BTreeMap::from([
                (".claude/CLAUDE.md".into(), "profile-memory-v1".into()),
                (
                    ".claude/skills/review/SKILL.md".into(),
                    "profile-skill".into(),
                ),
                (".codex/AGENTS.md".into(), "profile-agents".into()),
            ]),
        },
    )
    .await;

    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let seen = t
        .run("git config user.name; git config user.email; cat ~/.claude/CLAUDE.md ~/.claude/skills/review/SKILL.md ~/.codex/AGENTS.md")
        .await;
    for want in [
        "Alice Example",
        "alice@example.com",
        "profile-memory-v1",
        "profile-skill",
        "profile-agents",
    ] {
        assert!(seen.contains(want), "{want} missing from:\n{seen}");
    }

    // A change reaches the running sandbox without a restart.
    update(
        &d,
        ProfileChange::PutFiles {
            files: BTreeMap::from([(".claude/CLAUDE.md".into(), "profile-memory-v2".into())]),
        },
    )
    .await;
    update(
        &d,
        ProfileChange::RemoveFile {
            path: ".claude/skills/review/SKILL.md".into(),
        },
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let now = t
            .run("cat ~/.claude/CLAUDE.md; test -e ~/.claude/skills/review/SKILL.md && echo SKILL\"\"PRESENT")
            .await;
        if now.contains("profile-memory-v2") && !now.contains("SKILLPRESENT") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the running sandbox never followed: {now}"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

const MEMORY: &str = ".claude/projects/-workspace-demo/memory/MEMORY.md";

/// Starts a `SHELL` agent in a new sandbox, has it write a project memory
/// file the way Claude Code does, and waits until the agent went idle.
async fn agent_writes_memory(d: &Dine, note: &str) -> dine_proto::AgentId {
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    t.run(&format!(
        "mkdir -p ~/.claude/projects/-workspace-demo/memory && echo '- {note}' > ~/{MEMORY}"
    ))
    .await;
    let deadline = Instant::now() + Duration::from_secs(30);
    while d.agent(&agent).await.1.status != dine_proto::AgentStatus::Idle {
        assert!(Instant::now() < deadline, "the agent never went idle");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    agent
}

/// What a new sandbox's agent finds at `MEMORY`.
async fn memory_in_a_new_sandbox(d: &Dine, previous: &dine_proto::AgentId) -> String {
    // One VM at a time: the memory travels through the profile.
    d.cli(&["rm", &previous.workspace.to_string()]);
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    t.run(&format!("cat ~/{MEMORY} || echo NO''MEMORY")).await
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn with_learning_on_memory_an_agent_writes_reaches_the_next_sandbox() {
    let d = Dine::start();
    d.cli(&["profile", "learn", "on"]);
    let a = agent_writes_memory(&d, "learned-in-a").await;

    let deadline = Instant::now() + Duration::from_secs(30);
    let want = FileRef::of(b"- learned-in-a\n");
    while get(&d).await.files.get(MEMORY) != Some(&want) {
        assert!(
            Instant::now() < deadline,
            "the memory never reached the profile:\n{}",
            d.log()
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let seen = memory_in_a_new_sandbox(&d, &a).await;
    assert!(seen.contains("- learned-in-a"), "{seen}");
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn with_learning_off_nothing_flows_back() {
    let d = Dine::start();
    assert!(!get(&d).await.learn, "learning is off by default");
    let a = agent_writes_memory(&d, "kept-in-a").await;
    // An idle agent is when learning would have read it.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!get(&d).await.files.contains_key(MEMORY));
    let seen = memory_in_a_new_sandbox(&d, &a).await;
    assert!(seen.contains("NOMEMORY"), "{seen}");
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn the_profile_reaches_every_machine_of_the_fleet() {
    let a = Dine::start();
    let b = Dine::start();
    let token = match a.request(Request::CreateInvite).await {
        Response::Invite { token } => token,
        other => panic!("{other:?}"),
    };
    b.cli(&["join", &token]);
    let set = update(
        &a,
        ProfileChange::PutFiles {
            files: BTreeMap::from([(".claude/CLAUDE.md".into(), "fleet-wide".into())]),
        },
    )
    .await;

    let deadline = Instant::now() + Duration::from_secs(60);
    while get(&b).await != set {
        assert!(Instant::now() < deadline, "machine B never got the profile");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // And back: a change made on B reaches A.
    let set = update(
        &b,
        ProfileChange::Git {
            name: "Bob Example".into(),
            email: "bob@example.org".into(),
        },
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(60);
    while get(&a).await != set {
        assert!(Instant::now() < deadline, "machine A never got B's change");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

const FONT: &str = ".claude/skills/video/assets/font.woff2";

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn a_large_profile_with_binary_files_arrives_intact_and_a_change_moves_alone() {
    let d = Dine::start();
    // 300 skills, a 71 KB SKILL.md, and a 3 MiB binary font.
    let mut files: BTreeMap<String, String> = (0..300)
        .map(|i| {
            (
                format!(".claude/skills/s{i:03}/SKILL.md"),
                format!("skill {i}\n"),
            )
        })
        .collect();
    let long = "y".repeat(71 * 1024);
    files.insert(".claude/skills/long/SKILL.md".into(), long.clone());
    update(&d, ProfileChange::PutFiles { files }).await;
    let font: Vec<u8> = (0..3 * 1024 * 1024u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let font_file = d.home.join("font.woff2");
    std::fs::write(&font_file, &font).unwrap();
    d.cli(&["profile", "put", FONT, font_file.to_str().unwrap()]);
    let p = get(&d).await;
    assert_eq!(p.files.len(), 302);
    assert!(p.files[FONT].binary);
    // What dined holds reads back byte for byte.
    assert_eq!(d.cli(&["profile", "cat", FONT]).stdout, font);

    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let seen = t
        .run(&format!(
            "find ~/.claude/skills -type f | wc -l; sha256sum ~/{FONT} ~/.claude/skills/long/SKILL.md"
        ))
        .await;
    let font_hash = dine_proto::profile::sha256_hex(&font);
    let long_hash = dine_proto::profile::sha256_hex(long.as_bytes());
    for want in ["302", &font_hash, &long_hash] {
        assert!(seen.contains(want), "{want} missing from:\n{seen}");
    }

    // One small change reaches the running sandbox, and only it is sent.
    update(
        &d,
        ProfileChange::PutFiles {
            files: BTreeMap::from([(
                ".claude/skills/s007/SKILL.md".into(),
                "skill 7, edited\n".into(),
            )]),
        },
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let now = t.run("cat ~/.claude/skills/s007/SKILL.md").await;
        if now.contains("skill 7, edited") {
            break;
        }
        assert!(Instant::now() < deadline, "the change never arrived: {now}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !d.log().contains("sent 1 of 302 files") {
        assert!(
            Instant::now() < deadline,
            "the change was not sent alone:\n{}",
            d.log()
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let after = t.run(&format!("sha256sum ~/{FONT}")).await;
    assert!(after.contains(&font_hash), "{after}");
}

/// A home with one enabled Claude Code plugin, `hello@fixmk`, with one
/// skill, installed the way Claude Code installs one.
fn home_with_a_plugin() -> std::path::PathBuf {
    let h = std::env::temp_dir().join(format!("dine-e2e-plugin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    let put = |p: &str, b: &str| {
        let f = h.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
    };
    let cache = h.join(".claude/plugins/cache/fixmk/hello/1.0.0");
    let market = h.join(".claude/plugins/marketplaces/fixmk");
    put(
        ".claude/settings.json",
        r#"{"enabledPlugins": {"hello@fixmk": true}}"#,
    );
    put(
        ".claude/plugins/installed_plugins.json",
        &serde_json::json!({"version": 2, "plugins": {"hello@fixmk": [{
            "scope": "user",
            "installPath": cache,
            "version": "1.0.0",
            "installedAt": "2026-01-01T00:00:00.000Z",
            "lastUpdated": "2026-01-01T00:00:00.000Z",
        }]}})
        .to_string(),
    );
    put(
        ".claude/plugins/known_marketplaces.json",
        &serde_json::json!({"fixmk": {
            "source": {"source": "github", "repo": "example/fixmk"},
            "installLocation": market,
            "lastUpdated": "2026-01-01T00:00:00.000Z",
        }})
        .to_string(),
    );
    put(
        ".claude/plugins/marketplaces/fixmk/.claude-plugin/marketplace.json",
        r#"{"name": "fixmk", "owner": {"name": "Alice"}, "plugins": [{"name": "hello", "source": "./plugins/hello"}]}"#,
    );
    put(
        ".claude/plugins/cache/fixmk/hello/1.0.0/.claude-plugin/plugin.json",
        r#"{"name": "hello", "version": "1.0.0", "description": "Says hello"}"#,
    );
    put(
        ".claude/plugins/cache/fixmk/hello/1.0.0/skills/hello/SKILL.md",
        "---\nname: hello\ndescription: Says hello\n---\nSay plugin-skill-hello.\n",
    );
    h
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn an_enabled_claude_code_plugin_arrives_installed_and_enabled() {
    let d = Dine::start();
    let h = home_with_a_plugin();
    let found = dine::plugin_import::collect(&h, &["hello@fixmk"]);
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    let named: BTreeMap<String, dine_proto::profile::FileRef> = found
        .files
        .iter()
        .map(|(p, b)| (p.clone(), dine_proto::profile::FileRef::of(b)))
        .collect();
    // Contents never uploaded are refused.
    let refused = d
        .request(Request::ProfileUpdate {
            change: ProfileChange::SetPlugins {
                plugins: found.plugins.clone(),
                files: named.clone(),
            },
        })
        .await;
    assert!(matches!(refused, Response::Error { .. }), "{refused:?}");
    for body in found.files.values() {
        dine::blobs::upload(|req| async { Ok(d.request(req).await) }, body)
            .await
            .unwrap();
    }
    update(
        &d,
        ProfileChange::SetPlugins {
            plugins: found.plugins,
            files: named,
        },
    )
    .await;
    let shown = String::from_utf8(d.cli(&["profile", "show"]).stdout).unwrap();
    assert!(
        shown.contains("plugin hello@fixmk  1.0.0, from github example/fixmk  (2 files"),
        "{shown}"
    );

    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    // What Claude Code itself says, without a session or a network.
    let listed = t
        .run("claude plugin list --json > /tmp/p.json 2>&1; node -e \"const p = require('/tmp/p.json').find(x => x.id === 'hello@fixmk'); console.log(['HE'+'LLO', p && p.enabled, p && p.version, JSON.stringify(p && p.errors || [])].join(' '))\"")
        .await;
    assert!(listed.contains("HELLO true 1.0.0 []"), "{listed}");
    let details = t.run("claude plugin details hello@fixmk 2>&1 | cat").await;
    assert!(details.contains("Skills (1)  hello"), "{details}");
    let skill = t
        .run("cat ~/.claude/plugins/marketplaces/fixmk/hello/skills/hello/SKILL.md")
        .await;
    assert!(skill.contains("plugin-skill-hello"), "{skill}");
    std::fs::remove_dir_all(&h).unwrap();
}
