//! The terminal modes (`CSI ? Pm h` and `l`: the alternate screen, mouse
//! reporting and its encoding, bracketed paste, cursor keys and the rest)
//! that output cut from the front of the scrollback had set. A viewer
//! that attaches later gets them before the scrollback that is left, so
//! its terminal is in the state the program put it in, as if it had seen
//! everything. Without them, a full-screen program that turned on the
//! mouse (Pi, Codex, opencode) looked to a late viewer like plain output
//! with no history, and its wheel did nothing.

use vte::{Params, Parser, Perform};

#[derive(Default)]
pub struct Modes {
    parser: Parser,
    set: Set,
}

/// Each mode's last setting, in the order they were last changed: mouse
/// tracking modes overwrite one another, so the last one must come last.
#[derive(Default)]
struct Set(Vec<(u16, bool)>);

impl Modes {
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.set, bytes);
    }

    /// The sequences that put a fresh terminal in the modes seen so far.
    pub fn preamble(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for &(mode, on) in &self.set.0 {
            out.extend_from_slice(format!("\x1b[?{mode}{}", if on { 'h' } else { 'l' }).as_bytes());
        }
        out
    }
}

impl Perform for Set {
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if ignore || intermediates != b"?" || !matches!(action, 'h' | 'l') {
            return;
        }
        for p in params.iter() {
            let Some(&mode) = p.first() else { continue };
            self.0.retain(|&(m, _)| m != mode);
            self.0.push((mode, action == 'h'));
        }
    }
}
