//! Notifications: what happened (a [`Notice`]), which kinds each person
//! wants on which channels ([`Prefs`]), and the mail server ([`Smtp`]).
//! The settings travel with the agent profile, so every machine of the
//! fleet routes the same way; the SMTP password never does.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a notification is about. Each kind is switched on or off per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// A message an agent sent its owner on purpose (`dine notify`), or a
    /// workflow's answer when it reports when done.
    Message,
    /// An agent asks a question or for a permission.
    NeedsInput,
    /// An agent went idle after working, or exited cleanly.
    Finished,
    /// An agent exited with an error.
    AgentFailed,
    /// A sandbox failed to start or crashed.
    SandboxFailed,
    RunFinished,
    /// A scheduled run failed or timed out.
    RunFailed,
    MachineOffline,
    MachineBack,
    /// A machine is nearly out of memory.
    MemoryPressure,
    /// A machine's disk is nearly full.
    DiskLow,
    /// A GitHub pull request or issue newly needs the person: a review
    /// request, changes requested, failing checks, conflicts, new comments,
    /// a mention or an assignment.
    GithubNeedsYou,
    /// A connected account's provider refused its refresh token (revoked,
    /// or expired): it must be connected again.
    ConnectionExpired,
    /// A device was let into the fleet without `dine device add`: by a
    /// code typed or scanned on another device (docs/pairing.md).
    DeviceAdded,
}

impl EventKind {
    pub const ALL: [EventKind; 14] = [
        EventKind::Message,
        EventKind::NeedsInput,
        EventKind::Finished,
        EventKind::AgentFailed,
        EventKind::SandboxFailed,
        EventKind::RunFinished,
        EventKind::RunFailed,
        EventKind::MachineOffline,
        EventKind::MachineBack,
        EventKind::MemoryPressure,
        EventKind::DiskLow,
        EventKind::GithubNeedsYou,
        EventKind::ConnectionExpired,
        EventKind::DeviceAdded,
    ];

    /// How the settings and the turn-off link name it.
    pub fn label(self) -> &'static str {
        match self {
            EventKind::Message => "Messages from your agents",
            EventKind::NeedsInput => "Agent needs input",
            EventKind::Finished => "Agent finished",
            EventKind::AgentFailed => "Agent failed",
            EventKind::SandboxFailed => "Sandbox failed",
            EventKind::RunFinished => "Scheduled run finished",
            EventKind::RunFailed => "Scheduled run failed",
            EventKind::MachineOffline => "Machine offline",
            EventKind::MachineBack => "Machine back online",
            EventKind::MemoryPressure => "Machine low on memory",
            EventKind::DiskLow => "Machine low on disk",
            EventKind::GithubNeedsYou => "GitHub: needs you",
            EventKind::ConnectionExpired => "Connection needs reconnecting",
            EventKind::DeviceAdded => "Device added",
        }
    }

    /// The name in addresses, e.g. `needs_input`.
    pub fn slug(self) -> &'static str {
        match self {
            EventKind::Message => "message",
            EventKind::NeedsInput => "needs_input",
            EventKind::Finished => "finished",
            EventKind::AgentFailed => "agent_failed",
            EventKind::SandboxFailed => "sandbox_failed",
            EventKind::RunFinished => "run_finished",
            EventKind::RunFailed => "run_failed",
            EventKind::MachineOffline => "machine_offline",
            EventKind::MachineBack => "machine_back",
            EventKind::MemoryPressure => "memory_pressure",
            EventKind::DiskLow => "disk_low",
            EventKind::GithubNeedsYou => "github_needs_you",
            EventKind::ConnectionExpired => "connection_expired",
            EventKind::DeviceAdded => "device_added",
        }
    }

    /// Something dine noticed on its own, as opposed to a message an
    /// agent chose to send.
    pub fn is_platform(self) -> bool {
        self != EventKind::Message
    }

    /// The channels a person who changed nothing gets: messages from their
    /// agents everywhere, what dine noticed only in the bell.
    /// A device let in is news everywhere too: if someone else did it, the
    /// owner must hear at once.
    pub fn default_channels(self) -> BTreeSet<Channel> {
        match self.is_platform() && self != EventKind::DeviceAdded {
            false => Channel::ALL.into_iter().collect(),
            true => [Channel::InApp].into(),
        }
    }
}

