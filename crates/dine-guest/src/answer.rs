//! An agent's final answer, from its own record of the conversation rather
//! than its terminal: the text it ended its last turn with, as the Markdown
//! it wrote. Each harness keeps that record its own way:
//!
//! - Claude Code: its transcript, `~/.claude/projects/*/<session-id>.jsonl`.
//! - Pi: its session file, `~/.pi/agent/sessions/*/<time>_<session-id>.jsonl`.
//! - Codex: no plain transcript to read (its rollouts may be compressed),
//!   so its `notify` program, `dine-guest hook codex-notify`, is handed each
//!   turn's last message and keeps it next to the session's socket.

pub use dine_proto::AnswerSource as Source;
use std::io;
use std::path::{Path, PathBuf};

/// The answer of the last turn of agent `agent` (harness session
/// `session`) whose prompt came at or after `since_ms`. `None` when there
/// is no such turn, or it ended with no text.
pub fn find(
    home: &Path,
    run: &Path,
    source: Source,
    agent: &str,
    session: &str,
    since_ms: u64,
) -> io::Result<Option<String>> {
    let read = |p: Option<PathBuf>| -> io::Result<Option<String>> {
        match p.map(std::fs::read_to_string) {
            None => Ok(None),
            Some(Ok(s)) => Ok(Some(s)),
            Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Some(Err(e)) => Err(e),
        }
    };
    Ok(match source {
        Source::Claude => {
            let file = in_subdirs(&home.join(".claude/projects"), |n| {
                n == format!("{session}.jsonl")
            });
            read(file)?.and_then(|t| claude(&t, since_ms))
        }
        Source::Pi => {
            let end = format!("_{session}.jsonl");
            let file = in_subdirs(&home.join(".pi/agent/sessions"), |n| n.ends_with(&end));
            read(file)?.and_then(|t| pi(&t, since_ms))
        }
        Source::Codex => read(Some(codex_file(run, agent)))?.and_then(|t| codex_kept(&t, since_ms)),
    })
}

/// The first file named so one directory down, as each harness groups its
/// sessions by project directory.
fn in_subdirs(dir: &Path, name: impl Fn(&str) -> bool) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|d| std::fs::read_dir(d.path()).ok())
        .flat_map(|d| d.flatten())
        .find(|f| f.file_name().to_str().is_some_and(&name))
        .map(|f| f.path())
}

/// One message of a conversation, as far as finding the answer goes.
enum Entry {
    /// What the person (or dine) sent, at this time.
    Prompt(u64),
    /// Text the agent wrote.
    Text(String),
    /// The agent used a tool, or a tool answered: text before it was
    /// narration, not the answer.
    Tool,
}

/// The text after the last tool use of the last turn, when that turn's
/// prompt came at or after `since_ms`.
fn answer(entries: impl Iterator<Item = Entry>, since_ms: u64) -> Option<String> {
    let (mut prompt_at, mut texts) = (None, Vec::new());
    for e in entries {
        match e {
            Entry::Prompt(at) => {
                prompt_at = Some(at);
                texts.clear();
            }
            Entry::Tool => texts.clear(),
            Entry::Text(t) => texts.push(t),
        }
    }
    let text = texts.join("\n\n");
    (prompt_at? >= since_ms && !text.trim().is_empty()).then(|| text.trim().to_owned())
}

fn lines(jsonl: &str) -> impl Iterator<Item = serde_json::Value> + '_ {
    jsonl.lines().filter_map(|l| serde_json::from_str(l).ok())
}

/// A message's content blocks as entries: text, or a tool block.
fn blocks(content: &serde_json::Value, tool: &[&str]) -> Vec<Entry> {
    let Some(list) = content.as_array() else {
        return content
            .as_str()
            .map(|t| Entry::Text(t.to_owned()))
            .into_iter()
            .collect();
    };
    list.iter()
        .filter_map(|b| match b["type"].as_str()? {
            "text" => Some(Entry::Text(b["text"].as_str()?.to_owned())),
            t if tool.contains(&t) => Some(Entry::Tool),
            _ => None,
        })
        .collect()
}

