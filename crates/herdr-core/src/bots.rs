//! Bots: `~/.config/quoterm-core/bots/<id>/bot.md`, read fresh on every use.
//! A bot is a template with an address: its conversations are mail threads,
//! each led by at most one terminal at a time, woken by mail and put to sleep
//! when idle. This file decides; `bots/live.rs` starts and stops terminals.

use crate::paths::Paths;
use crate::runtime::{Core, State};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A bot's `bot.md`: the template part (command, first message) and the bot's own fields.
#[derive(Debug, Clone, PartialEq)]
pub struct BotFile {
    pub id: String,
    pub name: String,
    pub description: String,
    /// How its agent starts: `command`, `ready`, `submit`, `stop`, `paste_gap_ms`, and the body.
    pub template: crate::templates::Template,
    /// Where its conversations run: `cwd` with `~` expanded, else the bot's folder.
    pub cwd: PathBuf,
    /// `paused: yes`: no conversation wakes, no routine runs; mail waits.
    pub paused: bool,
    /// The app's fields, passed through: `agent`, `model`, `account`.
    pub agent: Option<String>,
    pub model: Option<String>,
    pub account: Option<String>,
}

/// What the core knows of each bot between reads: enough to answer `known`
/// under the mail book's lock, without touching the disk.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Registry {
    /// Bot id -> its display name, or why its `bot.md` can't be used.
    pub bots: BTreeMap<String, Result<String, String>>,
    /// Conversations whose mail waits for a terminal, and why: `waking`, `bot_busy` or `paused`.
    pub waiting: BTreeMap<String, &'static str>,
    /// `bots/`, to look for a bot made since the last read.
    pub dir: PathBuf,
    /// Conversations whose agent ended right after it started: failures in a row, and when to try again.
    pub failed: BTreeMap<String, (u32, u64)>,
}

/// Conversations that want a terminal, filled from anywhere (also under the
/// book's lock) and emptied by the bots task, which does the work.
#[derive(Default)]
pub struct Wanted {
    pub queue: std::sync::Mutex<Wants>,
    pub due: tokio::sync::Notify,
    /// Bot work (waking, sleeping) one at a time: the task's rounds and API calls.
    pub work: tokio::sync::Mutex<()>,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Wants {
    /// Addresses (`bot:cto#th12`) to wake.
    pub wake: std::collections::BTreeSet<String>,
    /// Of those, the ones to start afresh: no resume, a live terminal is put to sleep first.
    pub fresh: std::collections::BTreeSet<String>,
}

/// `bots/` beside `templates/` in the config home.
pub fn dir(paths: &Paths) -> PathBuf {
    paths.config.parent().expect("config file has a dir").join("bots")
}

/// A bot id: the folder's name, never changed.
pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The ids of every folder under `bots/` with a `bot.md`, sorted.
pub fn ids(paths: &Paths) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(dir(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("bot.md").is_file())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|id| valid_id(id))
        .collect();
    ids.sort();
    ids
}

/// Every bot on disk and whether its `bot.md` can be used.
pub fn scan(paths: &Paths) -> Registry {
    Registry {
        bots: ids(paths)
            .into_iter()
            .map(|id| {
                let name = read(paths, &id).map(|b| b.name);
                (id, name)
            })
            .collect(),
        dir: dir(paths),
        ..Default::default()
    }
}

