//! Agent programs' first-run screens (folder trust, onboarding, terms),
//! which no agent may ever wait on: dine answers each in the agent's config
//! (`presets`). One seen on an agent's screen is a dine bug.

/// The screen's last lines: a first-run screen fills the bottom.
const TAIL_LINES: usize = 15;

/// What each screen says, lower case, and what it asks.
const SCREENS: &[(&str, &str)] = &[
    // agy 1.5.9
    ("do you trust the contents of this", "folder trust"),
    ("terms of service & data use", "terms"),
    ("choose your color scheme", "colour scheme"),
    // Claude Code 2.1
    (
        "is this a project you created or one you trust",
        "folder trust",
    ),
    ("choose the text style that looks best", "colour scheme"),
    // Either
    ("yes, i trust this folder", "folder trust"),
];

/// The first-run question `screen` shows at its bottom, if any.
pub fn waiting_on(screen: &str) -> Option<&'static str> {
    let lines: Vec<&str> = screen.lines().collect();
    let tail = lines[lines.len().saturating_sub(TAIL_LINES)..]
        .join("\n")
        .to_lowercase();
    SCREENS
        .iter()
        .find(|(said, _)| tail.contains(said))
        .map(|(_, what)| *what)
}
