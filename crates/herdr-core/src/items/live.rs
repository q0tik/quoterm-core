//! Items' IO: the book behind its own lock, the journal under it, and the
//! outbox that hands the owner's writes to mail. Locks go items -> mail ->
//! core, and mail never takes items'.
use super::decide::{Adding, Answered};
use super::store::{Journal, Record};
use super::types::*;
use super::{Book, Event, Filter, Item, Sent, Status, Write, bot_of, item_number, number, text};
use crate::mail::{OWNER, Send};
use crate::rpc::RpcError;
use crate::runtime::{Core, now_ms};
use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub struct Items {
    book: Mutex<(Book, Journal)>,
}

type Guard<'a> = MutexGuard<'a, (Book, Journal)>;

impl Items {
    pub fn open(state: &Path) -> io::Result<Items> {
        let (journal, records) = Journal::open(&state.join("items.jsonl"))?;
        let mut book = Book::default();
        for r in records {
            match r {
                Record::Write(w) => book.apply(&w),
                Record::Sent(s) => book.sent(&s),
            }
        }
        Ok(Items { book: Mutex::new((book, journal)) })
    }

    fn lock(&self) -> Guard<'_> {
        self.book.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn read<T>(&self, f: impl FnOnce(&Book) -> T) -> T {
        f(&self.lock().0)
    }
}

/// Why mail can't reach this agent now: its terminal ended or went, its bot was removed.
fn gone(core: &Core, agent: &str) -> Option<String> {
    let st = core.lock();
    match crate::terminals::parse_id(agent).map(|id| st.reg.terminals.get(&id)) {
        Some(Some(t)) if t.is_live() => None,
        Some(Some(_)) => Some(format!("{agent} has finished")),
        Some(None) => Some(format!("{agent} was removed")),
        None => bot_gone(&st, agent),
    }
}

/// A bot's conversation: there while its bot is, asleep or not; mail wakes it.
fn bot_gone(st: &crate::runtime::State, agent: &str) -> Option<String> {
    let bot = bot_of(agent)?;
    (!crate::bots::known(st, bot)).then(|| format!("bot:{bot} was removed"))
}

/// Debug builds (tests) only: the core dies where the trigger file says. Empty:
/// after a write is on disk, before its mail; `before`: before the write;
/// `mail`: after its mail is made, before the line saying so.
fn crash_point(at: &str) {
    #[cfg(debug_assertions)]
    if let Some(path) = crate::legacy::var_os("QC_ITEMS_CRASH_AFTER_WRITE")
        && std::fs::read_to_string(&path).is_ok_and(|s| s.trim() == at)
        && std::fs::remove_file(&path).is_ok()
    {
        std::process::abort();
    }
    #[cfg(not(debug_assertions))]
    let _ = at;
}

/// Decide against the book, write the line, apply it; then its mail goes,
/// after any of its item's mail still owed, so an item's mail keeps its order
/// and its thread. Returns the write (none when nothing changed) and its mail.
fn write<T>(
    core: &Core,
    decide: impl FnOnce(&Book, super::Gone) -> Result<(T, Write), RpcError>,
) -> Result<(T, Write, Option<MailRef>), RpcError> {
    let mut guard = core.items.lock();
    let (out, w) = decide(&guard.0, &|agent: &str| gone(core, agent))?;
    if w.events.is_empty() {
        return Ok((out, w, None));
    }
    let (book, journal) = &mut *guard;
    crash_point("before");
    if let Err(e) = journal.append(&Record::Write(Box::new(w.clone()))) {
        book.burn(&w);
        return Err(RpcError::internal(format!("cannot save items: {e}")));
    }
    book.apply(&w);
    crash_point("");
    let mut failed = None;
    if w.mail.is_some() {
        let item = item_number(&w.events[0].item).unwrap_or(0);
        failed = flush(core, &mut guard, Some(item)).err();
    }
    let mail = mail_ref(core, &guard.0, &w.id).map(|mut m| {
        if m.state == "owed" {
            m.why = failed.clone();
        }
        m
    });
    Ok((out, w, mail))
}

