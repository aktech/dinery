//! Phone calls an AI voice places for a sandbox's owner (`dine call`): to
//! book a table, ask opening hours, and the like. Nothing dials until the
//! owner approves the call in the app; the voice says it is an AI
//! assistant calling on the owner's behalf, never gives payment details,
//! and stops within the call's time limit. See docs/calls.md.

use crate::{AgentId, WorkspaceId};
use serde::{Deserialize, Serialize};

/// The longest goal, in characters.
pub const MAX_GOAL: usize = 2000;
/// The longest name of a business or a person, in characters.
pub const MAX_NAME: usize = 120;
/// No call lasts longer than this, whatever the settings say.
pub const HARD_MAX_MINUTES: u32 = 15;
/// A call waits this long for the owner's answer, then expires.
pub const APPROVAL_WAIT_MS: u64 = 30 * 60 * 1000;

/// What the agent asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// The number to call, E.164 (`+442079460123`).
    pub to: String,
    /// Who answers: "Dishoom Covent Garden".
    pub business: String,
    /// Who the call is for, as the voice names them: "Alice".
    pub on_behalf_of: String,
    /// What to achieve and within which limits, in plain words.
    pub goal: String,
    /// Where the agent found the number, shown to the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Where a call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting for the owner to approve or decline it.
    AwaitingApproval,
    Declined,
    /// Nobody answered the approval in time.
    Expired,
    /// Approved, being placed.
    Dialing,
    Ringing,
    InProgress,
    Ended,
    /// It could not be placed or broke off: `ended_reason` says why.
    Failed,
}

impl State {
    /// No more changes come.
    pub fn is_final(self) -> bool {
        matches!(
            self,
            State::Declined | State::Expired | State::Ended | State::Failed
        )
    }

    /// The provider has it.
    pub fn is_live(self) -> bool {
        matches!(self, State::Dialing | State::Ringing | State::InProgress)
    }

    pub fn word(self) -> &'static str {
        match self {
            State::AwaitingApproval => "awaiting approval",
            State::Declined => "declined",
            State::Expired => "expired",
            State::Dialing => "dialing",
            State::Ringing => "ringing",
            State::InProgress => "in progress",
            State::Ended => "ended",
            State::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    /// dine's AI voice.
    Assistant,
    /// Whoever answered.
    Callee,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub who: Speaker,
    pub text: String,
}

/// What came of the call, as the voice model reported it at the end.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The goal was reached (the table is booked).
    pub achieved: bool,
    /// One or two sentences: what was agreed, or why not.
    pub summary: String,
    /// A booking's date and time as the business confirmed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_time: Option<String>,
    /// A booking or confirmation reference, if one was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The business asked for card or payment details; none were given.
    #[serde(default)]
    pub payment_requested: bool,
    /// What the owner must do next, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<String>,
}

/// The owner's limits, set in the app. Every call is checked against them
/// before it dials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// The longest a call may last; the provider hangs up then.
    pub max_minutes: u32,
    /// Calls placed per day (UTC), counting failed ones.
    pub per_day: u32,
    /// What the day's calls may cost, in whole US dollars, as the provider
    /// reported it.
    pub daily_spend_usd: u32,
    /// Record calls. The voice says so first thing; off: nothing is recorded.
    pub record: bool,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            max_minutes: 5,
            per_day: 5,
            daily_spend_usd: 5,
            record: true,
        }
    }
}

impl Limits {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_minutes == 0 || self.max_minutes > HARD_MAX_MINUTES {
            return Err(format!("a call lasts 1 to {HARD_MAX_MINUTES} minutes"));
        }
        if self.per_day == 0 || self.per_day > 50 {
            return Err("calls per day must be 1 to 50".into());
        }
        if self.daily_spend_usd == 0 || self.daily_spend_usd > 100 {
            return Err("the daily spend limit must be $1 to $100".into());
        }
        Ok(())
    }
}

/// One call, as kept on the machine of the sandbox that asked for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    /// 16 lowercase hex characters.
    pub id: String,
    pub ask: Ask,
    pub state: State,
    pub created_ms: u64,
    pub workspace: WorkspaceId,
    pub agent: Option<AgentId>,
    pub agent_title: String,
    /// Whose it is: the sandbox's owner, who alone approves it. None: the
    /// fleet's owner.
    pub owner: Option<String>,
    /// The limits it was approved under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
    /// Who approved or declined it, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_ms: Option<u64>,
    /// The provider's id for the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transcript: Vec<Turn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// Why it ended, in the provider's words ("customer-ended-call").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// What the provider charged, in thousandths of a US dollar.
    pub cost_milli_usd: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
}

/// Whether `to` is a phone number dine dials: E.164, a `+`, a country
/// code that does not start with 0, and 8 to 15 digits in all. Premium
/// and short numbers are left to the owner, who sees the number.
pub fn valid_number(to: &str) -> bool {
    let Some(d) = to.strip_prefix('+') else {
        return false;
    };
    (8..=15).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()) && !d.starts_with('0')
}

/// `to` written the way people type it ("+44 20 7946 0123", "+1 (415)
/// 555-0100") as E.164; `None` when it is not one.
pub fn normalize_number(to: &str) -> Option<String> {
    let t = to.trim();
    let plus = t.starts_with('+');
    if !t
        .chars()
        .skip(usize::from(plus))
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')' | '.'))
    {
        return None;
    }
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    let n = format!("+{digits}");
    (plus && valid_number(&n)).then_some(n)
}

/// How calling is set up on a machine, as the app shows it. Never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The machine holds a provider key.
    pub connected: bool,
    /// The provider's numbers calls go out from, E.164.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<String>,
    pub limits: Limits,
    /// Whether the asker may change the key and the limits (the owner).
    pub editable: bool,
}
