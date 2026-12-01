//! "Forgot to answer" (bots.md §3.6): at the end of an agent's turn, mail it
//! had before it and neither answered nor acked is owed. Ended on `done` or
//! `clear`, the core types it once more; 10 minutes later, or at the next end
//! of a turn, it is forgotten and its sender hears so. Deciding is here and
//! pure (`decide`, `tick`, `digest`); `on_turn_end` and `act` do it through
//! the mail book, from the mail deliverer's task with no lock held.
use crate::mail::{Book, Message, NOTICE, OWNER, Stage};
use crate::runtime::{Core, now_ms};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Owed this long without an answer, mail is forgotten: a constant, nobody asked to set it.
pub const FORGOTTEN_AFTER_MS: u64 = 10 * 60 * 1000;
/// The digest shows what has waited for the owner this long.
pub const DIGEST_AFTER_MS: u64 = 24 * 60 * 60 * 1000;

/// A turn that ended, as the `turn` event tells it.
#[derive(Clone, Debug)]
pub struct TurnEnd {
    pub terminal: u32,
    /// The mailbox, not the terminal: bot:cto#th12 for a bot's conversation, else t7.
    pub address: String,
    /// done, idle, clear, blocked, error or exit.
    pub ended_on: String,
    /// When the turn began (the root record entered working).
    pub started_ms: Option<u64>,
    pub ended_ms: u64,
}

/// What to do to a message (by id).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Its recipient ended a turn without answering it.
    Owe(String),
    /// Type it once more, as owed.
    Retype(String),
    /// Still no answer: the owner sees it.
    Forget(String),
    /// Tell its sender (not the owner) that it went unanswered.
    NotifySender(String),
}

/// Words a turn ends on with mail owed: `blocked` waits for a person and has
/// not ended; `exit` types the mail again to the next agent anyway.
fn owes_on(word: &str) -> bool {
    matches!(word, "done" | "idle" | "clear" | "error")
}

/// Words the mail is typed again on: the agent finished (`done`) or lost its
/// context (`clear`). Not `idle` (a person interrupted it) or `error` (a retry
/// may fail again).
fn retypes_on(word: &str) -> bool {
    matches!(word, "done" | "clear")
}

/// Typing of it began by `by`.
fn typed_by(m: &Message, by: u64) -> bool {
    m.typing_ms.is_some_and(|t| t <= by)
}

/// Mail `m.to` still owes an answer to, as far as it could know by `by`. An
/// answer (`in_reply_to`) is owed nothing, help that came back included. A
/// message passed on (`send --in`) is owed only once all the help it waits for
/// has been typed back to it. A mail item letter, kept out of `open_for`, is
/// owed until acked.
fn waits(book: &Book, m: &Message, by: u64) -> bool {
    if m.from == NOTICE || m.in_reply_to.is_some() || !typed_by(m, by) {
        return false;
    }
    match m.state {
        Stage::Delivered => true,
        Stage::Read => !m.passed_on.is_empty() && m.passed_on.iter().all(|p| helped(book, p, by)),
        _ => false,
    }
}

/// Neither answered, acked nor bounced, in whatever state it is now (put back
/// in the queue by a conversation's sleep too): what the owner sees as unanswered.
fn unanswered(m: &Message) -> bool {
    match m.state {
        Stage::Answered | Stage::Bounced => false,
        Stage::Read => !m.passed_on.is_empty(),
        _ => true,
    }
}

/// The help asked for in `passed` came back and was typed by `by`.
fn helped(book: &Book, passed: &str, by: u64) -> bool {
    let answer = book.message(passed).and_then(|p| p.answer.as_deref()).and_then(|a| book.message(a));
    answer.is_some_and(|a| typed_by(a, by))
}

fn forget(m: &Message, out: &mut Vec<Action>) {
    out.push(Action::Forget(m.id.clone()));
    if m.from != OWNER && m.from != NOTICE {
        out.push(Action::NotifySender(m.id.clone()));
    }
}

/// What a turn's end owes: mail to its mailbox typed no later than the turn
/// began (what started it, and all before), not answered, acked or forgotten.
/// Owed already (an earlier turn's), it is forgotten now. Mail typed while the
/// agent worked is taken up by its next turn.
///
/// Mail passed on whose help came back is owed but not typed again: retyping
/// is for typed mail (`Delivered`), and the help typed back is its reminder.
pub fn decide(book: &Book, end: &TurnEnd, _now: u64) -> Vec<Action> {
    let Some(started) = end.started_ms.filter(|_| owes_on(&end.ended_on)) else { return Vec::new() };
    let mut out = Vec::new();
    for m in book.messages().filter(|m| m.to == end.address && m.forgotten_ms.is_none()) {
        if !waits(book, m, started) {
            continue;
        }
        if m.owed_ms.is_some() {
            forget(m, &mut out);
            continue;
        }
        out.push(Action::Owe(m.id.clone()));
        if retypes_on(&end.ended_on) && m.state == Stage::Delivered && m.nudged_ms.is_none() {
            out.push(Action::Retype(m.id.clone()));
        }
    }
    out
}

