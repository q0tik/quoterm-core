//! Items: cards of an agent's work for the owner, with a status, a feed of
//! events, questions with choices, and links. Each write is one journal line
//! holding its events and, for the owner's writes, the mail its agent gets:
//! who to and what, fixed when written and never worked out again. This file
//! keeps the book (items folded from their events); `decide.rs` decides each
//! write, `live.rs` does the IO, `store.rs` keeps the journal.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod decide;
pub mod live;
mod store;
#[cfg(test)]
mod tests;
pub mod text;
pub mod types;

pub use decide::{Adding, Answered, Close, Gone, adder};

pub const MAX_TITLE: usize = 200;
pub const MAX_DESCRIPTION: usize = 20_000;
pub const MAX_DONE_MEANS: usize = 2_000;
pub const MAX_NOTE: usize = 200;
pub const MAX_QUESTIONS: usize = 5;
pub const MAX_OPTIONS: usize = 8;
pub const MAX_PROMPT: usize = 500;
pub const MAX_LABEL: usize = 150;
pub const MAX_DETAIL: usize = 500;
pub const MAX_URL: usize = 2_000;
pub const MAX_REF: usize = 200;
pub const MAX_LINKS: usize = 200;
/// Closed items `ls` shows without `--all`: closed this many days ago at most.
pub const CLOSED_DAYS: u32 = 7;

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Planned,
    InProgress,
    Waiting,
    NeedsYou,
    Done,
    Cancelled,
}

impl Status {
    pub fn closed(self) -> bool {
        matches!(self, Status::Done | Status::Cancelled)
    }

    pub fn name(self) -> &'static str {
        match self {
            Status::Planned => "planned",
            Status::InProgress => "in-progress",
            Status::Waiting => "waiting",
            Status::NeedsYou => "needs-you",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
        }
    }

    /// `canceled` too.
    pub fn parse(word: &str) -> Option<Status> {
        Some(match word {
            "planned" => Status::Planned,
            "in-progress" => Status::InProgress,
            "waiting" => Status::Waiting,
            "needs-you" => Status::NeedsYou,
            "done" => Status::Done,
            "cancelled" | "canceled" => Status::Cancelled,
            _ => return None,
        })
    }

    /// Where `ls` puts it: needs-you first, closed last.
    pub fn rank(self) -> u8 {
        match self {
            Status::NeedsYou => 0,
            Status::InProgress => 1,
            Status::Waiting => 2,
            Status::Planned => 3,
            Status::Done | Status::Cancelled => 4,
        }
    }
}

/// One choice of a question.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
}

/// A question as asked: its options are numbered from 1.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Asked {
    /// One line, at most 500 characters.
    pub prompt: String,
    /// At most 8; none means a text answer only.
    #[serde(default)]
    pub options: Vec<Choice>,
    /// The option suggested (from 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<u32>,
}

/// A question as a write asks it, with its id.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Posed {
    pub id: String,
    #[serde(flatten)]
    pub asked: Asked,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QuestionState {
    Open,
    Answered,
    Withdrawn,
}

