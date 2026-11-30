//! Bots' conversations in the book (bots.md §2.2, §11.4): a conversation is a
//! thread with a bot, its mailbox is `bot:<id>#<thread>`, and the terminal
//! leading it is kept in the thread. Deciding only; no IO.
use super::live::ThreadRoute;
use super::{Book, Change, Message, NOTICE, Stage, Thread};
use crate::rpc::RpcError;

/// The address prefix of a bot's conversations.
pub const BOT: &str = "bot:";

impl Thread {
    /// `bot:cto#th12` for a bot's conversation, else none.
    pub fn address(&self) -> Option<String> {
        self.bot.as_ref().map(|bot| format!("{BOT}{bot}#{}", self.id))
    }
}

/// `bot:cto#th12` → (`cto`, `th12`); `bot:cto` → (`cto`, none).
pub fn parse(address: &str) -> Option<(&str, Option<&str>)> {
    let rest = address.strip_prefix(BOT)?;
    Some(match rest.split_once('#') {
        Some((bot, thread)) => (bot, Some(thread)),
        None => (rest, None),
    })
}

impl Book {
    /// Every message, by id, items' own mail too.
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        self.messages.values()
    }

    /// Every thread, by id.
    pub fn threads(&self) -> impl Iterator<Item = &Thread> {
        self.threads.values()
    }

    /// `bot:cto#th12` → the terminal leading it now (`t21`); whether it lives is the caller's to check.
    pub fn terminal_of(&self, conversation: &str) -> Option<&str> {
        let (_, thread) = parse(conversation)?;
        self.thread(thread?).filter(|t| t.address().as_deref() == Some(conversation))?.terminal.as_deref()
    }

    /// A terminal (`t15`) that leads or once led a bot's conversation → that conversation (`bot:cto#th12`).
    pub fn conversation_of(&self, terminal: &str) -> Option<String> {
        self.threads().filter(|t| t.terminals.iter().any(|a| a == terminal)).find_map(Thread::address)
    }

    fn changed_thread(&self, id: &str, f: impl FnOnce(&mut Thread)) -> Change {
        let Some(mut t) = self.thread(id).cloned() else { return Change::default() };
        f(&mut t);
        if Some(&t) == self.thread(id) {
            return Change::default();
        }
        Change { threads: vec![t], ..Default::default() }
    }

    fn changed_message(&self, id: &str, f: impl FnOnce(&mut Message)) -> Change {
        let Some(mut m) = self.message(id).cloned() else { return Change::default() };
        f(&mut m);
        if Some(&m) == self.message(id) {
            return Change::default();
        }
        Change { messages: vec![m], ..Default::default() }
    }

    /// The conversation woke in `terminal` (`t21`): it leads it now, and is remembered.
    pub fn bind(&self, thread: &str, terminal: &str, _now: u64) -> Change {
        self.changed_thread(thread, |t| {
            t.terminal = Some(terminal.into());
            if !t.terminals.iter().any(|a| a == terminal) {
                t.terminals.push(terminal.into());
            }
        })
    }

    /// The conversation's terminal slept or died: none leads it, `resume` is
    /// kept, and mail typed into it but not answered goes again on waking.
    pub fn unbind(&self, thread: &str, resume: Option<String>, _now: u64) -> Change {
        let mut change = self.changed_thread(thread, |t| {
            t.terminal = None;
            t.resume = resume;
        });
        let Some(address) = self.thread(thread).and_then(Thread::address) else { return change };
        for m in self.messages.values().filter(|m| m.to == address && m.state == Stage::Delivered) {
            let mut m = m.clone();
            m.state = Stage::Queued;
            m.why = Some("its conversation slept before answering it".into());
            change.messages.push(m);
        }
        change
    }

    /// A turn ended without an answer to it.
    pub fn owe(&self, id: &str, now: u64) -> Change {
        self.changed_message(id, |m| {
            m.owed_ms.get_or_insert(now);
        })
    }

    /// Typed again with `owed="1"`: back in the queue, once.
    pub fn retype(&self, id: &str, now: u64) -> Change {
        self.changed_message(id, |m| {
            if m.state == Stage::Delivered {
                m.state = Stage::Queued;
                m.nudged_ms = Some(now);
                m.why = Some("it ended its turn without answering".into());
            }
        })
    }

    /// Still unanswered after it was owed: the owner hears so.
    pub fn forget(&self, id: &str, now: u64) -> Change {
        self.changed_message(id, |m| {
            m.forgotten_ms.get_or_insert(now);
        })
    }

    /// A notice from the core (`from = mail`) to `to`, in `thread`: it takes no answer.
    pub fn notice(&self, to: &str, thread: &str, text: &str, now: u64) -> Result<(Message, Change), RpcError> {
        let text = super::clean(text)?;
        if self.thread(thread).is_none() {
            return Err(super::not_found(format!("no thread {thread:?}")));
        }
        let mut change = Change::default();
        let m = self.new_message(&change, NOTICE, to, thread, &text, now);
        change.messages.push(m.clone());
        Ok((m, change))
    }

    /// A new thread (its id not yet taken by `change`).
    pub(super) fn new_thread(&self, change: &Change, now: u64) -> Thread {
        let taken = change.threads.iter().filter_map(|t| super::number(&t.id, "th"));
        let n = self.threads.keys().copied().chain(taken).max().unwrap_or(0).max(self.used.1) + 1;
        Thread { id: format!("th{n}"), created_ms: now, ..Default::default() }
    }

    /// A bot's new conversation: its route in the thread's fields and, for mods, its labels.
    pub fn open(&self, route: &ThreadRoute, now: u64) -> (Thread, Change) {
        let mut t = self.new_thread(&Change::default(), now);
        t.bot = Some(route.bot.clone());
        t.kind = Some(route.kind.clone());
        t.item = route.item.clone();
        t.routine = route.routine.clone();
        let labels = [("bot", Some(&route.bot)), ("kind", Some(&route.kind))].into_iter().chain([
            ("item", route.item.as_ref()),
            ("routine", route.routine.as_ref()),
            ("from", route.from.as_ref()),
        ]);
        for (k, v) in labels {
            if let Some(v) = v {
                t.labels.insert(k.into(), v.clone());
            }
        }
        (t.clone(), Change { threads: vec![t], ..Default::default() })
    }
}

#[cfg(test)]
#[path = "conv_tests.rs"]
mod tests;
