//! What each write would be, decided against the book without changing it:
//! who may, which events, and the mail the owner's writes send.
use super::types::*;
use super::*;
use crate::mail::{CLI, MAX_TEXT, OWNER};
use crate::rpc::RpcError;

/// Why mail can't reach an agent now (`t7 has finished`), if so.
pub type Gone<'a> = &'a dyn Fn(&str) -> Option<String>;

/// An answer: written, or every question named was already answered by this write.
#[derive(Debug)]
pub enum Answered {
    Write(Box<Write>),
    Duplicate(String),
}

/// A close: done or cancelled, with its note or reason, at the version read.
pub struct Close<'a> {
    pub id: &'a str,
    pub to: Status,
    pub why: Option<&'a str>,
    pub expected: Option<u32>,
}

/// Where a new item belongs: its agent, its thread, where it was added from.
#[derive(Default, Debug)]
pub struct Adding {
    /// `t7`, or a bot's task conversation (`bot:cto#th13`).
    pub agent: String,
    pub thread: Option<String>,
    pub terminal: Option<String>,
    /// `--in`: the message or thread given.
    pub within: Option<String>,
}

/// Whose task an `add` makes: a bot's (the owner with `--bot`, or any of the
/// bot's conversations), else none: the caller's own item.
pub fn adder<'a>(by: &'a str, bot: Option<&'a str>, within: Option<&str>) -> Result<Option<&'a str>, RpcError> {
    if let Some(bot) = bot.filter(|_| by != OWNER) {
        return Err(RpcError::new(
            "owner_only",
            "only the owner adds an item for a bot",
            format!("ask the bot in a new conversation: {CLI} mail send bot:{bot} \"...\" --new"),
        ));
    }
    let bot = bot.or_else(|| bot_of(by));
    if bot.is_some() && within.is_some() {
        return Err(invalid("a bot's item gets its own task conversation; --in is not taken")
            .with_hint("link the message instead: --link m42"));
    }
    Ok(bot)
}

fn usage(message: impl Into<String>) -> RpcError {
    RpcError::new("usage", message, format!("see `{CLI} item --help`"))
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::invalid_params(message)
}

/// Without control characters (newlines and tabs stay), not empty, at most `max` characters;
/// one line unless `lines`.
pub fn text(value: &str, what: &str, max: usize, lines: bool) -> Result<String, RpcError> {
    let value: String = value.chars().filter(|&c| c == '\n' || c == '\t' || !c.is_control()).collect();
    if value.trim().is_empty() {
        return Err(usage(format!("{what} is empty")));
    }
    if !lines && value.contains('\n') {
        return Err(invalid(format!("{what} is one line")));
    }
    let n = value.chars().count();
    if n > max {
        let hint = if lines { "put the rest in a file and link it" } else { "say it shorter" };
        return Err(invalid(format!("{what} is {n} characters, at most {max}")).with_hint(hint));
    }
    Ok(value)
}

fn optional(value: Option<&str>, what: &str, max: usize, lines: bool) -> Result<Option<String>, RpcError> {
    value.map(|v| text(v, what, max, lines)).transpose()
}

/// `http(s)://…` is a url, anything else on one line is text.
pub fn link(value: &str) -> Result<LinkRef, RpcError> {
    let url = value.starts_with("http://") || value.starts_with("https://");
    let (kind, max) = if url { ("url", MAX_URL) } else { ("text", MAX_REF) };
    Ok(LinkRef { kind: kind.into(), reference: text(value, "a link", max, false)? })
}

fn not_found(id: &str) -> RpcError {
    RpcError::new("not_found", format!("no item {id:?}"), format!("see `{CLI} item ls`"))
}

fn not_an_agent(what: &str) -> RpcError {
    RpcError::new(
        "not_an_agent",
        format!("only an item's agent can {what}"),
        format!(
            "the owner answers (item answer), comments, marks done or cancels; an item for a bot: {CLI} item add --bot ID"
        ),
    )
}

fn closed(item: &Item, book: &Book) -> RpcError {
    let at = book.events(&item.id).iter().rev().find(|k| matches!(k.event.what, What::Status { .. }));
    let at = at.map(|k| format!(" ({})", k.event.id)).unwrap_or_default();
    RpcError::new(
        "closed",
        format!("{} is {}", item.id, item.status.name()),
        format!(
            "it was {}{at}; its agent can reopen it: {CLI} item set {} --status in-progress",
            item.status.name(),
            item.id
        ),
    )
}