/// The owner's answer to one question: an option (from 1), their own text, or both.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Answer {
    /// `q1`.
    pub question: String,
    #[serde(default)]
    pub pick: Vec<u32>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Reply {
    /// The event that answered it.
    pub event: String,
    pub pick: Vec<u32>,
    pub text: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Withdrawal {
    pub event: String,
    /// `replaced` (ask --replace) or `closed` (done, cancelled).
    pub why: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Question {
    /// `q1`, numbered within its item.
    pub id: String,
    /// The `ask` event.
    pub event: String,
    #[serde(flatten)]
    pub asked: Asked,
    pub state: QuestionState,
    pub answer: Option<Reply>,
    pub withdrawn: Option<Withdrawal>,
}

/// A link as given: `url` (http or https) or `text` (anything else on one line).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct LinkRef {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Link {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
    /// The event that added it.
    pub event: String,
}

/// Where its agent was when it was added.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Default)]
pub struct Origin {
    /// The terminal it was added from (none when the owner added it for a bot).
    pub terminal: Option<String>,
    /// The message or thread it was added from (`add --in`).
    #[serde(rename = "in")]
    pub within: Option<String>,
}

/// What an event did.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(tag = "kind", content = "data", rename_all = "lowercase")]
pub enum What {
    Created {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        done_means: Option<String>,
        status: Status,
        #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
        within: Option<String>,
        /// Its agent: a terminal (`t7`) or a bot's conversation (`bot:cto#th13`).
        agent: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
    },
    /// Fields changed; an empty string clears one.
    Edited {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        done_means: Option<String>,
    },
    Status {
        from: Status,
        to: Status,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// set, ask, answer, done, cancel or reopen.
        cause: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        withdrew: Vec<String>,
    },
    Comment {
        text: String,
    },
    /// The questions' text is in the item's `questions`.
    Ask {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
        questions: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        withdrew: Vec<String>,
    },
    Answer {
        answers: Vec<Answer>,
    },
    Link {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        added: Vec<LinkRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        removed: Vec<LinkRef>,
    },
}

impl What {
    pub fn kind(&self) -> &'static str {
        match self {
            What::Created { .. } => "created",
            What::Edited { .. } => "edited",
            What::Status { .. } => "status",
            What::Comment { .. } => "comment",
            What::Ask { .. } => "ask",
            What::Answer { .. } => "answer",
            What::Link { .. } => "link",
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Event {
    /// `e44`, never again on this core.
    pub id: String,
    /// `i12`.
    pub item: String,
    /// The agent's address, or `owner`.
    pub by: String,
    pub at_ms: u64,
    #[serde(flatten)]
    pub what: What,
}

/// The mail a write owes its agent, fixed when written.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub to: String,
    pub text: String,
}

/// What became of a write's mail: the message made, or why none was.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Sent {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub write: String,
    pub mail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// One write: one journal line, whole or not at all. Its id is its first event's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Write {
    pub id: String,
    pub by: String,
    pub at_ms: u64,
    pub events: Vec<Event>,
    /// The questions an `ask` in it asks, with their ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Posed>,
    /// The owner's writes to a live agent: what it gets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<Outgoing>,
    /// Set in the same line when no mail can go (its agent is gone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<Sent>,
}

/// An item: the fold of its events.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub done_means: Option<String>,
    pub status: Status,
    pub note: Option<String>,
    pub agent: String,
    pub origin: Origin,
    pub thread: Option<String>,
    pub version: u32,
    pub questions: Vec<Question>,
    pub links: Vec<Link>,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub closed_ms: Option<u64>,
    /// The last event worth showing (a status change an ask or answer made is not).
    pub last_event: String,
}

impl Item {
    pub fn open_questions(&self) -> impl Iterator<Item = &Question> {
        self.questions.iter().filter(|q| q.state == QuestionState::Open)
    }

    pub fn question(&self, id: &str) -> Option<&Question> {
        self.questions.iter().find(|q| q.id == id)
    }

    /// Writes by `who` may change it: its agent, or another conversation of the same bot.
    pub fn owned_by(&self, who: &str) -> bool {
        self.agent == who || bot_of(who).is_some_and(|b| bot_of(&self.agent) == Some(b))
    }
}

/// `bot:cto#th13` -> `cto`.
pub fn bot_of(address: &str) -> Option<&str> {
    address.strip_prefix("bot:")?.split_once('#').map(|(bot, _)| bot)
}

/// A write's mail and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    pub item: u32,
    pub mail: Option<Outgoing>,
    pub sent: Option<Sent>,
}

/// An event as kept: in which write.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub event: Event,
    pub write: String,
}

#[derive(Default)]
pub struct Book {
    items: BTreeMap<u32, Item>,
    /// Each item's events, oldest first.
    events: BTreeMap<u32, Vec<Kept>>,
    /// Writes that carry mail (or a reason for none), by write number.
    posts: BTreeMap<u32, Post>,
    /// Ids a failed write handed out (items, events): it may be on disk, so never again.
    used: (u32, u32),
    /// The same for question numbers, per item.
    used_questions: BTreeMap<u32, u32>,
}

pub(crate) fn number(id: &str, prefix: &str) -> Option<u32> {
    id.strip_prefix(prefix)?.parse().ok()
}

/// `i12` or `12`.
pub fn item_number(id: &str) -> Option<u32> {
    number(id, "i").or_else(|| id.parse().ok())
}

/// Which items `ls` shows.
#[derive(Default, Debug)]
pub struct Filter {
    /// One agent (`t7`, `bot:cto#th13`), or with a trailing `#` every conversation of a bot.
    pub agent: Option<String>,
    /// Exact statuses: override everything else.
    pub statuses: Vec<Status>,
    /// Every closed item, however old.
    pub all: bool,
    pub closed_days: u32,
}

