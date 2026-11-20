//! What dined keeps when a sandbox fails, so its owner sees the whole
//! story without a shell on the host: the error, the exact command dined
//! ran, how it ended, everything it printed, the journal of the systemd
//! unit it ran in, and the end of the sandbox's own logs.
//!
//! A backend command that does not succeed is a `CommandFailure`, which
//! keeps its output. Its message is never empty: a command that printed
//! nothing (msb hides some errors under `-q`) still says how it ended.

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

/// Lines kept from the end of each of a sandbox's own logs.
const LOG_TAIL_LINES: usize = 200;
/// Bytes read from the end of a log, before taking lines.
const LOG_TAIL_BYTES: u64 = 64 * 1024;

/// A command that did not succeed, with all it printed.
#[derive(Debug, Clone)]
pub struct CommandFailure {
    /// What it was, for messages: `msb start`.
    pub what: String,
    /// The exact command line dined ran (arguments only; values of
    /// secrets travel in the environment, never here).
    pub command: String,
    /// How it ended: `exit status 1`, `killed by signal 9`, `timed out after 30s`.
    pub ended: String,
    pub stdout: String,
    pub stderr: String,
    /// The systemd unit it ran in, when it booted a VM in one.
    pub unit: Option<String>,
}

impl CommandFailure {
    pub fn new(
        what: String,
        program: &OsStr,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        ended: String,
        stdout: &[u8],
        stderr: &[u8],
        unit: Option<String>,
    ) -> CommandFailure {
        let command = std::iter::once(quote(program))
            .chain(args.into_iter().map(|a| quote(a.as_ref())))
            .collect::<Vec<_>>()
            .join(" ");
        CommandFailure {
            what,
            command,
            ended,
            stdout: String::from_utf8_lossy(stdout).into_owned(),
            stderr: String::from_utf8_lossy(stderr).into_owned(),
            unit,
        }
    }
}

/// `exit status 1`, or the signal that killed it.
pub fn ended(status: ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("exit status {code}"),
        (None, Some(sig)) => format!("killed by signal {sig}"),
        (None, None) => status.to_string(),
    }
}

impl fmt::Display for CommandFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let said = self.stderr.trim();
        match said.is_empty() {
            true => write!(
                f,
                "{} failed ({}) and printed no error; its full log says more",
                self.what, self.ended
            ),
            false => write!(f, "{} failed ({}): {said}", self.what, self.ended),
        }
    }
}

impl std::error::Error for CommandFailure {}

/// One argument as a shell would need it typed.
fn quote(a: &OsStr) -> String {
    let s = a.to_string_lossy();
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@,+%".contains(c));
    match plain {
        true => s.into_owned(),
        false => format!("'{}'", s.replace('\'', r"'\''")),
    }
}

/// Where a sandbox's failure logs are kept, one file per sandbox: the last
/// failure's.
#[derive(Debug, Clone)]
pub struct Logs {
    dir: PathBuf,
}

/// What a failure log is made of besides the error: the unit's journal and
/// the sandbox's own logs, each a titled section.
pub struct Context {
    pub sections: Vec<(String, String)>,
}

impl Logs {
    pub fn new(dir: PathBuf) -> Logs {
        Logs { dir }
    }

    fn path(&self, sandbox: &str) -> PathBuf {
        self.dir.join(format!("{sandbox}.log"))
    }

    /// Writes the failure log of `sandbox` for `error` (failing at
    /// `at_ms`), replacing the one before, and returns it.
    pub fn record(
        &self,
        sandbox: &str,
        at_ms: u64,
        error: &anyhow::Error,
        context: Context,
    ) -> std::io::Result<String> {
        let log = render(sandbox, at_ms, error, context);
        std::fs::create_dir_all(&self.dir)?;
        let path = self.path(sandbox);
        let tmp = path.with_extension("log.new");
        std::fs::write(&tmp, &log)?;
        std::fs::rename(&tmp, &path)?;
        Ok(log)
    }

    /// The last failure log of `sandbox`, if it ever failed.
    pub fn get(&self, sandbox: &str) -> Option<String> {
        std::fs::read_to_string(self.path(sandbox)).ok()
    }

    pub fn remove(&self, sandbox: &str) {
        let _ = std::fs::remove_file(self.path(sandbox));
    }
}

/// The message to show for `error`: never empty.
pub fn message(error: &anyhow::Error) -> String {
    let m = format!("{error:#}");
    match m.trim().is_empty() {
        true => "it failed without a message; its full log says more".into(),
        false => m,
    }
}

