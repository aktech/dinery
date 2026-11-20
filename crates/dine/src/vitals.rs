//! Each sandbox's CPU and memory for its whole life, kept on disk next to
//! its other state (`vitals_file`), with its starts, stops, resizes and
//! out-of-memory kills, and its current reading in memory
//! (docs/usage.md#vitals).

use crate::vitals_file;
use dine_proto::{Vitals, VitalsEvent, VitalsEventKind, WorkspaceId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What a request without a range covers: every reading of this long.
pub const WINDOW_MS: u64 = 15 * 60 * 1000;
/// A reading older than this is not the sandbox's current one.
pub const FRESH_MS: u64 = 10_000;

/// `dine ls`'s MEM: in use of the most it has, as "3.1G/8G".
pub fn memory_cell(v: Option<Vitals>) -> String {
    match v.and_then(|v| Some((v.memory_mib?, v.memory_limit_mib))) {
        None => "-".into(),
        Some((used, None)) => size(used),
        Some((used, Some(limit))) => format!("{}/{}", size(used), size(limit)),
    }
}

/// MiB as `dine ls` shows them: "700M", "3.1G", "8G".
fn size(mib: u32) -> String {
    match mib {
        0..1024 => format!("{mib}M"),
        _ => {
            let tenths = (u64::from(mib) * 10 + 512) / 1024;
            match tenths % 10 {
                0 => format!("{}G", tenths / 10),
                t => format!("{}.{t}G", tenths / 10),
            }
        }
    }
}

/// `dine ls`'s CPU: cores in use, as "1.25".
pub fn cpu_cell(v: Option<Vitals>) -> String {
    v.and_then(|v| v.cpu_milli).map_or("-".into(), cores)
}

/// Thousandths of a core as cores: "1.25".
fn cores(milli: u32) -> String {
    let hundredths = (milli + 5) / 10;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// What `Store::query` answers: `Response::Vitals` but the sandbox and
/// `every_ms`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    pub step_ms: u64,
    pub samples: Vec<Vitals>,
    pub ooms: Vec<u64>,
    pub events: Vec<dine_proto::VitalsEvent>,
    pub kept_from_ms: Option<u64>,
}

/// Every sandbox's CPU and memory for its whole life, one directory each
/// under `root` (`vitals_file`, events.jsonl), and its current reading.
///
/// Two kinds of lock, never one across file I/O that another needs:
/// `state` holds only what is in memory (the current readings `list`
/// shows, and what the events say), for a moment at a time; each
/// sandbox's `files` lock is held while its files are appended to,
/// compacted, read or deleted, and by nothing else.
#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    state: Mutex<HashMap<WorkspaceId, Tracked>>,
    files: Mutex<HashMap<WorkspaceId, Arc<Mutex<()>>>>,
}

/// What dined knows of a sandbox without reading its files.
#[derive(Debug, Default, Clone, Copy)]
struct Tracked {
    /// Whether its events say it runs, and its limit from then on: read
    /// from events.jsonl once, then kept up to date.
    running: bool,
    limit_mib: Option<u32>,
    latest: Option<Vitals>,
}

/// Events: one JSON line each, forever.
const EVENTS: &str = "events.jsonl";
/// The most points one answer has.
const MAX_POINTS: u32 = 5000;
const DEFAULT_POINTS: u32 = 1000;

impl Store {
    pub fn new(root: PathBuf) -> Store {
        Store {
            root,
            state: Mutex::default(),
            files: Mutex::default(),
        }
    }

    /// Where sandbox `id`'s files are.
    pub fn dir(&self, id: &WorkspaceId) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// The sandboxes that have history on disk.
    pub fn on_disk(&self) -> Vec<WorkspaceId> {
        std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .collect()
    }

    /// Sandbox `id`'s files lock.
    fn files_of(&self, id: &WorkspaceId) -> Arc<Mutex<()>> {
        self.files
            .lock()
            .unwrap()
            .entry(id.clone())
            .or_default()
            .clone()
    }

    /// What the sandbox's events say, read from its files the first time;
    /// called with its files lock held.
    fn tracked(&self, id: &WorkspaceId) -> Tracked {
        if let Some(t) = self.state.lock().unwrap().get(id) {
            return *t;
        }
        let mut t = Tracked::default();
        for e in read_events(&self.dir(id)) {
            match e.kind {
                VitalsEventKind::Start => {
                    t.running = true;
                    t.limit_mib = e.memory_limit_mib.or(t.limit_mib);
                }
                VitalsEventKind::Stop => t.running = false,
                VitalsEventKind::Resize => t.limit_mib = e.memory_limit_mib,
                VitalsEventKind::Oom => {}
            }
        }
        *self.state.lock().unwrap().entry(id.clone()).or_insert(t)
    }

