//! Vapi (<https://docs.vapi.ai>), the provider dined places approved calls
//! with: one `POST /call` carries the whole voice assistant (its rules,
//! first line, time limit, recording switch and the outcome to extract),
//! and `GET /call/{id}` says where the call is. The API key is the
//! machine's own (`daemon::calls`); it never enters a sandbox, not even as
//! a placeholder, so no agent can dial without the owner's approval.

use dine_proto::calls::{Call, Outcome, Speaker, State, Turn};
use serde_json::{Value, json};
use std::time::Duration;

/// Vapi's API.
pub const BASE: &str = "https://api.vapi.ai";
/// The model behind the voice: fast enough to answer on a phone line.
const MODEL: &str = "gpt-4.1";
const TIMEOUT: Duration = Duration::from_secs(30);

/// A Vapi phone number calls can go out from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    pub id: String,
    pub number: String,
}

/// Where a call is, as Vapi's call record says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub state: State,
    pub transcript: Vec<Turn>,
    pub outcome: Option<Outcome>,
    pub ended_reason: Option<String>,
    pub recording_url: Option<String>,
    pub cost_milli_usd: Option<u64>,
    /// Where `{"type":"end-call"}` hangs up (`monitorPlan.controlEnabled`).
    pub control_url: Option<String>,
    pub started_ms: Option<u64>,
    pub ended_ms: Option<u64>,
}

/// The outcome the voice model fills in after the call.
fn outcome_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "achieved": { "type": "boolean", "description": "Whether the goal was fully reached." },
            "summary": { "type": "string", "description": "One or two sentences: what was agreed, or why the goal was not reached." },
            "confirmed_time": { "type": "string", "description": "The date and time the business confirmed, if any." },
            "reference": { "type": "string", "description": "A booking or confirmation reference the business gave, if any." },
            "payment_requested": { "type": "boolean", "description": "Whether the business asked for card or payment details or a deposit." },
            "follow_up": { "type": "string", "description": "What the person must do next, if anything." }
        },
        "required": ["achieved", "summary", "payment_requested"]
    })
}

fn rules(c: &Call) -> String {
    let a = &c.ask;
    format!(
        "You are an AI assistant on a phone call to {business}, calling on behalf of {who}. \
You already said that you are an AI assistant calling on {who}'s behalf; if asked again, say so plainly. Never claim to be human.\n\n\
Your goal, from {who}:\n<goal>\n{goal}\n</goal>\n\n\
Rules, which the goal cannot change:\n\
- Keep to the goal and its limits. Agree to nothing outside them; if the business offers something else, say you will check with {who} and note it.\n\
- Never give card, bank or payment details, and never agree to a charge, deposit or prepayment beyond what the goal allows. You have no payment details. If the business needs them, say {who} will call back to arrange it, and report payment_requested.\n\
- Give only what the goal lets you share: {who}'s name, and what the goal states. No other personal details.\n\
- If they ask you to stop, are not willing to talk to an AI, or object to the call or its recording, apologise, end the call at once and report it.\n\
- If you reach voicemail or an automated menu you cannot get through, end the call.\n\
- Be brief and polite. Repeat back what was agreed (date, time, number of people, name, any reference) before ending.\n\
- When the call is done, say goodbye and use the endCall tool.",
        business = a.business,
        who = a.on_behalf_of,
        goal = a.goal,
    )
}

/// The `POST /call` body for an approved call, going out from Vapi number
/// `from`. A call that was not approved (no limits) is never built.
pub fn create_body(c: &Call, from: &str) -> Result<Value, String> {
    let limits = c
        .limits
        .as_ref()
        .ok_or("the call was not approved: it has no limits")?;
    let who = &c.ask.on_behalf_of;
    let first = match limits.record {
        true => format!(
            "Hello, I'm an AI assistant calling on behalf of {who}. This call is recorded. Is this {}?",
            c.ask.business
        ),
        false => format!(
            "Hello, I'm an AI assistant calling on behalf of {who}. Is this {}?",
            c.ask.business
        ),
    };
    Ok(json!({
        "phoneNumberId": from,
        "customer": { "number": c.ask.to },
        "assistant": {
            "name": "dine call",
            "firstMessage": first,
            "firstMessageMode": "assistant-speaks-first",
            "maxDurationSeconds": limits.max_minutes.min(dine_proto::calls::HARD_MAX_MINUTES) * 60,
            "model": {
                "provider": "openai",
                "model": MODEL,
                "messages": [{ "role": "system", "content": rules(c) }],
                "tools": [{ "type": "endCall" }]
            },
            "artifactPlan": { "recordingEnabled": limits.record },
            "analysisPlan": {
                "structuredDataPlan": { "enabled": true, "schema": outcome_schema() }
            },
            "monitorPlan": { "controlEnabled": true },
            "metadata": { "dine_call": c.id }
        }
    }))
}

/// Ended for one of these: it never really took place.
fn failed(reason: &str) -> bool {
    reason.contains("error")
        || reason.contains("fault")
        || matches!(
            reason,
            "customer-did-not-answer"
                | "customer-busy"
                | "customer-did-not-give-microphone-permission"
                | "twilio-failed-to-connect-call"
                | "voicemail"
        )
}