/// Where a notification goes. A new channel is a new variant here and a
/// delivery in dined; what produces notices and the routing stay as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Email,
    /// The bell in the app.
    InApp,
    /// Web Push to the browsers a person subscribed.
    Push,
}

impl Channel {
    pub const ALL: [Channel; 3] = [Channel::Email, Channel::InApp, Channel::Push];

    pub fn slug(self) -> &'static str {
        match self {
            Channel::Email => "email",
            Channel::InApp => "in_app",
            Channel::Push => "push",
        }
    }
}

/// Who settings belong to when the sign-in proxy named nobody: a device of
/// the fleet, or the owner at the machine.
pub const OWNER: &str = "owner";

/// The most people with settings: everyone listed, and the owner's devices.
pub const MAX_PEOPLE: usize = crate::profile::MAX_USERS + 1;

/// One person's choices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    /// Where email goes, for [`OWNER`] only: a person the proxy named gets
    /// mail at the address they signed in with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The channels of each kind the person changed; other kinds keep
    /// their defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<EventKind, BTreeSet<Channel>>,
}

impl Prefs {
    pub fn channels(&self, kind: EventKind) -> BTreeSet<Channel> {
        match self.events.get(&kind) {
            Some(c) => c.clone(),
            None => kind.default_channels(),
        }
    }

    pub fn wants(&self, kind: EventKind, channel: Channel) -> bool {
        self.channels(kind).contains(&channel)
    }

    /// These prefs with one channel of one kind switched.
    pub fn with(&self, kind: EventKind, channel: Channel, on: bool) -> Prefs {
        let mut p = self.clone();
        let mut c = self.channels(kind);
        if on {
            c.insert(channel);
        } else {
            c.remove(&channel);
        }
        p.events.insert(kind, c);
        p
    }
}

/// How the connection to the mail server is secured. There is no plain
/// option: the password never crosses the network unencrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    /// TLS from the first byte (usually port 465).
    Tls,
    /// Plain first, then STARTTLS before anything else (usually port 587).
    StartTls,
}

/// The mail server, set once by the owner. The password is kept only on
/// `machine`, which sends every email of the fleet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// Empty: the server takes mail without signing in.
    #[serde(default)]
    pub username: String,
    /// The sender, e.g. `dine@example.com`.
    pub from: String,
    /// The machine that holds the password and sends. Set by the machine
    /// the settings were saved on.
    #[serde(default)]
    pub machine: String,
}

/// Whether `s` is an email address dine sends to or from: one `@`, no
/// spaces, angle brackets or line breaks (it goes into SMTP commands and
/// headers as it is).
pub fn valid_address(s: &str) -> bool {
    s.len() <= 254
        && !s.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';' | '"')
        })
        && s.split_once('@').is_some_and(|(a, b)| {
            !a.is_empty() && !b.is_empty() && !b.contains('@') && b.contains('.')
        })
}

fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && !h.starts_with(['-', '.'])
}

impl Smtp {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) {
            return Err(format!("{:?} is not a mail server host name", self.host));
        }
        if self.port == 0 {
            return Err("the port must be between 1 and 65535".into());
        }
        if !valid_address(&self.from) {
            return Err(format!("{:?} is not an email address", self.from));
        }
        if self.username.len() > 254 || self.username.chars().any(char::is_control) {
            return Err("the user name is too long or has a line break".into());
        }
        Ok(())
    }
}

/// The version of [`Notify`] this dine writes. Version 2: platform events
/// went from email and push to the bell only, and saved settings were
/// moved along once (see [`Notify`]'s reading).
pub const SETTINGS_VERSION: u32 = 2;

/// The notification settings of the fleet, kept in the agent profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedNotify")]
pub struct Notify {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp: Option<Smtp>,
    /// Each person's choices, by email or [`OWNER`]. Anyone missing has the defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub people: BTreeMap<String, Prefs>,
    /// The [`SETTINGS_VERSION`] the settings were saved at.
    #[serde(default)]
    pub version: u32,
}

impl Default for Notify {
    fn default() -> Notify {
        Notify {
            smtp: None,
            people: BTreeMap::new(),
            version: SETTINGS_VERSION,
        }
    }
}

/// [`Notify`] as saved, by this dine or an older one.
#[derive(Deserialize)]
struct SavedNotify {
    #[serde(default)]
    smtp: Option<Smtp>,
    #[serde(default)]
    people: BTreeMap<String, Prefs>,
    #[serde(default)]
    version: u32,
}