/// Claude Code's transcript. Subagents' messages (`isSidechain`) and the
/// notes Claude adds as user messages (`isMeta`) are left out; a user
/// message that only carries tool results is a tool's answer.
pub fn claude(jsonl: &str, since_ms: u64) -> Option<String> {
    let entries = lines(jsonl)
        .filter(|v| v["isSidechain"] != true && v["isMeta"] != true)
        .flat_map(|v| {
            let content = &v["message"]["content"];
            match v["type"].as_str() {
                Some("assistant") => blocks(content, &["tool_use", "server_tool_use"]),
                Some("user") => {
                    let tool_result = content
                        .as_array()
                        .is_some_and(|b| b.iter().any(|b| b["type"] == "tool_result"));
                    match tool_result {
                        true => vec![Entry::Tool],
                        false => vec![Entry::Prompt(
                            v["timestamp"].as_str().and_then(iso_ms).unwrap_or(0),
                        )],
                    }
                }
                _ => vec![],
            }
        });
    answer(entries, since_ms)
}

/// Pi's session file: `message` entries, the message's own `timestamp` in
/// Unix milliseconds.
pub fn pi(jsonl: &str, since_ms: u64) -> Option<String> {
    let entries = lines(jsonl)
        .filter(|v| v["type"] == "message")
        .flat_map(|v| {
            let m = &v["message"];
            match m["role"].as_str() {
                Some("user") => vec![Entry::Prompt(m["timestamp"].as_u64().unwrap_or(0))],
                Some("assistant") => blocks(&m["content"], &["toolCall"]),
                Some("toolResult" | "bashExecution") => vec![Entry::Tool],
                _ => vec![],
            }
        });
    answer(entries, since_ms)
}

/// Where Codex's last answer for a session is kept.
pub fn codex_file(run: &Path, agent: &str) -> PathBuf {
    run.join(format!("{agent}.answer.json"))
}

/// The last message of Codex's `agent-turn-complete` notification (the
/// JSON Codex appends to its `notify` command), as kept: with the time it
/// came, since the notification has none.
pub fn codex_notification(json: &str, now_ms: u64) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v["type"] != "agent-turn-complete" {
        return None;
    }
    let text = v["last-assistant-message"].as_str()?;
    Some(serde_json::json!({ "at_ms": now_ms, "text": text }).to_string())
}

fn codex_kept(kept: &str, since_ms: u64) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(kept).ok()?;
    let text = v["text"].as_str()?.trim();
    (v["at_ms"].as_u64()? >= since_ms && !text.is_empty()).then(|| text.to_owned())
}

