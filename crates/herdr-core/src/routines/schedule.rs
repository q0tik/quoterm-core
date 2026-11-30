//! When a routine runs: `every` (presets or 5 cron fields, local time) or
//! `once` (ISO 8601), and what to do about runs missed while the Mac slept.
//! Pure: local time comes in as a function from UTC seconds to its offset.

/// UTC seconds → that moment's offset from UTC in seconds.
pub type Offset<'a> = &'a dyn Fn(i64) -> i32;

/// Within this of its time a run is on time, whatever `missed` says.
pub const ON_TIME_MS: u64 = 2 * 60_000;
/// `missed: once` still runs the latest missed run this late.
pub const MISSED_WINDOW_MS: u64 = 6 * 3_600_000;

/// Five cron fields as sets: bit n set = value n matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    /// Day of month or of week left as `*`: with both given, either matches.
    any_day: bool,
    any_weekday: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    Every(Cron),
    /// UTC ms.
    Once(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missed {
    Once,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Wait,
    /// Run now for this time.
    Run {
        slot_ms: u64,
    },
    /// Too late: `slots` runs missed, the latest at `slot_ms`.
    Skip {
        slot_ms: u64,
        slots: u32,
    },
}

const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// `hourly`, `daily HH:MM`, `weekdays HH:MM`, `weekly mon HH:MM` or 5 cron fields.
pub fn parse_every(text: &str) -> Result<Cron, String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = |hm: &str| -> Result<(u32, u32), String> {
        let (h, m) = hm.split_once(':').ok_or_else(|| format!("{hm:?} is not HH:MM"))?;
        match (h.parse::<u32>(), m.parse::<u32>()) {
            (Ok(h), Ok(min)) if h < 24 && min < 60 && m.len() == 2 => Ok((h, min)),
            _ => Err(format!("{hm:?} is not a time of day (HH:MM)")),
        }
    };
    let line = match words.as_slice() {
        ["hourly"] => "0 * * * *".to_string(),
        ["daily", hm] => at(hm).map(|(h, m)| format!("{m} {h} * * *"))?,
        ["weekdays", hm] => at(hm).map(|(h, m)| format!("{m} {h} * * 1-5"))?,
        ["weekly", day, hm] if WEEKDAYS.contains(&day.to_lowercase().as_str()) => {
            at(hm).map(|(h, m)| format!("{m} {h} * * {day}"))?
        }
        [_, _, _, _, _] => text.to_string(),
        _ => {
            return Err(format!(
                "{text:?}: use hourly, daily HH:MM, weekdays HH:MM, weekly mon HH:MM or 5 cron fields"
            ));
        }
    };
    let f: Vec<&str> = line.split_whitespace().collect();
    let field = |i: usize, lo: u32, hi: u32, names: &[&str]| field(f[i], lo, hi, names);
    let weekdays = field(4, 0, 7, &WEEKDAYS)?;
    Ok(Cron {
        minutes: field(0, 0, 59, &[])?,
        hours: field(1, 0, 23, &[])? as u32,
        days: field(2, 1, 31, &[])? as u32,
        months: field(3, 1, 12, &MONTHS)? as u16,
        // 7 is Sunday too.
        weekdays: ((weekdays | weekdays >> 7) & 0x7f) as u8,
        any_day: f[2].starts_with('*'),
        any_weekday: f[4].starts_with('*'),
    })
}

/// One cron field: `*`, `5`, `1-5`, `*/15`, `9-17/2`, lists of those; names
/// where given (the first name is `lo`).
fn field(text: &str, lo: u32, hi: u32, names: &[&str]) -> Result<u64, String> {
    let value = |s: &str| -> Result<u32, String> {
        let n = names.iter().position(|n| n.eq_ignore_ascii_case(s)).map(|i| i as u32 + lo);
        n.or_else(|| s.parse().ok())
            .filter(|n| (lo..=hi).contains(n))
            .ok_or_else(|| format!("{s:?} is not in {lo}-{hi}"))
    };
    let mut bits = 0u64;
    for item in text.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((r, s)) => {
                (r, s.parse::<u32>().ok().filter(|s| *s > 0).ok_or_else(|| format!("bad step in {item:?}"))?)
            }
            None => (item, 1),
        };
        let (from, to) = match range.split_once('-') {
            _ if range == "*" => (lo, hi),
            Some((a, b)) => (value(a)?, value(b)?),
            None if step > 1 => (value(range)?, hi),
            None => (value(range)?, value(range)?),
        };
        if from > to {
            return Err(format!("{item:?} runs backwards"));
        }
        for n in (from..=to).step_by(step as usize) {
            bits |= 1 << n;
        }
    }
    Ok(bits)
}

