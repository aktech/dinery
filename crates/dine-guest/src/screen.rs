//! A small model of what a terminal's screen shows, fed the PTY's output,
//! so the activity line is the text a viewer sees: carriage-return progress
//! bars, cursor-up redraws and full-screen programs leave only their final
//! frame. Colours and other attributes are not kept.

use unicode_width::UnicodeWidthChar;
use vte::{Params, Parser, Perform};

/// Larger windows are modelled at this size; the text past it is lost.
const MAX_COLS: usize = 1000;
const MAX_ROWS: usize = 500;
/// The second cell of a double-width character.
const WIDE_TAIL: char = '\0';
/// A bordered box or rule among this many rows with text at the bottom
/// frames a program's input area; the rows from it down are its footer.
/// Claude Code 2.1 shows up to four hint rows under its input. A table
/// drawn with box lines just before a short summary loses the summary.
const FOOTER_ROWS: usize = 8;
/// Rows kept after they scroll off the top, as a terminal's scrollback:
/// as many as `dine screen` shows.
const HISTORY_ROWS: usize = 2000;
const RENDER_COLS: u16 = 200;
const RENDER_ROWS: u16 = 500;

pub struct Screen {
    parser: Parser,
    grid: Grid,
}

impl Screen {
    pub fn new(cols: u16, rows: u16) -> Screen {
        Screen {
            parser: Parser::new(),
            grid: Grid::new(dim(cols, MAX_COLS), dim(rows, MAX_ROWS)),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.grid, bytes);
    }

    /// Everything `bytes` print, as plain text, on a screen tall enough that
    /// a long reply does not scroll off. Lines are right-trimmed and blank
    /// lines at the end dropped.
    pub fn render(bytes: &[u8]) -> String {
        let mut s = Screen::new(RENDER_COLS, RENDER_ROWS);
        s.feed(bytes);
        s.text()
    }

    /// What the terminal shows, with the rows that scrolled off its top
    /// above it, as plain text. Programs that redraw in place (Claude
    /// Code's footer) address the rows of the terminal they run in, so
    /// only a screen of that size shows what a viewer sees.
    pub fn text(&self) -> String {
        let rows = joined(self.grid.history.iter().chain(&self.grid.cells));
        let mut lines: Vec<&str> = rows.iter().map(|l| l.trim_end()).collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines.join("\n")
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.grid.resize(dim(cols, MAX_COLS), dim(rows, MAX_ROWS));
    }

    /// The last row of the screen with text worth showing, cleaned by
    /// `dine_proto::activity::clean`. Rows from a box or rule near the
    /// bottom down are skipped when there is text above them, so Claude
    /// Code's input box and the hints under it never hide its output.
    pub fn activity(&self) -> Option<String> {
        let rows = self.grid.lines();
        let shown: Vec<&String> = rows.iter().filter(|r| !r.trim().is_empty()).collect();
        let footer = shown
            .iter()
            .rev()
            .take(FOOTER_ROWS)
            .position(|r| is_border(r))
            .map(|from_end| shown.len() - 1 - from_end);
        let last = |rows: &[&String]| {
            rows.iter()
                .rev()
                .find_map(|r| dine_proto::activity::clean(r))
        };
        footer
            .and_then(|f| last(&shown[..f]))
            .or_else(|| last(&shown))
    }
}

fn dim(n: u16, max: usize) -> usize {
    (n as usize).clamp(1, max)
}

/// A row with box drawing and no text of its own.
fn is_border(row: &str) -> bool {
    row.chars().any(|c| ('\u{2500}'..='\u{257f}').contains(&c))
        && dine_proto::activity::clean(row).is_none()
}

#[derive(Clone)]
struct Row {
    cells: Vec<char>,
    /// The text ran past the last column and continues on the next row.
    wrapped: bool,
}

#[derive(Clone, Copy, Default)]
struct Cursor {
    x: usize,
    y: usize,
}

struct Grid {
    cols: usize,
    rows: usize,
    cells: Vec<Row>,
    /// The normal screen, kept while a full-screen program uses the
    /// alternate one.
    saved_main: Option<Vec<Row>>,
    cur: Cursor,
    saved: Cursor,
    /// The last column was written; the next character wraps first.
    wrap_pending: bool,
    /// The scrolling region, inclusive.
    top: usize,
    bottom: usize,
    /// Rows that scrolled off the top of the normal screen, oldest first.
    history: std::collections::VecDeque<Row>,
}

impl Grid {
    fn new(cols: usize, rows: usize) -> Grid {
        Grid {
            cols,
            rows,
            cells: vec![blank(cols); rows],
            saved_main: None,
            cur: Cursor::default(),
            saved: Cursor::default(),
            wrap_pending: false,
            top: 0,
            bottom: rows - 1,
            history: std::collections::VecDeque::new(),
        }
    }