/// Sends the mail of writes that owe it (one item's, or all), oldest first.
/// A write whose mail can't be saved stays owed and is tried again.
fn flush(core: &Core, guard: &mut Guard, item: Option<u32>) -> Result<(), String> {
    for (write, n) in guard.0.owed() {
        if item.is_some_and(|i| i != n) {
            continue;
        }
        let (book, journal) = &mut **guard;
        let (Some(post), Some(it)) = (book.post(&write), book.items.get(&n)) else { continue };
        let mail = post.mail.clone().expect("owed mail");
        let key = format!("{}/{write}", it.id);
        let within = it.thread.as_deref();
        let send = Send { from: OWNER, to: &mail.to, text: &mail.text, within, labels: BTreeMap::new(), new: false };
        let sent = match core.mail.change(core, |b| b.send_keyed(send, &it.id, &key, now_ms())) {
            Ok(m) => Sent { write: write.clone(), mail: Some(m.id), thread: Some(m.thread), why: None },
            Err(e) if e.kind == "internal" => return Err(e.message),
            Err(e) => Sent { write: write.clone(), mail: None, thread: None, why: Some(e.message) },
        };
        crash_point("mail");
        // Not saved: the next start sends it again under the same key, and mail returns the same message.
        if let Err(e) = journal.append(&Record::Sent(sent.clone())) {
            let _ = writeln!(io::stderr(), "core: items: cannot save that {write}'s mail went: {e}");
        }
        book.sent(&sent);
    }
    Ok(())
}

/// The outbox: mail owed by writes on disk (a crash after a write, mail that
/// could not be saved). At start before connections are taken, and before
/// each delivery round.
pub fn drain(core: &Core) {
    let mut guard = core.items.lock();
    if guard.0.owed().is_empty() {
        return;
    }
    if let Err(e) = flush(core, &mut guard, None) {
        let _ = writeln!(io::stderr(), "core: items mail: {e}");
    }
}

/// The mail a write made, as it is now.
fn mail_ref(core: &Core, book: &Book, write: &str) -> Option<MailRef> {
    let post = book.post(write)?;
    Some(match &post.sent {
        None => MailRef { id: None, state: "owed".into(), attempts: None, why: None },
        Some(Sent { mail: None, why, .. }) => {
            MailRef { id: None, state: "none".into(), attempts: None, why: why.clone() }
        }
        Some(Sent { mail: Some(id), .. }) => {
            let m = core.mail.read(|b| b.message(id).map(|m| (m.state.name(), m.attempts, m.why.clone())));
            let (state, attempts, why) = m.unwrap_or(("owed", 0, None));
            MailRef { id: Some(id.clone()), state: state.into(), attempts: Some(attempts), why }
        }
    })
}

/// Its agent as read now.
fn agent(core: &Core, address: &str) -> AgentView {
    let bot = bot_of(address).map(String::from);
    let st = core.lock();
    let t = crate::terminals::parse_id(address).and_then(|id| st.reg.terminals.get(&id));
    let (who, named) = (t.map(crate::notes::who), bot.as_deref().and_then(|b| crate::bots::name(&st, b)));
    drop(st);
    // A bot made since the bots' last round is read from its folder.
    let named = named.or_else(|| crate::bots::read(&core.paths, bot.as_deref()?).ok().map(|f| f.name));
    let name = who.or(named).unwrap_or_else(|| address.to_string());
    AgentView { address: address.into(), name, live: gone(core, address).is_none(), bot }
}

fn returned(core: &Core, book: &Book, item: &Item) -> bool {
    let last = book.events(&item.id).iter().rev().find_map(|k| book.post(&k.write).filter(|p| p.sent.is_some()));
    let id = last.and_then(|p| p.sent.as_ref()?.mail.clone());
    id.is_some_and(|id| core.mail.read(|b| b.message(&id).is_some_and(|m| m.state == crate::mail::Stage::Bounced)))
}

fn last_event(book: &Book, item: &Item) -> LastEvent {
    match book.event(&item.id, &item.last_event) {
        Some(k) => LastEvent {
            id: k.event.id.clone(),
            kind: k.event.what.kind().into(),
            by: k.event.by.clone(),
            at_ms: k.event.at_ms,
            text: text::line(item, &k.event),
        },
        None => LastEvent {
            id: item.last_event.clone(),
            kind: String::new(),
            by: String::new(),
            at_ms: 0,
            text: String::new(),
        },
    }
}

fn view(core: &Core, book: &Book, item: &Item) -> ItemView {
    let i = item.clone();
    ItemView {
        agent: agent(core, &i.agent),
        returned: returned(core, book, item),
        last_event: last_event(book, item),
        id: i.id,
        title: i.title,
        description: i.description,
        done_means: i.done_means,
        status: i.status,
        note: i.note,
        origin: i.origin,
        thread: i.thread,
        version: i.version,
        questions: i.questions,
        links: i.links,
        created_ms: i.created_ms,
        updated_ms: i.updated_ms,
        closed_ms: i.closed_ms,
    }
}

