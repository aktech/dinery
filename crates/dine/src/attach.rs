//! `dine attach`: puts the local terminal in raw mode and bridges it to an agent.

use crate::client::Client;
use dine_proto::AgentId;
use dine_proto::term::TermFrame;
use rustix::termios::{self, OptionalActions, Termios};
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Removes OSC 52 sequences, which let a program write to the clipboard of
/// the user's own terminal. Agent output is untrusted, and the clipboard is
/// outside the sandbox. Other bytes pass through unchanged.
#[derive(Default)]
pub struct OscFilter {
    /// An OSC sequence seen so far (from ESC ]), held until it ends.
    held: Vec<u8>,
    /// The last byte was ESC, outside any OSC.
    esc: bool,
}

const OSC_MAX: usize = 64 * 1024;

impl OscFilter {
    pub fn feed(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len());
        for &b in input {
            if !self.held.is_empty() {
                self.held.push(b);
                let ended = b == 0x07 || self.held.ends_with(b"\x1b\\");
                if ended || self.held.len() > OSC_MAX {
                    if !self.held.starts_with(b"\x1b]52;") {
                        out.extend_from_slice(&self.held);
                    }
                    self.held.clear();
                }
                continue;
            }
            if self.esc {
                self.esc = false;
                if b == b']' {
                    self.held.extend_from_slice(b"\x1b]");
                    continue;
                }
                out.push(0x1b);
            }
            if b == 0x1b {
                self.esc = true;
            } else {
                out.push(b);
            }
        }
        out
    }
}

/// Ctrl-] detaches, as in telnet.
const DETACH: u8 = 0x1d;

struct RawMode(Option<Termios>);

impl RawMode {
    fn enter() -> RawMode {
        let stdin = std::io::stdin();
        if !stdin.is_terminal() {
            return RawMode(None);
        }
        let Ok(orig) = termios::tcgetattr(&stdin) else {
            return RawMode(None);
        };
        let mut raw = orig.clone();
        raw.make_raw();
        let _ = termios::tcsetattr(&stdin, OptionalActions::Now, &raw);
        RawMode(Some(orig))
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if let Some(orig) = &self.0 {
            let _ = termios::tcsetattr(std::io::stdin(), OptionalActions::Now, orig);
        }
    }
}

fn size() -> (u16, u16) {
    termios::tcgetwinsize(std::io::stdout())
        .map(|w| (w.ws_col, w.ws_row))
        .unwrap_or((80, 24))
}

pub async fn interactive(client: Client, agent: &AgentId) -> anyhow::Result<ExitCode> {
    let (cols, rows) = size();
    let attached = client.attach(agent, true, cols, rows).await?;
    eprintln!("attached to {agent}. Detach with Ctrl-].\r");
    let raw = RawMode::enter();
    let (mut r, mut w, mut dec) = attached.split();

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut stdin = std::io::stdin().lock();
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || tx.blocking_send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut winch = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut exit = None;
    let mut filter = OscFilter::default();
    loop {
        tokio::select! {
            input = rx.recv() => {
                let Some(input) = input else { break };
                if let Some(i) = input.iter().position(|&b| b == DETACH) {
                    if i > 0 {
                        w.write_all(&TermFrame::Data(input[..i].to_vec()).encode()).await?;
                    }
                    break;
                }
                w.write_all(&TermFrame::Data(input).encode()).await?;
            }
            _ = winch.recv() => {
                let (cols, rows) = size();
                w.write_all(&TermFrame::Resize { cols, rows }.encode()).await?;
            }
            n = r.read(&mut buf) => {
                let n = n?;
                if n == 0 { break }
                dec.push(&buf[..n]);
                let mut out = std::io::stdout().lock();
                while let Some(f) = dec.next_frame()? {
                    match f {
                        TermFrame::Data(d) => out.write_all(&filter.feed(&d))?,
                        TermFrame::Exit(code) => exit = Some(code),
                        _ => {}
                    }
                }
                out.flush()?;
            }
        }
    }
    drop(raw);
    match exit {
        Some(code) => eprintln!("\n{agent} exited with code {code}"),
        None => eprintln!("\ndetached from {agent}. Reattach with: dine attach {agent}"),
    }
    Ok(ExitCode::SUCCESS)
}
