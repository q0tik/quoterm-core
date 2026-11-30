//! Routines: `bots/<id>/routines/<name>.md`, read fresh each minute. The core
//! runs them on schedule as mail from the owner into the routine's own
//! conversation (never `direct`); its history is that conversation: each run
//! is a message there, each skip a notice. This file decides; `live.rs` does
//! the IO, `schedule.rs` the clock.

pub mod live;
pub mod schedule;
#[cfg(test)]
mod tests;

use crate::mail::{Book, Filter, Message, NOTICE, OWNER};
use crate::paths::Paths;
use crate::rpc::RpcError;
use crate::runtime::Core;
use schedule::{Decision, Missed, Offset, When};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// How a skip notice starts: `routine skipped (missed): …`. `last.skipped` is read back from it.
pub const SKIPPED: &str = "routine skipped";
/// How a failed run's notice starts.
pub const FAILED: &str = "routine failed";
/// `on: forgotten`: runs when an answer owed by one of its bot's conversations is forgotten.
pub const ON_FORGOTTEN: &str = "forgotten";

pub use crate::mail::Notify;

/// `notify` as a routine file and `routines.list` write it.
pub fn notify_name(n: Notify) -> &'static str {
    match n {
        Notify::Attention => "attention",
        Notify::Always => "always",
        Notify::Never => "never",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutineFile {
    pub bot: String,
    pub name: String,
    pub every: Option<String>,
    pub once: Option<String>,
    /// None only for a routine that runs on events (`on`).
    pub when: Option<When>,
    pub missed: Missed,
    pub fresh: bool,
    pub notify: Notify,
    pub enabled: bool,
    pub on: Option<String>,
    pub check: Option<String>,
    pub body: String,
    /// When its file was last written: a routine never seen to run counts from then.
    pub written_ms: u64,
}

/// A file that can't be used: (bot, routine, why).
pub type Broken = (String, String, String);

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct RoutinesListParams {
    /// One bot's routines (`cto`).
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
pub struct RoutineRunParams {
    /// `bot/name` (`cto/weekly-audit`).
    pub routine: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineList {
    pub routines: Vec<Routine>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct Routine {
    pub bot: String,
    pub name: String,
    pub every: Option<String>,
    pub once_ms: Option<u64>,
    pub enabled: bool,
    /// `once` or `skip`.
    pub missed: String,
    pub fresh: bool,
    /// `attention`, `always` or `never`.
    pub notify: String,
    /// Its conversation's thread, once it has run (or been skipped).
    pub thread: Option<String>,
    pub next_ms: Option<u64>,
    pub last: Option<RoutineLast>,
    /// Why its file can't be used.
    pub error: Option<String>,
    /// An event of the core it runs on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// A command run first: exit 0 runs it, anything else skips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineLast {
    /// Its run's message, or the notice of its skip.
    pub message: String,
    pub at_ms: u64,
    /// That message's state (`delivered`, `answered`, `bounced`, …).
    pub state: String,
    /// Its answer is owed past its turn (see `mail ls`).
    pub owed: bool,
    /// `missed`, `check` or `paused`: it did not run.
    pub skipped: Option<String>,
    /// Why its run could not start (`message` is then the core's notice of it, unread for the owner).
    pub failed: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineRun {
    /// `cto/weekly-audit`.
    pub routine: String,
    /// The launch message.
    pub message: String,
    pub thread: String,
}

/// The frontmatter's `key: value` lines and the body.
fn front(text: &str) -> Result<(BTreeMap<String, String>, String), String> {
    let text = text.replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n").ok_or("no frontmatter (start the file with ---)")?;
    let end = rest.find("\n---").ok_or("frontmatter never closes (---)")?;
    let mut keys = BTreeMap::new();
    for line in rest[..end].lines().filter(|l| !l.trim().is_empty()) {
        let (key, value) = line.split_once(':').ok_or_else(|| format!("not `key: value`: {line:?}"))?;
        keys.insert(key.trim().to_string(), value.trim().to_string());
    }
    let body = &rest[end + 4..];
    Ok((keys, body.strip_prefix('\n').unwrap_or(body).trim().to_string()))
}

pub fn parse(bot: &str, name: &str, text: &str, written_ms: u64, offset: Offset) -> Result<RoutineFile, String> {
    let (keys, body) = front(text)?;
    let get = |k: &str| keys.get(k).filter(|v| !v.is_empty()).cloned();
    let yes_no = |k: &str, default: bool| match get(k).as_deref() {
        None => Ok(default),
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        Some(v) => Err(format!("{k}: {v:?} (yes or no)")),
    };
    let (every, once, on) = (get("every"), get("once"), get("on"));
    match on.as_deref() {
        None | Some(ON_FORGOTTEN) => {}
        Some(e @ ("item-idle" | "needs-you")) => return Err(format!("on: {e} comes with items in the core")),
        Some(e) => return Err(format!("on: {e:?} (forgotten)")),
    }
    let when = match (&every, &once) {
        (Some(_), Some(_)) => return Err("every or once, not both".into()),
        (Some(e), None) => Some(When::Every(schedule::parse_every(e)?)),
        (None, Some(o)) => Some(When::Once(schedule::parse_once(o, offset)?)),
        (None, None) if on.is_some() => None,
        (None, None) => return Err("no every or once (when it runs)".into()),
    };
    let missed = match get("missed").as_deref() {
        None | Some("once") => Missed::Once,
        Some("skip") => Missed::Skip,
        Some(v) => return Err(format!("missed: {v:?} (once or skip)")),
    };
    let notify = match get("notify").as_deref() {
        None | Some("attention") => Notify::Attention,
        Some("always") => Notify::Always,
        Some("never") => Notify::Never,
        Some(v) => return Err(format!("notify: {v:?} (attention, always or never)")),
    };
    if body.is_empty() {
        return Err("empty: the body is the message each run sends".into());
    }
    Ok(RoutineFile {
        bot: bot.into(),
        name: name.into(),
        every,
        once,
        when,
        missed,
        fresh: yes_no("fresh", true)?,
        notify,
        enabled: yes_no("enabled", true)?,
        on,
        check: get("check"),
        body,
        written_ms,
    })
}

/// Every routine file of one bot or all of them, by bot then name.
pub fn read_all(paths: &Paths, bot: Option<&str>, offset: Offset) -> Vec<Result<RoutineFile, Broken>> {
    let names = |dir: PathBuf, suffix: &str| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(suffix).map(String::from))
            .filter(|n| crate::bots::valid_id(n))
            .collect();
        names.sort();
        names
    };
    let bots = match bot {
        Some(bot) => vec![bot.to_string()],
        None => crate::bots::ids(paths),
    };
    let mut out = Vec::new();
    for bot in bots {
        for name in names(crate::bots::dir(paths).join(&bot).join("routines"), ".md") {
            let path = crate::bots::dir(paths).join(&bot).join("routines").join(format!("{name}.md"));
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| {
                let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                let written = written.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                parse(&bot, &name, &text, written.map_or(0, |d| d.as_millis() as u64), offset)
            });
            out.push(read.map_err(|e| (bot.clone(), name, e)));
        }
    }
    out
}

/// Whether `bot.md` says the bot is paused.
pub fn paused(paths: &Paths, bot: &str) -> bool {
    crate::bots::read(paths, bot).is_ok_and(|b| b.paused)
}

/// The routine's conversation: its thread (the newest, should a crash have
/// made two) and the runs and skips in it, oldest first.
fn history(book: &Book, bot: &str, name: &str) -> (Option<String>, Vec<Message>) {
    let labels = [("bot", bot), ("kind", "routine"), ("routine", name)];
    let filter =
        Filter { labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() };
    let (messages, threads) = book.list(&filter);
    let thread = threads.iter().max_by_key(|t| (t.created_ms, t.id.len(), t.id.clone())).map(|t| t.id.clone());
    let marks = messages
        .into_iter()
        .filter(|m| m.from == OWNER || m.from == NOTICE && (m.text.starts_with(SKIPPED) || m.text.starts_with(FAILED)))
        .collect();
    (thread, marks)
}

/// `missed` from `routine skipped (missed): …`.
pub fn skipped_why(text: &str) -> Option<String> {
    let rest = text.strip_prefix(SKIPPED)?.strip_prefix(" (")?;
    Some(rest.split_once(')')?.0.to_string())
}

/// What the live loop does now.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Send the routine (by index) `text` as its run, in `thread` (or a new conversation).
    Run { routine: usize, thread: Option<String>, text: String },
    /// Note in its conversation that it did not run.
    Skip { routine: usize, thread: Option<String>, why: &'static str, text: String },
}

/// Which routines run or are skipped now: by the clock (`every`, `once`),
/// or for answers forgotten since they last ran (`on: forgotten`).
pub fn plan(
    routines: &[RoutineFile],
    paused: &dyn Fn(&str) -> bool,
    book: &Book,
    now: u64,
    offset: Offset,
) -> Vec<Step> {
    let mut steps = Vec::new();
    for (i, r) in routines.iter().enumerate().filter(|(_, r)| r.enabled) {
        let (thread, marks) = history(book, &r.bot, &r.name);
        let handled = marks.last().map_or(r.written_ms, |m| m.created_ms);
        let at = |ms| schedule::local_text(ms, offset);
        let held = |what: String| Step::Skip {
            routine: i,
            thread: thread.clone(),
            why: "paused",
            text: format!("{SKIPPED} (paused): {what} found {} paused", r.bot),
        };
        let run = |text: String| Step::Run { routine: i, thread: thread.clone(), text };
        let decided = r.when.as_ref().map(|when| schedule::decide(when, r.missed, handled, now, offset).0);
        match decided {
            None | Some(Decision::Wait) => {}
            Some(Decision::Run { slot_ms }) if paused(&r.bot) => {
                steps.push(held(format!("the run at {}", at(slot_ms))));
                continue;
            }
            Some(Decision::Run { .. }) => {
                steps.push(run(r.body.clone()));
                continue;
            }
            Some(Decision::Skip { slot_ms, slots }) => {
                steps.push(Step::Skip {
                    routine: i,
                    thread: thread.clone(),
                    why: "missed",
                    text: format!(
                        "{SKIPPED} (missed): {slots} run(s) missed while the core was away, the latest at {} (missed: {})",
                        at(slot_ms),
                        if r.missed == Missed::Once { "once, within 6 h" } else { "skip" }
                    ),
                });
                continue;
            }
        }
        if r.on.as_deref() != Some(ON_FORGOTTEN) {
            continue;
        }
        let forgotten = forgotten_since(book, &r.bot, handled, thread.as_deref());
        if forgotten.is_empty() {
        } else if paused(&r.bot) {
            steps.push(held(format!("forgotten answers ({})", forgotten.join(", "))));
        } else {
            steps.push(run(format!("{}\n\nForgotten answers: {}", r.body, forgotten.join(", "))));
        }
    }
    steps
}

/// `m42 (bot:cto#th13)`: messages to the bot's conversations, other than the
/// routine's own, that were forgotten after `since`.
fn forgotten_since(book: &Book, bot: &str, since: u64, own: Option<&str>) -> Vec<String> {
    let prefix = format!("bot:{bot}#");
    // Every message, items' mail too (mail ls hides it, a forgotten answer to an item counts).
    book.messages()
        .filter(|m| m.to.starts_with(&prefix) && Some(m.thread.as_str()) != own)
        .filter(|m| m.forgotten_ms.is_some_and(|at| at > since))
        .map(|m| format!("{} ({})", m.id, m.to))
        .collect()
}

/// One routine as `routines.list` shows it.
pub fn info(read: &Result<RoutineFile, Broken>, book: &Book, now: u64, offset: Offset) -> Routine {
    let r = match read {
        Ok(r) => r,
        Err((bot, name, error)) => {
            let (thread, marks) = history(book, bot, name);
            return Routine {
                bot: bot.clone(),
                name: name.clone(),
                every: None,
                once_ms: None,
                enabled: false,
                missed: "once".into(),
                fresh: true,
                notify: notify_name(Notify::Attention).into(),
                thread,
                next_ms: None,
                last: marks.last().map(last),
                error: Some(error.clone()),
                on: None,
                check: None,
            };
        }
    };
    let (thread, marks) = history(book, &r.bot, &r.name);
    let handled = marks.last().map_or(r.written_ms, |m| m.created_ms);
    let next_ms = match &r.when {
        Some(when) if r.enabled => match schedule::decide(when, r.missed, handled, now, offset) {
            (Decision::Wait, next) => next,
            // Due now: its next run is this one.
            (_, _) => Some(now),
        },
        _ => None,
    };
    Routine {
        bot: r.bot.clone(),
        name: r.name.clone(),
        every: r.every.clone(),
        once_ms: match r.when {
            Some(When::Once(at)) => Some(at),
            _ => None,
        },
        enabled: r.enabled,
        missed: if r.missed == Missed::Once { "once" } else { "skip" }.into(),
        fresh: r.fresh,
        notify: notify_name(r.notify).into(),
        thread,
        next_ms,
        last: marks.last().map(last),
        error: None,
        on: r.on.clone(),
        check: r.check.clone(),
    }
}

fn last(m: &Message) -> RoutineLast {
    let notice = |prefix: &str| (m.from == NOTICE).then(|| m.text.strip_prefix(prefix)).flatten();
    RoutineLast {
        message: m.id.clone(),
        at_ms: m.created_ms,
        state: m.state.name().into(),
        owed: m.owed_ms.is_some() && m.state.open(),
        skipped: notice(SKIPPED).and_then(|_| skipped_why(&m.text)),
        failed: notice(FAILED).map(|why| why.trim_start_matches(':').trim().to_string()),
    }
}

/// `routines.list`: every routine, or one bot's.
pub fn list(core: &Arc<Core>, bot: Option<&str>) -> Result<RoutineList, RpcError> {
    let paths = &core.paths;
    if let Some(bot) = bot.filter(|b| !crate::bots::ids(paths).iter().any(|id| id == b)) {
        return Err(RpcError::new("not_found", format!("no bot {bot:?}"), format!("see {} bots", crate::mail::CLI)));
    }
    let offset = crate::platform::utc_offset_secs;
    let routines = read_all(paths, bot, &offset);
    let now = crate::runtime::now_ms();
    core.mail.read(|book| Ok(RoutineList { routines: routines.iter().map(|r| info(r, book, now, &offset)).collect() }))
}

/// `routines.run`: run `cto/weekly-audit` now, whatever its schedule says.
pub fn run(core: &Arc<Core>, routine: &str) -> Result<RoutineRun, RpcError> {
    let not_found =
        || RpcError::new("not_found", format!("no routine {routine:?}"), format!("see {} routines", crate::mail::CLI));
    let (bot, name) = routine
        .split_once('/')
        .filter(|(b, n)| crate::bots::valid_id(b) && crate::bots::valid_id(n))
        .ok_or_else(not_found)?;
    let offset = crate::platform::utc_offset_secs;
    let r = read_all(&core.paths, Some(bot), &offset).into_iter().find(|r| match r {
        Ok(r) => r.name == name,
        Err((_, n, _)) => n == name,
    });
    let r = match r {
        Some(Ok(r)) => r,
        Some(Err((_, _, e))) => {
            return Err(RpcError::new("invalid_routine", format!("{routine}: {e}"), "fix the file"));
        }
        None => return Err(not_found()),
    };
    let thread = core.mail.read(|book| history(book, bot, name).0);
    live::start(core, &r, thread, &r.body)
}
