//! `dine agents`: custom agents, the same requests as Settings > Agents.
//! A definition's settings are locked: a start uses exactly them, and only
//! the prompt is the starter's.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::agents::{AgentDef, Level, Warning, run_key};
use dine_proto::schedule::Size;
use dine_proto::{Harness, Request, Response};

#[derive(Subcommand)]
pub enum AgentsCmd {
    /// List custom agents, with what each may reach and any warnings.
    Ls,
    /// Everything about one custom agent, and its recent starts.
    Show {
        id: String,
    },
    /// Create a custom agent, or change the one with this id. Flags left
    /// out keep what it has (a new one starts from nothing).
    Set(Box<SetArgs>),
    Rm {
        id: String,
    },
    /// Start one with exactly its settings. Only PROMPT (default: its own) is yours.
    Start {
        id: String,
        prompt: Option<String>,
        /// Print the agent id instead of attaching to its terminal.
        #[arg(long)]
        no_attach: bool,
    },
}

#[derive(clap::Args)]
pub struct SetArgs {
    /// a-z, 0-9 and -, like inbox-triage.
    id: String,
    #[arg(long)]
    name: Option<String>,
    /// A Lucide icon name, like inbox or mail (lucide.dev/icons).
    #[arg(long)]
    icon: Option<String>,
    #[arg(long)]
    description: Option<String>,
    /// A preset id (claude, codex, pi, see `dine presets`), or any command line.
    #[arg(long, short)]
    agent: Option<String>,
    /// The model it starts on: provider/model for Pi (one of the machine's
    /// Pi models), the model name for Claude Code or Codex. "default" clears it.
    #[arg(long)]
    model: Option<String>,
    /// Added to its system prompt.
    #[arg(long)]
    instructions: Option<String>,
    /// The prompt a start uses when it brings none.
    #[arg(long)]
    prompt: Option<String>,
    /// A repository to clone (https://...). Repeat for more; replaces the list.
    #[arg(long)]
    repo: Vec<String>,
    /// Exactly the credentials it gets. Repeat for more; replaces the list.
    #[arg(long = "cred", conflicts_with = "no_creds")]
    credentials: Vec<String>,
    /// It gets no credentials.
    #[arg(long)]
    no_creds: bool,
    /// The machine it always starts on (name or id), or "any".
    #[arg(long)]
    machine: Option<String>,
    #[arg(long)]
    cpus: Option<u32>,
    /// Like 2G or 512M.
    #[arg(long)]
    memory: Option<String>,
    /// It may start other agents (off unless given).
    #[arg(long, value_enum)]
    delegate: Option<crate::cli_policy::OnOff>,
    /// It reads content others wrote (email, web pages, issues).
    #[arg(long, value_enum)]
    untrusted: Option<crate::cli_policy::OnOff>,
    /// A bare sandbox: none of your agent profile, its output untrusted
    /// (docs/bare.md). It may not start other agents.
    #[arg(long, value_enum)]
    bare: Option<crate::cli_policy::OnOff>,
    /// A bare workflow's agent may send you notifications.
    #[arg(long, value_enum)]
    bare_notify: Option<crate::cli_policy::OnOff>,
    /// The notification's title when a start finishes, like "Email digest ready".
    #[arg(long)]
    done_title: Option<String>,
    /// When a start finishes, send its answer to whoever started it as a
    /// message (email and push by default).
    #[arg(long, value_enum)]
    notify: Option<crate::cli_policy::OnOff>,
    /// The starter's Chrome profile of this name, in a Chrome of its own
    /// signed in to its sites (`dine browser profile ls`). Repeat for
    /// several; they replace the ones it had. "none" for none.
    #[arg(long = "browser-profile")]
    browser_profiles: Vec<String>,
    #[command(flatten)]
    net: crate::cli_policy::NetArgs,
}

async fn ask(paths: &Paths, req: Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(&req).await? {
        Response::Error { message } => anyhow::bail!("{message}"),
        r => Ok(r),
    }
}

type Listed = (
    Vec<AgentDef>,
    std::collections::BTreeMap<String, Vec<Warning>>,
    Vec<dine_proto::schedule::Run>,
);