/// The command failure behind `error`, if one is.
pub fn command(error: &anyhow::Error) -> Option<&CommandFailure> {
    error
        .chain()
        .find_map(|c| c.downcast_ref::<CommandFailure>())
}

fn render(sandbox: &str, at_ms: u64, error: &anyhow::Error, context: Context) -> String {
    let at = utc(at_ms);
    let mut out = format!(
        "Sandbox {sandbox} failed at {at}.\n\nError: {}\n",
        message(error)
    );
    if let Some(c) = command(error) {
        out.push_str(&format!("\nCommand: {}\nEnded: {}\n", c.command, c.ended));
        if let Some(u) = &c.unit {
            out.push_str(&format!("Unit: {u}\n"));
        }
        section(&mut out, "stdout", &c.stdout);
        section(&mut out, "stderr", &c.stderr);
    }
    for (title, body) in &context.sections {
        section(&mut out, title, body);
    }
    out
}

fn section(out: &mut String, title: &str, body: &str) {
    out.push_str(&format!("\n--- {title} ---\n"));
    match body.trim_end() {
        "" => out.push_str("(empty)\n"),
        b => {
            out.push_str(b);
            out.push('\n');
        }
    }
}

/// `2026-11-24 11:09:38 UTC`.
fn utc(ms: u64) -> String {
    jiff::Timestamp::from_millisecond(ms as i64)
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|_| format!("{ms} ms"))
}

/// The last `LOG_TAIL_LINES` lines of the log at `path`, titled with it;
/// says so when there is none.
pub fn tail_section(path: &Path) -> (String, String) {
    let title = format!("{} (last {LOG_TAIL_LINES} lines)", path.display());
    let body = match tail(path) {
        Ok(t) => t,
        Err(e) => format!("(not read: {e})"),
    };
    (title, body)
}

fn tail(path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL_BYTES)))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(LOG_TAIL_LINES)..].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(stderr: &str) -> CommandFailure {
        CommandFailure::new(
            "msb start".into(),
            OsStr::new("systemd-run"),
            ["--user", "--", "msb", "start", "it's"],
            "exit status 1".into(),
            b"out",
            stderr.as_bytes(),
            Some("dine-a-1-0.scope".into()),
        )
    }

    #[test]
    fn a_failure_that_printed_nothing_still_says_how_it_ended() {
        assert_eq!(
            failure("").to_string(),
            "msb start failed (exit status 1) and printed no error; its full log says more"
        );
        assert_eq!(
            failure("error: no disk\n").to_string(),
            "msb start failed (exit status 1): error: no disk"
        );
    }

    #[test]
    fn the_command_reads_as_it_was_run() {
        assert_eq!(
            failure("").command,
            r"systemd-run --user -- msb start 'it'\''s'"
        );
    }

    #[test]
    fn the_log_holds_the_command_its_output_and_the_context() {
        let dir = std::env::temp_dir().join(format!("dine-failure-{}", std::process::id()));
        let logs = Logs::new(dir.clone());
        let e = anyhow::Error::new(failure("")).context("starting the sandbox");
        let log = logs
            .record(
                "dine-a",
                1_795_518_578_375,
                &e,
                Context {
                    sections: vec![("journal".into(), "Started it".into())],
                },
            )
            .unwrap();
        assert_eq!(logs.get("dine-a").as_deref(), Some(log.as_str()));
        for want in [
            "failed at 2026-11-24 11:09:38 UTC",
            "Error: starting the sandbox: msb start failed (exit status 1)",
            "Command: systemd-run --user -- msb start",
            "Unit: dine-a-1-0.scope",
            "--- stdout ---\nout\n",
            "--- stderr ---\n(empty)\n",
            "--- journal ---\nStarted it\n",
        ] {
            assert!(log.contains(want), "{want:?} not in:\n{log}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_error_without_words_gets_some() {
        assert!(!message(&anyhow::anyhow!("")).is_empty());
    }

    #[test]
    fn a_tail_keeps_the_last_lines() {
        let dir = std::env::temp_dir().join(format!("dine-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("runtime.log");
        let all: Vec<String> = (0..500).map(|i| format!("line {i}")).collect();
        std::fs::write(&p, all.join("\n")).unwrap();
        let (_, body) = tail_section(&p);
        assert!(
            body.starts_with("line 300\n") && body.ends_with("line 499"),
            "{body}"
        );
        let (_, missing) = tail_section(&dir.join("kernel.log"));
        assert!(missing.starts_with("(not read:"), "{missing}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
