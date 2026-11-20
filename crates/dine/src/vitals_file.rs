//! The files that keep a sandbox's CPU and memory for its whole life
//! (docs/usage.md#vitals): `full.bin`, every reading of the last day, and
//! `minutes.bin`, one point per minute (average and max) for 90 days.
//! Each starts with an 8-byte header (magic, kind, version) followed by
//! fixed-size little-endian records, oldest first. A record cut short by a
//! crash is ignored when read and cut off before the next append.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// One reading: `full.bin`'s 10-byte record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full {
    /// Unix seconds.
    pub at_s: u32,
    pub memory_mib: Option<u32>,
    /// Hundredths of a core.
    pub cpu_centi: Option<u16>,
}

/// One minute's readings summed up: `minutes.bin`'s 16-byte record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Minute {
    /// The minute's start, in Unix seconds.
    pub at_s: u32,
    pub memory_avg_mib: Option<u32>,
    pub memory_max_mib: Option<u32>,
    /// Hundredths of a core.
    pub cpu_avg_centi: Option<u16>,
    pub cpu_max_centi: Option<u16>,
}

/// A fixed-size record of one of the files.
pub trait Record: Sized + Copy {
    /// The header's kind byte.
    const KIND: u8;
    const SIZE: usize;
    fn at_s(&self) -> u32;
    fn encode(&self, out: &mut Vec<u8>);
    fn decode(b: &[u8]) -> Self;
}

/// The value that means "not measured".
const NO_U32: u32 = u32::MAX;
const NO_U16: u16 = u16::MAX;

fn put32(out: &mut Vec<u8>, v: Option<u32>) {
    out.extend_from_slice(&v.unwrap_or(NO_U32).to_le_bytes());
}

fn put16(out: &mut Vec<u8>, v: Option<u16>) {
    out.extend_from_slice(&v.unwrap_or(NO_U16).to_le_bytes());
}

fn get32(b: &[u8], at: usize) -> Option<u32> {
    let v = u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"));
    (v != NO_U32).then_some(v)
}

fn get16(b: &[u8], at: usize) -> Option<u16> {
    let v = u16::from_le_bytes(b[at..at + 2].try_into().expect("2 bytes"));
    (v != NO_U16).then_some(v)
}

impl Record for Full {
    const KIND: u8 = b'F';
    const SIZE: usize = 10;
    fn at_s(&self) -> u32 {
        self.at_s
    }
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.at_s.to_le_bytes());
        put32(out, self.memory_mib);
        put16(out, self.cpu_centi);
    }
    fn decode(b: &[u8]) -> Self {
        Full {
            at_s: get32(b, 0).unwrap_or(NO_U32),
            memory_mib: get32(b, 4),
            cpu_centi: get16(b, 8),
        }
    }
}

impl Record for Minute {
    const KIND: u8 = b'M';
    const SIZE: usize = 16;
    fn at_s(&self) -> u32 {
        self.at_s
    }
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.at_s.to_le_bytes());
        put32(out, self.memory_avg_mib);
        put32(out, self.memory_max_mib);
        put16(out, self.cpu_avg_centi);
        put16(out, self.cpu_max_centi);
    }
    fn decode(b: &[u8]) -> Self {
        Minute {
            at_s: get32(b, 0).unwrap_or(NO_U32),
            memory_avg_mib: get32(b, 4),
            memory_max_mib: get32(b, 8),
            cpu_avg_centi: get16(b, 12),
            cpu_max_centi: get16(b, 14),
        }
    }
}

/// The 8 bytes every file starts with.
const HEADER: usize = 8;
const VERSION: u8 = 1;

fn header<R: Record>() -> [u8; HEADER] {
    [b'd', b'i', b'n', b'e', b'v', R::KIND, VERSION, 0]
}

fn bad(what: &str, path: &Path) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("{}: {what}", path.display()),
    )
}

/// Adds `records` at the end of the file at `path`, making it with its
/// header if it is missing, and first cutting off a torn last record.
pub fn append<R: Record>(path: &Path, records: &[R]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let len = f.metadata()?.len() as usize;
    let mut out = Vec::with_capacity(HEADER + records.len() * R::SIZE);
    let end = if len < HEADER {
        // New, or torn while its header was written.
        f.set_len(0)?;
        out.extend_from_slice(&header::<R>());
        0
    } else {
        let mut h = [0; HEADER];
        f.read_exact(&mut h)?;
        if h != header::<R>() {
            return Err(bad("not this kind of vitals file", path));
        }
        let whole = HEADER + (len - HEADER) / R::SIZE * R::SIZE;
        if whole != len {
            f.set_len(whole as u64)?;
        }
        whole
    };
    for r in records {
        r.encode(&mut out);
    }
    f.seek(SeekFrom::Start(end as u64))?;
    f.write_all(&out)
}

