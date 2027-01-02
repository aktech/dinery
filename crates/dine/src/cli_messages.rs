//! `dine send AGENT "message"` and `dine messages AGENT`: messages kept on
//! the agent's machine until it is ready for them (`daemon::messages`).
//! `dine screen AGENT`: what the agent's terminal shows now.
//! `dine interrupt AGENT`: Esc into its terminal.

use dine::client::Client;
use dine::paths::Paths;
use dine_proto::{AgentId, AgentMessage, MessageState, Request, Response};
use std::time::{Duration, Instant};

async fn ask(paths: &Paths, req: Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(&req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn list(paths: &Paths, agent: &AgentId) -> anyhow::Result<Vec<AgentMessage>> {
    match ask(
        paths,
        Request::Messages {
            agent: agent.clone(),
        },
    )
    .await?
    {
        Response::Messages { messages } => Ok(messages),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

/// Queues the message, then follows it until it is read or `wait` passes.
pub async fn send(
    paths: &Paths,
    agent: AgentId,
    text: String,
    now: bool,
    wait: Option<Duration>,
) -> anyhow::Result<()> {
    let req = Request::SendMessage {
        agent: agent.clone(),
        text,
        now,
    };
    let id = match ask(paths, req).await? {
        Response::MessageQueued { id } => id,
        other => anyhow::bail!("unexpected reply {other:?}"),
    };
    println!("queued as message {id} for {agent}");
    let Some(wait) = wait else { return Ok(()) };
    let deadline = Instant::now() + wait;
    let (mut said_typed, mut said_delivered) = (false, false);
    while Instant::now() < deadline {
        let m = list(paths, &agent).await?;
        let Some(m) = m.iter().find(|m| m.id == id) else {
            break;
        };
        let state = m.state();
        if state == MessageState::Typed && !said_typed {
            println!("typed in; the agent has not taken it yet");
            said_typed = true;
        }
        if matches!(state, MessageState::Delivered | MessageState::Read) && !said_delivered {
            println!("delivered");
            said_delivered = true;
        }
        if state == MessageState::Read {
            println!("read");
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    println!(
        "still {}; it stays queued on the machine (dine messages {agent})",
        if said_delivered {
            "unread"
        } else if said_typed {
            "not taken"
        } else {
            "waiting for the agent"
        }
    );
    Ok(())
}

pub async fn messages(paths: &Paths, agent: AgentId) -> anyhow::Result<()> {
    let all = list(paths, &agent).await?;
    if all.is_empty() {
        println!("no messages");
    }
    for m in all {
        let text: String = m.text.chars().take(70).collect();
        println!(
            "{:>3}  {:<9}  {:<20}  {text}",
            m.id,
            m.state().to_string(),
            m.from
        );
    }
    Ok(())
}

/// `dine screen AGENT`: the agent's status and the end of its terminal.
pub async fn screen(paths: &Paths, agent: AgentId, lines: u32) -> anyhow::Result<()> {
    match ask(paths, Request::Screen { agent, lines }).await? {
        Response::Screen {
            status,
            text,
            stalled,
        } => println!(
            "status: {}\n---\n{text}",
            dine_proto::screen_status(status, stalled.as_deref())
        ),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
    Ok(())
}

/// Sends Esc to the agent's terminal, as its owner would press it.
pub async fn interrupt(paths: &Paths, agent: AgentId) -> anyhow::Result<()> {
    match ask(
        paths,
        Request::Interrupt {
            agent: agent.clone(),
        },
    )
    .await?
    {
        Response::Ok => println!("sent Esc to {agent}"),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
    Ok(())
}
