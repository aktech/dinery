//! The network audit log on disk (docs/notes/net-audit.md).
//!
//! Each writer (the egress proxy, dined) keeps its own hash chain in its
//! own files under `netlog/`: one line per record, `<hash> <body>`, where
//! the body is the record's JSON with its writer, its number in the chain
//! and the previous line's hash, and the hash is SHA-256 of the body. A
//! line changed, removed or put in shows in [`verify`]. A writer's first
//! record names the last hash of every other chain it found, so a chain
//! removed whole shows too.
//!
//! Records go through a bounded queue to one thread that writes them:
//! traffic never waits for the disk. A record the queue or the disk
//! cannot take is counted and the count written as a `loss` record as
//! soon as one can be written, so no record goes missing unseen.
//!
//! Files are per hour (`<YYYYMMDDHH>-<writer>-<n>.log`, a new `n` past
//! `max_file_bytes`); files older than the retention are removed, and the
//! last hash of each removed file is written as a `pruned` record.

use dine_proto::netaudit::{Event, NetQuery, Record};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static DINED: std::sync::OnceLock<Writer> = std::sync::OnceLock::new();

/// dined's own chain, for the calls its proxies make for sandboxes; set
/// once when dined starts (`set_dined`).
pub fn dined() -> Option<&'static Writer> {
    DINED.get()
}

/// Starts dined's chain under `data`, once.
pub fn set_dined(data: &Path, key: Option<LogKey>) -> std::io::Result<()> {
    if DINED.get().is_none() {
        let w = Writer::start(
            &data.join(DIR),
            "dined",
            Opts {
                key,
                ..Opts::default()
            },
        )?;
        let _ = DINED.set(w);
    }
    Ok(())
}

/// The directory under dined's data directory.
pub const DIR: &str = "netlog";

/// How many days records are kept when nothing else is set.
pub const DEFAULT_RETENTION_DAYS: u32 = 90;

const HOUR_MS: u64 = 3_600_000;

#[derive(Debug, Clone)]
pub struct Opts {
    /// Records waiting for the disk before more are counted as lost.
    pub queue: usize,
    pub max_file_bytes: u64,
    pub retention_days: u32,
    /// How often written records are synced to the disk.
    pub sync_every: Duration,
    /// The key the chain's hashes are made with (HMAC-SHA256), so a line
    /// cannot be made again by someone who can write the files but does
    /// not hold the key; none: plain SHA-256.
    pub key: Option<LogKey>,
}

/// A chain key; never printed.
#[derive(Clone)]
pub struct LogKey(pub Vec<u8>);

impl std::fmt::Debug for LogKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LogKey(..)")
    }
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            queue: 65_536,
            max_file_bytes: 64 << 20,
            retention_days: DEFAULT_RETENTION_DAYS,
            sync_every: Duration::from_secs(1),
            key: None,
        }
    }
}

/// A line's body: the record and where it sits in its chain.
#[derive(Debug, Serialize, Deserialize)]
struct Body {
    w: String,
    seq: u64,
    prev: String,
    /// Its hash is keyed (`Opts::key`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    k: bool,
    #[serde(flatten)]
    rec: Record,
}

enum Msg {
    Rec(Box<Record>),
    Flush(std::sync::mpsc::Sender<()>),
}

/// A chain's writer. Cloning shares it.
#[derive(Clone)]
pub struct Writer {
    inner: Arc<Inner>,
}

struct Inner {
    tx: Mutex<Option<SyncSender<Msg>>>,
    /// Records the queue refused, not yet written down as a loss.
    dropped: Arc<AtomicU64>,
    /// Every record lost since the writer started.
    lost_total: Arc<AtomicU64>,
    id: String,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    #[cfg(test)]
    gate: Arc<Mutex<()>>,
}

impl Writer {
    /// Starts writer `role` (`egress`, `dined`) on `dir`: a new chain,
    /// named for the role, the time and this process.
    pub fn start(dir: &Path, role: &str, opts: Opts) -> std::io::Result<Writer> {
        let id = format!("{role}.{}.{}", now_ms(), std::process::id());
        Writer::start_as(dir, &id, opts)
    }