async fn list(paths: &Paths) -> anyhow::Result<Listed> {
    match ask(paths, Request::AgentDefList).await? {
        Response::AgentDefs {
            defs,
            warnings,
            runs,
        } => Ok((defs, warnings, runs)),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

/// What each credential a definition names is called (`identity::label`),
/// by id and by name; empty when the machine does not list them.
async fn cred_labels(paths: &Paths) -> std::collections::HashMap<String, String> {
    let Ok(Response::Credentials { credentials }) = ask(paths, Request::CredList).await else {
        return Default::default();
    };
    credentials
        .iter()
        .flat_map(|c| {
            let l = dine::identity::label(c);
            [(c.id.clone(), l.clone()), (c.name.clone(), l)]
        })
        .collect()
}

/// A definition's credentials by what people call them; an unknown one keeps its id.
fn creds_text(
    d: &AgentDef,
    labels: &std::collections::HashMap<String, String>,
    sep: &str,
) -> String {
    match d.credentials.is_empty() {
        true => "none".to_owned(),
        false => d
            .credentials
            .iter()
            .map(|n| labels.get(n).unwrap_or(n).as_str())
            .collect::<Vec<_>>()
            .join(sep),
    }
}

/// The agent, and its model when it has one: "pi on local/model-a".
fn harness_text(d: &AgentDef) -> String {
    let h = match &d.harness {
        Harness::Command { line } => line.clone(),
        h => h.preset_id().unwrap_or_default().to_owned(),
    };
    match &d.model {
        Some(m) => format!("{h} on {m}"),
        None => h,
    }
}

fn network_text(d: &AgentDef) -> String {
    crate::cli_policy::describe(&d.network)
}

fn print_warnings(ws: &[Warning]) {
    for w in ws {
        let tag = match w.level {
            Level::Warn => "warning",
            Level::Note => "note",
        };
        println!("  {tag}: {}", w.text);
    }
}

/// A bare workflow, in one line.
fn bare_text(b: dine_proto::bare::Bare) -> &'static str {
    match b.notify {
        true => "profile: bare (none of your profile), may notify you",
        false => "profile: bare (none of your profile)",
    }
}

pub async fn run(paths: &Paths, cmd: AgentsCmd) -> anyhow::Result<Option<dine_proto::AgentId>> {
    match cmd {
        AgentsCmd::Ls => {
            let (defs, warnings, _) = list(paths).await?;
            let labels = cred_labels(paths).await;
            println!(
                "{:<16} {:<22} {:<28} {:<12} CREDENTIALS",
                "ID", "NAME", "AGENT", "STATE"
            );
            for d in &defs {
                let state = if d.setup.is_some() {
                    "needs setup"
                } else {
                    "ready"
                };
                let creds = creds_text(d, &labels, ", ");
                println!(
                    "{:<16} {:<22} {:<28} {:<12} {creds}",
                    d.id,
                    d.name,
                    harness_text(d),
                    state
                );
                println!("  network: {}", network_text(d));
                if let Some(b) = d.bare {
                    println!("  {}", bare_text(b));
                }
                print_warnings(warnings.get(&d.id).map_or(&[][..], Vec::as_slice));
            }
        }
        AgentsCmd::Show { id } => {
            let (defs, warnings, runs) = list(paths).await?;
            let d = defs
                .iter()
                .find(|d| d.id == id)
                .ok_or_else(|| anyhow::anyhow!("no custom agent {id}"))?;
            println!("{} ({})", d.name, d.id);
            if !d.description.is_empty() {
                println!("{}", d.description);
            }
            println!("agent: {}", harness_text(d));
            println!(
                "machine: {}",
                d.machine
                    .as_deref()
                    .unwrap_or("any that holds its credentials")
            );
            println!(
                "credentials: {}",
                creds_text(d, &cred_labels(paths).await, ", ")
            );
            println!("network: {}", network_text(d));
            println!(
                "may start other agents: {}",
                if d.delegate { "yes" } else { "no" }
            );
            println!(
                "reads untrusted content: {}",
                if d.untrusted_input { "yes" } else { "no" }
            );
            if let Some(b) = d.bare {
                println!("{}", bare_text(b));
            }
            if !d.repos.is_empty() {
                println!("repositories: {}", d.repos.join(" "));
            }
            if let Some(why) = &d.setup {
                println!("needs setup: {why}");
            }
            println!("instructions:\n{}\nprompt:\n{}", d.instructions, d.prompt);
            print_warnings(warnings.get(&d.id).map_or(&[][..], Vec::as_slice));
            let key = run_key(&d.id);
            for r in runs.iter().filter(|r| r.schedule == key).take(10) {
                println!(
                    "run {} {:?} {}",
                    r.id,
                    r.status,
                    r.agent.as_ref().map(|a| a.to_string()).unwrap_or_default()
                );
            }
        }
        AgentsCmd::Set(a) => {
            let (defs, _, _) = list(paths).await?;
            let old = defs.into_iter().find(|d| d.id == a.id);
            let d = apply(old, *a, paths).await?;
            let id = d.id.clone();
            ask(paths, Request::AgentDefSave { def: Box::new(d) }).await?;
            // Read back, so the warnings shown are dined's.
            let (_, warnings, _) = list(paths).await?;
            println!("saved {id}");
            print_warnings(warnings.get(&id).map_or(&[][..], Vec::as_slice));
        }
        AgentsCmd::Rm { id } => {
            ask(paths, Request::AgentDefRemove { id }).await?;
        }
        AgentsCmd::Start {
            id,
            prompt,
            no_attach,
        } => {
            let agent = match ask(
                paths,
                Request::AgentDefStart {
                    id,
                    prompt,
                    files: vec![],
                },
            )
            .await?
            {
                Response::Created { agent, notes } => {
                    for n in notes {
                        eprintln!("{n}");
                    }
                    agent
                }
                other => anyhow::bail!("unexpected reply {other:?}"),
            };
            if no_attach {
                println!("{agent}");
                return Ok(None);
            }
            return Ok(Some(agent));
        }
    }
    Ok(None)
}

/// `old` (or nothing) with the flags given.
async fn apply(old: Option<AgentDef>, a: SetArgs, paths: &Paths) -> anyhow::Result<AgentDef> {
    let fresh = old.is_none();
    let mut d = old.unwrap_or_else(|| AgentDef {
        id: a.id.clone(),
        name: a.id.clone(),
        icon: String::new(),
        description: String::new(),
        harness: Harness::Claude,
        model: None,
        instructions: String::new(),
        prompt: String::new(),
        repos: vec![],
        credentials: vec![],
        network: Default::default(),
        machine: None,
        size: None,
        delegate: false,
        auto_nudge: false,
        untrusted_input: false,
        done_title: None,
        notify: false,
        setup: None,
        builtin: false,
        created_ms: 0,
        updated_ms: 0,
        deleted: false,
        owner: None,
        browser_profiles: vec![],
        bare: None,
        shared: Vec::new(),
        lend_credentials: false,
    });
    if fresh && a.agent.is_none() {
        anyhow::bail!("a new custom agent needs --agent (claude, codex, pi or a command line)");
    }
    if let Some(v) = a.name {
        d.name = v;
    }
    if let Some(v) = a.icon {
        d.icon = v;
    }
    if let Some(v) = a.description {
        d.description = v;
    }
    if let Some(v) = &a.agent {
        d.harness = Harness::from_cli(v);
    }
    if let Some(m) = a.model {
        d.model = Some(m).filter(|m| m != "default");
    }
    if let Some(v) = a.instructions {
        d.instructions = v;
    }
    if let Some(v) = a.prompt {
        d.prompt = v;
    }
    if !a.browser_profiles.is_empty() {
        d.browser_profiles = a.browser_profiles;
        d.browser_profiles.retain(|v| v != "none");
    }
    if !a.repo.is_empty() {
        d.repos = a.repo;
    }
    if a.no_creds {
        d.credentials.clear();
    } else if !a.credentials.is_empty() {
        d.credentials = a.credentials;
    }
    if let Some(m) = a.machine {
        d.machine = match m.as_str() {
            "any" => None,
            _ => Some(crate::cli_schedule::machine_id(paths, Some(m)).await?),
        };
    }
    let memory_mib = a
        .memory
        .as_deref()
        .map(crate::cli_policy::parse_mib)
        .transpose()?;
    if a.cpus.is_some() || memory_mib.is_some() {
        let had = d.size.unwrap_or(Size {
            cpus: None,
            memory_mib: None,
        });
        d.size = Some(Size {
            cpus: a.cpus.or(had.cpus),
            memory_mib: memory_mib.or(had.memory_mib),
        });
    }
    if let Some(v) = a.delegate {
        d.delegate = matches!(v, crate::cli_policy::OnOff::On);
    }
    if let Some(v) = a.untrusted {
        d.untrusted_input = matches!(v, crate::cli_policy::OnOff::On);
    }
    if let Some(v) = a.bare {
        d.bare = matches!(v, crate::cli_policy::OnOff::On).then(|| d.bare.unwrap_or_default());
    }
    if let Some(v) = a.bare_notify {
        let Some(b) = &mut d.bare else {
            anyhow::bail!("--bare-notify is for a bare workflow: add --bare on");
        };
        b.notify = matches!(v, crate::cli_policy::OnOff::On);
    }
    if let Some(v) = a.notify {
        d.notify = matches!(v, crate::cli_policy::OnOff::On);
    }
    if let Some(v) = a.done_title {
        d.done_title = Some(v).filter(|t| !t.trim().is_empty());
    }
    if let Some(n) = a.net.network()? {
        d.network = n;
    }
    Ok(d)
}
