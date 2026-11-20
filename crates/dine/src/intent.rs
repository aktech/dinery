//! The command bar's model call (`Request::Propose`): one sentence in, one
//! proposed action out, shaped by `dine_proto::INTENT_SCHEMA`. It uses a
//! model the machine already has: Pi's default model when that is one of
//! the machine's own OpenAI-compatible providers, else a stored Claude
//! credential. The model only proposes; the app checks every name it gives
//! and starts nothing until the person confirms.

use crate::vault::Credential;
use dine_proto::{MachineSettings, ProposeCatalog, ProposeStep};
use serde_json::{Value, json};
use std::time::Duration;

/// The Claude model a stored Claude credential asks.
pub const CLAUDE_MODEL: &str = "claude-opus-5-5";
const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";
/// Room for a task written out in full (steps, names, links), shorter
/// than a runaway paste.
const MAX_TEXT: usize = 8000;
const MAX_CATALOG: usize = 64 * 1024;

/// Where the sentence goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// An OpenAI-compatible chat completions endpoint from Pi's models.json.
    OpenAi {
        url: String,
        /// `provider/model`, as Pi names it.
        name: String,
        model: String,
        key: Option<String>,
    },
    /// The Messages API with a stored Claude credential.
    Anthropic { key: String, oauth: bool },
}

impl Backend {
    /// The model it asks, `provider/model`.
    pub fn name(&self) -> String {
        match self {
            Backend::OpenAi { name, .. } => name.clone(),
            Backend::Anthropic { .. } => format!("anthropic/{CLAUDE_MODEL}"),
        }
    }
}

/// The model to ask: Pi's default model when its provider is one of the
/// machine's own (in models.json, with a `baseUrl`), else the first Claude
/// credential in `creds` (a `claude setup-token` before an API key). None
/// when the machine has neither.
pub fn backend(settings: &MachineSettings, creds: &[Credential]) -> Option<Backend> {
    if let Some(b) = pi_backend(settings) {
        return Some(b);
    }
    let find = |env: &str| creds.iter().find(|c| c.env == env && !c.value.is_empty());
    if let Some(c) = find("CLAUDE_CODE_OAUTH_TOKEN") {
        return Some(Backend::Anthropic {
            key: c.value.clone(),
            oauth: true,
        });
    }
    find("ANTHROPIC_API_KEY").map(|c| Backend::Anthropic {
        key: c.value.clone(),
        oauth: false,
    })
}

fn pi_backend(s: &MachineSettings) -> Option<Backend> {
    let name = s.pi_default_model.as_deref()?;
    let (provider, model) = name.split_once('/')?;
    let v: Value = serde_json::from_str(s.pi_models.as_deref()?).ok()?;
    let p = v.get("providers")?.get(provider)?;
    let base = p.get("baseUrl")?.as_str()?.trim_end_matches('/');
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        return None;
    }
    let key = p
        .get("apiKey")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("none"))
        .map(str::to_owned);
    Some(Backend::OpenAi {
        url: format!("{base}/chat/completions"),
        name: name.to_owned(),
        model: model.to_owned(),
        key,
    })
}

/// Each kind of action the schema allows, as the model is told it.
const KINDS: &[(&str, &str)] = &[
    (
        "start_agent",
        "start a new agent in a new sandbox, with the task as prompt (\"start an agent to ...\", \
         \"triage my inbox\", \"fix the tests in a repo\"), also when it limits what the agent \
         may reach",
    ),
    (
        "start_workflow",
        "start one of the workflows listed below, by its id in workflow, only when the sentence \
         names that workflow",
    ),
    (
        "create_workflow",
        "save a new workflow: a named agent setup (agent, prompt, repositories, credentials, \
         network) to start again later (\"create a workflow that ...\", \"make a workflow ...\"); \
         when the sentence also says a time (\"every morning\"), put it in when",
    ),
    (
        "open_page",
        "open one of the pages listed below, by its id in page",
    ),
    (
        "create_schedule",
        "run a task at a time or on a repeat (\"every morning\", \"at 9\") without saving a \
         workflow; the time goes in when",
    ),
    ("none", "the text is not an instruction dine can carry out"),
];

/// The answer's shape in words: an OpenAI-compatible server enforces the
/// schema as a grammar without showing it to the model, so the model is
/// told every kind and field here.
fn answer_shape() -> String {
    let schema: Value =
        serde_json::from_str(dine_proto::INTENT_SCHEMA).expect("intent-schema.json is JSON");
    let kinds: Vec<String> = KINDS
        .iter()
        .map(|(k, what)| format!("- {k}: {what}"))
        .collect();
    let fields: Vec<String> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|f| {
            let what = schema["properties"][f]["description"]
                .as_str()
                .unwrap_or("");
            format!("- \"{f}\": {what}")
        })
        .collect();
    format!(
        "Answer with one JSON object and nothing else. Its \"kind\" is one of:\n{}\n\n\
         Its fields, every one present:\n{}",
        kinds.join("\n"),
        fields.join("\n")
    )
}