    fn start_as(dir: &Path, id: &str, opts: Opts) -> std::io::Result<Writer> {
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
        let anchors = chain_heads(dir)
            .into_iter()
            .filter(|(w, _)| w != id)
            .collect();
        let (tx, rx) = std::sync::mpsc::sync_channel(opts.queue.max(1));
        let dropped = Arc::new(AtomicU64::new(0));
        let lost_total = Arc::new(AtomicU64::new(0));
        #[cfg(test)]
        let gate = Arc::new(Mutex::new(()));
        let mut chain = Chain {
            dir: dir.to_path_buf(),
            id: id.to_string(),
            opts,
            seq: 0,
            prev: String::new(),
            file: None,
            lost_unwritten: 0,
            dropped: dropped.clone(),
            lost_total: lost_total.clone(),
            last_sync: Instant::now(),
            dirty: false,
            last_prune_hour: 0,
            #[cfg(test)]
            gate: gate.clone(),
        };
        chain.append(Record {
            at_ms: now_ms(),
            sandbox: String::new(),
            owner: String::new(),
            ev: Event::Open {
                writer: id.to_string(),
                anchors,
            },
        });
        chain.sync();
        let thread = std::thread::Builder::new()
            .name("netlog".into())
            .spawn(move || chain.run(rx))?;
        Ok(Writer {
            inner: Arc::new(Inner {
                tx: Mutex::new(Some(tx)),
                dropped,
                lost_total,
                id: id.to_string(),
                thread: Mutex::new(Some(thread)),
                #[cfg(test)]
                gate,
            }),
        })
    }

    /// Queues `r`; never waits. A full queue counts it as lost.
    pub fn log(&self, r: Record) {
        let tx = self.inner.tx.lock().unwrap().clone();
        let sent = match tx {
            Some(tx) => match tx.try_send(Msg::Rec(Box::new(r))) {
                Ok(()) => true,
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
            },
            None => false,
        };
        if !sent {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
            self.inner.lost_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Waits until everything queued so far is written and synced.
    pub fn flush(&self) {
        let tx = self.inner.tx.lock().unwrap().clone();
        if let Some(tx) = tx {
            let (done, wait) = std::sync::mpsc::channel();
            if tx.send(Msg::Flush(done)).is_ok() {
                let _ = wait.recv_timeout(Duration::from_secs(30));
            }
        }
    }

    /// Writes everything queued, syncs and stops the thread.
    pub fn close(&self) {
        self.flush();
        self.inner.tx.lock().unwrap().take();
        if let Some(t) = self.inner.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }

    /// Records lost since this writer started (queue full, disk refused).
    pub fn lost(&self) -> u64 {
        self.inner.lost_total.load(Ordering::Relaxed)
    }

    pub fn id(&self) -> &str {
        &self.inner.id
    }

    /// Holds the writing thread until the guard drops (tests).
    #[cfg(test)]
    fn pause(&self) -> std::sync::MutexGuard<'_, ()> {
        self.inner.gate.lock().unwrap()
    }
}

struct Chain {
    dir: PathBuf,
    id: String,
    opts: Opts,
    seq: u64,
    prev: String,
    /// The open file: its hour, number and size.
    file: Option<(u64, u32, u64, std::io::BufWriter<std::fs::File>)>,
    /// Records the disk refused, not yet written down as a loss.
    lost_unwritten: u64,
    dropped: Arc<AtomicU64>,
    lost_total: Arc<AtomicU64>,
    last_sync: Instant,
    dirty: bool,
    last_prune_hour: u64,
    #[cfg(test)]
    gate: Arc<Mutex<()>>,
}

impl Chain {
    fn run(mut self, rx: Receiver<Msg>) {
        loop {
            let msg = rx.recv_timeout(self.opts.sync_every);
            #[cfg(test)]
            let gate = self.gate.clone();
            #[cfg(test)]
            let _held = gate.lock().unwrap();
            match msg {
                Ok(Msg::Rec(r)) => {
                    self.note_losses();
                    self.append(*r);
                }
                Ok(Msg::Flush(done)) => {
                    self.note_losses();
                    self.sync();
                    let _ = done.send(());
                }
                Err(RecvTimeoutError::Timeout) => self.note_losses(),
                Err(RecvTimeoutError::Disconnected) => {
                    self.note_losses();
                    self.sync();
                    return;
                }
            }
            if self.dirty && self.last_sync.elapsed() >= self.opts.sync_every {
                self.sync();
            }
            self.prune_hourly();
        }
    }

