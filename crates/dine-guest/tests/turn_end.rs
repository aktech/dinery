//! What an agent's turn-end hook means: done (idle), waiting for the
//! person (needs input), or waiting for its own background work (working).

use dine_guest::turn_end::status;
use dine_proto::AgentStatus::{self, Idle, NeedsInput};

/// A Claude Code Stop hook's input whose turn ended with `message`.
fn claude_stop(message: &str) -> String {
    serde_json::json!({
        "session_id": "s-1",
        "hook_event_name": "Stop",
        "stop_hook_active": false,
        "last_assistant_message": message,
    })
    .to_string()
}

fn check(cases: &[(&str, AgentStatus)]) {
    for (message, want) in cases {
        assert_eq!(status(&claude_stop(message)), *want, "{message}");
    }
}

#[test]
fn an_explicit_hold_for_the_person_needs_input() {
    check(&[(
        "Cut 3 is rendered at 1080p.\n\nI'm holding for your notes on the cut 3 preview.",
        NeedsInput,
    )]);
}

#[test]
fn holds_and_requests_for_notes_approval_or_a_decision_need_input() {
    check(&[
        (
            "Rendered all 12 shots of cut 3. Waiting for notes before the 4K master.",
            NeedsInput,
        ),
        ("Holding for your notes.", NeedsInput),
        (
            "The migration is written but not applied.\n\nI'll wait for your go-ahead before running it on staging.",
            NeedsInput,
        ),
        (
            "Both designs are in `docs/`. Let me know which one to build.",
            NeedsInput,
        ),
        ("I need your approval to delete the old bucket.", NeedsInput),
        ("Paused here until you confirm the budget.", NeedsInput),
        (
            "Two options:\n\n1. Keep the cache\n2. Drop it\n\nYour call.",
            NeedsInput,
        ),
        ("Draft is ready for your review. Standing by.", NeedsInput),
    ]);
}

#[test]
fn a_question_to_the_person_needs_input() {
    check(&[
        ("Want me to open a draft PR for it?", NeedsInput),
        (
            "Tests pass on both branches.\n\nShould I merge `feature-a` first, or `feature-b`?",
            NeedsInput,
        ),
        (
            "Which voice do you prefer for the narration: alice or bob?",
            NeedsInput,
        ),
        (
            "Do you want 30fps or 60fps? I've left it at 30 for now.",
            NeedsInput,
        ),
        ("**Shall I push this to main?**", NeedsInput),
    ]);
}

#[test]
fn a_finished_turn_is_idle_even_with_an_offer() {
    check(&[
        (
            "Done. Next I could add caching to the thumbnail step.",
            Idle,
        ),
        ("Done. All 42 tests pass and the branch is pushed.", Idle),
        (
            "Fixed the off-by-one in `paginate`.\n\nIf you'd like, I can also add a regression test.",
            Idle,
        ),
        ("Pushed. Let me know if you need anything else.", Idle),
        (
            "Why did it fail? Because the cache key ignored the locale. Fixed and pushed.",
            Idle,
        ),
        (
            "Merged; no need to wait for your approval since CI is green.",
            Idle,
        ),
        (
            "Here is the script:\n\n```sh\nread -p 'Continue?' x\n```",
            Idle,
        ),
        ("Anything else?", Idle),
        ("", Idle),
    ]);
}

#[test]
fn background_work_that_wakes_the_agent_is_working() {
    let hook = serde_json::json!({
        "last_assistant_message": "Want me to wait for the render?",
        "background_tasks": [{"id": "b-1", "type": "shell"}],
    });
    assert_eq!(status(&hook.to_string()), AgentStatus::Working);
}

