//! An agent must never wait on its program's first-run screens (trust,
//! onboarding, terms): dine answers them in the agent's config. The
//! watchdog reports one it finds as a bug in dine's log.

use dine::first_run::waiting_on;

#[test]
fn agys_and_claude_codes_first_run_screens_are_recognised() {
    let agy_trust = "Accessing workspace:\n/workspace/work\nDo you trust the contents of this project?\nAntigravity CLI requires permission to read, edit, and execute files here.\n> Yes, I trust this folder\nNo, exit\n↑/↓ Navigate · enter Confirm";
    assert_eq!(waiting_on(agy_trust), Some("folder trust"));
    let agy_terms = "Terms of Service & Data Use\n> [x] Yes, I agree to help improve Antigravity CLI\n[Previous]      [Done]";
    assert_eq!(waiting_on(agy_terms), Some("terms"));
    let agy_theme = "Welcome to Antigravity CLI!\nChoose your color scheme:\n> terminal\n[Next]";
    assert_eq!(waiting_on(agy_theme), Some("colour scheme"));
    let claude_trust = "Quick safety check: Is this a project you created or one you trust?\n❯ 1. Yes, I trust this folder\n  2. No, exit";
    assert_eq!(waiting_on(claude_trust), Some("folder trust"));
    let claude_theme = "Let's get started.\nChoose the text style that looks best with your terminal\n❯ 1. Dark mode";
    assert_eq!(waiting_on(claude_theme), Some("colour scheme"));
}

#[test]
fn a_working_agent_whose_output_once_mentioned_trust_is_not_flagged() {
    let mut screen = String::from(
        "I read the README: \"Do you trust the contents of this project?\" is agy's prompt.\n",
    );
    for i in 0..30 {
        screen.push_str(&format!("line {i} of the agent's work\n"));
    }
    screen.push_str("> ");
    assert_eq!(waiting_on(&screen), None);
    assert_eq!(waiting_on("> what next?\n? for shortcuts"), None);
}