/// Every whole record of the file at `path`; none when it is missing.
pub fn read<R: Record>(path: &Path) -> std::io::Result<Vec<R>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    if bytes.len() < HEADER {
        return Ok(Vec::new());
    }
    if bytes[..HEADER] != header::<R>() {
        return Err(bad("not this kind of vitals file", path));
    }
    Ok(bytes[HEADER..]
        .chunks_exact(R::SIZE)
        .map(R::decode)
        .collect())
}

impl Full {
    /// A reading as `full.bin` keeps it: whole seconds, and CPU in
    /// hundredths of a core (rounded, at most 655.34 cores).
    pub fn of(v: &dine_proto::Vitals) -> Full {
        Full {
            at_s: u32::try_from(v.at_ms / 1000).unwrap_or(u32::MAX - 1),
            memory_mib: v.memory_mib.map(|m| m.min(NO_U32 - 1)),
            cpu_centi: v.cpu_milli.map(|m| {
                u16::try_from(m.saturating_add(5) / 10).map_or(NO_U16 - 1, |c| c.min(NO_U16 - 1))
            }),
        }
    }
}

/// `readings` (oldest first) summed up per minute: the average and the
/// most of each, over the readings that measured it.
pub fn fold(readings: &[Full]) -> Vec<Minute> {
    let mut out: Vec<Minute> = Vec::new();
    let mut memory = Mean::default();
    let mut cpu = Mean::default();
    let mut at = None;
    let close = |at: u32, memory: &mut Mean, cpu: &mut Mean, out: &mut Vec<Minute>| {
        out.push(Minute {
            at_s: at,
            memory_avg_mib: memory.avg().map(|v| v as u32),
            memory_max_mib: memory.max.map(|v| v as u32),
            cpu_avg_centi: cpu.avg().map(|v| v as u16),
            cpu_max_centi: cpu.max.map(|v| v as u16),
        });
        *memory = Mean::default();
        *cpu = Mean::default();
    };
    for r in readings {
        let minute = r.at_s - r.at_s % 60;
        if let Some(a) = at
            && a != minute
        {
            close(a, &mut memory, &mut cpu, &mut out);
        }
        at = Some(minute);
        memory.add(r.memory_mib.map(u64::from), 1);
        cpu.add(r.cpu_centi.map(u64::from), 1);
    }
    if let Some(a) = at {
        close(a, &mut memory, &mut cpu, &mut out);
    }
    out
}

/// A weighted average and the most, of the values that were measured.
#[derive(Debug, Default, Clone, Copy)]
pub struct Mean {
    sum: u128,
    weight: u64,
    pub max: Option<u64>,
}

impl Mean {
    /// Counts `value` (if measured) `weight` times.
    pub fn add(&mut self, value: Option<u64>, weight: u64) {
        self.add_peak(value, value, weight);
    }

    /// Counts `avg` `weight` times and `peak` towards the most.
    pub fn add_peak(&mut self, avg: Option<u64>, peak: Option<u64>, weight: u64) {
        if let Some(v) = avg {
            self.sum += u128::from(v) * u128::from(weight);
            self.weight += weight;
        }
        if let Some(p) = peak.or(avg) {
            self.max = Some(self.max.map_or(p, |m| m.max(p)));
        }
    }

    /// Rounded; `None` when nothing was measured.
    pub fn avg(&self) -> Option<u64> {
        (self.weight > 0).then(|| {
            let w = u128::from(self.weight);
            ((self.sum + w / 2) / w) as u64
        })
    }
}

/// Every reading is kept for this long, then only its minute.
pub const FULL_KEEP_S: u32 = 24 * 3600;
/// Minutes are kept for this long.
pub const MINUTES_KEEP_S: u32 = 90 * 24 * 3600;
pub const FULL: &str = "full.bin";
pub const MINUTES: &str = "minutes.bin";

/// Folds the readings in `dir` older than a day (to the minute) into
/// minutes, keeps the rest, and drops minutes older than 90 days. Safe to
/// stop at any point: run again, it neither loses nor counts twice.
pub fn compact(dir: &Path, now_s: u32) -> std::io::Result<()> {
    let day_ago = now_s.saturating_sub(FULL_KEEP_S);
    let cut = day_ago - day_ago % 60;
    let full = read::<Full>(&dir.join(FULL))?;
    let recent = full.partition_point(|r| r.at_s < cut);
    let mut minutes = read::<Minute>(&dir.join(MINUTES))?;
    if recent > 0 {
        // Minutes already there were folded by a run cut short.
        let last = minutes.last().map(|m| m.at_s);
        let new: Vec<Minute> = fold(&full[..recent])
            .into_iter()
            .filter(|m| last.is_none_or(|l| m.at_s > l))
            .collect();
        append(&dir.join(MINUTES), &new)?;
        std::fs::File::open(dir.join(MINUTES))?.sync_all()?;
        minutes.extend(new);
        rewrite(&dir.join(FULL), &full[recent..])?;
    }
    let keep = minutes
        .partition_point(|m| u64::from(m.at_s) + u64::from(MINUTES_KEEP_S) <= u64::from(now_s));
    if keep > 0 {
        rewrite(&dir.join(MINUTES), &minutes[keep..])?;
    }
    Ok(())
}

