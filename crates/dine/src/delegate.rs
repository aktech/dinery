//! What an agent inside a sandbox may do with `dine`: the sandboxes it may
//! reach and how deep and wide its tree of children may grow. The requests
//! themselves (`SandboxRequest`) cannot name anything else.

use dine_proto::delegate::{Caller, MAX_DEPTH, MAX_LIVE_CHILDREN, OFF, Parent, SandboxRequest};
use dine_proto::{SandboxState, WorkspaceId};

/// Whether the sandbox `c` may see and talk to sandbox `id` on machine
/// `here`, whose record names `parent`: itself, or a child it started.
/// Grandchildren belong to the child that started them.
pub fn may_reach(c: &Caller, here: &str, id: &WorkspaceId, parent: Option<&Parent>) -> bool {
    let itself = here == c.machine && *id == c.workspace;
    let child = parent.is_some_and(|p| p.machine == c.machine && p.agent.workspace == c.workspace);
    itself || child
}

/// Where a new child sits: its depth, and the levels its own agents may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Child {
    pub depth: u8,
    pub delegate: u8,
}

/// Whether dined answers `req` from the sandbox `c`: starting, listing,
/// reading and prompting agents only when its owner allowed its agents to
/// start agents; notifications and documents always.
pub fn admit(c: &Caller, req: &SandboxRequest) -> Result<(), String> {
    let delegating = match req {
        SandboxRequest::New { .. }
        | SandboxRequest::List
        | SandboxRequest::AddAgent { .. }
        | SandboxRequest::Show { .. }
        | SandboxRequest::Send { .. } => true,
        SandboxRequest::Notify { .. }
        | SandboxRequest::ArtifactPublish { .. }
        | SandboxRequest::ArtifactBegin { .. }
        | SandboxRequest::ArtifactPiece { .. }
        | SandboxRequest::ArtifactFinish { .. }
        | SandboxRequest::ArtifactList
        | SandboxRequest::Call { .. }
        | SandboxRequest::CallGet { .. }
        | SandboxRequest::CallList => false,
    };
    match !delegating || c.delegate > OFF {
        true => Ok(()),
        false => Err(NOT_ALLOWED.into()),
    }
}

const NOT_ALLOWED: &str = "the owner did not allow agents in this sandbox to start other agents; they can turn on \"Allow agents to start other agents\" in its Sandbox settings";

/// The new child of `c`, or why it may not have one. A child may start
/// agents only when its parent was allowed more than one level.
pub fn child_of(c: &Caller, live_children: usize) -> Result<Child, String> {
    if c.delegate == OFF {
        return Err(NOT_ALLOWED.into());
    }
    if c.depth >= MAX_DEPTH {
        return Err(format!(
            "this sandbox is at delegation depth {} and the limit is {MAX_DEPTH}: do the work here instead of starting another agent",
            c.depth
        ));
    }
    if live_children >= MAX_LIVE_CHILDREN {
        return Err(format!(
            "this sandbox already has {live_children} children running and the limit is {MAX_LIVE_CHILDREN}: wait for one to finish (see dine ls), or ask the owner to remove finished ones"
        ));
    }
    Ok(Child {
        depth: c.depth + 1,
        delegate: c.delegate - 1,
    })
}

/// Whether an owner may allow a sandbox at `depth` to start `level`
/// levels of agents: no further than the depth limit.
pub fn check_level(depth: u8, level: u8) -> Result<(), String> {
    let most = MAX_DEPTH.saturating_sub(depth);
    match level <= most {
        true => Ok(()),
        false => Err(format!(
            "a sandbox at delegation depth {depth} may allow at most {most} levels of agents below it"
        )),
    }
}

/// Whether a child in state `s` counts against its parent's limit.
pub fn is_live(s: SandboxState) -> bool {
    matches!(
        s,
        SandboxState::Creating | SandboxState::Running | SandboxState::Restarting
    )
}
