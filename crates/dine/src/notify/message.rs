//! Messages an agent sends its owner on purpose (`dine notify` in the
//! sandbox), and a workflow's answer when it reports when done. Unlike
//! what dine notices by itself, these are on for email and push by default.
//! The sandbox names no recipient: a message goes to the sandbox's owner.

use super::{Audience, Delivery, RateLimit, route};
use dine_proto::notify::{Channel, EventKind, Notify};
use dine_proto::profile::Role;
use dine_proto::schedule::RunStatus;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The longest message, in bytes: room for a digest, not for logs.
pub const MAX_TEXT: usize = 16 * 1024;
/// The longest title, in characters; it becomes an email subject.
pub const MAX_TITLE: usize = 120;
/// Messages one sandbox may send in an hour.
pub const PER_HOUR: usize = 10;

const CUT: &str = "\n\n… The rest is on the run's page.";

/// What a message may carry: text with its lines and tabs, nothing that
/// steers a terminal or a mail program.
fn printable(s: &str, keep_lines: bool) -> String {
    s.chars()
        .filter(|c| !c.is_control() || (keep_lines && (*c == '\n' || *c == '\t')))
        .collect()
}

/// A message as it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: Option<String>,
    pub text: String,
}

/// Which channels the agent asked for. Neither: every channel the owner's
/// settings allow. One or both: those and the bell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Asked {
    pub email: bool,
    pub push: bool,
}

impl Asked {
    fn keeps(self, c: Channel) -> bool {
        if !self.email && !self.push {
            return true;
        }
        match c {
            Channel::InApp => true,
            Channel::Email => self.email,
            Channel::Push => self.push,
        }
    }
}

/// Checks each message a sandbox sends, and how many it sent this hour.
pub struct Gate(RateLimit);

impl Default for Gate {
    fn default() -> Gate {
        Gate(RateLimit::new(PER_HOUR, Duration::from_secs(3600)))
    }
}

impl Gate {
    /// The message `sandbox` asked to send, cleaned, or why it may not.
    pub fn admit(
        &mut self,
        sandbox: &str,
        title: Option<&str>,
        text: &str,
        now: Instant,
    ) -> Result<Message, String> {
        if text.len() > MAX_TEXT {
            return Err(format!(
                "the message is {} bytes; it may be at most {MAX_TEXT} (16 KiB): send the gist and leave the rest in a file",
                text.len()
            ));
        }
        let text = printable(text, true).trim_end().to_owned();
        if text.trim().is_empty() {
            return Err("the message is empty".into());
        }
        let title = title
            .map(|t| printable(t, false).trim().to_owned())
            .filter(|t| !t.is_empty());
        if title
            .as_ref()
            .is_some_and(|t| t.chars().count() > MAX_TITLE)
        {
            return Err(format!("the title may be at most {MAX_TITLE} characters"));
        }
        if !self.0.allow(sandbox, now) {
            return Err(format!(
                "this sandbox already sent {PER_HOUR} messages within an hour, the most it may: send one summary when the work is done"
            ));
        }
        Ok(Message { title, text })
    }
}

/// Where a message from a sandbox owned by `owner` goes: that person (or,
/// for a sandbox started from a device, the owners) and nobody else, on the
/// channels asked for that their settings allow.
pub fn deliveries(
    owner: Option<&str>,
    asked: Asked,
    users: &BTreeMap<String, Role>,
    notify: &Notify,
) -> Vec<Delivery> {
    route(&Audience::of(owner), EventKind::Message, users, notify)
        .into_iter()
        .filter(|d| asked.keeps(d.channel))
        .collect()
}

/// A workflow run's answer as a message body: whole when it fits, else cut
/// at a character with a pointer to the run.
pub fn body_of_answer(answer: &str) -> String {
    let answer = printable(answer, true).trim().to_owned();
    if answer.len() <= MAX_TEXT {
        return answer;
    }
    let mut end = MAX_TEXT - CUT.len();
    while !answer.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{CUT}", &answer[..end])
}

/// What a finished scheduled or workflow run tells: its answer as a
/// message when its workflow reports when done, else a platform event.
pub fn run_result(status: RunStatus, notify_when_done: bool) -> Option<EventKind> {
    match status {
        RunStatus::Succeeded if notify_when_done => Some(EventKind::Message),
        RunStatus::Succeeded => Some(EventKind::RunFinished),
        RunStatus::Failed | RunStatus::TimedOut => Some(EventKind::RunFailed),
        _ => None,
    }
}

/// What happened to a message on each channel, one line each, for the
/// agent that sent it: each delivery's channel, state and tries so far;
/// `sends_here` when this machine sends the email itself; `asked`, the
/// channels the agent named.
pub fn report(
    deliveries: &[(Channel, &super::outbox::State, u32)],
    sends_here: bool,
    asked: Asked,
) -> Vec<String> {
    use super::outbox::State;
    Channel::ALL
        .into_iter()
        .map(|c| {
            let name = match c {
                Channel::Email => "email",
                Channel::InApp => "in app",
                Channel::Push => "push",
            };
            let what = match deliveries.iter().find(|(ch, ..)| *ch == c) {
                None if !asked.keeps(c) => "not asked for".into(),
                None if c == Channel::Email => {
                    "not sent: off in the owner's settings, or no mail server or address".into()
                }
                None => "not sent: off in the owner's settings".into(),
                Some((_, State::GaveUp { why, .. }, _)) => format!("not sent: {why}"),
                Some((_, State::Pending, 0)) if c == Channel::Email => {
                    "waiting: it joins the next digest, within a minute".into()
                }
                Some((_, State::Pending, 0)) => "waiting".into(),
                Some((_, State::Pending, _)) => "not sent yet: it is tried again soon".into(),
                Some((_, State::Sent { .. }, _)) => match c {
                    Channel::Email if sends_here => "sent".into(),
                    Channel::Email => "handed to the machine that sends email".into(),
                    Channel::InApp => "in the bell".into(),
                    Channel::Push => "sent to the browsers the owner subscribed".into(),
                },
            };
            format!("{name}: {what}")
        })
        .collect()
}