/// What the model is told: what dine can do, and the only names it may use.
pub fn system_prompt(c: &ProposeCatalog) -> String {
    let list = |l: &[String]| {
        if l.is_empty() {
            "(none)".to_owned()
        } else {
            l.join("\n- ")
        }
    };
    format!(
        "You turn one sentence typed into dine's command bar into one action. dine runs coding \
         and other agents in sandboxes on the person's machines. You only propose; the person \
         reviews the proposal in a form and starts it themselves.\n\n\
         Rules:\n\
         - Use only the names listed below, copied exactly (the part before the colon). Never \
         invent a repository, credential, machine, workflow, connector or page.\n\
         - Leave a field null (or an empty list, or network kind unspecified) when the sentence \
         does not say it. Do not guess defaults.\n\
         - \"Only Google services\" or \"only Google\" means network kind connector with the \
         Google connector, and credentials limited to the matching Google accounts. When more \
         than one account fits and the sentence does not say which, give an empty list.\n\
         - A credential's tags follow \"tags:\" in its line. \"My work credentials\" (or any \
         other tag) means exactly the credentials tagged with it.\n\
         - prompt is the whole task in the person's own words, without the settings. Keep \
         every detail, step, name and URL of the task in it, however long; never summarise, \
         shorten or reword it.\n\
         - kind none only when the text is not an instruction dine can carry out.\n\n\
         {}\n\n\
         Machines:\n- {}\n\nRepositories:\n- {}\n\nAgents:\n- {}\n\nCredentials:\n- {}\n\n\
         Connectors:\n- {}\n\nWorkflows:\n- {}\n\nPages:\n- {}\n\nChrome profiles:\n- {}",
        answer_shape(),
        list(&c.machines),
        list(&c.repos),
        list(&c.agents),
        list(&c.credentials),
        list(&c.connectors),
        list(&c.workflows),
        list(&c.pages),
        list(&c.browser_profiles),
    )
}

/// The sentence and catalog, refused in plain words when too big to send.
pub fn check(text: &str, c: &ProposeCatalog) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("type what you want done".into());
    }
    if text.len() > MAX_TEXT {
        return Err(format!("keep it under {MAX_TEXT} characters"));
    }
    if serde_json::to_vec(c).map_or(true, |v| v.len() > MAX_CATALOG) {
        return Err("too many names to send to the model".into());
    }
    Ok(())
}

/// The HTTP request for `b`: url, headers and JSON body.
pub fn request(
    b: &Backend,
    text: &str,
    c: &ProposeCatalog,
) -> (String, Vec<(&'static str, String)>, Value) {
    let schema: Value =
        serde_json::from_str(dine_proto::INTENT_SCHEMA).expect("intent-schema.json is JSON");
    let system = system_prompt(c);
    match b {
        Backend::OpenAi {
            url, model, key, ..
        } => {
            let mut h = vec![("content-type", "application/json".to_owned())];
            if let Some(k) = key {
                h.push(("authorization", format!("Bearer {k}")));
            }
            let body = json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": text},
                ],
                "response_format": {
                    "type": "json_schema",
                    "json_schema": {"name": "dine_action", "strict": true, "schema": schema},
                },
            });
            (url.clone(), h, body)
        }
        Backend::Anthropic { key, oauth } => {
            let mut h = vec![
                ("content-type", "application/json".to_owned()),
                ("anthropic-version", "2023-06-01".to_owned()),
            ];
            if *oauth {
                h.push(("authorization", format!("Bearer {key}")));
                h.push(("anthropic-beta", "oauth-2025-04-20".to_owned()));
            } else {
                h.push(("x-api-key", key.clone()));
            }
            let body = json!({
                "model": CLAUDE_MODEL,
                "max_tokens": 4096,
                "system": system,
                "messages": [{"role": "user", "content": text}],
                "output_config": {
                    "effort": "low",
                    "format": {"type": "json_schema", "schema": schema},
                },
            });
            (ANTHROPIC_URL.to_owned(), h, body)
        }
    }
}

/// The action in the model's reply, or why there is none, in plain words.
pub fn parse(b: &Backend, reply: &Value) -> Result<Value, String> {
    let text = match b {
        Backend::OpenAi { .. } => {
            let m = &reply["choices"][0]["message"];
            if let Some(r) = m["refusal"].as_str() {
                return Err(format!("the model declined: {r}"));
            }
            m["content"].as_str().map(str::to_owned)
        }
        Backend::Anthropic { .. } => {
            if reply["stop_reason"] == "refusal" {
                return Err("the model declined".into());
            }
            reply["content"]
                .as_array()
                .and_then(|c| c.iter().find(|b| b["type"] == "text"))
                .and_then(|b| b["text"].as_str())
                .map(str::to_owned)
        }
    };
    action(text)
}