fn events<'a>(core: &Core, book: &Book, events: impl Iterator<Item = (&'a Event, &'a str)>) -> Vec<EventView> {
    let mut out = Vec::new();
    for (e, write) in events {
        let mail = (e.id == write).then(|| mail_ref(core, book, write)).flatten();
        out.push(EventView { event: e.clone(), write: write.into(), mail });
    }
    out
}

/// The item after a write and the events it wrote.
fn after(core: &Core, id: &str, w: &Write) -> (ItemView, Vec<EventView>) {
    let guard = core.items.lock();
    let book = &guard.0;
    let item = book.item(id).expect("the item written");
    (view(core, book, item), events(core, book, w.events.iter().map(|e| (e, w.id.as_str()))))
}

/// A write by `by` on item `id`: the item after it, what it wrote, its mail.
fn written(
    core: &Core,
    id: &str,
    decide: impl FnOnce(&Book, super::Gone) -> Result<Write, RpcError>,
) -> Result<ItemWriteResult, RpcError> {
    let ((), w, mail) = write(core, |b, gone| Ok(((), decide(b, gone)?)))?;
    let (item, events) = after(core, id, &w);
    Ok(ItemWriteResult { item, events, mail })
}

pub fn add(core: &Core, by: &str, to: &Adding, p: &ItemAddParams) -> Result<ItemAddResult, RpcError> {
    let (id, w, _) = write(core, |b, _| {
        let w = b.add(by, to, p, now_ms())?;
        Ok((w.events[0].item.clone(), w))
    })?;
    let (item, events) = after(core, &id, &w);
    let conversation = bot_of(&to.agent).map(|_| to.agent.clone());
    Ok(ItemAddResult { item, events, conversation, terminal: None })
}

/// Who a bot's task is for and where it lives (bots.md §3.4, step 2 of `item add`).
pub struct BotTask<'a> {
    /// `owner`, or the bot's conversation that asked (`bot:cto#th7`).
    pub by: &'a str,
    /// The task's conversation (`bot:cto#th13`): the item's agent.
    pub conversation: &'a str,
    /// Its thread (`th13`): the item's thread.
    pub thread: &'a str,
    /// The terminal of the conversation that asked; none when the owner adds it.
    pub terminal: Option<&'a str>,
}

/// Checks params as `add` would, writing nothing: a bad title makes no thread.
pub fn check_add(p: &ItemAddParams) -> Result<(), RpcError> {
    let to = Adding { agent: "bot:check#th0".into(), ..Default::default() };
    Book::default().add(OWNER, &to, p, 0).map(drop)
}

/// Step 2 of a bot's task: the item, one journal line, in its own conversation.
pub fn add_bot(core: &Core, task: BotTask, p: &ItemAddParams) -> Result<ItemAddResult, RpcError> {
    let to = Adding {
        agent: task.conversation.into(),
        thread: Some(task.thread.into()),
        terminal: task.terminal.map(String::from),
        within: None,
    };
    add(core, task.by, &to, p)
}

pub fn list(core: &Core, f: &Filter) -> ItemListResult {
    let guard = core.items.lock();
    let book = &guard.0;
    let mut agents: BTreeMap<String, AgentView> = BTreeMap::new();
    let mut items = Vec::new();
    for item in book.list(f, now_ms()) {
        let a = agents.entry(item.agent.clone()).or_insert_with(|| agent(core, &item.agent)).clone();
        items.push(ItemSummary {
            id: item.id.clone(),
            title: item.title.clone(),
            status: item.status,
            note: item.note.clone(),
            agent: a,
            version: item.version,
            open_questions: item.open_questions().count(),
            links: item.links.len(),
            returned: returned(core, book, item),
            created_ms: item.created_ms,
            updated_ms: item.updated_ms,
            closed_ms: item.closed_ms,
            last_event: last_event(book, item),
        });
    }
    ItemListResult { items }
}

pub fn show(core: &Core, p: &ItemShowParams) -> Result<ItemShowResult, RpcError> {
    let guard = core.items.lock();
    let book = &guard.0;
    let item = book.item(&p.id).ok_or_else(|| {
        RpcError::new("not_found", format!("no item {:?}", p.id), format!("see `{} item ls`", crate::mail::CLI))
    })?;
    let after = match &p.after {
        Some(e) => number(e, "e").ok_or_else(|| RpcError::invalid_params(format!("{e:?} is not an event (e41)")))?,
        None => 0,
    };
    let kept = book.events(&item.id).iter().filter(|k| number(&k.event.id, "e").is_some_and(|n| n > after));
    let events = events(core, book, kept.map(|k| (&k.event, k.write.as_str())));
    Ok(ItemShowResult { item: view(core, book, item), events })
}