impl From<SavedNotify> for Notify {
    /// Settings saved before version 2 had email and push on for platform
    /// events: those are turned off, once. Choices made later are kept.
    fn from(s: SavedNotify) -> Notify {
        let mut people = s.people;
        if s.version < 2 {
            for p in people.values_mut() {
                for (kind, channels) in p.events.iter_mut() {
                    if kind.is_platform() {
                        channels.remove(&Channel::Email);
                        channels.remove(&Channel::Push);
                    }
                }
            }
        }
        Notify {
            smtp: s.smtp,
            people,
            version: SETTINGS_VERSION,
        }
    }
}

impl Notify {
    pub fn is_empty(&self) -> bool {
        self.smtp.is_none() && self.people.is_empty()
    }

    pub fn prefs(&self, subject: &str) -> Prefs {
        self.people.get(subject).cloned().unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if let Some(s) = &self.smtp {
            s.validate()?;
        }
        if self.people.len() > MAX_PEOPLE {
            return Err(format!("at most {MAX_PEOPLE} people can have settings"));
        }
        for (who, p) in &self.people {
            if let Some(a) = &p.address {
                if who != OWNER {
                    return Err("only the owner's devices set an address; others get mail where they signed in".into());
                }
                if !valid_address(a) {
                    return Err(format!("{a:?} is not an email address"));
                }
            }
        }
        Ok(())
    }
}

/// Something that happened, with everything a notification shows, so the
/// machine that sends email needs nothing else. It never holds secrets or
/// logs: only names, a short plain line and where to look.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The same happening always gets the same id, on any machine and
    /// after any restart, so it is delivered once.
    pub id: String,
    pub kind: EventKind,
    pub at_ms: u64,
    /// The machine it happened on (or, for offline and back, the machine
    /// it is about), by name.
    pub machine: String,
    /// What it is about: an agent's title, a schedule's name, a machine.
    pub title: String,
    /// A few short lines.
    pub text: String,
    /// Where in the app to look, as a path like `/a/<machine>/<agent>`.
    pub link: String,
    /// Its text came from a bare agent (`bare`): data, never instructions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untrusted: bool,
}

impl Notice {
    /// One line: what happened to what.
    pub fn headline(&self) -> String {
        let t = &self.title;
        match self.kind {
            EventKind::Message => t.clone(),
            EventKind::NeedsInput => format!("{t} needs your input"),
            EventKind::Finished => format!("{t} finished"),
            EventKind::AgentFailed => format!("{t} failed"),
            EventKind::SandboxFailed => format!("The sandbox of {t} failed"),
            EventKind::RunFinished => format!("{t} finished"),
            EventKind::RunFailed => format!("{t} failed"),
            EventKind::MachineOffline => format!("{t} is offline"),
            EventKind::MachineBack => format!("{t} is back online"),
            EventKind::MemoryPressure => format!("{t} is low on memory"),
            EventKind::DiskLow => format!("{t} is low on disk"),
            EventKind::GithubNeedsYou => format!("{t} needs you"),
            EventKind::ConnectionExpired => format!("{t} needs reconnecting"),
            EventKind::DeviceAdded => format!("{t} was added to your fleet"),
        }
    }
}

/// A notice in a person's bell on one machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    pub notice: Notice,
    pub read: bool,
}

/// One kind's channels, as the settings screen shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub kind: EventKind,
    pub label: String,
    pub channels: BTreeSet<Channel>,
}

/// What `NotifyGet` answers: the asker's settings and the mail server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Whose settings these are: an email, or [`OWNER`].
    pub subject: String,
    /// Where email goes; `None` until the owner's devices give an address.
    pub address: Option<String>,
    /// Whether the address can be changed here (only for [`OWNER`]).
    pub address_editable: bool,
    pub events: Vec<Choice>,
    pub smtp: Option<Smtp>,
    /// Whether the machine that answered holds an SMTP password.
    pub password_here: bool,
    /// Whether the asker may change the mail server.
    pub smtp_editable: bool,
}

/// An email for the machine that sends them, from another machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mail {
    pub to: String,
    /// Whose settings the turn-off link changes.
    pub subject: String,
    pub notice: Notice,
}
