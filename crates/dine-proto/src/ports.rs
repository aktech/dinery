//! What each port a sandbox serves is: a web page and its title, or
//! something else. dine-guest probes the port inside the sandbox; the
//! title is text the page chose, so dined cleans it again.

use serde::{Deserialize, Serialize};

/// The longest title, in characters, ellipsis included.
pub const MAX_TITLE_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortInfo {
    pub port: u16,
    /// The page's `<title>`, cleaned by [`clean_title`].
    #[serde(default)]
    pub title: Option<String>,
    pub kind: PortKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortKind {
    /// Answered an HTTP request.
    Http,
    /// Anything else, including a kind from a newer guest.
    #[serde(other)]
    Other,
}

/// One line of display text, or `None` when nothing visible is left.
/// Whitespace runs become one space; control, direction-override and
/// invisible characters are dropped.
pub fn clean_title(s: &str) -> Option<String> {
    let kept: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !invisible(*c))
        .collect();
    let text = kept
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= MAX_TITLE_CHARS {
        return Some(text);
    }
    let mut cut: String = text.chars().take(MAX_TITLE_CHARS - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    Some(cut)
}

/// Zero-width and bidirectional formatting characters, which can make a
/// title read differently from what it holds.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
    )
}