/// Unix milliseconds of a UTC ISO 8601 time, as JavaScript's
/// `toISOString` writes it: `2026-11-24T09:00:00.500Z`.
fn iso_ms(s: &str) -> Option<u64> {
    let s = s.strip_suffix('Z').or_else(|| s.strip_suffix("+00:00"))?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
    let mut t = hms.splitn(3, ':').map(|p| p.parse::<i64>().ok());
    let (h, min, sec) = (t.next()??, t.next()??, t.next()??);
    let ms: i64 = format!("{frac:0<3}").get(..3)?.parse().ok()?;
    // Days from the civil date (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(((days * 24 + h) * 60 + min) * 60_000 + sec * 1000 + ms).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = include_str!("fixtures/claude.jsonl");
    const PI: &str = include_str!("fixtures/pi.jsonl");
    /// 2026-11-24T09:00:00.000Z, just before the fixtures' second prompt.
    const RUN_STARTED: u64 = 1_795_510_800_000;

    #[test]
    fn claudes_answer_is_its_text_after_the_last_tool_leaving_out_subagents() {
        assert_eq!(
            claude(CLAUDE, RUN_STARTED).as_deref(),
            Some("## Tests\n\nAll **12** passed.\n\n| crate | tests |\n|---|---|\n| dine | 12 |")
        );
    }

    #[test]
    fn a_turn_prompted_before_the_run_is_not_its_answer() {
        assert_eq!(claude(CLAUDE, RUN_STARTED + 1000), None);
        let first_turn: String = CLAUDE.lines().take(4).collect::<Vec<_>>().join("\n");
        assert_eq!(claude(&first_turn, RUN_STARTED), None);
        assert_eq!(
            claude(&first_turn, 0).as_deref(),
            Some("Hi from yesterday's run.")
        );
    }

    #[test]
    fn a_turn_still_using_tools_has_no_answer_yet() {
        let mid: String = CLAUDE.lines().take(9).collect::<Vec<_>>().join("\n");
        assert_eq!(claude(&mid, RUN_STARTED), None);
    }

    #[test]
    fn pis_answer_is_its_text_after_the_last_tool() {
        assert_eq!(
            pi(PI, RUN_STARTED).as_deref(),
            Some("All tests pass.\n\n- 4 suites")
        );
        assert_eq!(pi(PI, RUN_STARTED + 1000), None);
    }

    #[test]
    fn codex_keeps_the_last_message_of_a_finished_turn_with_when_it_came() {
        // Codex 0.169.0's notification, as its legacy_notify.rs writes it.
        let note = r#"{"type":"agent-turn-complete","thread-id":"b5f6c1c2-1111-2222-3333-444455556666","turn-id":"12345","cwd":"/workspace/app","client":"codex-tui","input-messages":["Run the tests."],"last-assistant-message":"Rename complete and verified `cargo build` succeeds."}"#;
        let kept = codex_notification(note, RUN_STARTED + 5).unwrap();
        assert_eq!(
            codex_kept(&kept, RUN_STARTED).as_deref(),
            Some("Rename complete and verified `cargo build` succeeds.")
        );
        assert_eq!(codex_kept(&kept, RUN_STARTED + 10), None);
        assert_eq!(codex_notification(r#"{"type":"other"}"#, 1), None);
    }

    #[test]
    fn find_reads_each_harness_file_by_its_session() {
        let dir = std::env::temp_dir().join(format!("dine-answer-{}", std::process::id()));
        let (home, run) = (dir.join("home"), dir.join("run"));
        let claude_dir = home.join(".claude/projects/-workspace-app");
        let pi_dir = home.join(".pi/agent/sessions/--workspace-app--");
        for d in [&claude_dir, &pi_dir, &run] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(claude_dir.join("s-1.jsonl"), CLAUDE).unwrap();
        std::fs::write(pi_dir.join("2026-11-24T08-59-59-000Z_s-2.jsonl"), PI).unwrap();
        let note = r#"{"type":"agent-turn-complete","last-assistant-message":"Done."}"#;
        std::fs::write(
            codex_file(&run, "w1.0"),
            codex_notification(note, RUN_STARTED).unwrap(),
        )
        .unwrap();
        let got = |s, session| find(&home, &run, s, "w1.0", session, RUN_STARTED).unwrap();
        assert!(got(Source::Claude, "s-1").unwrap().starts_with("## Tests"));
        assert_eq!(got(Source::Claude, "s-other"), None);
        assert_eq!(
            got(Source::Pi, "s-2").as_deref(),
            Some("All tests pass.\n\n- 4 suites")
        );
        assert_eq!(got(Source::Codex, "-").as_deref(), Some("Done."));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn iso_times_are_read_to_the_millisecond() {
        assert_eq!(iso_ms("2026-11-24T09:00:00.500Z"), Some(RUN_STARTED + 500));
        assert_eq!(iso_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(iso_ms("2026-11-24 09:00"), None);
    }
}
