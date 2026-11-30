//! Bots' conversations in the book (bots.md §2.2, §11.4): a conversation is a
//! thread with a bot, its mailbox is `bot:<id>#<thread>`, and the terminal
//! leading it is kept in the thread. Deciding only; no IO.
use super::live::ThreadRoute;
use super::{Book, CLI, Change, Message, NOTICE, OWNER, Stage, Thread};
use crate::rpc::RpcError;

/// A message as its sender asked for it, before its route is fixed (bots.md §3.2).
pub struct Route<'a> {
    /// `owner`, or the caller's terminal (its conversation's address if it leads or led one).
    pub from: &'a str,
    /// `owner`, a terminal address, `bot:<id>` or `bot:<id>#<thread>`.
    pub to: &'a str,
    /// A terminal `to` still runs.
    pub to_live: bool,
    /// `--in`: a message or thread to join.
    pub within: Option<&'a str>,
    pub new: bool,
}

/// Where a message goes: its sender and recipient as stored, the thread it
/// joins (none: a new one), and a bot's conversation to open for it.
#[derive(Debug, PartialEq)]
pub struct Routed {
    pub from: String,
    pub to: String,
    pub within: Option<String>,
    pub open: Option<Thread>,
}

/// The refusals a route can end in, as `core.log` counts them.
pub const REFUSALS: &[&str] = &["no_conversation", "direct_owner_only", "own_conversation"];