/// ISO 8601: `2026-12-12`, `2026-12-12T10:00[:SS]`, with `Z` or `±HH:MM`;
/// without a zone, local time.
pub fn parse_once(text: &str, offset: Offset) -> Result<u64, String> {
    let bad = || format!("{text:?} is not an ISO time (2026-12-12T10:00)");
    let num = |s: &str| s.parse::<i64>().ok().filter(|_| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    let (date, time) = match text.get(10..) {
        Some("") => (text, "00:00"),
        Some(rest) if rest.starts_with(['T', ' ']) => (&text[..10], &rest[1..]),
        _ => return Err(bad()),
    };
    let d: Vec<&str> = date.split('-').collect();
    let [y, mo, day] = d.as_slice() else { return Err(bad()) };
    let (y, mo, day) = (num(y).ok_or_else(bad)?, num(mo).ok_or_else(bad)?, num(day).ok_or_else(bad)?);
    if !(1..=12).contains(&mo) || day < 1 || day > days_in_month(y, mo as u32) {
        return Err(bad());
    }
    let (clock, zone) = match time.find(['Z', '+', '-']) {
        Some(i) => (&time[..i], Some(&time[i..])),
        None => (time, None),
    };
    let c: Vec<&str> = clock.split(':').collect();
    let (h, mi, s) = match c.as_slice() {
        [h, m] => (num(h), num(m), Some(0)),
        [h, m, s] => (num(h), num(m), num(s)),
        _ => return Err(bad()),
    };
    let (h, mi, s) = (h.ok_or_else(bad)?, mi.ok_or_else(bad)?, s.ok_or_else(bad)?);
    if h > 23 || mi > 59 || s > 59 {
        return Err(bad());
    }
    let local = days_from_civil(y, mo as u32, day as u32) * 86_400 + h * 3600 + mi * 60 + s;
    let utc = match zone {
        None => to_utc(local, offset),
        Some("Z") => local,
        Some(z) => {
            let (zh, zm) = z[1..].split_once(':').ok_or_else(bad)?;
            let (zh, zm) = (num(zh).filter(|_| zh.len() == 2).ok_or_else(bad)?, num(zm).ok_or_else(bad)?);
            let off = zh * 3600 + zm * 60;
            if z.starts_with('-') { local + off } else { local - off }
        }
    };
    u64::try_from(utc * 1000).map_err(|_| bad())
}

/// The first run strictly after `after_ms` (UTC ms), if any.
pub fn next_after(when: &When, after_ms: u64, offset: Offset) -> Option<u64> {
    let cron = match when {
        When::Once(at) => return (*at > after_ms).then_some(*at),
        When::Every(cron) => cron,
    };
    let after = (after_ms / 1000) as i64;
    let mut local_min = (after + i64::from(offset(after))).div_euclid(60);
    // A clock turned back repeats local times: look past ones already gone.
    for _ in 0..3 {
        let next = cron.next_local(local_min)?;
        let at = (to_utc(next * 60, offset) * 1000) as u64;
        if at > after_ms {
            return Some(at);
        }
        local_min = next;
    }
    None
}

/// What to do now, given the last time this routine ran or was skipped
/// (`handled_ms`), and when it runs next.
pub fn decide(when: &When, missed: Missed, handled_ms: u64, now_ms: u64, offset: Offset) -> (Decision, Option<u64>) {
    let first = next_after(when, handled_ms, offset);
    let Some(mut latest) = first.filter(|&s| s <= now_ms) else { return (Decision::Wait, first) };
    let mut slots = 1u32;
    while let Some(next) = next_after(when, latest, offset).filter(|&s| s <= now_ms) {
        latest = next;
        slots += 1;
        if slots == 100_000 {
            break;
        }
    }
    let late = now_ms - latest;
    let run = late <= ON_TIME_MS || (missed == Missed::Once && late <= MISSED_WINDOW_MS);
    let decision = if run { Decision::Run { slot_ms: latest } } else { Decision::Skip { slot_ms: latest, slots } };
    (decision, next_after(when, now_ms, offset))
}

impl Cron {
    /// The first local minute (since the epoch) after `after` that matches.
    fn next_local(&self, after: i64) -> Option<i64> {
        let start = after + 1;
        let (mut day, mut minute) = (start.div_euclid(1440), start.rem_euclid(1440));
        // Eight years cover any date that exists at all (29 February).
        for _ in 0..8 * 366 {
            if self.day_matches(day) {
                for m in minute..1440 {
                    if self.hours >> (m / 60) & 1 == 1 && self.minutes >> (m % 60) & 1 == 1 {
                        return Some(day * 1440 + m);
                    }
                }
            }
            (day, minute) = (day + 1, 0);
        }
        None
    }

    fn day_matches(&self, days: i64) -> bool {
        let (_, m, d) = civil_from_days(days);
        let weekday = (days + 4).rem_euclid(7);
        let by_day = self.days >> d & 1 == 1;
        let by_weekday = self.weekdays >> weekday & 1 == 1;
        let day = match (self.any_day, self.any_weekday) {
            (false, false) => by_day || by_weekday,
            _ => by_day && by_weekday,
        };
        day && self.months >> m & 1 == 1
    }
}

/// `2026-12-07 10:00`: a moment as the local clock shows it.
pub fn local_text(ms: u64, offset: Offset) -> String {
    let secs = (ms / 1000) as i64;
    let local = secs + i64::from(offset(secs));
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    let minute = local.rem_euclid(86_400) / 60;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", minute / 60, minute % 60)
}

/// Local seconds → UTC seconds (the offset asked twice: once near, once at it).
fn to_utc(local: i64, offset: Offset) -> i64 {
    let guess = local - i64::from(offset(local));
    local - i64::from(offset(guess))
}

fn days_in_month(y: i64, m: u32) -> i64 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    next - days_from_civil(y, m, 1)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