    /// Writes down losses counted since the last `loss` record.
    fn note_losses(&mut self) {
        let dropped = self.dropped.swap(0, Ordering::Relaxed) + self.lost_unwritten;
        if dropped == 0 {
            return;
        }
        self.lost_unwritten = 0;
        let rec = Record {
            at_ms: now_ms(),
            sandbox: String::new(),
            owner: String::new(),
            ev: Event::Loss { dropped },
        };
        if !self.write(rec) {
            // Not written: still owed, with the loss record itself not counted.
            self.lost_unwritten += dropped;
        }
    }

    fn append(&mut self, r: Record) {
        if !self.write(r) {
            self.lost_unwritten += 1;
            self.lost_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Writes one record at the end of the chain; false when the disk
    /// refused it (the chain is then as it was).
    fn write(&mut self, rec: Record) -> bool {
        let hour = rec.at_ms.max(now_ms()) / HOUR_MS * HOUR_MS;
        let body = Body {
            w: self.id.clone(),
            seq: self.seq,
            prev: self.prev.clone(),
            k: self.opts.key.is_some(),
            rec,
        };
        let text = serde_json::to_string(&body).expect("plain data");
        let hash = line_hash(self.opts.key.as_ref(), text.as_bytes());
        let line = format!("{hash} {text}\n");
        let Some(file) = self.file_for(hour, line.len() as u64) else {
            return false;
        };
        if file
            .3
            .write_all(line.as_bytes())
            .and_then(|_| file.3.flush())
            .is_err()
        {
            // A partial line breaks the chain where the disk failed: start a
            // new file so the rest stays whole.
            self.file = None;
            return false;
        }
        file.2 += line.len() as u64;
        self.seq += 1;
        self.prev = hash;
        self.dirty = true;
        true
    }

    /// The file a line of `len` bytes in `hour` goes to.
    fn file_for(
        &mut self,
        hour: u64,
        len: u64,
    ) -> Option<&mut (u64, u32, u64, std::io::BufWriter<std::fs::File>)> {
        let next = match &self.file {
            Some((h, n, size, _)) if *h == hour => {
                (*size + len > self.opts.max_file_bytes && *size > 0).then_some(n + 1)
            }
            Some(_) | None => Some(0),
        };
        if let Some(mut n) = next {
            if self.file.as_ref().is_some_and(|f| f.0 == hour) {
                // n is already the next number.
            } else {
                n = next_number(&self.dir, hour, &self.id);
            }
            self.sync();
            let path = self.dir.join(file_name(hour, &self.id, n));
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .ok()?;
            self.file = Some((hour, n, 0, std::io::BufWriter::new(f)));
        }
        self.file.as_mut()
    }

    fn sync(&mut self) {
        if let Some(f) = &mut self.file {
            let _ = f.3.flush();
            let _ = f.3.get_ref().sync_data();
        }
        self.dirty = false;
        self.last_sync = Instant::now();
    }

    fn prune_hourly(&mut self) {
        let hour = now_ms() / HOUR_MS;
        if hour == self.last_prune_hour {
            return;
        }
        self.last_prune_hour = hour;
        self.prune(now_ms());
    }

    /// Removes files older than the retention and writes what went.
    fn prune(&mut self, now: u64) {
        let keep_from = now.saturating_sub(self.opts.retention_days as u64 * 24 * HOUR_MS);
        let mut gone = Vec::new();
        for (path, name) in files(&self.dir) {
            let Some((hour, _, _)) = parse_name(&name) else {
                continue;
            };
            if hour + HOUR_MS > keep_from {
                continue;
            }
            let last = last_hash(&path).unwrap_or_default();
            if std::fs::remove_file(&path).is_ok() {
                gone.push((name, last));
            }
        }
        if !gone.is_empty() {
            self.append(Record {
                at_ms: now_ms(),
                sandbox: String::new(),
                owner: String::new(),
                ev: Event::Pruned { files: gone },
            });
        }
    }
}

fn file_name(hour: u64, writer: &str, n: u32) -> String {
    let t = jiff::Timestamp::from_millisecond(hour as i64).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    format!("{}-{writer}-{n}.log", t.strftime("%Y%m%d%H"))
}

/// A file name's hour (Unix ms), writer and number.
fn parse_name(name: &str) -> Option<(u64, String, u32)> {
    let stem = name.strip_suffix(".log")?;
    let (hour, rest) = stem.split_once('-')?;
    let (writer, n) = rest.rsplit_once('-')?;
    let t = jiff::civil::DateTime::strptime("%Y%m%d%H", hour).ok()?;
    let ms = t
        .to_zoned(jiff::tz::TimeZone::UTC)
        .ok()?
        .timestamp()
        .as_millisecond();
    Some((ms as u64, writer.to_string(), n.parse().ok()?))
}

fn next_number(dir: &Path, hour: u64, writer: &str) -> u32 {
    files(dir)
        .iter()
        .filter_map(|(_, n)| parse_name(n))
        .filter(|(h, w, _)| *h == hour && w == writer)
        .map(|(_, _, n)| n + 1)
        .max()
        .unwrap_or(0)
}

/// The log files in `dir`, sorted by hour, then writer, then number.
fn files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String, (u64, String, u32))> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let key = parse_name(&name)?;
            Some((e.path(), name, key))
        })
        .collect();
    out.sort_by(|a, b| a.2.cmp(&b.2));
    out.into_iter().map(|(p, n, _)| (p, n)).collect()
}

