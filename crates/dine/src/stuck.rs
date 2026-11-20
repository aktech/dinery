//! Notices dined's own runtime is stuck. A plain OS thread, outside the
//! runtime, checks it every `every`:
//! - It asks the runtime to run a tiny task. No answer within `limit`
//!   means every worker is blocked.
//! - It watches each worker's park count and busy time (tokio's stable
//!   metrics). A worker that is not parked and whose numbers do not move
//!   for `limit` has spent all that time inside one poll of one task: a
//!   blocking lock or call, the start of a deadlock that takes the other
//!   workers one request at a time.
//!
//! Nothing inside dined could log either, so this thread reports what it
//! can see of the process instead.

use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// How often dined checks its runtime.
pub const EVERY: Duration = Duration::from_secs(2);
/// How long its runtime, or one worker, may stay stuck before dined gives
/// up on it.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Starts the thread. `on_stuck` runs once, on that thread, with the
/// report, the first time the runtime or one of its workers stays stuck
/// for `limit`.
pub fn watch(
    rt: Handle,
    every: Duration,
    limit: Duration,
    on_stuck: impl FnOnce(String) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("dine-stuck-watch".into())
        .spawn(move || {
            let why = wait_until_stuck(&rt, every, limit);
            on_stuck(report(&rt, &why));
        })
        .expect("starting the stuck-runtime watch thread");
}

/// Returns, in plain words, what got stuck.
fn wait_until_stuck(rt: &Handle, every: Duration, limit: Duration) -> String {
    let m = rt.metrics();
    let mut ping: Option<(mpsc::Receiver<()>, Instant)> = None;
    // Per worker: (park/unpark count, busy time) and since when unchanged.
    let mut seen: Vec<Option<((u64, Duration), Instant)>> = vec![None; m.num_workers()];
    loop {
        std::thread::sleep(every);
        let now = Instant::now();
        match &ping {
            None => {
                let (tx, rx) = mpsc::channel();
                rt.spawn(async move {
                    let _ = tx.send(());
                });
                ping = Some((rx, now));
            }
            Some((rx, asked)) => match rx.try_recv() {
                Ok(()) => ping = None,
                Err(_) if now.duration_since(*asked) >= limit => {
                    return format!(
                        "the runtime did not answer for {:?}: every worker is blocked (a deadlock or a blocking call)",
                        now.duration_since(*asked)
                    );
                }
                Err(_) => {}
            },
        }
        for (i, last) in seen.iter_mut().enumerate() {
            let now_seen = (
                m.worker_park_unpark_count(i),
                m.worker_total_busy_duration(i),
            );
            // An odd count means the worker is parked: idle, not stuck.
            let parked = now_seen.0 % 2 == 1;
            match last {
                Some((was, since)) if *was == now_seen && !parked => {
                    if now.duration_since(*since) >= limit {
                        return format!(
                            "worker {i} has been inside one task for {:?} without returning (a deadlock or a blocking call)",
                            now.duration_since(*since)
                        );
                    }
                }
                _ => *last = Some((now_seen, now)),
            }
        }
    }
}

/// What the process looks like: the runtime's counts, then each thread's
/// name, state and the kernel function it waits in.
fn report(rt: &Handle, why: &str) -> String {
    let m = rt.metrics();
    let mut out = format!(
        "{why}. {} workers, {} live tasks, {} tasks queued.\nthreads (tid name state wchan):",
        m.num_workers(),
        m.num_alive_tasks(),
        m.global_queue_depth(),
    );
    let tasks = std::fs::read_dir("/proc/self/task").into_iter().flatten();
    let mut tids: Vec<String> = tasks
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    tids.sort_by_key(|t| t.parse::<u64>().unwrap_or(u64::MAX));
    for tid in tids {
        let dir = format!("/proc/self/task/{tid}");
        let read = |f: &str| {
            std::fs::read_to_string(format!("{dir}/{f}"))
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let stat = read("stat");
        // The state follows the name in parentheses, which may hold spaces.
        let state = stat
            .rsplit_once(") ")
            .and_then(|(_, rest)| rest.split(' ').next())
            .unwrap_or("?")
            .to_owned();
        out.push_str(&format!(
            "\n  {tid} {} {state} {}",
            read("comm"),
            read("wchan")
        ));
        let stack = read("stack");
        if !stack.is_empty() {
            for line in stack.lines() {
                out.push_str(&format!("\n      {line}"));
            }
        }
    }
    out
}

/// Writes `report` straight to stderr (the journal under systemd) and exits
/// with 70, so `Restart=on-failure` starts dined again. The write skips
/// Rust's stderr lock and the log subscriber, which a blocked thread may
/// hold.
pub fn exit_with(report: &str) -> ! {
    let mut msg = format!("dined: stuck, exiting so systemd restarts it: {report}\n").into_bytes();
    let fd = rustix::stdio::stderr();
    while !msg.is_empty() {
        match rustix::io::write(fd, &msg) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                msg.drain(..n);
            }
        }
    }
    std::process::exit(70)
}