/// Reads `bots/<bot>/bot.md`. The error says what is wrong, for `qc bots`.
pub fn read(paths: &Paths, bot: &str) -> Result<BotFile, String> {
    if !valid_id(bot) {
        return Err(format!("{bot:?} is not a bot id (a-z, 0-9 and -, at most 32)"));
    }
    let folder = dir(paths).join(bot);
    let text = std::fs::read_to_string(folder.join("bot.md")).map_err(|e| format!("cannot read bot.md: {e}"))?;
    parse(bot, &folder, &text, home().as_deref())
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn parse(id: &str, folder: &std::path::Path, text: &str, home: Option<&std::path::Path>) -> Result<BotFile, String> {
    let template = crate::templates::parse(id, text)?;
    let text = text.replace("\r\n", "\n");
    let front = text.strip_prefix("---\n").and_then(|r| r.split_once("\n---")).map_or("", |(f, _)| f);
    let fields: BTreeMap<&str, &str> =
        front.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim(), v.trim())).collect();
    let text_of = |key: &str| fields.get(key).filter(|v| !v.is_empty()).map(|v| v.to_string());
    let name = text_of("name").ok_or("no name")?;
    let cwd = match text_of("cwd") {
        None => folder.to_path_buf(),
        Some(cwd) => match (cwd.strip_prefix('~'), home) {
            (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
                home.join(rest.trim_start_matches('/'))
            }
            _ => PathBuf::from(cwd),
        },
    };
    Ok(BotFile {
        id: id.into(),
        name,
        description: text_of("description").unwrap_or_default(),
        template,
        cwd,
        paused: fields.get("paused").is_some_and(|v| *v == "yes"),
        agent: text_of("agent"),
        model: text_of("model"),
        account: text_of("account"),
    })
}

/// `bot:cto#th12`.
pub fn address(bot: &str, thread: &str) -> String {
    format!("bot:{bot}#{thread}")
}

/// `bot:cto#th12` -> (`cto`, `th12`).
pub fn split(conversation: &str) -> Option<(&str, &str)> {
    let (bot, thread) = conversation.strip_prefix("bot:")?.split_once('#')?;
    (valid_id(bot) && thread.starts_with("th")).then_some((bot, thread))
}

/// The terminal leading a conversation now (`t21`), as the mail thread records
/// it. Whether it still lives is the caller's to check.
pub fn terminal_of(book: &crate::mail::Book, conversation: &str) -> Option<String> {
    book.terminal_of(conversation).map(String::from)
}

/// The conversation a terminal leads or once led (`t15` -> `bot:cto#th12`).
pub fn conversation_of(book: &crate::mail::Book, terminal_address: &str) -> Option<String> {
    book.conversation_of(terminal_address)
}

/// Mail waits for this conversation: wake it. Only queues the work, so it can
/// be called from anywhere, under any lock.
pub fn want(core: &Core, conversation: &str) {
    queue(core, conversation, false);
}

/// Like `want`, but the conversation starts afresh: no resume command, and a
/// terminal still leading it is put to sleep first (a routine with `fresh: yes`).
pub fn fresh(core: &Core, conversation: &str) {
    queue(core, conversation, true);
}

fn queue(core: &Core, conversation: &str, fresh: bool) {
    {
        let mut wants = core.bots_wanted.queue.lock().unwrap_or_else(|p| p.into_inner());
        wants.wake.insert(conversation.into());
        if fresh {
            wants.fresh.insert(conversation.into());
        }
    }
    core.bots_wanted.due.notify_one();
}

/// Whether a bot by this id exists (its folder has a `bot.md`): as last read,
/// else on disk (one made since).
pub fn known(st: &State, bot: &str) -> bool {
    st.bots.bots.contains_key(bot) || valid_id(bot) && st.bots.dir.join(bot).join("bot.md").is_file()
}

/// A bot's display name (`name` in bot.md), as last read; None when unknown or broken.
pub fn name(st: &State, bot: &str) -> Option<String> {
    st.bots.bots.get(bot)?.as_ref().ok().cloned()
}

/// Why mail to this conversation waits instead of being typed, while it has
/// no live terminal: `waking`, `bot_busy` (no room among the bot's live
/// conversations) or `paused`. None when nothing was asked of it yet.
pub fn why(st: &State, conversation: &str) -> Option<&'static str> {
    st.bots.waiting.get(conversation).copied()
}

/// Live conversations a bot may have at once, `direct` aside.
pub const MAX_LIVE: usize = 4;
/// A conversation quiet this long goes to sleep.
pub const SLEEP_AFTER_MS: u64 = 30 * 60_000;
/// To make room, a conversation quiet this long may be put to sleep early.
pub const EVICT_AFTER_MS: u64 = 2 * 60_000;

