//! What a session's program printed, kept for viewers that attach later,
//! with the terminal's size at each point of it. A replay sets the
//! viewer's terminal to each size before the output written at it, as a
//! viewer that watched it live saw it: replayed at one width, a redraw a
//! program made for another width lands on the wrong rows and stays there.

use crate::modes::Modes;
use dine_proto::term::TermFrame;

pub struct History {
    bytes: Vec<u8>,
    /// The size at the start of `bytes`.
    first: Size,
    /// Each later size, from its offset in `bytes` on, oldest first.
    changes: Vec<(usize, Size)>,
    /// The modes the output cut from the front set.
    trimmed: Modes,
    /// The most bytes kept.
    cap: usize,
}

type Size = (u16, u16);

impl History {
    pub fn new(cols: u16, rows: u16, cap: usize) -> History {
        History {
            bytes: Vec::new(),
            first: (cols, rows),
            changes: Vec::new(),
            trimmed: Modes::default(),
            cap,
        }
    }

    /// The terminal's size now.
    pub fn size(&self) -> Size {
        self.changes.last().map_or(self.first, |&(_, s)| s)
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        let Some(cut) = self.bytes.len().checked_sub(self.cap).filter(|&c| c > 0) else {
            return;
        };
        self.trimmed.feed(&self.bytes[..cut]);
        self.bytes.drain(..cut);
        let gone = self.changes.partition_point(|&(at, _)| at <= cut);
        if let Some(&(_, s)) = self.changes[..gone].last() {
            self.first = s;
        }
        self.changes.drain(..gone);
        for (at, _) in &mut self.changes {
            *at -= cut;
        }
    }

    /// The terminal is `cols` by `rows` from here on.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let at = self.bytes.len();
        // Sizes with no output between them: only the last one shows.
        while self.changes.last().is_some_and(|&(a, _)| a == at) {
            self.changes.pop();
        }
        if at == 0 {
            self.first = (cols, rows);
        } else if self.size() != (cols, rows) {
            self.changes.push((at, (cols, rows)));
        }
    }

    /// The frames that bring a fresh terminal to where this one is: the
    /// modes cut off, then each size followed by the output written at it.
    pub fn replay(&self) -> Vec<TermFrame> {
        let preamble = self.trimmed.preamble();
        let mut out: Vec<TermFrame> = TermFrame::data_frames(&preamble).collect();
        let resize = |(cols, rows): Size| TermFrame::Resize { cols, rows };
        out.push(resize(self.first));
        let mut from = 0;
        for &(at, size) in &self.changes {
            out.extend(TermFrame::data_frames(&self.bytes[from..at]));
            out.push(resize(size));
            from = at;
        }
        out.extend(TermFrame::data_frames(&self.bytes[from..]));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(h: &History) -> Vec<String> {
        h.replay()
            .iter()
            .map(|f| match f {
                TermFrame::Resize { cols, rows } => format!("{cols}x{rows}"),
                TermFrame::Data(d) => String::from_utf8_lossy(d).into_owned(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn each_part_follows_the_size_it_was_written_at() {
        let mut h = History::new(80, 24, 1000);
        h.push(b"wide ");
        h.resize(40, 30);
        h.push(b"narrow ");
        h.resize(80, 24);
        assert_eq!(shown(&h), ["80x24", "wide ", "40x30", "narrow ", "80x24"]);
        assert_eq!(h.size(), (80, 24));
    }

    #[test]
    fn sizes_with_no_output_between_them_leave_only_the_last() {
        let mut h = History::new(80, 24, 1000);
        h.resize(100, 50);
        h.push(b"a");
        h.resize(40, 30);
        h.resize(60, 20);
        h.resize(80, 24);
        h.resize(80, 24);
        h.push(b"b");
        assert_eq!(shown(&h), ["100x50", "a", "80x24", "b"]);
    }

    #[test]
    fn trimming_keeps_the_size_in_effect_where_the_output_now_starts() {
        let mut h = History::new(80, 24, 6);
        h.push(b"aaaa");
        h.resize(40, 30);
        h.push(b"bbbb");
        h.resize(60, 20);
        h.push(b"c");
        assert_eq!(shown(&h), ["80x24", "a", "40x30", "bbbb", "60x20", "c"]);
        h.push(b"ddddddd");
        assert_eq!(shown(&h), ["60x20", "dddddd"]);
        assert_eq!(h.size(), (60, 20));
    }

    #[test]
    fn modes_set_by_trimmed_output_come_first() {
        let mut h = History::new(80, 24, 4);
        h.push(b"\x1b[?1049hxxxxxxxxx");
        assert_eq!(shown(&h), ["\x1b[?1049h", "80x24", "xxxx"]);
    }
}
