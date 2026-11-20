//! Agents never sit unseen on unfinished business, and dine never types
//! into an agent's conversation on its own. On watchdog passes:
//!
//! - a turn that ended on an API, tool or network error (the screen's
//!   end shows it, `dine_proto::turn_end`) is shown on the agent as cut
//!   short (`AgentInfo::cut_short`, with what "Ask it to continue" sends)
//!   and told to its owner;
//! - finished work on no remote (commits, worktrees, old uncommitted
//!   changes, `crate::leftover`) while no agent works is shown on the
//!   agents ("Ask it to push") and told to the owner once per new finding.
//!
//! Nothing reaches the agent until its owner sends it. Only where the owner
//! turned automatic nudges on for a workflow (`Schedule::auto_nudge`) does
//! dine still type them itself, through the inbox (`daemon::messages`).

use super::Daemon;
use crate::leftover::{
    AFTER_DEFAULT_MS, OWNER_AFTER_DEFAULT_MS, findings, owner_text, summary, told,
};
use crate::model::Leftover;
use crate::sandbox::As;
use dine_proto::turn_end::{self, ErrorKind};
use dine_proto::unpushed::Report;
use dine_proto::{AgentId, AgentStatus, WorkspaceId};
use std::sync::Arc;
use std::time::Duration;

/// Left-behind work is looked for every this many watchdog passes.
const EVERY_PASSES: u64 = 4;
/// Continues after errors in a row before the owner is needed.
const CONTINUE_MAX: usize = 3;
/// A streak of errors older than this is forgotten.
const CONTINUE_WINDOW_MS: u64 = 60 * 60_000;
/// The start of what a cut-short turn is told; the screen before its last
/// copy belongs to the turn before.
pub const CONTINUE: &str = "Continue from where you stopped";
/// The start of the note an agent gets once dine stops continuing it.
const GAVE_UP: &str = "Its turn ended on an error";

fn env_ms(var: &str) -> Option<u64> {
    std::env::var(var).ok().and_then(|v| v.parse().ok())
}

/// How long to wait before continuing, the `n`th time in a row (from 0).
fn backoff_ms(kind: ErrorKind, n: usize) -> u64 {
    if let Some(ms) = env_ms("DINE_TURN_ERROR_BACKOFF_MS") {
        return ms;
    }
    let steps: [u64; 3] = match kind {
        ErrorKind::RateLimit => [5 * 60_000, 15 * 60_000, 30 * 60_000],
        _ => [30_000, 2 * 60_000, 5 * 60_000],
    };
    steps[n.min(steps.len() - 1)]
}

/// What an agent whose turn an error cut short is asked, by its owner's
/// "Ask it to continue" (or by dine, under `auto_nudges`).
fn continue_text(line: &str) -> String {
    format!(
        "{CONTINUE}. Your last turn ended on an error, not because you were done: `{line}`. If you had in fact finished, say so and stop."
    )
}

/// The screen after dine last told the agent to continue.
fn since_continue(screen: &str) -> &str {
    match screen.rfind(CONTINUE) {
        Some(i) => &screen[i + CONTINUE.len()..],
        None => screen,
    }
}

impl Daemon {
    /// Whether dine may type into the agents of sandbox `id` on its own:
    /// only for the run of a workflow or schedule whose owner turned
    /// automatic nudges on. Never for an agent someone started by hand.
    pub(super) fn auto_nudges(&self, id: &WorkspaceId) -> bool {
        let Some((schedule, _)) = self.run_of(id) else {
            return false;
        };
        let g = self.schedules.lock().unwrap();
        let Some(s) = g.schedules.iter().find(|s| s.id == schedule && !s.deleted) else {
            return false;
        };
        // A schedule's own switch, or that of the workflow it runs.
        s.auto_nudge
            || s.target.agent_def.as_deref().is_some_and(|d| {
                g.agents
                    .iter()
                    .any(|a| a.id == d && !a.deleted && a.auto_nudge)
            })
    }

    /// `agent`'s turn was cut short (`why`) and it waits: shown on it as cut
    /// short, with `prompt` for its owner to send, and told to its owner.
    /// Typed into it (after `not_before`) only under `auto_nudges`.
    pub(super) fn offer_continue(
        self: &Arc<Self>,
        agent: &AgentId,
        why: &str,
        prompt: &str,
        not_before: Option<u64>,
    ) {
        if self.auto_nudges(&agent.workspace) {
            if let Err(e) = self.queue_message(agent, prompt, "dine", not_before) {
                tracing::warn!("{agent}: queueing its continue: {e:#}");
            }
            return;
        }
        let cut = dine_proto::CutShort {
            why: why.to_owned(),
            prompt: prompt.to_owned(),
            at_ms: super::now_ms(),
        };
        self.update(&agent.workspace, |w| {
            if let Some(a) = w.agents.iter_mut().find(|a| a.index == agent.index) {
                a.turns.cut_short = Some(cut.clone());
            }
        });
        tracing::info!(
            "{agent}: its turn was cut short ({why}); shown to its owner, nothing typed"
        );
        if let Some(w) = self.get(&agent.workspace) {
            self.agent_needs_you(
                &w,
                agent,
                &format!("Its last turn was cut short: {why}. It waits; ask it to continue from its terminal."),
                "cut-short",
            );
        }
    }