    /// What the sampler saw of sandbox `id` now: whether it runs, its size,
    /// and its reading if msb reported one. Notes starts, stops and
    /// resizes, and keeps the reading.
    pub fn observe(
        &self,
        id: &WorkspaceId,
        running: bool,
        size_mib: u32,
        reading: Option<Vitals>,
        now_ms: u64,
    ) -> std::io::Result<()> {
        let files = self.files_of(id);
        let _files = files.lock().unwrap();
        let mut t = self.tracked(id);
        let mut events = Vec::new();
        if running && !t.running {
            let limit = reading.and_then(|r| r.memory_limit_mib).unwrap_or(size_mib);
            t.limit_mib = Some(limit);
            events.push(event(now_ms, VitalsEventKind::Start, None, Some(limit)));
        } else if !running && t.running {
            events.push(event(now_ms, VitalsEventKind::Stop, None, None));
        }
        t.running = running;
        if let Some(limit) = reading.and_then(|r| r.memory_limit_mib)
            && running
            && t.limit_mib != Some(limit)
        {
            t.limit_mib = Some(limit);
            events.push(event(now_ms, VitalsEventKind::Resize, None, Some(limit)));
        }
        let reading = reading.filter(|_| running);
        if !running {
            t.latest = None;
        } else if reading.is_some() {
            t.latest = reading;
        }
        self.state.lock().unwrap().insert(id.clone(), t);
        let dir = self.dir(id);
        if !events.is_empty() || reading.is_some() {
            make_dir(&dir)?;
        }
        append_events(&dir, &events)?;
        if let Some(r) = reading {
            vitals_file::append(&dir.join(vitals_file::FULL), &[vitals_file::Full::of(&r)])?;
        }
        Ok(())
    }

    /// Notes an out-of-memory kill of `process` in sandbox `id`.
    pub fn oom(&self, id: &WorkspaceId, at_ms: u64, process: &str) -> std::io::Result<()> {
        let files = self.files_of(id);
        let _files = files.lock().unwrap();
        let dir = self.dir(id);
        make_dir(&dir)?;
        append_events(
            &dir,
            &[event(
                at_ms,
                VitalsEventKind::Oom,
                Some(process.to_owned()),
                None,
            )],
        )
    }

    /// Sandbox `id`'s newest reading, if it runs and the reading is under
    /// `FRESH_MS` old. Never waits for its files.
    pub fn latest(&self, id: &WorkspaceId, now_ms: u64) -> Option<Vitals> {
        let v = self.state.lock().unwrap().get(id)?.latest?;
        (now_ms.saturating_sub(v.at_ms) < FRESH_MS).then_some(v)
    }

    /// Folds sandbox `id`'s old readings into minutes and drops old minutes
    /// (`vitals_file::compact`).
    pub fn compact(&self, id: &WorkspaceId, now_s: u32) -> std::io::Result<()> {
        let files = self.files_of(id);
        let _files = files.lock().unwrap();
        vitals_file::compact(&self.dir(id), now_s)
    }

    /// Deletes sandbox `id`'s history.
    pub fn remove(&self, id: &WorkspaceId) {
        let files = self.files_of(id);
        let _files = files.lock().unwrap();
        self.state.lock().unwrap().remove(id);
        let _ = std::fs::remove_dir_all(self.dir(id));
        self.files.lock().unwrap().remove(id);
    }

