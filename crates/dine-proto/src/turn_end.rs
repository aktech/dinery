//! Whether an agent's turn ended on an API, auth or network error rather
//! than finishing, judged from the text of its screen right after the turn.
//!
//! Only the bottom of the screen counts (the last [`TAIL_LINES`] non-empty
//! lines), since the input box and footer sit just below the error and an
//! older error further up is history. A line counts only when it starts with
//! one of the agents' own error phrases (after the TUI's bullet glyphs), so
//! an answer that mentions "401" or "API Error" in prose or code does not.
//!
//! The phrases come from the strings in the installed binaries:
//!
//! Claude Code 2.1.324 (`claude.exe`): every API error line starts with
//! `API Error` (`nc="API Error"`), as `API Error: <status> <body>`
//! (401/403 auth, 429 rate limit, 5xx server), or `API Error: <text>` with
//! `Request rejected (429)`, `Server is temporarily limiting requests`,
//! `Repeated 529 Overloaded errors`, `Server error mid-response`,
//! `... This is a server-side issue`, `Connection error.`,
//! `Unable to connect to API (<code>)`, `Connection refused`,
//! `Connection to the API was lost (<code>)`, `Connection lost ...`,
//! `Can't reach the API server`, `No internet route`, `Request timed out`,
//! `No response from API`, `The response stopped arriving`, and so on.
//! Auth lines without that prefix: `Please run /login \u{b7} API Error: ...`,
//! `Failed to authenticate. API Error: ...`,
//! `Authentication error \u{b7} This may be a temporary network issue ...`.
//! Usage limits: `You've hit your session limit \u{b7} resets ...`.
//!
//! Codex CLI 0.169.0 (`@openai/codex-linux-x64` binary): errors are printed
//! after a `\u{25a0}` glyph, as `unexpected status <code> <reason>: <body>`,
//! `exceeded retry limit, last status: <code> <reason>`,
//! `stream disconnected before completion: <cause>` (except the
//! `content_filter` one, which a retry does not fix), `error sending request`,
//! `We\u{2019}re currently experiencing high demand, ...`,
//! `You\u{2019}ve hit your usage limit. ...` and
//! `Your access token could not be refreshed ... Please log out and sign in again.`

use serde::{Deserialize, Serialize};

/// How many non-empty lines at the bottom of the screen are looked at.
pub const TAIL_LINES: usize = 30;
const MAX_LINE: usize = 200;
/// Bullets and tree glyphs the TUIs print before a message.
const GLYPHS: &[char] = &[
    '\u{23bf}', '\u{25cf}', '\u{23fa}', '\u{25a0}', '\u{2022}', '\u{2514}', '\u{2502}', '\u{26a0}',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    Auth,
    RateLimit,
    Server,
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnError {
    pub kind: ErrorKind,
    /// The screen line that showed the error, trimmed, at most 200 bytes.
    pub line: String,
}

/// The error the turn ended on, if the bottom of `screen` shows one: the
/// last matching line among the last [`TAIL_LINES`] non-empty lines.
pub fn error(screen: &str) -> Option<TurnError> {
    let lines: Vec<&str> = screen
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..]
        .iter()
        .rev()
        .find_map(|line| {
            classify(line.trim_start_matches(|c: char| c.is_whitespace() || GLYPHS.contains(&c)))
                .map(|kind| TurnError {
                    kind,
                    line: line[..line.floor_char_boundary(MAX_LINE)].to_string(),
                })
        })
}

fn classify(msg: &str) -> Option<ErrorKind> {
    if let Some(rest) = msg.strip_prefix("API Error") {
        return claude_api_error(rest.strip_prefix(": ")?);
    }
    if let Some(rest) = msg
        .strip_prefix("unexpected status ")
        .or_else(|| msg.strip_prefix("exceeded retry limit, last status: "))
    {
        return status(rest);
    }
    let starts = |p: &[&str]| p.iter().any(|p| msg.starts_with(p));
    if starts(&[
        "Please run /login",
        "Failed to authenticate.",
        "Authentication error \u{b7}",
        "Your access token could not be refreshed",
    ]) {
        return Some(ErrorKind::Auth);
    }
    if starts(&["You've hit your ", "You\u{2019}ve hit your "]) && msg.contains("limit") {
        return Some(ErrorKind::RateLimit);
    }
    if starts(&[
        "We're currently experiencing high demand",
        "We\u{2019}re currently experiencing high demand",
    ]) {
        return Some(ErrorKind::Server);
    }
    if msg.starts_with("stream disconnected before completion") {
        return (!msg.contains("content_filter")).then_some(ErrorKind::Network);
    }
    if msg.starts_with("error sending request") {
        return Some(ErrorKind::Network);
    }
    None
}

/// The text after Claude Code's `API Error: `.
fn claude_api_error(rest: &str) -> Option<ErrorKind> {
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        return status(rest);
    }
    let has = |p: &[&str]| p.iter().any(|p| rest.contains(p));
    if has(&[
        "Request rejected (429)",
        "temporarily limiting requests",
        "rate_limit_error",
    ]) {
        Some(ErrorKind::RateLimit)
    } else if has(&[
        "Repeated 529",
        "overloaded_error",
        "Server error mid-response",
        "server-side issue",
        "temporarily unavailable",
        "Internal server error",
    ]) {
        Some(ErrorKind::Server)
    } else if rest.starts_with("Connection")
        || has(&[
            "Unable to connect to API",
            "Can't reach the API server",
            "No internet route",
            "Couldn't connect through your proxy",
            "Request timed out",
            "No response from API",
            "response stopped arriving",
            "response stalled",
            "never arrived",
            "went to sleep",
            "stream was malformed",
            "fetch failed",
            "ECONNRESET",
            "ECONNREFUSED",
            "ETIMEDOUT",
            "EPROTO",
        ])
    {
        Some(ErrorKind::Network)
    } else if has(&["authentication_error", "OAuth token has expired", "/login"]) {
        Some(ErrorKind::Auth)
    } else {
        None
    }
}

/// An HTTP status at the start of `rest`, such as `401 Unauthorized: ...`.
fn status(rest: &str) -> Option<ErrorKind> {
    match rest.get(..3)?.parse::<u16>().ok()? {
        401 | 403 => Some(ErrorKind::Auth),
        429 => Some(ErrorKind::RateLimit),
        500..=599 => Some(ErrorKind::Server),
        _ => None,
    }
}