    pub(super) async fn watch_finish(self: &Arc<Self>, id: &WorkspaceId, pass: u64) {
        self.configs_once(id).await;
        self.check_first_run(id).await;
        self.check_turn_ends(id).await;
        let every = env_ms("DINE_UNPUSHED_EVERY").unwrap_or(EVERY_PASSES).max(1);
        if pass.is_multiple_of(every) {
            self.check_leftover(id).await;
        }
    }

    /// Once per dined run, a running sandbox's agent configs are written
    /// again: what a newer dine writes reaches sandboxes made before it,
    /// with no agent restarted (an agent's next start writes them too).
    async fn configs_once(self: &Arc<Self>, id: &WorkspaceId) {
        static DONE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let key = id.to_string();
        if DONE.lock().unwrap().contains(&key) {
            return;
        }
        let Some(w) = self.get(id) else { return };
        match self.write_agent_configs(&w).await {
            Ok(()) => DONE.lock().unwrap().push(key),
            Err(e) => tracing::warn!("{id}: writing its agents' configs again: {e:#}"),
        }
    }

    /// An agent on its program's first-run screen (trust, onboarding,
    /// terms) waits for nobody: dine should have answered it in the
    /// agent's config. Reported once per agent and screen, as a dine bug.
    async fn check_first_run(self: &Arc<Self>, id: &WorkspaceId) {
        static TOLD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let Some(w) = self.get(id) else { return };
        for a in &w.agents {
            if a.stopped
                || matches!(a.status, AgentStatus::Exited { .. })
                || crate::harness::preset(&a.harness).ok().flatten().is_none()
            {
                continue;
            }
            let agent = w.agent_id(a);
            let Some(screen) = self.terminal_text(&w, &agent).await else {
                continue;
            };
            let Some(what) = crate::first_run::waiting_on(&screen) else {
                continue;
            };
            let key = format!("{agent}/{what}");
            if TOLD.lock().unwrap().contains(&key) {
                continue;
            }
            TOLD.lock().unwrap().push(key);
            tracing::error!(
                "dine bug: {agent} ({}) waits on its first-run {what} screen; dine must answer it in the agent's config",
                a.harness.preset_id().unwrap_or("command")
            );
        }
    }

    /// Each agent whose turn ended since the last look: on an error, it is
    /// continued once the cause has had time to pass.
    async fn check_turn_ends(self: &Arc<Self>, id: &WorkspaceId) {
        let Some(w) = self.get(id) else { return };
        let now = super::now_ms();
        for a in &w.agents {
            let Some(since) = a.since else { continue };
            if a.stopped
                || !matches!(a.status, AgentStatus::Idle | AgentStatus::NeedsInput)
                || since <= a.turns.checked.unwrap_or(0)
                || now.saturating_sub(since) < 1_000
                || crate::harness::preset(&a.harness).ok().flatten().is_none()
            {
                continue;
            }
            let agent = w.agent_id(a);
            // Unread: looked at again on the next pass.
            let Some(screen) = self.terminal_text(&w, &agent).await else {
                continue;
            };
            let err = turn_end::error(since_continue(&screen));
            let waiting = a.inbox.iter().any(|m| m.delivered_ms.is_none());
            if !self.auto_nudges(id) {
                self.update(id, |w| {
                    if let Some(a) = w.agents.iter_mut().find(|b| b.index == agent.index) {
                        a.turns.checked = Some(since);
                    }
                });
                if let Some(e) = err.filter(|_| !waiting) {
                    self.offer_continue(
                        &agent,
                        &format!("it ended on an error: {}", e.line),
                        &continue_text(&e.line),
                        None,
                    );
                }
                continue;
            }
            let (mut wait, mut gave_up) = (None, false);
            self.update(id, |w| {
                let Some(a) = w.agents.iter_mut().find(|b| b.index == agent.index) else {
                    return;
                };
                a.turns.checked = Some(since);
                let Some(e) = &err else {
                    a.turns.continued.clear();
                    if a.note.as_deref().is_some_and(|n| n.starts_with(GAVE_UP)) {
                        a.note = None;
                    }
                    return;
                };
                // A message already waiting for it continues it.
                if waiting {
                    return;
                }
                a.turns
                    .continued
                    .retain(|t| now.saturating_sub(*t) < CONTINUE_WINDOW_MS);
                if a.turns.continued.len() >= CONTINUE_MAX {
                    gave_up = true;
                    a.note = Some(format!(
                        "{GAVE_UP} {CONTINUE_MAX} times in a row, so dine stopped telling it to continue: {}",
                        e.line
                    ));
                } else {
                    wait = Some(backoff_ms(e.kind, a.turns.continued.len()));
                    a.turns.continued.push(now);
                }
            });
            let Some(e) = err else { continue };
            if let Some(wait) = wait {
                let text = continue_text(&e.line);
                match self.queue_message(&agent, &text, "dine", Some(now + wait)) {
                    Ok(_) => tracing::info!(
                        "{agent}: its turn ended on an error ({:?}: {}); continuing it in {} s",
                        e.kind,
                        e.line,
                        wait / 1000
                    ),
                    Err(e) => tracing::warn!("{agent}: queueing its continue: {e:#}"),
                }
            }
            if gave_up {
                tracing::warn!("{agent}: its turn ended on an error {CONTINUE_MAX} times in a row");
                let why = format!(
                    "{GAVE_UP} {CONTINUE_MAX} times in a row, so dine stopped telling it to continue: {}. Fix the cause, then send it a message (dine send).",
                    e.line
                );
                if let Some(w) = self.get(id) {
                    self.agent_needs_you(&w, &agent, &why, "turn-error");
                }
            }
        }
    }