fn last_hash(path: &Path) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    std::io::BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| l.split_once(' ').map(|(h, _)| h.to_string()))
        .last()
}

/// The last hash of every chain in `dir`.
fn chain_heads(dir: &Path) -> Vec<(String, String)> {
    let mut heads: BTreeMap<String, String> = BTreeMap::new();
    for (path, name) in files(dir) {
        if let (Some((_, w, _)), Some(h)) = (parse_name(&name), last_hash(&path)) {
            heads.insert(w, h);
        }
    }
    heads.into_iter().collect()
}

/// A line's hash: HMAC-SHA256 under `key`, else SHA-256.
fn line_hash(key: Option<&LogKey>, b: &[u8]) -> String {
    match key {
        Some(k) => {
            use hmac::{KeyInit, Mac};
            let mut m = <hmac::Hmac<sha2::Sha256> as KeyInit>::new_from_slice(&k.0)
                .expect("any key length");
            m.update(b);
            m.finalize()
                .into_bytes()
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect()
        }
        None => sha256_hex(b),
    }
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What [`read`] found.
#[derive(Debug, Default)]
pub struct Found {
    /// The matching records, oldest first: at most `q.limit()`, the newest.
    pub records: Vec<Record>,
    /// More matched than `records` holds.
    pub more: bool,
    /// Records lost in the time asked about, by every writer.
    pub lost: u64,
}

/// The records matching `q` that `allow` lets through.
pub fn read(dir: &Path, q: &NetQuery, mut allow: impl FnMut(&Record) -> bool) -> Found {
    let limit = q.limit();
    let mut out = std::collections::VecDeque::with_capacity(limit.min(4096));
    let (mut more, mut lost) = (false, 0);
    for_each(dir, q.since_ms, q.until_ms, |r| {
        if let Event::Loss { dropped } = r.ev
            && q.since_ms.is_none_or(|t| r.at_ms >= t)
            && q.until_ms.is_none_or(|t| r.at_ms < t)
        {
            lost += dropped;
        }
        if q.matches(&r) && allow(&r) {
            if out.len() == limit {
                out.pop_front();
                more = true;
            }
            out.push_back(r);
        }
    });
    Found {
        records: out.into(),
        more,
        lost,
    }
}

/// Calls `f` with every record in files that can hold times in
/// `[since, until)`, in file order. Lines that do not parse are skipped
/// ([`verify`] reports them).
pub fn for_each(dir: &Path, since: Option<u64>, until: Option<u64>, mut f: impl FnMut(Record)) {
    for (path, name) in files(dir) {
        let Some((hour, _, _)) = parse_name(&name) else {
            continue;
        };
        // A record is filed in the hour it was written, which is never
        // before the hour it happened.
        if until.is_some_and(|u| hour >= u + HOUR_MS) || since.is_some_and(|s| hour + HOUR_MS <= s)
        {
            continue;
        }
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        for line in std::io::BufReader::new(file).lines().map_while(Result::ok) {
            if let Some((_, body)) = line.split_once(' ')
                && let Ok(b) = serde_json::from_str::<Body>(body)
            {
                f(b.rec);
            }
        }
    }
}

pub use dine_proto::netaudit::Verified;

/// Checks every chain in `dir`: each line's hash, its link to the line
/// before, its number, and that every chain another names is there or was
/// pruned.
/// With `key` (the chains' key), each keyed line's hash is checked with
/// it, and a line not keyed is a fault: it could have been written by
/// anyone who can write the files. Without it, keyed lines are counted as
/// not checked.
pub fn verify(dir: &Path, key: Option<&LogKey>) -> Verified {
    let mut v = Verified::default();
    // Per chain: the next number and the hash the next line must name.
    let mut state: HashMap<String, (u64, String)> = HashMap::new();
    // What retention removed, from every file first: a chain's next file
    // is read before the newer one that says its older ones went.
    let mut pruned: std::collections::HashSet<String> = Default::default();
    for_each(dir, None, None, |r| {
        if let Event::Pruned { files } = r.ev {
            pruned.extend(files.into_iter().map(|(_, h)| h));
        }
    });
    let mut anchors: Vec<(String, String, String)> = Vec::new();
    let mut all_hashes: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    let mut seen_file = std::collections::HashSet::new();
    for (path, name) in files(dir) {
        v.files += 1;
        let Some((_, writer, _)) = parse_name(&name) else {
            continue;
        };
        seen_file.insert(name.clone());
        let Ok(file) = std::fs::File::open(&path) else {
            v.faults.push((name, 0, "unreadable".into()));
            continue;
        };
        for (i, line) in std::io::BufReader::new(file).lines().enumerate() {
            let n = i as u64 + 1;
            let Ok(line) = line else {
                v.faults.push((name.clone(), n, "unreadable line".into()));
                continue;
            };
            let Some((hash, body)) = line.split_once(' ') else {
                v.faults.push((name.clone(), n, "no hash".into()));
                continue;
            };
            let Ok(b) = serde_json::from_str::<Body>(body) else {
                v.faults.push((name.clone(), n, "not a record".into()));
                continue;
            };
            let bad = match key {
                Some(k) if b.k => line_hash(Some(k), body.as_bytes()) != hash,
                Some(_) => {
                    v.faults
                        .push((name.clone(), n, "a line without the chains' key".into()));
                    false
                }
                None if b.k => {
                    v.unchecked += 1;
                    false
                }
                None => sha256_hex(body.as_bytes()) != hash,
            };
            if bad {
                v.faults
                    .push((name.clone(), n, "hash does not match the line".into()));
            }
            v.records += 1;
            if b.w != writer {
                v.faults
                    .push((name.clone(), n, "line of another chain".into()));
            }
            match state.get(&b.w) {
                None => {
                    let starts = b.seq == 0 && b.prev.is_empty();
                    if !starts && !pruned.contains(&b.prev) {
                        v.faults
                            .push((name.clone(), n, "chain starts mid-way".into()));
                    }
                }
                Some((seq, prev)) => {
                    if b.seq != *seq || &b.prev != prev {
                        v.faults.push((
                            name.clone(),
                            n,
                            format!("missing or moved lines before this one (expected {seq})"),
                        ));
                    }
                }
            }
            match &b.rec.ev {
                Event::Loss { dropped } => v.lost += dropped,
                Event::Open { anchors: a, .. } => {
                    for (w, h) in a {
                        anchors.push((name.clone(), w.clone(), h.clone()));
                    }
                }
                _ => {}
            }
            all_hashes
                .entry(b.w.clone())
                .or_default()
                .insert(hash.to_string());
            state.insert(b.w.clone(), (b.seq + 1, hash.to_string()));
        }
    }
    v.chains = state.len();
    for (file, writer, hash) in anchors {
        let present = all_hashes.get(&writer).is_some_and(|h| h.contains(&hash));
        if !present && !pruned.contains(&hash) {
            v.faults.push((
                file,
                1,
                format!("chain {writer} it names is gone or cut short"),
            ));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use dine_proto::netaudit::{Phase, Proto};

    fn conn(sandbox: &str, host: &str) -> Record {
        Record {
            at_ms: now_ms(),
            sandbox: sandbox.into(),
            owner: "alice@example.com".into(),
            ev: Event::Conn {
                id: 1,
                phase: Phase::Close,
                proto: Proto::Tcp,
                dst_ip: "192.0.2.1".into(),
                dst_port: 443,
                host: Some(host.into()),
                host_from: None,
                app: None,
                up: 1,
                down: 2,
                start_ms: 0,
                dur_ms: 3,
                error: None,
            },
        }
    }

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "netlog-test-{}-{}",
            std::process::id(),
            getrandom::u64().unwrap()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn all(dir: &Path) -> Vec<Record> {
        read(dir, &NetQuery::default(), |_| true).records
    }

    fn lines_of(dir: &Path) -> Vec<(PathBuf, Vec<String>)> {
        files(dir)
            .into_iter()
            .map(|(p, _)| {
                let t = std::fs::read_to_string(&p).unwrap();
                (p, t.lines().map(String::from).collect())
            })
            .collect()
    }

    #[test]
    fn records_read_back_filtered_and_the_chain_verifies() {
        let dir = tmp();
        let w = Writer::start(&dir, "egress", Opts::default()).unwrap();
        w.log(conn("a", "api.github.com"));
        w.log(conn("b", "example.com"));
        w.close();
        let q = NetQuery {
            sandbox: Some("a".into()),
            ..NetQuery::default()
        };
        let found = read(&dir, &q, |_| true);
        let got = found.records;
        assert_eq!(got.len(), 1);
        assert!(!found.more);
        assert_eq!(got[0].host(), Some("api.github.com"));
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert_eq!((v.records, v.chains, v.lost), (3, 1, 0));
    }

    #[test]
    fn a_changed_line_shows() {
        let dir = tmp();
        let w = Writer::start(&dir, "egress", Opts::default()).unwrap();
        w.log(conn("a", "api.github.com"));
        w.log(conn("a", "example.com"));
        w.close();
        let (path, lines) = &lines_of(&dir)[0];
        let mut lines = lines.clone();
        lines[1] = lines[1].replace("api.github.com", "api.gitlab.com");
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
        let v = verify(&dir, None);
        assert_eq!(v.faults.len(), 1, "{:?}", v.faults);
        assert_eq!(v.faults[0].1, 2);
    }

    #[test]
    fn a_removed_line_shows_even_with_its_hash_recomputed() {
        let dir = tmp();
        let w = Writer::start(&dir, "egress", Opts::default()).unwrap();
        for h in ["a.example", "b.example", "c.example"] {
            w.log(conn("a", h));
        }
        w.close();
        let (path, lines) = &lines_of(&dir)[0];
        let mut lines = lines.clone();
        lines.remove(2);
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
        let v = verify(&dir, None);
        assert!(
            v.faults.iter().any(|f| f.2.contains("missing")),
            "{:?}",
            v.faults
        );
    }

    #[test]
    fn a_chain_removed_whole_shows_in_the_next_writer() {
        let dir = tmp();
        let first = Writer::start_as(&dir, "egress.1.1", Opts::default()).unwrap();
        first.log(conn("a", "x.example"));
        first.close();
        let second = Writer::start_as(&dir, "egress.2.2", Opts::default()).unwrap();
        second.log(conn("a", "y.example"));
        second.close();
        assert!(verify(&dir, None).faults.is_empty());
        assert_eq!(all(&dir).iter().filter(|r| !r.is_meta()).count(), 2);
        for (p, n) in files(&dir) {
            if n.contains("egress.1.1") {
                std::fs::remove_file(p).unwrap();
            }
        }
        let v = verify(&dir, None);
        assert!(
            v.faults.iter().any(|f| f.2.contains("egress.1.1")),
            "{:?}",
            v.faults
        );
    }

    #[test]
    fn a_full_queue_never_waits_and_its_losses_are_written() {
        let dir = tmp();
        let w = Writer::start(
            &dir,
            "egress",
            Opts {
                queue: 2,
                ..Opts::default()
            },
        )
        .unwrap();
        {
            let _held = w.pause();
            let t = Instant::now();
            for _ in 0..50 {
                w.log(conn("a", "x.example"));
            }
            assert!(t.elapsed() < Duration::from_millis(500), "log never waits");
        }
        w.close();
        let kept = all(&dir)
            .iter()
            .filter(|r| matches!(r.ev, Event::Conn { .. }))
            .count() as u64;
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert!(v.lost > 0);
        assert_eq!(kept + v.lost, 50, "every record is either kept or counted");
        assert_eq!(w.lost(), v.lost);
    }

    #[test]
    fn records_the_disk_refuses_are_counted_and_written_later() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmp();
        let w = Writer::start(
            &dir,
            "egress",
            Opts {
                max_file_bytes: 1,
                ..Opts::default()
            },
        )
        .unwrap();
        w.flush();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        // Each record needs a new file, which the directory refuses.
        w.log(conn("a", "x.example"));
        w.log(conn("a", "y.example"));
        w.flush();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        w.log(conn("a", "z.example"));
        w.close();
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert_eq!(v.lost, 2);
        assert_eq!(w.lost(), 2);
    }

    #[test]
    fn retention_removes_old_files_and_says_so() {
        let dir = tmp();
        // A file from long ago, as an earlier writer left it.
        let old_hour = (now_ms() - 400 * 24 * HOUR_MS) / HOUR_MS * HOUR_MS;
        let old = Writer::start_as(&dir, "egress.0.0", Opts::default()).unwrap();
        old.close();
        let (p, _) = &files(&dir)[0];
        let renamed = dir.join(file_name(old_hour, "egress.0.0", 0));
        std::fs::rename(p, &renamed).unwrap();
        let w = Writer::start_as(&dir, "egress.9.9", Opts::default()).unwrap();
        w.log(conn("a", "x.example"));
        w.close();
        assert!(!renamed.exists(), "an old file goes");
        let pruned = all(&dir)
            .into_iter()
            .any(|r| matches!(&r.ev, Event::Pruned { files } if files.len() == 1));
        assert!(pruned);
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
    }

    #[test]
    fn a_long_running_chain_whose_oldest_file_went_still_verifies() {
        let dir = tmp();
        let w = Writer::start_as(&dir, "egress.5.5", Opts::default()).unwrap();
        w.log(conn("a", "x.example"));
        w.close();
        // That file is from long ago; the same chain goes on in a new one.
        let (p, _) = &files(&dir)[0];
        let old_hour = (now_ms() - 400 * 24 * HOUR_MS) / HOUR_MS * HOUR_MS;
        std::fs::rename(p, dir.join(file_name(old_hour, "egress.5.5", 0))).unwrap();
        let last = last_hash(&files(&dir)[0].0).unwrap();
        let mut chain = Chain {
            dir: dir.clone(),
            id: "egress.5.5".into(),
            opts: Opts::default(),
            seq: 2,
            prev: last,
            file: None,
            lost_unwritten: 0,
            dropped: Arc::default(),
            lost_total: Arc::default(),
            last_sync: Instant::now(),
            dirty: false,
            last_prune_hour: 0,
            gate: Arc::default(),
        };
        chain.append(conn("a", "y.example"));
        chain.prune(now_ms());
        chain.sync();
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
    }

    #[test]
    fn big_files_roll_over_and_the_chain_runs_across_them() {
        let dir = tmp();
        let w = Writer::start(
            &dir,
            "egress",
            Opts {
                max_file_bytes: 600,
                ..Opts::default()
            },
        )
        .unwrap();
        for _ in 0..10 {
            w.log(conn("a", "x.example"));
        }
        w.close();
        assert!(files(&dir).len() > 2);
        let v = verify(&dir, None);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert_eq!(v.records, 11);
    }

    #[test]
    fn a_keyed_chain_cannot_be_written_again_without_its_key() {
        let dir = tmp();
        let key = LogKey(b"0123456789abcdef0123456789abcdef".to_vec());
        let w = Writer::start(
            &dir,
            "egress",
            Opts {
                key: Some(key.clone()),
                ..Opts::default()
            },
        )
        .unwrap();
        w.log(conn("a", "api.github.com"));
        w.close();
        assert!(verify(&dir, Some(&key)).faults.is_empty());
        assert_eq!(verify(&dir, None).unchecked, 2, "no key: not checked");
        // Someone who can write the file changes a line and makes its hash
        // again, as an unkeyed chain would let them.
        let (path, lines) = &lines_of(&dir)[0];
        let mut lines = lines.clone();
        let body = lines[1]
            .split_once(' ')
            .unwrap()
            .1
            .replace("api.github.com", "api.gitlab.com");
        lines[1] = format!("{} {body}", sha256_hex(body.as_bytes()));
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
        let v = verify(&dir, Some(&key));
        assert_eq!(v.faults.len(), 1, "{:?}", v.faults);
    }

    #[test]
    fn names_hold_the_hour() {
        let hour = 1_795_910_400_000; // 2026-11-29T00:00Z
        let n = file_name(hour, "egress.1.2", 3);
        assert_eq!(n, "2026112900-egress.1.2-3.log");
        assert_eq!(parse_name(&n), Some((hour, "egress.1.2".into(), 3)));
    }
}