fn refuse(kind: &str, message: String, hint: String) -> RpcError {
    RpcError::new(kind, message, hint)
}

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

    /// The conversation at this address (`bot:cto#th12`), if it is one.
    pub fn conversation(&self, address: &str) -> Option<&Thread> {
        let (_, thread) = parse(address)?;
        self.thread(thread?).filter(|t| t.address().as_deref() == Some(address))
    }

    /// A caller's mailbox: a terminal that leads or led a bot's conversation is that conversation.
    pub fn mailbox(&self, caller: &str) -> String {
        match caller {
            OWNER | NOTICE => caller.into(),
            _ => self.conversation_of(caller).unwrap_or_else(|| caller.into()),
        }
    }

    /// A bot's direct conversation now (the archived ones aside).
    fn direct(&self, bot: &str) -> Option<&Thread> {
        self.threads()
            .filter(|t| t.bot.as_deref() == Some(bot) && t.kind.as_deref() == Some("direct"))
            .find(|t| t.labels.get("archived").is_none_or(|a| a != "1"))
    }

    /// Fixes a message's route (bots.md §2.2, §3.2-3.5): who sends, to whom, in
    /// which thread; or refuses it before anything is kept. `known` says
    /// whether a bot exists.
    pub fn route(&self, r: &Route, known: &dyn Fn(&str) -> bool, now: u64) -> Result<Routed, RpcError> {
        let from = self.mailbox(r.from);
        let joined = r.within.map(|id| self.thread_of(id)).transpose()?;
        let mut open = None;
        let to = match parse(r.to) {
            Some((bot, thread)) => {
                if !known(bot) {
                    return Err(RpcError::new("not_found", format!("no bot {bot:?}"), format!("see `{CLI} bots`")));
                }
                let no_conversation = || {
                    refuse(
                        "no_conversation",
                        format!("{BOT}{bot} takes mail only in a conversation"),
                        format!(
                            "answer in one with {CLI} mail reply <id>, ask in a new one with \
                             {CLI} mail send {BOT}{bot} \"...\" --new, or open a task with {CLI} item add"
                        ),
                    )
                };
                match (thread, &joined) {
                    (Some(_), _) => {
                        self.conversation(r.to).ok_or_else(|| super::not_found(format!("no conversation {}", r.to)))?;
                        r.to.to_string()
                    }
                    (None, Some(t)) if t.bot.as_deref() == Some(bot) => t.address().expect("a bot's thread"),
                    (None, Some(_)) => return Err(no_conversation()),
                    (None, None) => {
                        let kind = match (r.new, from == OWNER) {
                            (true, _) => "ask",
                            (false, true) => "direct",
                            (false, false) => return Err(no_conversation()),
                        };
                        match self.direct(bot).filter(|_| kind == "direct") {
                            Some(t) => t.address().expect("a bot's thread"),
                            None => {
                                let asker = (kind == "ask").then(|| from.clone());
                                let route = ThreadRoute {
                                    bot: bot.into(),
                                    kind: kind.into(),
                                    from: asker,
                                    ..Default::default()
                                };
                                let (t, _) = self.open(&route, now);
                                let address = t.address().expect("a bot's thread");
                                open = Some(t);
                                address
                            }
                        }
                    }
                }
            }
            None => match self.conversation_of(r.to) {
                Some(conversation) => conversation,
                None if r.to != OWNER && !r.to_live => {
                    return Err(RpcError::new(
                        "finished",
                        format!("{} has finished", r.to),
                        format!("nothing was sent; see {CLI} read {}", r.to),
                    ));
                }
                None => r.to.into(),
            },
        };
        // Without --in: a new thread if asked, else the recipient's conversation, else the sender's.
        let within = match (r.within, &open) {
            (Some(w), _) => Some(w.to_string()),
            (None, Some(_)) => None,
            (None, None) if r.new => None,
            (None, None) => self.conversation(&to).or_else(|| self.conversation(&from)).map(|t| t.id.clone()),
        };
        let thread = within.as_deref().and_then(|w| self.thread_of(w).ok());
        self.guard(r, &from, &to, thread.as_ref())?;
        Ok(Routed { from, to, within, open })
    }

    /// `direct` is the owner's and its bot's alone; a task, routine or ask
    /// conversation answers the owner in itself.
    pub(super) fn guard(&self, r: &Route, from: &str, to: &str, thread: Option<&Thread>) -> Result<(), RpcError> {
        let kind = |address: &str| self.conversation(address).and_then(|t| t.kind.as_deref());
        let bot = |address: &str| parse(address).map_or("", |(bot, _)| bot).to_string();
        if from != OWNER && from != NOTICE {
            if kind(from) == Some("direct") && to != OWNER {
                return Err(refuse(
                    "direct_owner_only",
                    format!("{from} is {}'s conversation with the owner: it mails only the owner", bot(from)),
                    format!("open a task and write from there: {CLI} item add --title \"...\""),
                ));
            }
            let into_direct = kind(to) == Some("direct")
                || thread.is_some_and(|t| t.kind.as_deref() == Some("direct") && t.address().as_deref() != Some(from));
            if into_direct {
                let direct = if kind(to) == Some("direct") {
                    to.to_string()
                } else {
                    thread.and_then(Thread::address).unwrap_or_default()
                };
                let hint = if parse(from).is_none() {
                    format!(
                        "report by finishing with your result on screen or with {CLI} send {t}; for mail, ask the \
                         bot to open a task ({CLI} item add)",
                        t = if parse(r.to).is_none() { r.to } else { direct.as_str() }
                    )
                } else {
                    format!("ask in a new conversation: {CLI} mail send {BOT}{} \"...\" --new", bot(&direct))
                };
                let shown = if parse(r.to).is_none() { r.to } else { direct.as_str() };
                return Err(refuse(
                    "direct_owner_only",
                    format!("{shown} is {}'s conversation with the owner", bot(&direct)),
                    hint,
                ));
            }
        }
        if to == OWNER && r.new && matches!(kind(from), Some("task" | "routine" | "ask")) {
            return Err(refuse(
                "own_conversation",
                format!("{from} writes to the owner in its own conversation"),
                format!("leave out --new; a new topic is a new task: {CLI} item add --title \"...\""),
            ));
        }
        Ok(())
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

    /// The owner asks again: an unanswered message is typed once more, marked owed.
    pub fn nudge(&self, id: &str, now: u64) -> Result<(Message, Change), RpcError> {
        let m = self.message(id).ok_or_else(|| super::not_found(format!("no message {id:?}")))?;
        if m.to == OWNER || m.from == NOTICE || !m.state.open() {
            return Err(RpcError::invalid_params(format!("{id} waits for no answer: nothing to nudge")));
        }
        let mut m = m.clone();
        if m.state == Stage::Delivered {
            m.state = Stage::Queued;
            m.why = Some("the owner asked again".into());
        }
        m.nudged_ms = Some(now);
        m.forgotten_ms = None;
        Ok((m.clone(), Change { messages: vec![m], ..Default::default() }))
    }
}

/// Labels the core keeps for bots: no one else sets them (bots.md §11.2).
pub const RESERVED: &[&str] = &["bot", "conv", "kind", "item", "routine", "from", "archived"];

pub fn reserved(labels: &std::collections::BTreeMap<String, String>) -> Result<(), RpcError> {
    match labels.keys().find(|k| RESERVED.contains(&k.as_str())) {
        Some(k) => Err(RpcError::new("reserved_label", format!("the label {k:?} is the core's"), String::new())),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "conv_tests.rs"]
mod tests;
