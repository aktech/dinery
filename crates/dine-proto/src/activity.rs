//! The one line of terminal text an agent card shows: what the agent's
//! screen says last. The guest picks the line; dined cleans it again
//! because the guest controls it.

/// The longest activity line, in characters, ellipsis included.
pub const MAX_CHARS: usize = 120;

/// Cleans one screen row for display, or `None` when nothing in it is
/// worth showing (blank, box drawing, a spinner, a bare prompt).
pub fn clean(line: &str) -> Option<String> {
    let words: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c.is_control() || frame(c))
        .filter(|w| !w.is_empty())
        .collect();
    let joined = words.join(" ");
    let text = joined.trim_start_matches(SPINNER).trim_start();
    if !text.chars().any(char::is_alphanumeric) {
        return None;
    }
    if text.chars().count() <= MAX_CHARS {
        return Some(text.to_owned());
    }
    let mut cut: String = text.chars().take(MAX_CHARS - 1).collect();
    cut.push('…');
    Some(cut)
}

/// Line-drawing characters, block elements and braille spinners frame or
/// animate text wherever they stand.
fn frame(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259f}' | '\u{2800}'..='\u{28ff}')
}

/// The glyphs Claude Code spins in front of its status line. Dropped only
/// in front, so the line does not change with every frame, while a `·`
/// between words stays.
const SPINNER: &[char] = &['·', '✢', '✳', '✶', '✻', '✽', '*'];