/// Owed mail still unanswered `FORGOTTEN_AFTER_MS` later is forgotten. Mail
/// typed again since it was owed (its agent died, its conversation slept) is
/// left alone, unless that was its one retype: it is forgotten only when the
/// turn that takes it up ends without an answer (`decide`). Mail waiting to be
/// typed again is not forgotten either.
pub fn tick(book: &Book, now: u64) -> Vec<Action> {
    let after = forgotten_after();
    let mut out = Vec::new();
    for m in book.messages().filter(|m| m.forgotten_ms.is_none()) {
        let Some(owed) = m.owed_ms else { continue };
        let typed_again = m.typing_ms.is_some_and(|t| t > owed) && m.nudged_ms.is_none();
        if now.saturating_sub(owed) >= after && !typed_again && waits(book, m, now) {
            forget(m, &mut out);
        }
    }
    out
}

/// Debug builds (tests) may shorten the wait: `QC_OWED_FORGET_MS`.
fn forgotten_after() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("QC_OWED_FORGET_MS").ok().and_then(|v| v.parse().ok()) {
        return ms;
    }
    FORGOTTEN_AFTER_MS
}

/// `qc mail digest`: what has waited for the owner more than a day, per bot.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct Digest {
    /// Older than this.
    pub since_ms: u64,
    /// Bots with something waiting, by id.
    pub bots: Vec<DigestBot>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct DigestBot {
    pub bot: String,
    /// Its mail to the owner, neither read nor answered.
    pub to_owner_unread: Vec<String>,
    /// Mail it forgot to answer, still unanswered.
    pub forgotten: Vec<String>,
    /// Its items that have needed the owner (needs-you) for more than a day.
    pub needs_you: Vec<String>,
}

/// The bot of a conversation's address (`bot:cto#th12` → `cto`).
fn bot_of(address: &str) -> Option<&str> {
    address.strip_prefix("bot:").map(|rest| rest.split('#').next().unwrap_or(rest)).filter(|b| !b.is_empty())
}

pub fn digest(book: &Book, now: u64) -> Digest {
    let since_ms = now.saturating_sub(DIGEST_AFTER_MS);
    let mut bots: BTreeMap<String, DigestBot> = BTreeMap::new();
    for m in book.messages() {
        let (bot, unread) = match (bot_of(&m.from), bot_of(&m.to)) {
            (Some(bot), _) if m.to == OWNER && m.state == Stage::Delivered && m.created_ms <= since_ms => (bot, true),
            (_, Some(bot)) if m.forgotten_ms.is_some_and(|at| at <= since_ms) && unanswered(m) => (bot, false),
            _ => continue,
        };
        let entry = bots.entry(bot.into()).or_insert_with(|| DigestBot { bot: bot.into(), ..Default::default() });
        if unread { &mut entry.to_owner_unread } else { &mut entry.forgotten }.push(m.id.clone());
    }
    Digest { since_ms, bots: bots.into_values().collect() }
}

/// A turn ended: owe, retype, forget as `decide` says. Called by the mail
/// deliverer on a `turn` event, with no lock held; takes the book itself.
pub fn on_turn_end(core: &Arc<Core>, end: TurnEnd) {
    let actions = core.mail.read(|book| decide(book, &end, now_ms()));
    act(core, &actions);
}

/// Does each action in its own write, checked again against the book as it is
/// then (an answer may have come meanwhile).
pub fn act(core: &Arc<Core>, actions: &[Action]) {
    for a in actions {
        let done = core.mail.change(core, |book| {
            let now = now_ms();
            let id = match a {
                Action::Owe(id) | Action::Retype(id) | Action::Forget(id) | Action::NotifySender(id) => id,
            };
            let Some(m) = book.message(id).filter(|m| m.state.open() || m.state == Stage::Read) else {
                return Ok(((), Default::default()));
            };
            let change = match a {
                Action::Owe(_) if m.owed_ms.is_none() && waits(book, m, now) => book.owe(id, now),
                Action::Retype(_) if m.state == Stage::Delivered && m.nudged_ms.is_none() => book.retype(id, now),
                Action::Forget(_) if m.forgotten_ms.is_none() && waits(book, m, now) => book.forget(id, now),
                Action::NotifySender(_) if m.forgotten_ms.is_some() => {
                    let text = format!("{} ended its turn without answering {}", m.to, m.id);
                    book.notice(&m.from, &m.thread, &text, now)?.1
                }
                _ => Default::default(),
            };
            Ok(((), change))
        });
        if let Err(e) = done {
            let _ = writeln!(std::io::stderr(), "core: owed {a:?}: {}", e.message);
        }
    }
}