/// A draft write: events made one by one, the item folded after each.
struct Draft<'a> {
    by: &'a str,
    now: u64,
    item: Option<Item>,
    id: String,
    events: Vec<Event>,
    asked: Vec<Posed>,
    next: u32,
}

impl<'a> Draft<'a> {
    fn new(book: &'a Book, item: Option<&Item>, by: &'a str, now: u64) -> Draft<'a> {
        let id = item.map_or_else(|| format!("i{}", book.next_item()), |i| i.id.clone());
        let item = item.cloned();
        Draft { by, now, item, id, events: Vec::new(), asked: Vec::new(), next: book.next_event() }
    }

    fn push(&mut self, what: What) {
        let e =
            Event { id: format!("e{}", self.next), item: self.id.clone(), by: self.by.into(), at_ms: self.now, what };
        self.next += 1;
        self.item = fold(self.item.take(), &e, &self.asked);
        self.events.push(e);
    }

    /// The write. An owner's answer, comment, done or cancel (`gone` given) sends
    /// its agent mail, or says why none can go; an add sends none.
    fn done(self, gone: Option<Gone>) -> Write {
        let id = self.events.first().map(|e| e.id.clone()).unwrap_or_default();
        let (mut mail, mut sent) = (None, None);
        if let (Some(item), Some(gone)) =
            (self.item.as_ref().filter(|_| self.by == OWNER && !self.events.is_empty()), gone)
        {
            match gone(&item.agent) {
                None => mail = Some(Outgoing { to: item.agent.clone(), text: super::text::mail(item, &self.events) }),
                Some(why) => sent = Some(Sent { write: id.clone(), mail: None, thread: None, why: Some(why) }),
            }
        }
        Write { id, by: self.by.into(), at_ms: self.now, events: self.events, asked: self.asked, mail, sent }
    }
}

/// The owner reaches every item; an agent its own (a bot: every conversation's of that bot).
fn may_write(by: &str, item: &Item) -> Result<(), RpcError> {
    if by == OWNER || item.owned_by(by) {
        return Ok(());
    }
    Err(RpcError::new(
        "not_yours",
        format!("{} is {}'s item", item.id, item.agent),
        format!("write only your own items; read any with {CLI} item show {}", item.id),
    ))
}

fn agent_writes(by: &str, item: &Item, what: &str) -> Result<(), RpcError> {
    if by == OWNER {
        return Err(not_an_agent(what));
    }
    may_write(by, item)
}

impl Book {
    fn find(&self, id: &str) -> Result<&Item, RpcError> {
        self.item(id).ok_or_else(|| not_found(id))
    }

    fn version(&self, item: &Item, expected: Option<u32>) -> Result<(), RpcError> {
        match expected {
            Some(v) if v != item.version => {
                let seen = (v as usize).checked_sub(1).and_then(|n| self.events(&item.id).get(n));
                let after = seen.map(|k| format!(" --after {}", k.event.id)).unwrap_or_default();
                Err(RpcError::new(
                    "conflict",
                    format!("{} is at version {}, not {v}", item.id, item.version),
                    format!("read it again: {CLI} item show {}{after}, then decide", item.id),
                ))
            }
            _ => Ok(()),
        }
    }

    pub fn add(&self, by: &str, to: &Adding, p: &ItemAddParams, now: u64) -> Result<Write, RpcError> {
        if by == OWNER && bot_of(&to.agent).is_none() {
            return Err(not_an_agent("add one"));
        }
        let title = text(&p.title, "the title", MAX_TITLE, false)?;
        let description = optional(p.description.as_deref(), "the description", MAX_DESCRIPTION, true)?;
        let done_means = optional(p.done_means.as_deref(), "done-means", MAX_DONE_MEANS, true)?;
        let status = match p.status.as_deref().map(|s| (s, Status::parse(s))) {
            None => Status::Planned,
            Some((_, Some(s @ (Status::Planned | Status::InProgress)))) => s,
            Some((s, _)) => return Err(invalid(format!("an item starts planned or in-progress, not {s:?}"))),
        };
        let mut links = Vec::new();
        for l in &p.links {
            let l = link(l)?;
            if !links.contains(&l) {
                links.push(l);
            }
        }
        if links.len() > MAX_LINKS {
            return Err(invalid(format!("at most {MAX_LINKS} links")));
        }
        let mut d = Draft::new(self, None, by, now);
        d.push(What::Created {
            title,
            description,
            done_means,
            status,
            within: to.within.clone(),
            agent: to.agent.clone(),
            thread: to.thread.clone(),
            terminal: to.terminal.clone(),
        });
        if !links.is_empty() {
            d.push(What::Link { added: links, removed: Vec::new() });
        }
        Ok(d.done(None))
    }