impl Book {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.get(&item_number(id)?)
    }

    pub fn events(&self, id: &str) -> &[Kept] {
        item_number(id).and_then(|n| self.events.get(&n)).map_or(&[], Vec::as_slice)
    }

    pub fn event(&self, item: &str, id: &str) -> Option<&Kept> {
        self.events(item).iter().find(|k| k.event.id == id)
    }

    pub fn post(&self, write: &str) -> Option<&Post> {
        self.posts.get(&number(write, "e")?)
    }

    /// The item a thread belongs to (a bot's task conversation): its id and status.
    pub fn by_thread(&self, thread: &str) -> Option<(String, Status)> {
        self.items.values().find(|i| i.thread.as_deref() == Some(thread)).map(|i| (i.id.clone(), i.status))
    }

    /// Items of bots' conversations: (item, its conversation, thread, status).
    pub fn bot_items(&self) -> Vec<(String, String, String, Status)> {
        let bots = self.items.values().filter(|i| bot_of(&i.agent).is_some());
        bots.filter_map(|i| Some((i.id.clone(), i.agent.clone(), i.thread.clone()?, i.status))).collect()
    }

    /// Writes whose mail has not gone yet, oldest first: (write id, item number).
    pub fn owed(&self) -> Vec<(String, u32)> {
        let owed = self.posts.iter().filter(|(_, p)| p.mail.is_some() && p.sent.is_none());
        owed.map(|(n, p)| (format!("e{n}"), p.item)).collect()
    }

    pub fn list(&self, f: &Filter, now: u64) -> Vec<&Item> {
        let day = 24 * 3600 * 1000;
        let mut items: Vec<&Item> = self
            .items
            .values()
            .filter(|i| match &f.agent {
                Some(a) if a.ends_with('#') => i.agent.starts_with(a.as_str()),
                Some(a) => &i.agent == a,
                None => true,
            })
            .filter(|i| match (f.statuses.is_empty(), i.closed_ms) {
                (false, _) => f.statuses.contains(&i.status),
                (true, Some(closed)) => {
                    f.all || f.closed_days > 0 && now.saturating_sub(closed) <= u64::from(f.closed_days) * day
                }
                (true, None) => true,
            })
            .collect();
        items.sort_by(|a, b| a.status.rank().cmp(&b.status.rank()).then(b.updated_ms.cmp(&a.updated_ms)));
        items
    }

    /// Applies a write the journal has taken (or replays it at start).
    pub fn apply(&mut self, w: &Write) {
        let Some(first) = w.events.first() else { return };
        let Some(n) = item_number(&first.item) else { return };
        for e in &w.events {
            let item = self.items.remove(&n);
            if let Some(item) = fold(item, e, &w.asked) {
                self.items.insert(n, item);
            }
            self.events.entry(n).or_default().push(Kept { event: e.clone(), write: w.id.clone() });
        }
        if (w.mail.is_some() || w.sent.is_some())
            && let Some(id) = number(&w.id, "e")
        {
            self.posts.insert(id, Post { item: n, mail: w.mail.clone(), sent: w.sent.clone() });
        }
    }

    /// The write's mail went (or can't): the item's thread is the first one's.
    pub fn sent(&mut self, s: &Sent) {
        let Some(post) = number(&s.write, "e").and_then(|n| self.posts.get_mut(&n)) else { return };
        post.sent = Some(s.clone());
        if let (Some(item), Some(thread)) = (self.items.get_mut(&post.item), &s.thread) {
            item.thread.get_or_insert_with(|| thread.clone());
        }
    }

    /// A write that failed: its ids stay used.
    pub fn burn(&mut self, w: &Write) {
        for e in &w.events {
            self.used.0 = self.used.0.max(item_number(&e.item).unwrap_or(0));
            self.used.1 = self.used.1.max(number(&e.id, "e").unwrap_or(0));
        }
        if let Some(n) = w.events.first().and_then(|e| item_number(&e.item)) {
            let top = w.asked.iter().filter_map(|p| number(&p.id, "q")).max().unwrap_or(0);
            let used = self.used_questions.entry(n).or_default();
            *used = (*used).max(top);
        }
    }

    fn next_item(&self) -> u32 {
        self.items.keys().next_back().copied().unwrap_or(0).max(self.used.0) + 1
    }

    fn next_event(&self) -> u32 {
        let top = self.events.values().filter_map(|v| v.last()).filter_map(|k| number(&k.event.id, "e")).max();
        top.unwrap_or(0).max(self.used.1) + 1
    }

    fn next_question(&self, item: &Item) -> u32 {
        let top = item.questions.iter().filter_map(|q| number(&q.id, "q")).max().unwrap_or(0);
        let used = item_number(&item.id).and_then(|n| self.used_questions.get(&n)).copied().unwrap_or(0);
        top.max(used) + 1
    }
}