/// The action in the model's answer text.
fn action(text: Option<String>) -> Result<Value, String> {
    let text = text.ok_or("the model gave no answer")?;
    let v: Value = serde_json::from_str(text.trim())
        .map_err(|_| "the model's answer is not JSON".to_owned())?;
    if !v.is_object() || !v["kind"].is_string() {
        return Err("the model's answer is not an action".into());
    }
    Ok(v)
}

/// The top-level fields of a JSON object whose text so far is `prefix`,
/// each once its value is complete, in the order written.
pub fn fields(prefix: &str) -> Vec<(String, Value)> {
    let b = prefix.as_bytes();
    let ws = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut i = ws(0);
    if b.get(i) != Some(&b'{') {
        return out;
    }
    i += 1;
    loop {
        i = ws(i);
        if b.get(i) == Some(&b',') {
            i = ws(i + 1);
        }
        let Some(key_end) = string_end(b, i) else {
            return out;
        };
        let Ok(key) = serde_json::from_str::<String>(&prefix[i..key_end]) else {
            return out;
        };
        i = ws(key_end);
        if b.get(i) != Some(&b':') {
            return out;
        }
        let start = ws(i + 1);
        let Some(end) = value_end(b, start) else {
            return out;
        };
        let Ok(v) = serde_json::from_str::<Value>(&prefix[start..end]) else {
            return out;
        };
        out.push((key, v));
        i = end;
    }
}

/// Just past the string starting at `b[i]`, when it is closed.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

/// Just past the JSON value starting at `b[i]`, when nothing written
/// after it could still change it.
fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => string_end(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = string_end(b, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        // A number or word ends only where something else begins.
        _ => {
            let n = b[i..]
                .iter()
                .position(|c| matches!(c, b',' | b'}' | b']') || c.is_ascii_whitespace())?;
            Some(i + n)
        }
    }
}

/// A streamed reply (server-sent events) read so far: the answer's text,
/// and the steps already given for it.
#[derive(Default)]
pub struct Streamed {
    /// Bytes of an event not yet ended by a blank line.
    pending: Vec<u8>,
    text: String,
    answering: bool,
    fields: usize,
    refusal: Option<String>,
    /// The end event came: nothing after it counts.
    done: bool,
}

impl Streamed {
    /// Reads `bytes` of the reply, giving each new step to `step`. An error
    /// event, or a refusal, is the error.
    pub fn push(
        &mut self,
        b: &Backend,
        bytes: &[u8],
        step: &mut impl FnMut(ProposeStep),
    ) -> Result<(), String> {
        self.pending.extend_from_slice(bytes);
        while let Some((end, len)) = event_end(&self.pending) {
            let event: Vec<u8> = self.pending.drain(..end + len).collect();
            let data = sse_data(&String::from_utf8_lossy(&event[..end]));
            if let Some(d) = data {
                self.event(b, &d, step)?;
            }
        }
        Ok(())
    }

    fn event(
        &mut self,
        b: &Backend,
        data: &str,
        step: &mut impl FnMut(ProposeStep),
    ) -> Result<(), String> {
        let v: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        if data == "[DONE]" || v["type"] == "message_stop" {
            self.done = true;
            return Ok(());
        }
        if let Some(m) = v["error"]["message"].as_str() {
            return Err(format!("the model failed: {m}"));
        }
        let (output, text) = match b {
            Backend::OpenAi { .. } => {
                let d = &v["choices"][0]["delta"];
                if let Some(r) = d["refusal"].as_str() {
                    self.refusal.get_or_insert_default().push_str(r);
                }
                let thinking = d["reasoning_content"]
                    .as_str()
                    .is_some_and(|t| !t.is_empty());
                let text = d["content"].as_str().unwrap_or("");
                (thinking || !text.is_empty(), text)
            }
            Backend::Anthropic { .. } => {
                if v["delta"]["stop_reason"] == "refusal" {
                    return Err("the model declined".into());
                }
                let d = &v["delta"];
                let text = match d["type"].as_str() {
                    Some("text_delta") => d["text"].as_str().unwrap_or(""),
                    _ => "",
                };
                (v["type"] == "content_block_delta", text)
            }
        };
        if output && !self.answering {
            self.answering = true;
            step(ProposeStep::Answering);
        }
        if !text.is_empty() {
            self.text.push_str(text);
            let done = fields(&self.text);
            for (name, value) in done.into_iter().skip(self.fields) {
                self.fields += 1;
                step(ProposeStep::Field { name, value });
            }
        }
        Ok(())
    }

