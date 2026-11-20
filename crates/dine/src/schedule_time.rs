//! Wall-clock times in a person's time zone, for `dine schedule`.

use jiff::{Timestamp, civil::DateTime, tz::TimeZone};

fn zone(name: &str) -> anyhow::Result<TimeZone> {
    TimeZone::get(name)
        .map_err(|_| anyhow::anyhow!("{name:?} is not a time zone name like Europe/Lisbon"))
}

pub fn zone_ok(name: &str) -> bool {
    zone(name).is_ok()
}

/// The Unix time at which `text` ("2026-11-24 09:00") is on the clock in `tz`.
pub fn local_to_unix(text: &str, tz: &str) -> anyhow::Result<u64> {
    let tz = zone(tz)?;
    let text = text.trim().replacen(' ', "T", 1);
    let civil: DateTime = text
        .parse()
        .or_else(|_| format!("{text}:00").parse())
        .map_err(|_| anyhow::anyhow!("{text:?} is not a time like \"2026-11-24 09:00\""))?;
    let at = civil.to_zoned(tz)?.timestamp().as_second();
    u64::try_from(at).map_err(|_| anyhow::anyhow!("that time is before 1970"))
}

/// `2026-07-01 09:00 WEST`: `unix` on the clock in `tz`.
pub fn unix_to_local(unix: u64, tz: &str) -> String {
    let Some(tz) = zone(tz).ok() else {
        return format!("{unix}");
    };
    Timestamp::from_second(unix as i64)
        .map(|t| t.to_zoned(tz).strftime("%Y-%m-%d %H:%M %Z").to_string())
        .unwrap_or_else(|_| format!("{unix}"))
}

/// This computer's time zone: `$TZ`, else the zone `/etc/localtime` points
/// at, else UTC.
pub fn local_zone() -> String {
    let named = std::env::var("TZ").ok().filter(|t| zone_ok(t));
    let linked = || {
        let target = std::fs::read_link("/etc/localtime").ok()?;
        let s = target.to_str()?;
        let name = s.split_once("zoneinfo/")?.1.to_owned();
        zone_ok(&name).then_some(name)
    };
    named.or_else(linked).unwrap_or_else(|| "UTC".into())
}