    /// The screen's text, with rows that wrap joined into one line.
    fn lines(&self) -> Vec<String> {
        joined(&self.cells)
    }

    /// Keeps `rows`, scrolled off the top of the normal screen.
    fn remember(&mut self, rows: impl IntoIterator<Item = Row>) {
        if self.saved_main.is_some() {
            return;
        }
        self.history.extend(rows);
        let over = self.history.len().saturating_sub(HISTORY_ROWS);
        self.history.drain(..over);
    }

    fn blank(&self) -> Row {
        blank(self.cols)
    }

    /// Keeps the cursor's row on screen, dropping rows from the top only as
    /// far as that needs, as a terminal does when it shrinks.
    fn resize(&mut self, cols: usize, rows: usize) {
        let shift = (self.cur.y + 1).saturating_sub(rows);
        let gone: Vec<Row> = self.cells[..shift.min(self.cells.len())].to_vec();
        self.remember(gone);
        let fit = |cells: &mut Vec<Row>| {
            cells.drain(..shift.min(cells.len()));
            cells.resize(rows, blank(cols));
            for r in cells.iter_mut() {
                r.cells.resize(cols, ' ');
            }
        };
        fit(&mut self.cells);
        if let Some(m) = self.saved_main.as_mut() {
            fit(m);
        }
        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.cur.y = self.cur.y.saturating_sub(shift);
        self.clamp();
        self.saved = Cursor::default();
    }

    fn clamp(&mut self) {
        self.cur.x = self.cur.x.min(self.cols - 1);
        self.cur.y = self.cur.y.min(self.rows - 1);
        self.wrap_pending = false;
    }

    fn scroll_up(&mut self, n: usize) {
        let n = n.min(self.bottom - self.top + 1);
        let blank = self.blank();
        let gone: Vec<Row> = self.cells.drain(self.top..self.top + n).collect();
        if self.top == 0 {
            self.remember(gone);
        }
        for _ in 0..n {
            self.cells.insert(self.bottom + 1 - n, blank.clone());
        }
    }

    fn scroll_down(&mut self, n: usize) {
        let n = n.min(self.bottom - self.top + 1);
        let blank = self.blank();
        self.cells.drain(self.bottom + 1 - n..=self.bottom);
        for _ in 0..n {
            self.cells.insert(self.top, blank.clone());
        }
    }

    fn linefeed(&mut self) {
        if self.cur.y == self.bottom {
            self.scroll_up(1);
        } else if self.cur.y < self.rows - 1 {
            self.cur.y += 1;
        }
        self.wrap_pending = false;
    }

    fn reverse_index(&mut self) {
        if self.cur.y == self.top {
            self.scroll_down(1);
        } else {
            self.cur.y = self.cur.y.saturating_sub(1);
        }
        self.wrap_pending = false;
    }

    fn erase(&mut self, y: usize, from: usize, to: usize) {
        let row = &mut self.cells[y];
        let to = to.min(row.cells.len());
        row.cells[from.min(to)..to].fill(' ');
        if to == row.cells.len() {
            row.wrapped = false;
        }
    }

    /// Lines inserted or deleted at the cursor move the rest of the
    /// scrolling region; outside it they do nothing.
    fn shift_lines(&mut self, n: usize, insert: bool) {
        if self.cur.y < self.top || self.cur.y > self.bottom {
            return;
        }
        let (top, cur) = (self.top, self.cur);
        self.top = cur.y;
        if insert {
            self.scroll_down(n);
        } else {
            self.scroll_up(n);
        }
        self.top = top;
        self.cur.x = 0;
        self.wrap_pending = false;
    }

    fn alternate(&mut self, on: bool) {
        match (on, self.saved_main.is_some()) {
            (true, false) => {
                let alt = vec![self.blank(); self.rows];
                self.saved_main = Some(std::mem::replace(&mut self.cells, alt));
            }
            (false, true) => self.cells = self.saved_main.take().expect("checked"),
            _ => {}
        }
    }
}