    pub fn set(&self, by: &str, p: &ItemSetParams, now: u64) -> Result<Write, RpcError> {
        let item = self.find(&p.id)?;
        agent_writes(by, item, "set it")?;
        self.version(item, p.expected_version)?;
        let to = p.status.as_deref().map(|s| Status::parse(s).ok_or_else(|| invalid(format!("no status {s:?}"))));
        let to = to.transpose()?;
        let note = optional(p.note.as_deref(), "the note", MAX_NOTE, false)?;
        let reason = optional(p.reason.as_deref(), "the reason", MAX_NOTE, false)?;
        let comment = optional(p.comment.as_deref(), "the comment", MAX_TEXT, true)?;
        let title = optional(p.title.as_deref(), "the title", MAX_TITLE, false)?.filter(|t| *t != item.title);
        let field = |v: Option<&str>, now: &Option<String>, what, max| match v {
            Some("") => Ok(now.is_some().then(String::new)),
            v => Ok(optional(v, what, max, true)?.filter(|v| Some(v) != now.as_ref())),
        };
        let description = field(p.description.as_deref(), &item.description, "the description", MAX_DESCRIPTION)?;
        let done_means = field(p.done_means.as_deref(), &item.done_means, "done-means", MAX_DONE_MEANS)?;
        let edits = title.is_some() || description.is_some() || done_means.is_some();
        let reopen = to.is_some_and(|s| matches!(s, Status::Planned | Status::InProgress));
        if item.status.closed() && !reopen && (to.is_some() || edits) {
            return Err(closed(item, self));
        }
        match (to, &note, &reason) {
            (None, Some(_), _) | (None, _, Some(_)) => return Err(invalid("--note and --reason go with --status")),
            (Some(Status::Waiting), None, _) => return Err(invalid("waiting needs --note: what it waits for")),
            (Some(Status::Cancelled), _, None) => return Err(invalid("cancelled needs --reason")),
            (Some(Status::Waiting | Status::Done), _, Some(_)) => return Err(invalid("--reason goes with cancelled")),
            (Some(s), Some(_), _) if !matches!(s, Status::Waiting | Status::Done) => {
                return Err(invalid("--note goes with waiting or done"));
            }
            (Some(Status::NeedsYou), ..) if comment.is_none() && item.open_questions().next().is_none() => {
                return Err(invalid("needs-you needs --comment, or an open question")
                    .with_hint(format!("ask it: {CLI} item ask {} --ask \"...\" --option \"...\"", item.id)));
            }
            _ => {}
        }
        let mut d = Draft::new(self, Some(item), by, now);
        if edits {
            d.push(What::Edited { title, description, done_means });
        }
        if let Some(text) = comment {
            d.push(What::Comment { text });
        }
        let changed = |to: Status| to != item.status || note.as_ref().or(reason.as_ref()) != item.note.as_ref();
        if let Some(to) = to.filter(|&to| changed(to)) {
            let withdrew = if to.closed() { item.open_questions().map(|q| q.id.clone()).collect() } else { Vec::new() };
            let cause = if item.status.closed() { "reopen" } else { "set" };
            d.push(What::Status { from: item.status, to, note, reason, cause: cause.into(), withdrew });
        }
        Ok(d.done(None))
    }

    pub fn comment(&self, by: &str, p: &ItemCommentParams, now: u64, gone: Gone) -> Result<Write, RpcError> {
        let item = self.find(&p.id)?;
        may_write(by, item)?;
        self.version(item, p.expected_version)?;
        let text = text(&p.text, "the comment", MAX_TEXT, true)?;
        let mut d = Draft::new(self, Some(item), by, now);
        d.push(What::Comment { text });
        Ok(d.done(Some(gone)))
    }