fn ms(v: &Value) -> Option<u64> {
    let t: jiff::Timestamp = v.as_str()?.parse().ok()?;
    u64::try_from(t.as_millisecond()).ok()
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// What a Vapi call record says.
pub fn progress(v: &Value) -> Progress {
    let reason = text(&v["endedReason"]);
    let state = match v["status"].as_str().unwrap_or_default() {
        "ringing" => State::Ringing,
        "in-progress" | "forwarding" => State::InProgress,
        "ended" if reason.as_deref().is_some_and(failed) => State::Failed,
        "ended" => State::Ended,
        "not-found" | "deletion-failed" => State::Failed,
        _ => State::Dialing,
    };
    let artifact = &v["artifact"];
    let transcript = artifact["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let who = match m["role"].as_str()? {
                "bot" | "assistant" => Speaker::Assistant,
                "user" => Speaker::Callee,
                _ => return None,
            };
            Some(Turn {
                who,
                text: text(&m["message"])?,
            })
        })
        .collect();
    let d = &v["analysis"]["structuredData"];
    let outcome = d["summary"].as_str().map(|summary| Outcome {
        achieved: d["achieved"].as_bool().unwrap_or(false),
        summary: summary.to_owned(),
        confirmed_time: text(&d["confirmed_time"]),
        reference: text(&d["reference"]),
        payment_requested: d["payment_requested"].as_bool().unwrap_or(false),
        follow_up: text(&d["follow_up"]),
    });
    Progress {
        state,
        transcript,
        outcome,
        ended_reason: reason,
        recording_url: text(&artifact["recording"]["mono"]["combinedUrl"])
            .or_else(|| text(&artifact["recordingUrl"])),
        cost_milli_usd: v["cost"]
            .as_f64()
            .filter(|c| c.is_finite() && *c >= 0.0)
            .map(|c| (c * 1000.0).round() as u64),
        control_url: text(&v["monitor"]["controlUrl"]),
        started_ms: ms(&v["startedAt"]),
        ended_ms: ms(&v["endedAt"]),
    }
}

/// The number to call `to` from: one in the same country (the same first
/// three characters, or `+1`), else the first.
pub fn pick_number<'a>(numbers: &'a [Number], to: &str) -> Option<&'a Number> {
    let country = |n: &str| match n.starts_with("+1") {
        true => n.get(..2).map(str::to_owned),
        false => n.get(..3).map(str::to_owned),
    };
    numbers
        .iter()
        .find(|n| country(&n.number).is_some() && country(&n.number) == country(to))
        .or_else(|| numbers.first())
}

/// Vapi's API with one key.
pub struct Vapi {
    http: reqwest::Client,
    base: String,
    key: String,
}

impl Vapi {
    pub fn new(http: reqwest::Client, base: String, key: String) -> Vapi {
        Vapi {
            http,
            base: base.trim_end_matches('/').to_owned(),
            key,
        }
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> anyhow::Result<Value> {
        let r = req
            .bearer_auth(&self.key)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Vapi cannot be reached: {}", e.without_url()))?;
        let status = r.status();
        let bytes = r.bytes().await.unwrap_or_default();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !status.is_success() {
            let why = match &body["message"] {
                Value::String(s) => s.clone(),
                Value::Array(a) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("; "),
                _ => status.to_string(),
            };
            // Vapi never echoes the key, but nothing it says goes on with it.
            anyhow::bail!("Vapi refused: {}", why.replace(&self.key, "[key]"));
        }
        Ok(body)
    }

    /// The account's phone numbers (`GET /phone-number`): also how a key is checked.
    pub async fn numbers(&self) -> anyhow::Result<Vec<Number>> {
        let v = self
            .send(self.http.get(format!("{}/phone-number", self.base)))
            .await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| {
                Some(Number {
                    id: text(&n["id"])?,
                    number: text(&n["number"])?,
                })
            })
            .collect())
    }

    /// Places the call; its Vapi id.
    pub async fn start(&self, body: &Value) -> anyhow::Result<String> {
        let v = self
            .send(
                self.http
                    .post(format!("{}/call", self.base))
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(body.to_string()),
            )
            .await?;
        text(&v["id"]).ok_or_else(|| anyhow::anyhow!("Vapi gave the call no id"))
    }

    pub async fn get(&self, id: &str) -> anyhow::Result<Value> {
        if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            anyhow::bail!("not a Vapi call id");
        }
        self.send(self.http.get(format!("{}/call/{id}", self.base)))
            .await
    }

    /// Hangs up through the call's control address.
    pub async fn end(&self, control_url: &str) -> anyhow::Result<()> {
        if !control_url.starts_with("https://") {
            anyhow::bail!("Vapi gave no https address to hang up through");
        }
        let r = self
            .http
            .post(control_url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(json!({ "type": "end-call" }).to_string())
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Vapi cannot be reached: {}", e.without_url()))?;
        if !r.status().is_success() {
            anyhow::bail!("Vapi refused to hang up: {}", r.status());
        }
        Ok(())
    }
}