/// A conversation's live terminal, as sleep and the limit see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Lead {
    pub thread: String,
    pub kind: String,
    /// Since when its status has been idle or done (None: working, blocked, no word).
    pub quiet_since: Option<u64>,
    /// Mail to it queued or being typed.
    pub mail_waiting: bool,
    /// A terminal it started still runs (a worker would lose its parent).
    pub children: bool,
}

fn can_sleep(l: &Lead, now: u64, after: u64) -> bool {
    l.kind != "direct"
        && !l.mail_waiting
        && !l.children
        && l.quiet_since.is_some_and(|since| now.saturating_sub(since) >= after)
}

/// The conversations to put to sleep now: quiet for `after` (`SLEEP_AFTER_MS`), nothing
/// waiting, no live children; never `direct`. Owed answers don't keep one awake.
pub fn sleepers(leads: &[Lead], now: u64, after: u64) -> Vec<String> {
    leads.iter().filter(|l| can_sleep(l, now, after)).map(|l| l.thread.clone()).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Room {
    Free,
    /// Put this conversation to sleep first: the quietest of the bot's that may sleep.
    Evict(String),
    /// No room: the mail waits (`bot_busy`).
    Busy,
}

/// Whether a conversation of `kind` may start among a bot's live ones; one
/// quiet for `evict_after` (`EVICT_AFTER_MS`) may be put to sleep to make room.
pub fn room(live: &[Lead], kind: &str, now: u64, evict_after: u64) -> Room {
    let counted: Vec<&Lead> = live.iter().filter(|l| l.kind != "direct").collect();
    if kind == "direct" || counted.len() < MAX_LIVE {
        return Room::Free;
    }
    counted
        .into_iter()
        .filter(|l| can_sleep(l, now, evict_after))
        .min_by_key(|l| l.quiet_since)
        .map_or(Room::Busy, |l| Room::Evict(l.thread.clone()))
}

/// An agent that ends this soon after it started did not start: its
/// conversation waits `backoff` before the next try instead of looping.
pub const QUICK_EXIT_MS: u64 = 10_000;

/// The wait after `failures` failed starts in a row: 10 s, doubling, at most 10 min.
pub fn backoff(failures: u32) -> u64 {
    (10_000u64 << failures.saturating_sub(1).min(6)).min(600_000)
}

/// A conversation's `state` in `qc bots`.
pub fn state(live: bool, paused: bool, why: Option<&str>) -> &'static str {
    match (live, paused, why) {
        (true, ..) => "live",
        (false, true, _) | (false, _, Some("paused")) => "paused",
        (false, false, Some("bot_busy")) => "busy",
        (false, false, Some("waking")) => "waking",
        _ => "asleep",
    }
}

/// A task thread `item add` left half made, as the start of the core finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskThread {
    pub thread: String,
    /// Its `item` label, if step 3 happened.
    pub item: Option<String>,
    pub created_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Repair {
    /// The item was written (step 2) but the thread never got its label (step 3).
    Label { thread: String, item: String },
    /// No item points at it a minute on: step 2 never happened. The agent retries `item add`.
    Archive(String),
}

/// What to fix in task threads after a crash inside `item add` (thread, then
/// item, then label). `items` maps a thread to the item that names it.
pub fn repair(threads: &[TaskThread], items: &BTreeMap<String, String>, now: u64) -> Vec<Repair> {
    threads
        .iter()
        .filter(|t| t.item.is_none())
        .filter_map(|t| match items.get(&t.thread) {
            Some(item) => Some(Repair::Label { thread: t.thread.clone(), item: item.clone() }),
            None if now.saturating_sub(t.created_ms) > 60_000 => Some(Repair::Archive(t.thread.clone())),
            None => None,
        })
        .collect()
}

pub mod live;
pub mod types;

#[cfg(test)]
mod tests;
