//! The Program Status Protocol (OSC 7501), as specified at
//! <https://www.superlogical.com/rex/docs/build/program-status>: a program
//! writes `ESC ] 7501 ; state=working ST` to say what it is doing. Only the
//! root record counts (reports with an `id` describe a program's workers),
//! and only the state is read: messages are never shown.

use dine_proto::AgentStatus;

/// What dine-guest answers to `ESC ] 7501 ; ? ST`. It lists the states so
/// that, echoed back by a terminal in echo mode, it is not a query itself.
pub const REPLY: &[u8] = b"\x1b]7501;?:states=idle,working,done,blocked,error\x1b\\";

/// The whole sequence is capped here; anything longer is discarded.
const MAX: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Status(AgentStatus),
    /// The program asks whether the terminal speaks the protocol.
    Query,
}

#[derive(Default)]
pub struct ProgramStatus {
    scan: Scan,
    body: Vec<u8>,
    too_long: bool,
}

#[derive(Default, Clone, Copy)]
enum Scan {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

impl ProgramStatus {
    /// Scans terminal output; sequences may be split across calls.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Report> {
        let mut out = Vec::new();
        for &b in bytes {
            self.scan = match (self.scan, b) {
                (Scan::Ground, 0x1b) => Scan::Esc,
                (Scan::Ground, _) => Scan::Ground,
                (Scan::Esc | Scan::OscEsc, b']') => {
                    self.body.clear();
                    self.too_long = false;
                    Scan::Osc
                }
                (Scan::OscEsc, b'\\') => {
                    out.extend(self.finish());
                    Scan::Ground
                }
                (Scan::Esc | Scan::OscEsc, 0x1b) => Scan::Esc,
                (Scan::Esc | Scan::OscEsc, _) => Scan::Ground,
                (Scan::Osc, 0x07) => {
                    out.extend(self.finish());
                    Scan::Ground
                }
                (Scan::Osc, 0x1b) => Scan::OscEsc,
                (Scan::Osc, _) => {
                    if self.body.len() < MAX {
                        self.body.push(b);
                    } else {
                        self.too_long = true;
                    }
                    Scan::Osc
                }
            };
        }
        out
    }

    fn finish(&mut self) -> Option<Report> {
        if self.too_long {
            return None;
        }
        let body = std::str::from_utf8(&self.body).ok()?;
        let pairs = body.strip_prefix("7501;")?;
        if pairs == "?" {
            return Some(Report::Query);
        }
        let mut state = None;
        for pair in pairs.split(':') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            match key.trim() {
                // A worker's record, not the program's own.
                "id" => return None,
                "state" => state = Some(value.trim()),
                _ => {}
            }
        }
        let status = match state? {
            "working" => AgentStatus::Working,
            "blocked" => AgentStatus::NeedsInput,
            "idle" | "done" | "error" => AgentStatus::Idle,
            _ => return None,
        };
        Some(Report::Status(status))
    }
}