    /// Finished work on no remote, while no agent of the sandbox works.
    async fn check_leftover(self: &Arc<Self>, id: &WorkspaceId) {
        let Some(w) = self.get(id) else { return };
        let busy = |s: AgentStatus| matches!(s, AgentStatus::Working | AgentStatus::Starting);
        if w.agents.iter().any(|a| !a.stopped && busy(a.status)) {
            return;
        }
        // The agent that was last at work hears of it.
        let Some(a) = w
            .agents
            .iter()
            .filter(|a| {
                !a.stopped && matches!(a.status, AgentStatus::Idle | AgentStatus::NeedsInput)
            })
            .max_by_key(|a| a.since)
        else {
            return;
        };
        let agent = w.agent_id(a);
        let Ok(msb) = self.msb_for(&w) else { return };
        let out = msb
            .exec_limited(
                &id.sandbox_name(),
                As::Agent,
                &["dine-guest", "git", "unpushed", "/workspace"],
                Some(Duration::from_secs(20)),
            )
            .await;
        // From the guest: untrusted, and absent from an older dine-guest.
        let report: Report = match out.map(|o| serde_json::from_str(&o)) {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return tracing::warn!("{id}: reading its unpushed work: {e}"),
            Err(e) => return tracing::debug!("{id}: dine-guest git unpushed: {e:#}"),
        };
        let now = super::now_ms();
        let after = env_ms("DINE_UNPUSHED_AFTER_MS").unwrap_or(AFTER_DEFAULT_MS);
        let owner_after = env_ms("DINE_UNPUSHED_OWNER_MS").unwrap_or(OWNER_AFTER_DEFAULT_MS);
        let found = findings(&report, now, after);
        let prev = w.leftover.clone().unwrap_or_default();
        if found.is_empty() {
            if w.leftover.is_some() {
                tracing::info!("{id}: no finished work left on no remote");
                self.update(id, |w| w.leftover = None);
            }
            return;
        }
        let keys: Vec<String> = found.iter().map(|f| f.key.clone()).collect();
        let kept = |v: &[String]| -> Vec<String> {
            v.iter().filter(|k| keys.contains(k)).cloned().collect()
        };
        let tell = keys.iter().any(|k| !prev.told.contains(k));
        let auto = self.auto_nudges(id);
        // Without automatic nudges the owner hears of each new finding at
        // once, and the agent hears nothing.
        let owner_due = if !auto {
            keys.iter().any(|k| !prev.owner_told.contains(k))
        } else {
            !tell
                && prev
                    .told_ms
                    .is_some_and(|t| now.saturating_sub(t) >= owner_after)
                && keys.iter().any(|k| !prev.owner_told.contains(k))
        };
        let next = Leftover {
            summary: summary(&found),
            keys: keys.clone(),
            told: if tell { keys.clone() } else { kept(&prev.told) },
            told_ms: if tell { Some(now) } else { prev.told_ms },
            owner_told: if owner_due {
                keys.clone()
            } else {
                kept(&prev.owner_told)
            },
        };
        if w.leftover.as_ref() != Some(&next) {
            self.update(id, |w| w.leftover = Some(next.clone()));
        }
        let shown = next.summary.unwrap_or_default();
        if tell && auto {
            match self.queue_message(&agent, &told(&found), "dine", None) {
                Ok(_) => tracing::info!("{agent}: told of finished work on no remote: {shown}"),
                Err(e) => tracing::warn!("{agent}: telling it of finished work: {e:#}"),
            }
        }
        if owner_due {
            tracing::warn!("{agent}: finished work still on no remote; telling its owner: {shown}");
            if let Some(w) = self.get(id) {
                self.agent_needs_you(&w, &agent, &owner_text(&found, auto), "unpushed");
            }
        }
    }
}