    /// Sandbox `id` from `from_ms` (default: 15 minutes ago, every
    /// reading) to `to_ms` (default now), in at most `max_points` (default
    /// 1000, at most 5000).
    pub fn query(
        &self,
        id: &WorkspaceId,
        from_ms: Option<u64>,
        to_ms: Option<u64>,
        max_points: Option<u32>,
        now_ms: u64,
    ) -> std::io::Result<Answer> {
        let dir = self.dir(id);
        let to_ms = to_ms.unwrap_or(now_ms);
        let (from_ms, max_points) = match from_ms {
            Some(f) => (f, max_points.unwrap_or(DEFAULT_POINTS).clamp(1, MAX_POINTS)),
            None => (now_ms.saturating_sub(WINDOW_MS) + 1, u32::MAX),
        };
        let secs = |ms: u64| u32::try_from(ms / 1000).unwrap_or(u32::MAX);
        // Read whole: never between a compaction's steps or mid-append.
        let (series, all) = {
            let files = self.files_of(id);
            let _files = files.lock().unwrap();
            let series = vitals_file::range(
                &dir,
                secs(from_ms.saturating_add(999)),
                secs(to_ms),
                max_points,
            )?;
            (series, read_events(&dir))
        };
        let step_ms = u64::from(series.step_s) * 1000;
        let samples = series
            .points
            .iter()
            .map(|p| {
                let at_ms = u64::from(p.at_s) * 1000;
                // The limit in effect at the point's end.
                let end = at_ms + step_ms.max(1000);
                let limit = all
                    .iter()
                    .filter(|e| e.at_ms < end)
                    .filter(|e| matches!(e.kind, VitalsEventKind::Start | VitalsEventKind::Resize))
                    .filter_map(|e| e.memory_limit_mib)
                    .next_back();
                let milli = |c: Option<u16>| c.map(|c| u32::from(c) * 10);
                let spans = step_ms > 0;
                Vitals {
                    at_ms,
                    memory_mib: p.memory_avg_mib,
                    memory_limit_mib: limit,
                    cpu_milli: milli(p.cpu_avg_centi),
                    memory_max_mib: p.memory_max_mib.filter(|_| spans),
                    cpu_max_milli: milli(p.cpu_max_centi).filter(|_| spans),
                }
            })
            .collect();
        let events: Vec<VitalsEvent> = all
            .into_iter()
            .filter(|e| e.at_ms >= from_ms && e.at_ms <= to_ms)
            .collect();
        Ok(Answer {
            step_ms,
            samples,
            ooms: events
                .iter()
                .filter(|e| e.kind == VitalsEventKind::Oom)
                .map(|e| e.at_ms)
                .collect(),
            events,
            kept_from_ms: series.kept_from_s.map(|s| u64::from(s) * 1000),
        })
    }
}

/// A sandbox's directory, private to dine's user like its other state.
fn make_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

fn event(
    at_ms: u64,
    kind: VitalsEventKind,
    process: Option<String>,
    memory_limit_mib: Option<u32>,
) -> VitalsEvent {
    VitalsEvent {
        at_ms,
        kind,
        process,
        memory_limit_mib,
    }
}

/// The events of the sandbox in `dir`, oldest first; a line cut short by a
/// crash is skipped.
fn read_events(dir: &Path) -> Vec<VitalsEvent> {
    std::fs::read_to_string(dir.join(EVENTS))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds `events` to the sandbox's events.jsonl, first cutting off a line
/// cut short by a crash.
fn append_events(dir: &Path, events: &[VitalsEvent]) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    if events.is_empty() {
        return Ok(());
    }
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(EVENTS))?;
    let mut text = Vec::new();
    f.read_to_end(&mut text)?;
    let whole = text.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    if whole != text.len() {
        f.set_len(whole as u64)?;
    }
    let mut out = Vec::new();
    for e in events {
        serde_json::to_writer(&mut out, e)?;
        out.push(b'\n');
    }
    f.seek(SeekFrom::Start(whole as u64))?;
    f.write_all(&out)
}

/// `--range` of `dine ls` and `dine vitals`: `1h`, `24h`, `7d`, `30d` or
/// `all`, as the Unix ms it starts at.
pub fn range_from(range: &str, now_ms: u64) -> Result<u64, String> {
    const H: u64 = 3_600_000;
    let back = match range {
        "1h" => H,
        "24h" => 24 * H,
        "7d" => 7 * 24 * H,
        "30d" => 30 * 24 * H,
        "all" => return Ok(0),
        _ => {
            return Err(format!(
                "unknown range {range:?}: use 1h, 24h, 7d, 30d or all"
            ));
        }
    };
    Ok(now_ms.saturating_sub(back))
}

/// `dine ls --range`'s PEAK (the most memory in use) and AVG CPU (cores)
/// over `samples`.
pub fn summary_cells(samples: &[Vitals]) -> (String, String) {
    let peak = samples
        .iter()
        .filter_map(|v| v.memory_max_mib.or(v.memory_mib))
        .max();
    let mut cpu = vitals_file::Mean::default();
    for v in samples {
        cpu.add(v.cpu_milli.map(u64::from), 1);
    }
    (
        peak.map_or("-".into(), size),
        cpu.avg().map_or("-".into(), |m| cores(m as u32)),
    )
}