/// `mail digest`: bots' items that have needed the owner since before the
/// digest's `since_ms` (the last time they went to needs-you).
pub fn needs_you(digest: &mut crate::owed::Digest, book: &Book) {
    for item in book.items.values().filter(|i| i.status == Status::NeedsYou) {
        let Some(bot) = bot_of(&item.agent) else { continue };
        let asked = book.events(&item.id).iter().rev().find_map(|k| match k.event.what {
            What::Status { to: Status::NeedsYou, .. } => Some(k.event.at_ms),
            _ => None,
        });
        if asked.is_none_or(|at| at > digest.since_ms) {
            continue;
        }
        match digest.bots.iter_mut().find(|b| b.bot == bot) {
            Some(b) => b.needs_you.push(item.id.clone()),
            None => digest.bots.push(crate::owed::DigestBot {
                bot: bot.into(),
                needs_you: vec![item.id.clone()],
                ..Default::default()
            }),
        }
    }
    digest.bots.sort_by(|a, b| a.bot.cmp(&b.bot));
}

/// An item after one more event: the one place its fields change.
pub fn fold(item: Option<Item>, e: &Event, asked: &[Posed]) -> Option<Item> {
    let mut item = match (&e.what, item) {
        (What::Created { title, description, done_means, status, within, agent, thread, terminal }, _) => Item {
            id: e.item.clone(),
            title: title.clone(),
            description: description.clone(),
            done_means: done_means.clone(),
            status: *status,
            note: None,
            agent: agent.clone(),
            origin: Origin { terminal: terminal.clone(), within: within.clone() },
            thread: thread.clone(),
            version: 0,
            questions: Vec::new(),
            links: Vec::new(),
            created_ms: e.at_ms,
            updated_ms: e.at_ms,
            closed_ms: None,
            last_event: e.id.clone(),
        },
        (_, Some(item)) => item,
        (_, None) => return None,
    };
    let withdraw = |item: &mut Item, ids: &[String], why: &str| {
        for q in item.questions.iter_mut().filter(|q| ids.contains(&q.id)) {
            q.state = QuestionState::Withdrawn;
            q.withdrawn = Some(Withdrawal { event: e.id.clone(), why: why.into() });
        }
    };
    let clear = |v: &Option<String>, field: &mut Option<String>| {
        if let Some(v) = v {
            *field = (!v.is_empty()).then(|| v.clone());
        }
    };
    let mut shown = true;
    match &e.what {
        What::Created { .. } | What::Comment { .. } => {}
        What::Edited { title, description, done_means } => {
            if let Some(t) = title.as_ref().filter(|t| !t.is_empty()) {
                item.title = t.clone();
            }
            clear(description, &mut item.description);
            clear(done_means, &mut item.done_means);
        }
        What::Status { to, note, reason, cause, withdrew, .. } => {
            item.status = *to;
            item.note = note.clone().or_else(|| reason.clone());
            item.closed_ms = to.closed().then_some(e.at_ms);
            withdraw(&mut item, withdrew, "closed");
            shown = !matches!(cause.as_str(), "ask" | "answer");
        }
        What::Ask { questions, withdrew, .. } => {
            withdraw(&mut item, withdrew, "replaced");
            for p in asked.iter().filter(|p| questions.contains(&p.id)) {
                item.questions.push(Question {
                    id: p.id.clone(),
                    event: e.id.clone(),
                    asked: p.asked.clone(),
                    state: QuestionState::Open,
                    answer: None,
                    withdrawn: None,
                });
            }
        }
        What::Answer { answers } => {
            for a in answers {
                if let Some(q) = item.questions.iter_mut().find(|q| q.id == a.question) {
                    q.state = QuestionState::Answered;
                    q.answer = Some(Reply { event: e.id.clone(), pick: a.pick.clone(), text: a.text.clone() });
                }
            }
        }
        What::Link { added, removed } => {
            item.links.retain(|l| !removed.iter().any(|r| r.reference == l.reference));
            for a in added {
                let link = Link { kind: a.kind.clone(), reference: a.reference.clone(), event: e.id.clone() };
                item.links.push(link);
            }
        }
    }
    item.version += 1;
    item.updated_ms = e.at_ms;
    if shown {
        item.last_event = e.id.clone();
    }
    Some(item)
}