    pub fn ask(&self, by: &str, p: &ItemAskParams, now: u64) -> Result<Write, RpcError> {
        let item = self.find(&p.id)?;
        agent_writes(by, item, "ask in it")?;
        self.version(item, p.expected_version)?;
        if item.status.closed() {
            return Err(closed(item, self));
        }
        match p.questions.len() {
            0 => return Err(usage("ask at least one question (--ask)")),
            n if n > MAX_QUESTIONS => return Err(invalid(format!("{n} questions, at most {MAX_QUESTIONS} at once"))),
            _ => {}
        }
        let context = optional(p.context.as_deref(), "the comment", MAX_TEXT, true)?;
        let mut posed = Vec::new();
        let first = self.next_question(item);
        for (n, q) in (first..).zip(&p.questions) {
            if q.options.len() > MAX_OPTIONS {
                return Err(invalid(format!("{} options, at most {MAX_OPTIONS}", q.options.len())));
            }
            let mut options = Vec::new();
            for o in &q.options {
                let label = text(&o.label, "an option", MAX_LABEL, false)?;
                let detail = optional(o.detail.as_deref(), "an option's detail", MAX_DETAIL, false)?;
                options.push(Choice { label, detail });
            }
            if let Some(r) = q.recommended.filter(|&r| r == 0 || r as usize > options.len()) {
                return Err(invalid(format!("--recommended {r}: the question has {} options", options.len())));
            }
            let prompt = text(&q.prompt, "a question", MAX_PROMPT, false)?;
            posed.push(Posed { id: format!("q{n}"), asked: Asked { prompt, options, recommended: q.recommended } });
        }
        let withdrew = if p.replace { item.open_questions().map(|q| q.id.clone()).collect() } else { Vec::new() };
        let mut d = Draft::new(self, Some(item), by, now);
        let questions = posed.iter().map(|q| q.id.clone()).collect();
        d.asked = posed;
        d.push(What::Ask { context, questions, withdrew });
        if item.status != Status::NeedsYou {
            let to = Status::NeedsYou;
            let what = What::Status {
                from: item.status,
                to,
                note: None,
                reason: None,
                cause: "ask".into(),
                withdrew: Vec::new(),
            };
            d.push(what);
        }
        Ok(d.done(None))
    }