    /// The action, once the reply has ended, by `parse`'s rules.
    pub fn finish(self) -> Result<Value, String> {
        if let Some(r) = self.refusal {
            return Err(format!("the model declined: {r}"));
        }
        action((!self.text.is_empty()).then_some(self.text))
    }
}

/// Where the first event in `b` ends, and the length of the blank line that
/// ends it.
fn event_end(b: &[u8]) -> Option<(usize, usize)> {
    (0..b.len()).find_map(|i| {
        let rest = &b[i..];
        if rest.starts_with(b"\r\n\r\n") {
            Some((i, 4))
        } else if rest.starts_with(b"\n\n") || rest.starts_with(b"\r\r") {
            Some((i, 2))
        } else {
            None
        }
    })
}

/// The data of one event, its `data:` lines joined.
fn sse_data(event: &str) -> Option<String> {
    let lines: Vec<&str> = event
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .map(|d| d.strip_prefix(' ').unwrap_or(d))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// How long the model may take: to start answering (its first output),
/// between two pieces of its answer, and in all.
#[derive(Debug, Clone)]
pub struct Limits {
    pub first: Duration,
    pub idle: Duration,
    pub total: Duration,
}

/// The limits a machine's own model call keeps. A model on the home network
/// can take a while to load and read the prompt before its first output;
/// once it answers, a silence means it is stuck.
pub const LIMITS: Limits = Limits {
    first: Duration::from_secs(90),
    idle: Duration::from_secs(30),
    total: Duration::from_secs(150),
};

/// `LIMITS`, or for tests `DINE_MODEL_LIMITS_MS` ("first,idle,total").
pub fn limits() -> Limits {
    let ms: Vec<u64> = std::env::var("DINE_MODEL_LIMITS_MS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    match ms[..] {
        [first, idle, total] => Limits {
            first: Duration::from_millis(first),
            idle: Duration::from_millis(idle),
            total: Duration::from_millis(total),
        },
        _ => LIMITS,
    }
}

/// How long reaching the model's server may take.
const CONNECT: Duration = Duration::from_secs(10);

/// `d` as a person reads it: whole seconds when it is, else milliseconds.
fn span(d: Duration) -> String {
    match d.subsec_millis() {
        0 => format!("{}s", d.as_secs()),
        _ => format!("{}ms", d.as_millis()),
    }
}

/// Asks the model, within `limits()`, giving each step to `step` as it
/// happens; the action, or why not, in plain words.
pub async fn propose(
    b: &Backend,
    text: &str,
    c: &ProposeCatalog,
    step: impl FnMut(ProposeStep),
) -> Result<Value, String> {
    propose_within(b, text, c, &limits(), step).await
}

/// `propose`, within `l`. The answer is streamed (server-sent events); a
/// server that answers in one piece instead is read as before.
pub async fn propose_within(
    b: &Backend,
    text: &str,
    c: &ProposeCatalog,
    l: &Limits,
    mut step: impl FnMut(ProposeStep),
) -> Result<Value, String> {
    check(text, c)?;
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(crate::push::tls_config().map_err(|e| e.to_string())?)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .build()
        .map_err(|e| e.to_string())?;
    let (url, headers, mut body) = request(b, text, c);
    body["stream"] = json!(true);
    let mut req = client.post(&url).body(body.to_string());
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let name = b.name();
    let end = tokio::time::Instant::now() + l.total;
    let mut r = Streamed::default();
    // How long the next wait may be, and what to say when it runs out:
    // the limit for what is awaited, unless the total's end comes first.
    let wait = |r: &Streamed| {
        let (limit, what) = match r.answering {
            false => (
                l.first,
                format!("{name} did not start answering in {}", span(l.first)),
            ),
            true => (l.idle, format!("{name} sent nothing for {}", span(l.idle))),
        };
        let left = end.saturating_duration_since(tokio::time::Instant::now());
        match left < limit {
            true => (left, format!("{name} did not finish in {}", span(l.total))),
            false => (limit, what),
        }
    };
    let (limit, why) = wait(&r);
    let mut res = tokio::time::timeout(limit, req.send())
        .await
        .map_err(|_| why)?
        .map_err(|e| format!("could not reach {name}: {e}"))?;
    let status = res.status();
    let sse = status.is_success()
        && res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("text/event-stream"));
    let mut whole = Vec::new();
    loop {
        let (limit, why) = wait(&r);
        let chunk = tokio::time::timeout(limit, res.chunk())
            .await
            .map_err(|_| why)?
            .map_err(|e| format!("{name} answered badly: {e}"))?;
        let Some(chunk) = chunk else { break };
        match sse {
            true => r.push(b, &chunk, &mut step)?,
            false => whole.extend_from_slice(&chunk),
        }
        if r.done {
            break;
        }
    }
    if sse {
        return r.finish();
    }
    let reply: Value = serde_json::from_slice(&whole).unwrap_or(Value::Null);
    if !status.is_success() {
        let why = reply["error"]["message"]
            .as_str()
            .unwrap_or("no reason given");
        return Err(format!("{name} answered {status}: {why}"));
    }
    parse(b, &reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(name: &str, env: &str, value: &str) -> Credential {
        Credential {
            name: name.into(),
            env: env.into(),
            value: value.into(),
            ..Default::default()
        }
    }

    const MODELS: &str = r#"{"providers":{"local":{"baseUrl":"http://llm.example.lan:8080/v1/","api":"openai-completions","apiKey":"none","models":[{"id":"qwen3"}]}}}"#;

    fn pi(default: &str) -> MachineSettings {
        MachineSettings {
            pi_models: Some(MODELS.into()),
            pi_default_model: Some(default.into()),
            ..Default::default()
        }
    }

    #[test]
    fn pi_default_model_on_the_machines_own_provider_comes_first() {
        let b = backend(
            &pi("local/qwen3"),
            &[cred("claude", "CLAUDE_CODE_OAUTH_TOKEN", "t")],
        )
        .unwrap();
        assert_eq!(
            b,
            Backend::OpenAi {
                url: "http://llm.example.lan:8080/v1/chat/completions".into(),
                name: "local/qwen3".into(),
                model: "qwen3".into(),
                key: None
            }
        );
    }

    #[test]
    fn a_pi_default_of_pis_own_providers_falls_back_to_claude() {
        let creds = [
            cred("anthropic", "ANTHROPIC_API_KEY", "k"),
            cred("claude", "CLAUDE_CODE_OAUTH_TOKEN", "t"),
        ];
        assert_eq!(
            backend(&pi("anthropic/claude-x"), &creds),
            Some(Backend::Anthropic {
                key: "t".into(),
                oauth: true
            })
        );
        assert_eq!(
            backend(&MachineSettings::default(), &creds[..1]),
            Some(Backend::Anthropic {
                key: "k".into(),
                oauth: false
            })
        );
    }

    #[test]
    fn no_model_at_all_is_none() {
        assert_eq!(
            backend(
                &MachineSettings::default(),
                &[cred("github", "GH_TOKEN", "g")]
            ),
            None
        );
    }

    /// An OpenAI-compatible server (llama.cpp) enforces the schema as a
    /// grammar but never shows it to the model. Told only of "kind none",
    /// the local model planned "new_agent", and the grammar's only kind
    /// starting with "n" made it "none".
    #[test]
    fn the_prompt_names_every_kind_and_field_the_answer_may_have() {
        let schema: Value = serde_json::from_str(dine_proto::INTENT_SCHEMA).unwrap();
        let p = system_prompt(&ProposeCatalog::default());
        for kind in schema["properties"]["kind"]["enum"].as_array().unwrap() {
            let k = kind.as_str().unwrap();
            assert!(
                p.contains(&format!("- {k}: ")),
                "kind {k} is not explained:\n{p}"
            );
        }
        for field in schema["required"].as_array().unwrap() {
            let f = field.as_str().unwrap();
            assert!(
                p.contains(&format!("\"{f}\"")),
                "field {f} is not named:\n{p}"
            );
        }
    }

    #[test]
    fn the_local_models_recorded_reply_parses_to_a_new_agent_on_google_only() {
        let reply: Value =
            serde_json::from_str(include_str!("../tests/fixtures/propose-local-reply.json"))
                .unwrap();
        let a = parse(&backend(&pi("local/qwen3"), &[]).unwrap(), &reply).unwrap();
        assert_eq!(a["kind"], "start_agent");
        assert_eq!(a["network"]["kind"], "connector");
        assert_eq!(a["network"]["connector"], "google");
        assert_eq!(a["credentials"], json!(["google-alice"]));
    }

    #[test]
    fn both_requests_constrain_the_answer_to_the_schema() {
        let schema: Value = serde_json::from_str(dine_proto::INTENT_SCHEMA).unwrap();
        let c = ProposeCatalog {
            credentials: vec!["google-alice: Google, Gmail read-only".into()],
            ..Default::default()
        };
        let (url, h, body) = request(
            &backend(&pi("local/qwen3"), &[]).unwrap(),
            "triage my inbox",
            &c,
        );
        assert!(url.ends_with("/chat/completions"));
        assert!(
            !h.iter().any(|(k, _)| *k == "authorization"),
            "apiKey none sends no token"
        );
        assert_eq!(body["response_format"]["json_schema"]["schema"], schema);
        assert_eq!(body["messages"][1]["content"], "triage my inbox");
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("google-alice: Google, Gmail read-only")
        );

        let (url, h, body) = request(
            &Backend::Anthropic {
                key: "t".into(),
                oauth: true,
            },
            "x",
            &c,
        );
        assert_eq!(url, ANTHROPIC_URL);
        assert!(h.contains(&("authorization", "Bearer t".into())));
        assert!(h.contains(&("anthropic-beta", "oauth-2025-04-20".into())));
        assert_eq!(body["output_config"]["format"]["schema"], schema);
        assert_eq!(body["model"], CLAUDE_MODEL);
    }

    #[test]
    fn replies_parse_to_the_action_or_say_why_not() {
        let action = r#"{"kind":"start_agent","prompt":"triage"}"#;
        let oa = backend(&pi("local/qwen3"), &[]).unwrap();
        assert_eq!(
            parse(&oa, &json!({"choices":[{"message":{"content": action}}]})).unwrap()["kind"],
            "start_agent"
        );
        let an = Backend::Anthropic {
            key: "k".into(),
            oauth: false,
        };
        assert_eq!(
            parse(
                &an,
                &json!({"stop_reason":"end_turn","content":[{"type":"text","text": action}]})
            )
            .unwrap()["prompt"],
            "triage"
        );
        assert!(
            parse(&an, &json!({"stop_reason":"refusal","content":[]}))
                .unwrap_err()
                .contains("declined")
        );
        assert!(
            parse(&oa, &json!({"choices":[{"message":{"content":"sure!"}}]}))
                .unwrap_err()
                .contains("not JSON")
        );
        assert!(
            parse(&oa, &json!({"choices":[{"message":{"content":"[1]"}}]}))
                .unwrap_err()
                .contains("not an action")
        );
    }

    #[test]
    fn fields_are_given_once_their_value_is_complete() {
        let answer = r#" { "kind" : "start_agent", "prompt":"say \"hi\" {not} [an] \\ end, see https://example.com/a?b=1",
            "repos": [ "example-org/example-repo", {"x": "]}"} ], "network": {"kind":"only","hosts":["a,b"]},
            "agent": null, "n": -1.5e3, "ok": true }"#;
        let want: Vec<(String, Value)> =
            serde_json::from_str::<serde_json::Map<String, Value>>(answer)
                .unwrap()
                .into_iter()
                .collect();
        let all = fields(answer);
        assert_eq!(all.len(), 7);
        for (k, v) in &want {
            assert!(
                all.contains(&(k.clone(), v.clone())),
                "{k} missing: {all:?}"
            );
        }
        // Every prefix gives only fields whose value is complete, in order.
        let mut seen = 0;
        for end in 0..=answer.len() {
            if !answer.is_char_boundary(end) {
                continue;
            }
            let got = fields(&answer[..end]);
            assert!(got.len() >= seen, "a field went away at {end}");
            assert_eq!(got[..], all[..got.len()], "prefix {:?}", &answer[..end]);
            seen = got.len();
        }
        // A value still being written gives nothing.
        assert!(fields(r#"{"kind":"start_ag"#).is_empty());
        assert!(fields(r#"{"agent":nul"#).is_empty());
        assert!(fields(r#"{"n":12"#).is_empty(), "12 may go on to 123");
        assert_eq!(fields(r#"{"n":12 "#), vec![("n".into(), json!(12))]);
        assert!(fields(r#"{"repos":["a""#).is_empty());
        assert!(fields("not json").is_empty());
    }

    const ANSWER: &str = r#"{"kind":"start_agent","prompt":"triage my inbox, see https://example.com/a?b=1","repos":["example-org/example-repo"],"credentials":["google-alice"],"network":{"kind":"connector","hosts":[],"connector":"google"}}"#;

    /// `text` cut into pieces of `n` characters.
    fn pieces(text: &str, n: usize) -> Vec<String> {
        let c: Vec<char> = text.chars().collect();
        c.chunks(n).map(|p| p.iter().collect()).collect()
    }

    /// The way llama.cpp streams a chat completion.
    fn openai_sse(answer: &str) -> String {
        let mut s = String::from(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":null}}],\"object\":\"chat.completion.chunk\"}\n\n",
        );
        s += "data: {\"choices\":[{\"index\":0,\"delta\":{\"reasoning_content\":\"thinking\"}}]}\n\n";
        for p in pieces(answer, 5) {
            let chunk = json!({"choices":[{"index":0,"delta":{"content":p}}],"object":"chat.completion.chunk"});
            s += &format!("data: {chunk}\n\n");
        }
        s += "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        s
    }

    /// The way the Messages API streams, with CRLF line ends.
    fn anthropic_sse(answer: &str, stop: &str) -> String {
        let ev = |name: &str, data: Value| format!("event: {name}\r\ndata: {data}\r\n\r\n");
        let mut s = ev(
            "message_start",
            json!({"type":"message_start","message":{"id":"msg_1","content":[],"stop_reason":null}}),
        );
        s += &ev(
            "content_block_start",
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        );
        s += &ev("ping", json!({"type":"ping"}));
        for p in pieces(answer, 7) {
            s += &ev(
                "content_block_delta",
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":p}}),
            );
        }
        s += &ev(
            "content_block_stop",
            json!({"type":"content_block_stop","index":0}),
        );
        s += &ev(
            "message_delta",
            json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":9}}),
        );
        s += &ev("message_stop", json!({"type":"message_stop"}));
        s
    }

    /// Feeds `sse` in pieces of `n` bytes; the steps and the answer.
    fn stream(b: &Backend, sse: &str, n: usize) -> (Vec<ProposeStep>, Result<Value, String>) {
        let mut steps = Vec::new();
        let mut r = Streamed::default();
        for c in sse.as_bytes().chunks(n) {
            if let Err(e) = r.push(b, c, &mut |s| steps.push(s)) {
                return (steps, Err(e));
            }
        }
        (steps, r.finish())
    }

    fn openai() -> Backend {
        backend(&pi("local/qwen3"), &[]).unwrap()
    }

    fn anthropic() -> Backend {
        Backend::Anthropic {
            key: "k".into(),
            oauth: false,
        }
    }

    #[test]
    fn a_streamed_answer_gives_answering_then_each_field_then_the_action() {
        let want: Value = serde_json::from_str(ANSWER).unwrap();
        let mut fields_in_order = vec![ProposeStep::Answering];
        for k in ["kind", "prompt", "repos", "credentials", "network"] {
            fields_in_order.push(ProposeStep::Field {
                name: k.into(),
                value: want[k].clone(),
            });
        }
        for (b, sse) in [
            (openai(), openai_sse(ANSWER)),
            (anthropic(), anthropic_sse(ANSWER, "end_turn")),
        ] {
            for n in [1, 3, 64, 100_000] {
                let (steps, got) = stream(&b, &sse, n);
                assert_eq!(got.unwrap(), want, "{b:?} in pieces of {n}");
                assert_eq!(steps, fields_in_order, "{b:?} in pieces of {n}");
            }
        }
    }

    #[test]
    fn streamed_errors_and_refusals_say_why() {
        let overloaded = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        assert!(
            stream(&anthropic(), overloaded, 9)
                .1
                .unwrap_err()
                .contains("Overloaded")
        );
        let refused = anthropic_sse("", "refusal");
        assert!(
            stream(&anthropic(), &refused, 9)
                .1
                .unwrap_err()
                .contains("declined")
        );
        let refused = "data: {\"choices\":[{\"delta\":{\"refusal\":\"no\"}}]}\n\ndata: [DONE]\n\n";
        assert_eq!(
            stream(&openai(), refused, 9).1.unwrap_err(),
            "the model declined: no"
        );
        let failed = "data: {\"error\":{\"message\":\"context too long\"}}\n\n";
        assert!(
            stream(&openai(), failed, 9)
                .1
                .unwrap_err()
                .contains("context too long")
        );
        // Cut off before the object closed.
        let cut = openai_sse(&ANSWER[..40]);
        assert!(
            stream(&openai(), &cut, 9)
                .1
                .unwrap_err()
                .contains("not JSON")
        );
        assert_eq!(
            stream(&openai(), "data: [DONE]\n\n", 9).1.unwrap_err(),
            "the model gave no answer"
        );
    }

    /// A model on 127.0.0.1 that answers one request with `head` (status
    /// and headers), then each `(pause, bytes)` in turn, then stays silent;
    /// its Pi-style backend, and the request it was sent.
    async fn fake_model(
        head: &'static str,
        parts: Vec<(u64, Vec<u8>)>,
    ) -> (Backend, tokio::sync::oneshot::Receiver<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut c, _) = l.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = c.read(&mut chunk).await.unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let t = String::from_utf8_lossy(&buf).to_string();
                let len = t
                    .to_lowercase()
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("content-length:")
                            .map(|v| v.trim().to_owned())
                    })
                    .and_then(|v| v.parse::<usize>().ok());
                if let (Some(end), Some(len)) = (t.find("\r\n\r\n"), len)
                    && buf.len() >= end + 4 + len
                {
                    let _ = tx.send(t[end + 4..].to_owned());
                    break;
                }
                if n == 0 {
                    return;
                }
            }
            if head.is_empty() {
                tokio::time::sleep(Duration::from_secs(30)).await;
                return;
            }
            c.write_all(head.as_bytes()).await.unwrap();
            for (pause, bytes) in parts {
                tokio::time::sleep(Duration::from_millis(pause)).await;
                if c.write_all(&bytes).await.is_err() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let models = json!({"providers": {"local": {"baseUrl": url, "apiKey": "none"}}});
        let settings = MachineSettings {
            pi_models: Some(models.to_string()),
            pi_default_model: Some("local/qwen3".into()),
            ..Default::default()
        };
        (backend(&settings, &[]).unwrap(), rx)
    }

    const SSE_HEAD: &str =
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";

    fn limits(first: u64, idle: u64, total: u64) -> Limits {
        Limits {
            first: Duration::from_millis(first),
            idle: Duration::from_millis(idle),
            total: Duration::from_millis(total),
        }
    }

    async fn ask(b: &Backend, l: &Limits) -> (Vec<ProposeStep>, Result<Value, String>) {
        let mut steps = Vec::new();
        let r = propose_within(b, "triage my inbox", &ProposeCatalog::default(), l, |s| {
            steps.push(s)
        })
        .await;
        (steps, r)
    }

    #[tokio::test]
    async fn a_streamed_reply_over_http_gives_its_steps_and_the_action() {
        let sse = openai_sse(ANSWER).into_bytes();
        let (half, rest) = sse.split_at(sse.len() / 2);
        let (b, sent) = fake_model(SSE_HEAD, vec![(0, half.to_vec()), (50, rest.to_vec())]).await;
        let (steps, r) = ask(&b, &limits(5000, 5000, 5000)).await;
        assert_eq!(r.unwrap(), serde_json::from_str::<Value>(ANSWER).unwrap());
        assert_eq!(steps.len(), 6, "{steps:?}");
        let sent: Value = serde_json::from_str(&sent.await.unwrap()).unwrap();
        assert_eq!(sent["stream"], true);
    }

    #[tokio::test]
    async fn a_server_that_ignores_stream_and_answers_json_still_gives_the_action() {
        let body = include_str!("../tests/fixtures/propose-local-reply.json");
        let head = Box::leak(
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                body.len()
            )
            .into_boxed_str(),
        );
        let (b, _) = fake_model(head, vec![(0, body.as_bytes().to_vec())]).await;
        let (_, r) = ask(&b, &limits(5000, 5000, 5000)).await;
        assert_eq!(r.unwrap()["kind"], "start_agent");
    }

    #[tokio::test]
    async fn a_model_that_never_starts_is_named_with_how_long_it_was_given() {
        let (b, _) = fake_model("", vec![]).await;
        let (_, r) = ask(&b, &limits(300, 5000, 5000)).await;
        assert_eq!(
            r.unwrap_err(),
            "local/qwen3 did not start answering in 300ms"
        );
        // Headers alone are not an answer.
        let (b, _) = fake_model(SSE_HEAD, vec![]).await;
        let (_, r) = ask(&b, &limits(300, 5000, 5000)).await;
        assert_eq!(
            r.unwrap_err(),
            "local/qwen3 did not start answering in 300ms"
        );
    }

    #[tokio::test]
    async fn a_model_that_goes_silent_mid_answer_is_named_with_how_long() {
        let sse = openai_sse(ANSWER);
        let (b, _) = fake_model(SSE_HEAD, vec![(0, sse.as_bytes()[..400].to_vec())]).await;
        let (steps, r) = ask(&b, &limits(5000, 300, 5000)).await;
        assert_eq!(r.unwrap_err(), "local/qwen3 sent nothing for 300ms");
        assert_eq!(steps.first(), Some(&ProposeStep::Answering));
    }

    #[tokio::test]
    async fn a_model_that_trickles_forever_hits_the_total_limit() {
        let thinking = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\n";
        let parts = (0..100).map(|_| (100, thinking.to_vec())).collect();
        let (b, _) = fake_model(SSE_HEAD, parts).await;
        let (_, r) = ask(&b, &limits(1000, 1000, 700)).await;
        assert_eq!(r.unwrap_err(), "local/qwen3 did not finish in 700ms");
    }

    /// A task written out in full, with its steps and links, is sent as is.
    #[test]
    fn a_long_task_of_many_sentences_and_links_is_sent() {
        let step = "Open https://example.com/example-org/example-repo/issues/1 and read every \
                    comment, then write down what the reporter asked for and why. ";
        let text = step.repeat(5000 / step.len() + 1);
        assert!(text.len() > 5000);
        assert_eq!(check(&text, &ProposeCatalog::default()), Ok(()));
    }

    #[test]
    fn empty_or_huge_text_is_refused() {
        let c = ProposeCatalog::default();
        assert!(check("  ", &c).is_err());
        assert!(check(&"a".repeat(MAX_TEXT + 1), &c).is_err());
        assert!(check("triage my inbox", &c).is_ok());
    }
}
