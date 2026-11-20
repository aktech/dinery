//! `dine set`: resize a sandbox. Prints what will happen (live, or a
//! restart that resumes the agents) and the machine's room, then applies.

use crate::cli_policy::follow_restart;
use dine::client::Client;
use dine::paths::Paths;
use dine::resize::{cpus_words, size};
use dine_proto::{Request, Resize, ResizeHow, ResizePlan, Response, WorkspaceId};

pub async fn set(
    paths: &Paths,
    workspace: WorkspaceId,
    resize: Resize,
    dry_run: bool,
) -> anyhow::Result<()> {
    let plan = ask(
        paths,
        Request::ResizePlan {
            workspace: workspace.clone(),
            resize,
        },
    )
    .await?;
    print!("{}", describe(&plan));
    if let Some(why) = plan.refused {
        anyhow::bail!(why);
    }
    if dry_run || plan.how == ResizeHow::Unchanged {
        return Ok(());
    }
    let done = ask(
        paths,
        Request::Resize {
            workspace: workspace.clone(),
            resize,
        },
    )
    .await?;
    match done.how {
        ResizeHow::Restart => {
            follow_restart(paths, &workspace).await?;
        }
        ResizeHow::Live => println!("done; the agents kept running"),
        ResizeHow::NextStart => println!("saved; {workspace} starts with it"),
        ResizeHow::Unchanged => {}
    }
    Ok(())
}

/// Sends one resize request. A dined from before resizing closes the
/// stream without an answer, which says to restart it.
async fn ask(paths: &Paths, req: Request) -> anyhow::Result<ResizePlan> {
    let reply = Client::connect(&paths.socket).await?.request(&req).await;
    match reply {
        Ok(Response::ResizePlan { plan }) => Ok(plan),
        Ok(Response::Error { message }) => anyhow::bail!(message),
        Ok(other) => anyhow::bail!("unexpected reply {other:?}"),
        Err(e) if unanswered(&e) => anyhow::bail!(
            "the running dined is older than this dine and cannot resize; restart dined to update it (systemctl --user restart dined)"
        ),
        Err(e) => Err(e),
    }
}

fn unanswered(e: &anyhow::Error) -> bool {
    e.downcast_ref::<std::io::Error>()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::UnexpectedEof)
}

/// The plan in words: each size before and after, how it applies and why,
/// the machine's room, and any warning.
fn describe(p: &ResizePlan) -> String {
    let (c, t) = (p.current, p.target);
    let row = |name: &str, from: String, to: String| match from == to {
        true => format!("  {name:<7} {from}\n"),
        false => format!("  {name:<7} {from} -> {to}\n"),
    };
    let mut out = String::new();
    out += &row("CPUs", c.cpus.to_string(), t.cpus.to_string());
    out += &row("Memory", size(c.memory_mib), size(t.memory_mib));
    if let (Some(from), Some(to)) = (c.disk_mib, t.disk_mib) {
        out += &row("Disk", size(from), size(to));
    }
    if p.refused.is_none() {
        out += match p.how {
            ResizeHow::Unchanged => "Nothing to change.\n",
            ResizeHow::Live => "Applies live; the agents keep running.\n",
            ResizeHow::Restart => "Restarts the sandbox on its own disk; the agents resume.\n",
            ResizeHow::NextStart => "Applies when the sandbox next starts.\n",
        };
    }
    if let Some(why) = &p.why {
        out += &format!("  {why}\n");
    }
    let k = &p.capacity;
    out += &format!(
        "This machine has {}, {} of memory and {} of free disk",
        cpus_words(k.cpus),
        size(k.memory_mib),
        size(u32::try_from(k.disk_free_mib).unwrap_or(u32::MAX))
    );
    out += &match k.others {
        0 => ".\n".to_string(),
        n => format!(
            "; {n} other sandbox{} hold{} {} and {}.\n",
            if n == 1 { "" } else { "es" },
            if n == 1 { "s" } else { "" },
            cpus_words(k.others_cpus),
            size(k.others_memory_mib)
        ),
    };
    for w in &p.warnings {
        out += &format!("warning: {w}\n");
    }
    out
}