pub fn set(core: &Core, by: &str, p: &ItemSetParams) -> Result<ItemWriteResult, RpcError> {
    let r = written(core, &p.id, |b, _| b.set(by, p, now_ms()))?;
    // A bot's task starts its conversation when it goes in progress (planned waits).
    let started = r.events.iter().any(|e| matches!(e.event.what, super::What::Status { to: Status::InProgress, .. }));
    if started && bot_of(&r.item.agent.address).is_some() {
        crate::bots::want(core, &r.item.agent.address);
    }
    Ok(r)
}

/// At start, after the outbox: task threads a crash left between `item add`'s
/// steps get their label or are archived (bots' layer); an item in progress
/// whose thread had lost its label is woken only once it has it again.
pub fn restore_bots(core: &std::sync::Arc<Core>) {
    let items = core.items.read(Book::bot_items);
    let map: BTreeMap<String, String> = items.iter().map(|(i, _, t, _)| (t.clone(), i.clone())).collect();
    let unlabelled: Vec<String> = core.mail.read(|b| {
        let lost = |t: &str| b.thread(t).is_some_and(|th| th.item.is_none() && !th.labels.contains_key("item"));
        let started = items.iter().filter(|(_, _, t, s)| *s == Status::InProgress && lost(t));
        started.map(|(_, agent, _, _)| agent.clone()).collect()
    });
    crate::bots::live::restore_tasks(core, &map);
    for conversation in unlabelled {
        crate::bots::want(core, &conversation);
    }
}

pub fn comment(core: &Core, by: &str, p: &ItemCommentParams) -> Result<ItemWriteResult, RpcError> {
    written(core, &p.id, |b, gone| b.comment(by, p, now_ms(), gone))
}

pub fn link(core: &Core, by: &str, p: &ItemLinkParams) -> Result<ItemWriteResult, RpcError> {
    written(core, &p.id, |b, _| b.link(by, p, now_ms()))
}

pub fn done(core: &Core, by: &str, p: &ItemDoneParams) -> Result<ItemWriteResult, RpcError> {
    let note = p.note.as_deref();
    written(core, &p.id, |b, gone| {
        b.close(
            by,
            &super::Close { id: &p.id, to: Status::Done, why: note, expected: p.expected_version },
            now_ms(),
            gone,
        )
    })
}

pub fn cancel(core: &Core, by: &str, p: &ItemCancelParams) -> Result<ItemWriteResult, RpcError> {
    let reason = Some(p.reason.as_str());
    written(core, &p.id, |b, gone| {
        b.close(
            by,
            &super::Close { id: &p.id, to: Status::Cancelled, why: reason, expected: p.expected_version },
            now_ms(),
            gone,
        )
    })
}

pub fn ask(core: &Core, by: &str, p: &ItemAskParams) -> Result<ItemAskResult, RpcError> {
    let r = written(core, &p.id, |b, _| b.ask(by, p, now_ms()))?;
    let asked = r.events.iter().find_map(|e| match &e.event.what {
        super::What::Ask { questions, .. } => Some(questions.clone()),
        _ => None,
    });
    Ok(ItemAskResult { item: r.item, events: r.events, questions: asked.unwrap_or_default(), mail: r.mail })
}

pub fn answer(core: &Core, by: &str, p: &ItemAnswerParams) -> Result<ItemAnswerResult, RpcError> {
    let (dup, w, mail) = write(core, |b, gone| match b.answer(by, p, now_ms(), gone)? {
        Answered::Write(w) => Ok((None, *w)),
        Answered::Duplicate(write) => Ok((Some(write), Write::default())),
    })?;
    match dup {
        Some(write) => {
            let guard = core.items.lock();
            let book = &guard.0;
            let item = book.item(&p.id).expect("the item answered");
            let (item, mail) = (view(core, book, item), mail_ref(core, book, &write));
            Ok(ItemAnswerResult { item, events: Vec::new(), mail, duplicate: true })
        }
        None => {
            let (item, events) = after(core, &p.id, &w);
            Ok(ItemAnswerResult { item, events, mail, duplicate: false })
        }
    }
}