impl Perform for Grid {
    fn print(&mut self, c: char) {
        let width = c.width().unwrap_or(0);
        if width == 0 {
            return;
        }
        if self.wrap_pending || (width == 2 && self.cur.x + 1 >= self.cols && self.cols > 1) {
            self.cells[self.cur.y].wrapped = true;
            self.cur.x = 0;
            self.linefeed();
        }
        let (x, y) = (self.cur.x, self.cur.y);
        let row = &mut self.cells[y].cells;
        // Overwriting half of a wide character blanks the other half.
        if row[x] == WIDE_TAIL && x > 0 {
            row[x - 1] = ' ';
        }
        row[x] = c;
        if width == 2 && x + 1 < self.cols {
            row[x + 1] = WIDE_TAIL;
        }
        if x + width >= self.cols {
            self.cur.x = self.cols - 1;
            self.wrap_pending = true;
        } else {
            self.cur.x = x + width;
            if row[self.cur.x] == WIDE_TAIL {
                row[self.cur.x] = ' ';
            }
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\r' => {
                self.cur.x = 0;
                self.wrap_pending = false;
            }
            b'\n' | 0x0b | 0x0c => self.linefeed(),
            0x08 => {
                self.cur.x = self.cur.x.saturating_sub(1);
                self.wrap_pending = false;
            }
            b'\t' => {
                self.cur.x = ((self.cur.x / 8 + 1) * 8).min(self.cols - 1);
                self.wrap_pending = false;
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let p: Vec<usize> = params
            .iter()
            .map(|sub| sub.first().copied().unwrap_or(0) as usize)
            .collect();
        let arg = |i: usize| p.get(i).copied().filter(|&n| n > 0);
        let n = arg(0).unwrap_or(1);
        if intermediates == b"?" {
            if matches!(action, 'h' | 'l') {
                let on = action == 'h';
                for mode in &p {
                    match mode {
                        1049 if on => {
                            self.saved = self.cur;
                            self.alternate(true);
                        }
                        1049 => {
                            self.alternate(false);
                            self.cur = self.saved;
                            self.clamp();
                        }
                        47 | 1047 => self.alternate(on),
                        _ => {}
                    }
                }
            }
            return;
        }
        if !intermediates.is_empty() {
            return;
        }
        let (x, y, cols) = (self.cur.x, self.cur.y, self.cols);
        match action {
            'A' => self.cur.y = y.saturating_sub(n),
            'B' | 'e' => self.cur.y = y + n,
            'C' | 'a' => self.cur.x = x + n,
            'D' => self.cur.x = x.saturating_sub(n),
            'E' => self.cur = Cursor { x: 0, y: y + n },
            'F' => {
                self.cur = Cursor {
                    x: 0,
                    y: y.saturating_sub(n),
                }
            }
            'G' | '`' => self.cur.x = n - 1,
            'd' => self.cur.y = n - 1,
            'H' | 'f' => {
                self.cur = Cursor {
                    x: arg(1).unwrap_or(1) - 1,
                    y: n - 1,
                }
            }
            'J' => {
                let rows = match p.first().copied().unwrap_or(0) {
                    0 => {
                        self.erase(y, x, cols);
                        y + 1..self.rows
                    }
                    1 => {
                        self.erase(y, 0, x + 1);
                        0..y
                    }
                    3 => {
                        self.history.clear();
                        0..0
                    }
                    _ => 0..self.rows,
                };
                for r in rows {
                    self.erase(r, 0, cols);
                }
            }
            'K' => match p.first().copied().unwrap_or(0) {
                0 => self.erase(y, x, cols),
                1 => self.erase(y, 0, x + 1),
                _ => self.erase(y, 0, cols),
            },
            'X' => self.erase(y, x, x + n),
            '@' => {
                let row = &mut self.cells[y].cells;
                for _ in 0..n.min(cols - x) {
                    row.insert(x, ' ');
                }
                row.truncate(cols);
            }
            'P' => {
                let row = &mut self.cells[y].cells;
                row.drain(x..(x + n).min(cols));
                row.resize(cols, ' ');
            }
            'L' => self.shift_lines(n, true),
            'M' => self.shift_lines(n, false),
            'S' => self.scroll_up(n),
            'T' => self.scroll_down(n),
            'r' => {
                let top = n - 1;
                let bottom = arg(1).unwrap_or(self.rows).min(self.rows) - 1;
                if top < bottom {
                    self.top = top;
                    self.bottom = bottom;
                    self.cur = Cursor::default();
                }
            }
            's' => self.saved = self.cur,
            'u' => self.cur = self.saved,
            _ => return,
        }
        self.clamp();
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        if !intermediates.is_empty() {
            return;
        }
        match byte {
            b'7' => self.saved = self.cur,
            b'8' => {
                self.cur = self.saved;
                self.clamp();
            }
            b'D' => self.linefeed(),
            b'E' => {
                self.cur.x = 0;
                self.linefeed();
            }
            b'M' => self.reverse_index(),
            b'c' => *self = Grid::new(self.cols, self.rows),
            _ => {}
        }
    }
}

/// Rows as lines of text, the rows that wrap joined into one line.
fn joined<'a>(rows: impl IntoIterator<Item = &'a Row>) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for row in rows {
        line.extend(row.cells.iter().filter(|&&c| c != WIDE_TAIL));
        if !row.wrapped {
            out.push(std::mem::take(&mut line));
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn blank(cols: usize) -> Row {
    Row {
        cells: vec![' '; cols],
        wrapped: false,
    }
}