    /// Checked in the order the contract gives: item, closed, questions, withdrawn,
    /// all answered (a repeat, version not checked), some answered, version, picks, agent.
    pub fn answer(&self, by: &str, p: &ItemAnswerParams, now: u64, gone: Gone) -> Result<Answered, RpcError> {
        if by != OWNER {
            return Err(RpcError::new(
                "owner_only",
                "only the owner answers an item's questions",
                format!("comment on your own item instead: {CLI} item comment {} --text ...", p.id),
            ));
        }
        let item = self.find(&p.id)?;
        if item.status.closed() {
            return Err(closed(item, self));
        }
        if p.answers.is_empty() {
            return Err(usage("answer at least one question (--question)"));
        }
        let mut questions = Vec::new();
        for a in &p.answers {
            let q = item.question(&a.question).ok_or_else(|| {
                RpcError::new("not_found", format!("{} has no question {:?}", item.id, a.question), "")
                    .with_hint(format!("see {CLI} item show {}", item.id))
            })?;
            if questions.iter().any(|x: &&Question| x.id == q.id) {
                return Err(invalid(format!("{} answered twice", q.id)));
            }
            questions.push(q);
        }
        if let Some(q) = questions.iter().find(|q| q.state == QuestionState::Withdrawn) {
            let why = q.withdrawn.as_ref().map_or("", |w| w.why.as_str());
            return Err(RpcError::new(
                "withdrawn",
                format!("{} was withdrawn ({why})", q.id),
                format!("see the open ones: {CLI} item show {}", item.id),
            ));
        }
        let answered = |q: &&&Question| q.state == QuestionState::Answered;
        if questions.iter().all(|q| answered(&q)) {
            let event = questions[0].answer.as_ref().map(|a| a.event.as_str()).unwrap_or_default();
            let write = self.event(&item.id, event).map(|k| k.write.clone()).unwrap_or_default();
            return Ok(Answered::Duplicate(write));
        }
        if let Some(q) = questions.iter().find(answered) {
            let open: Vec<&str> = questions.iter().filter(|q| !answered(q)).map(|q| q.id.as_str()).collect();
            let at = q.answer.as_ref().map(|a| a.event.as_str()).unwrap_or_default();
            return Err(RpcError::new(
                "answered",
                format!("{} is already answered ({at})", q.id),
                format!("send only the open ones: {}", open.join(", ")),
            ));
        }
        self.version(item, p.expected_version)?;
        let mut answers = Vec::new();
        for (a, q) in p.answers.iter().zip(&questions) {
            let n = q.asked.options.len();
            match a.pick.as_slice() {
                [] if a.text.is_none() => return Err(invalid(format!("{}: give --pick or --text", q.id))),
                [_] if n == 0 => return Err(invalid(format!("{} has no options: answer with --text", q.id))),
                [_, _, ..] => return Err(invalid(format!("{}: one --pick only", q.id))),
                [k] if *k == 0 || *k as usize > n => {
                    return Err(invalid(format!("{}: --pick {k} is not one of its {n} options", q.id)));
                }
                _ => {}
            }
            let text = optional(a.text.as_deref(), "the answer", MAX_TEXT, true)?;
            answers.push(Answer { question: q.id.clone(), pick: a.pick.clone(), text });
        }
        if let Some(why) = gone(&item.agent) {
            return Err(RpcError::new(
                "finished",
                format!("{why}: the answer would reach nobody"),
                format!("cancel it or mark it done: {CLI} item cancel {} --reason ...", item.id),
            ));
        }
        let mut d = Draft::new(self, Some(item), by, now);
        d.push(What::Answer { answers });
        let after = d.item.as_ref().expect("the item");
        if after.status == Status::NeedsYou && after.open_questions().next().is_none() {
            let (from, to) = (Status::NeedsYou, Status::InProgress);
            d.push(What::Status { from, to, note: None, reason: None, cause: "answer".into(), withdrew: Vec::new() });
        }
        Ok(Answered::Write(Box::new(d.done(Some(gone)))))
    }

    pub fn link(&self, by: &str, p: &ItemLinkParams, now: u64) -> Result<Write, RpcError> {
        let item = self.find(&p.id)?;
        agent_writes(by, item, "link in it")?;
        self.version(item, p.expected_version)?;
        if item.status.closed() {
            return Err(closed(item, self));
        }
        if p.refs.is_empty() {
            return Err(usage("give a link"));
        }
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        for r in &p.refs {
            let l = link(r)?;
            let has = item.links.iter().any(|x| x.reference == l.reference);
            match (p.remove, has) {
                (false, false) if !added.contains(&l) => added.push(l),
                (true, true) if !removed.contains(&l) => removed.push(l),
                _ => {}
            }
        }
        if item.links.len() + added.len() > MAX_LINKS {
            return Err(invalid(format!("at most {MAX_LINKS} links on an item")));
        }
        let mut d = Draft::new(self, Some(item), by, now);
        if !added.is_empty() || !removed.is_empty() {
            d.push(What::Link { added, removed });
        }
        Ok(d.done(None))
    }

    /// `done` (with an optional note) or `cancel` (with a reason): open questions are withdrawn.
    pub fn close(&self, by: &str, c: &Close, now: u64, gone: Gone) -> Result<Write, RpcError> {
        let (id, to, why, expected) = (c.id, c.to, c.why, c.expected);
        let item = self.find(id)?;
        may_write(by, item)?;
        self.version(item, expected)?;
        if item.status.closed() {
            return Err(closed(item, self));
        }
        let (note, reason, cause) = match to {
            Status::Cancelled => {
                let reason = why.filter(|r| !r.trim().is_empty()).ok_or_else(|| invalid("cancel needs --reason"))?;
                (None, Some(text(reason, "the reason", MAX_NOTE, false)?), "cancel")
            }
            _ => (optional(why, "the note", MAX_NOTE, false)?, None, "done"),
        };
        let withdrew = item.open_questions().map(|q| q.id.clone()).collect();
        let mut d = Draft::new(self, Some(item), by, now);
        d.push(What::Status { from: item.status, to, note, reason, cause: cause.into(), withdrew });
        Ok(d.done(Some(gone)))
    }
}
