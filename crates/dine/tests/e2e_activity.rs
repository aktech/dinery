use crate::common;
use common::{Dine, SHELL};
use dine::wire::{read_frame, write_frame};
use dine_proto::{AgentId, AgentInfo, Event, Request, Response};
use std::time::{Duration, Instant, SystemTime};
use tokio::net::UnixStream;

/// The Watch stream, as the app reads it.
struct Watch {
    s: UnixStream,
    agent: AgentId,
    /// Every distinct activity line seen, in order.
    lines: Vec<String>,
}

impl Watch {
    async fn open(d: &Dine, agent: &AgentId) -> Watch {
        let mut s = UnixStream::connect(d.home.join("dined.sock"))
            .await
            .unwrap();
        write_frame(&mut s, &Request::Watch { usage: false })
            .await
            .unwrap();
        let ok: Response = read_frame(&mut s).await.unwrap();
        assert!(matches!(ok, Response::Ok), "{ok:?}");
        Watch {
            s,
            agent: agent.clone(),
            lines: Vec::new(),
        }
    }

    /// Reads events until the agent's info satisfies `pred`.
    async fn until(&mut self, what: &str, pred: impl Fn(&AgentInfo) -> bool) -> AgentInfo {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let ev: Event = tokio::time::timeout(left, read_frame(&mut self.s))
                .await
                .unwrap_or_else(|_| panic!("never saw {what}; lines so far {:?}", self.lines))
                .unwrap();
            let Event::Workspaces { workspaces, .. } = ev else {
                continue;
            };
            let Some(a) = workspaces
                .iter()
                .flat_map(|w| &w.agents)
                .find(|a| a.id == self.agent)
            else {
                continue;
            };
            if let Some(line) = &a.activity
                && self.lines.last() != Some(line)
            {
                self.lines.push(line.clone());
            }
            if pred(a) {
                return a.clone();
            }
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn the_watch_stream_carries_the_terminals_last_line_and_when_the_status_began() {
    let mut d = Dine::start();
    let created = now_ms();
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut w = Watch::open(&d, &agent).await;

    let first = w
        .until("the ready line", |a| a.activity.as_deref() == Some("ready"))
        .await;
    let since = first.since.expect("since is set");
    assert!(since >= created && since <= now_ms(), "{since} {created}");

    // A progress bar redrawn with carriage returns shows its last frame.
    let mut t = d.attach(&agent).await;
    t.type_str("printf 'progress 10%%\\r'; sleep 0.3; printf 'progress 100%%\\n'\r")
        .await;
    w.until("the progress line", |a| {
        a.activity.as_deref() == Some("progress 100%")
    })
    .await;
    assert!(
        !w.lines.iter().any(|l| l.contains("10%progress")),
        "{:?}",
        w.lines
    );
    // The output made the agent busy, then quiet again: a new status, so a
    // new since.
    let idle = w
        .until("a later status", |b| b.since.is_some_and(|s| s > since))
        .await;
    assert!(idle.since.unwrap() <= now_ms(), "{idle:?}");

    // A chatty terminal reaches the stream about every two seconds at most.
    let started = Instant::now();
    t.type_str("for i in $(seq 1 100); do echo tick $i; sleep 0.05; done\r")
        .await;
    let before = w.lines.len();
    w.until("the last tick", |a| {
        a.activity.as_deref() == Some("tick 100")
    })
    .await;
    let secs = started.elapsed().as_secs_f64();
    let updates = w.lines.len() - before;
    assert!(
        (updates as f64) <= secs / 2.0 + 2.0,
        "{updates} updates in {secs:.1} s: {:?}",
        &w.lines[before..]
    );

    // since survives a dined restart while the status stays the same.
    let settled = w
        .until("the agent going quiet", |a| {
            a.status == dine_proto::AgentStatus::Idle
        })
        .await;
    drop(t);
    drop(w);
    d.crash_and_restart();
    let mut again = Watch::open(&d, &agent).await;
    let after = again
        .until("the line again after the restart", |a| {
            a.activity.as_deref() == Some("tick 100")
        })
        .await;
    assert_eq!(after.since, settled.since, "{after:?}");
    assert!(
        !d.log().contains("tick 100"),
        "activity never reaches the log"
    );
}