/// Without the message in the hook, the transcript it names: the text
/// after the last tool use of the last turn.
#[test]
fn reads_the_last_message_from_the_claude_transcript() {
    let dir = std::env::temp_dir().join(format!("dine-turn-end-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let line = |v: serde_json::Value| format!("{v}\n");
    let prompt = line(
        serde_json::json!({"type": "user", "timestamp": "2026-12-01T09:00:00.000Z",
        "message": {"role": "user", "content": "render cut 3"}}),
    );
    let tool = line(
        serde_json::json!({"type": "assistant", "message": {"role": "assistant",
        "content": [{"type": "text", "text": "Should I render it?"}, {"type": "tool_use", "id": "t-1", "name": "Bash", "input": {}}]}}),
    );
    let result = line(
        serde_json::json!({"type": "user", "message": {"role": "user",
        "content": [{"type": "tool_result", "tool_use_id": "t-1", "content": "ok"}]}}),
    );
    let say = |t: &str| {
        line(
            serde_json::json!({"type": "assistant", "message": {"role": "assistant",
            "content": [{"type": "text", "text": t}]}}),
        )
    };
    for (end, want) in [
        (
            say("Rendered. I'm holding for your notes on the preview."),
            NeedsInput,
        ),
        (say("Rendered and uploaded."), Idle),
        (String::new(), Idle),
    ] {
        let path = dir.join("s-1.jsonl");
        std::fs::write(&path, format!("{prompt}{tool}{result}{end}")).unwrap();
        let hook = serde_json::json!({"hook_event_name": "Stop", "transcript_path": path});
        assert_eq!(status(&hook.to_string()), want, "{end}");
    }
}

/// Gemini CLI's AfterAgent hook hands over the turn's response.
#[test]
fn reads_gemini_clis_response() {
    let hook = |r: &str| {
        serde_json::json!({"hook_event_name": "AfterAgent", "prompt_response": r}).to_string()
    };
    assert_eq!(
        status(&hook("Which region should I deploy to?")),
        NeedsInput
    );
    assert_eq!(status(&hook("Deployed to the default region.")), Idle);
    assert_eq!(status("not json"), Idle);
}

/// Codex hands its `notify` program the turn's last message.
#[test]
fn reads_codexs_turn_complete_notification() {
    let n = |m: &str| {
        serde_json::json!({"type": "agent-turn-complete", "thread-id": "t-1", "turn-id": "u-1",
            "input-messages": ["fix it"], "last-assistant-message": m})
        .to_string()
    };
    assert_eq!(status(&n("Fixed. Want me to push it?")), NeedsInput);
    assert_eq!(status(&n("Fixed and pushed.")), Idle);
}

/// Pi's status sequence says only that its turn ended; the turn's text is
/// in its session file, the newest in `~/.pi/agent/sessions/--<cwd>--/`.
#[test]
fn reads_pis_newest_session_file_for_the_agents_folder() {
    let home = std::env::temp_dir().join(format!("dine-turn-end-pi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let dir = home.join(".pi/agent/sessions/--workspace-film--");
    std::fs::create_dir_all(&dir).unwrap();
    let cwd = std::path::Path::new("/workspace/film");
    assert_eq!(
        dine_guest::turn_end::pi(&home, cwd),
        None,
        "no session file"
    );

    let msg = |role: &str, content: serde_json::Value| {
        format!(
            "{}\n",
            serde_json::json!({"type": "message", "message": {"role": role, "content": content, "timestamp": 1}})
        )
    };
    let session = |end: &str| {
        format!(
            "{}{}",
            msg(
                "user",
                serde_json::json!([{"type": "text", "text": "render cut 3"}])
            ),
            msg(
                "assistant",
                serde_json::json!([{"type": "text", "text": end}])
            )
        )
    };
    std::fs::write(
        dir.join("2026-12-01T09-00-00-000Z_s-old.jsonl"),
        session("Want me to render it?"),
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(
        dir.join("2026-12-01T10-00-00-000Z_s-new.jsonl"),
        session("Rendered. Holding for your notes."),
    )
    .unwrap();
    assert_eq!(dine_guest::turn_end::pi(&home, cwd), Some(NeedsInput));

    std::fs::write(
        dir.join("2026-12-01T10-00-00-000Z_s-new.jsonl"),
        session("Rendered and uploaded."),
    )
    .unwrap();
    assert_eq!(dine_guest::turn_end::pi(&home, cwd), Some(Idle));
}

/// Claude Code runs `Interrupt` in place of `Stop` when the person presses
/// Esc (or Stop in the app) mid-turn, and `StopFailure` when an API error
/// ends the turn. Neither turn asks the person anything, whatever the
/// transcript's last text says: the interrupt can run before Claude Code
/// writes "[Request interrupted by user]" after a half-written question,
/// and an error's text is the error. The agent is idle and takes the next
/// message. Inputs as Claude Code 2.1.352 hands them over.
#[test]
fn an_interrupted_or_failed_claude_turn_is_idle() {
    let dir = std::env::temp_dir().join(format!("dine-turn-cut-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s-1.jsonl");
    let lines = [
        serde_json::json!({"type": "user", "timestamp": "2026-12-01T09:00:00.000Z",
            "message": {"role": "user", "content": "render cut 3"}}),
        serde_json::json!({"type": "assistant", "message": {"role": "assistant",
            "content": [{"type": "text", "text": "Rendered. Should I upload it?"}]}}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, text).unwrap();
    let interrupt = serde_json::json!({
        "session_id": "s-1", "transcript_path": path, "hook_event_name": "Interrupt",
        "source": "user", "reason": "stop", "via": "terminal",
    });
    let failure = serde_json::json!({
        "session_id": "s-1", "transcript_path": path, "hook_event_name": "StopFailure",
        "error": "rate_limit", "last_assistant_message": "API Error: 429 Shall I retry?",
    });
    // The same transcript as a Stop's still waits for the person.
    let stop = serde_json::json!({"hook_event_name": "Stop", "transcript_path": path});
    assert_eq!(status(&stop.to_string()), NeedsInput);
    assert_eq!(status(&interrupt.to_string()), Idle);
    assert_eq!(status(&failure.to_string()), Idle);
}
