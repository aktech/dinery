//! msb swaps a credential's real value in for its placeholder only on a
//! connection to an address its own DNS answer bound to the credential's
//! host, and only until that answer's TTL runs out (microsandbox v0.7.15,
//! `secret_host_allowed` and `SharedState::cache_resolved_hostname`). It
//! decides once, when the connection opens. Bun, which Claude Code is
//! built on, keeps every lookup for 30 seconds whatever its TTL
//! (`BUN_CONFIG_DNS_TIME_TO_LIVE_SECONDS`), so a connection it opened after
//! the answer's TTL ran out, still within its own 30 seconds, carried the
//! placeholder to api.anthropic.com for as long as it stayed open:
//! "401 Invalid bearer token". Every program dined runs in a sandbox is
//! told to look each address up again.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};

#[tokio::test]
async fn every_agent_looks_each_address_up_again_so_msb_keeps_swapping_its_token() {
    let w = World::start();
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    let env = std::fs::read_to_string(w.guest(&id).join(format!("run/sessions/{id}.env")))
        .unwrap_or_default();
    assert!(
        env.lines()
            .any(|l| l == "BUN_CONFIG_DNS_TIME_TO_LIVE_SECONDS=0"),
        "the agent's program keeps addresses past their TTL: {env:?}"
    );
}