/// Replaces the file at `path` with `records`, whole or not at all.
fn rewrite<R: Record>(path: &Path, records: &[R]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut out = Vec::with_capacity(HEADER + records.len() * R::SIZE);
    out.extend_from_slice(&header::<R>());
    for r in records {
        r.encode(&mut out);
    }
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&out)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    if let Some(parent) = path.parent() {
        std::fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}

/// How often a sandbox is read, in seconds: the time one reading stands for.
pub const READING_S: u32 = 3;

/// What `range` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    /// 0 when `points` are readings (average and max the same);
    /// otherwise each point sums up `step_s` seconds from its `at_s`.
    pub step_s: u32,
    pub points: Vec<Minute>,
    /// The earliest reading kept, in Unix seconds.
    pub kept_from_s: Option<u32>,
}

/// The readings in `dir` from `from_s` to `to_s` (both included), from
/// minutes where the readings are gone: every reading when they fit in
/// `max_points`, else at most `max_points` equal spans, each with its
/// average (weighted by time) and its most.
pub fn range(dir: &Path, from_s: u32, to_s: u32, max_points: u32) -> std::io::Result<Series> {
    let full = read::<Full>(&dir.join(FULL))?;
    let minutes = read::<Minute>(&dir.join(MINUTES))?;
    // Minutes only where no reading is left: never both for one minute.
    let first_full = full.first().map(|r| r.at_s);
    let minutes = &minutes[..minutes
        .partition_point(|m| first_full.is_none_or(|f| u64::from(m.at_s) + 60 <= u64::from(f)))];
    let kept_from_s = [minutes.first().map(|m| m.at_s), first_full]
        .into_iter()
        .flatten()
        .min();
    // Spans start at the first reading kept, not before.
    let from_s = from_s.max(kept_from_s.unwrap_or(from_s));
    let within = |at: u32| at >= from_s && at <= to_s;
    let old: Vec<Minute> = minutes.iter().filter(|m| within(m.at_s)).copied().collect();
    let new: Vec<Minute> = full
        .iter()
        .filter(|r| within(r.at_s))
        .map(|r| Minute {
            at_s: r.at_s,
            memory_avg_mib: r.memory_mib,
            memory_max_mib: r.memory_mib,
            cpu_avg_centi: r.cpu_centi,
            cpu_max_centi: r.cpu_centi,
        })
        .collect();
    let max_points = max_points.max(1);
    if old.is_empty() && new.len() <= max_points as usize {
        return Ok(Series {
            step_s: 0,
            points: new,
            kept_from_s,
        });
    }
    let span = u64::from(to_s.saturating_sub(from_s)) + 1;
    // Whole readings in a span, and whole minutes once minutes are used.
    let unit = if old.is_empty() { READING_S } else { 60 };
    let step = (span.div_ceil(u64::from(max_points)) as u32).next_multiple_of(unit);
    let mut spans: std::collections::BTreeMap<u32, (Mean, Mean)> = Default::default();
    let weighed = old
        .iter()
        .map(|m| (m, 60))
        .chain(new.iter().map(|r| (r, READING_S)));
    for (p, weight) in weighed {
        let (memory, cpu) = spans.entry((p.at_s - from_s) / step).or_default();
        let w = u64::from(weight);
        memory.add_peak(
            p.memory_avg_mib.map(u64::from),
            p.memory_max_mib.map(u64::from),
            w,
        );
        cpu.add_peak(
            p.cpu_avg_centi.map(u64::from),
            p.cpu_max_centi.map(u64::from),
            w,
        );
    }
    let points = spans
        .into_iter()
        .map(|(i, (memory, cpu))| Minute {
            at_s: from_s + i * step,
            memory_avg_mib: memory.avg().map(|v| v as u32),
            memory_max_mib: memory.max.map(|v| v as u32),
            cpu_avg_centi: cpu.avg().map(|v| v as u16),
            cpu_max_centi: cpu.max.map(|v| v as u16),
        })
        .collect();
    Ok(Series {
        step_s: step,
        points,
        kept_from_s,
    })
}
