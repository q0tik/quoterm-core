//! Mail's IO: the book behind its own lock (never held with the core's), the
//! journal under it, events, and the delivery loop that types mail into
//! agents' terminals with the same paste + Enter as `send`.
use super::store::Journal;
use super::{Book, Change, Message, NOTICE, Owner, Program, Seen, Thread, envelope};
use crate::rpc::RpcError;
use crate::runtime::{Core, now_ms};
use crate::terminals::Terminal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub struct Mail {
    book: Mutex<(Book, Journal)>,
    /// Terminals mail is being typed into right now: one message at a time each.
    typing: Mutex<HashSet<u32>>,
    /// The messages being typed, and whether their recipient settled one (answered or read
    /// it, e.g. found in its mailbox) while it waited: then it is not typed. A leaf lock,
    /// asked under the core's right before typing.
    settled: Mutex<HashMap<String, bool>>,
    /// The core is stopping: nothing new is typed, and typing that has not begun gives up.
    stopping: Arc<AtomicBool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Mail {
    pub fn open(state: &Path) -> io::Result<Mail> {
        let (journal, change) = Journal::open(&state.join("mail.jsonl"))?;
        let mut book = Book::default();
        book.apply(change);
        Ok(Mail {
            book: Mutex::new((book, journal)),
            typing: Mutex::default(),
            settled: Mutex::default(),
            stopping: Arc::default(),
        })
    }

    /// Decide against the book, write what changed, then apply it and tell
    /// subscribers, all under the book's lock so events keep the journal's order.
    /// (The core's lock is taken inside the book's, never the other way round.)
    pub fn change<T>(
        &self,
        core: &Core,
        decide: impl FnOnce(&Book) -> Result<(T, Change), RpcError>,
    ) -> Result<T, RpcError> {
        let mut guard = lock(&self.book);
        let (book, journal) = &mut *guard;
        let (out, change) = decide(book)?;
        if change.is_empty() {
            return Ok(out);
        }
        if let Err(e) = journal.append(&change) {
            book.burn(&change);
            return Err(RpcError::internal(format!("cannot save mail: {e}")));
        }
        {
            let mut settled = lock(&self.settled);
            for m in change.messages.iter().filter(|m| !m.state.open()) {
                if let Some(s) = settled.get_mut(&m.id) {
                    *s = true;
                }
            }
        }
        let mut st = core.lock();
        for m in &change.messages {
            let mut data = json!({"id": m.id, "thread": m.thread, "from": m.from, "to": m.to, "state": m.state});
            for (key, at) in [("owed_ms", m.owed_ms), ("nudged_ms", m.nudged_ms), ("forgotten_ms", m.forgotten_ms)] {
                if let Some(at) = at {
                    data[key] = at.into();
                }
            }
            core.mail_event(&mut st, data);
        }
        drop(st);
        book.apply(change);
        drop(guard);
        core.changed.notify_waiters();
        Ok(out)
    }

    pub fn read<T>(&self, f: impl FnOnce(&Book) -> T) -> T {
        f(&lock(&self.book).0)
    }
}

/// Delivers for as long as the core runs: after every fact change, and each
/// second in case none comes. Status reports name the agent each time.
pub async fn deliver(core: Arc<Core>) {
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut st = core.lock();
        core.subscribe(&mut st, crate::events::Filter::default(), crate::events::Sink::Waiter(tx));
    }
    loop {
        let changed = core.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        round(&core);
        tokio::select! {
            Some(event) = events.recv() => noticed(&core, &event),
            _ = changed => {}
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
    }
}

/// After a status report, which process is in front is the agent that made it
/// (kept in the terminal's record as its `reporter`, across core restarts).
fn noticed(core: &Arc<Core>, event: &Value) {
    let Some(id) = event["terminal"].as_str().and_then(crate::terminals::parse_id) else { return };
    if event["type"] == "turn" {
        turn_ended(core, id, &event["data"]);
    }
    if let Some("status" | "created" | "restarted") = event["type"].as_str() {
        drop(tokio::spawn(ask_owner(core.clone(), id)));
    }
}

/// A turn ended: what it owes is decided in the delivery loop, with no lock held
/// (the core's lock is never held while the book's is taken).
fn turn_ended(core: &Arc<Core>, id: u32, data: &Value) {
    let Some(ended_on) = data["ended_on"].as_str() else { return };
    let terminal = crate::terminals::address(id);
    let address = core.mail.read(|book| book.conversation_of(&terminal)).unwrap_or(terminal);
    let end = crate::owed::TurnEnd {
        terminal: id,
        address,
        ended_on: ended_on.into(),
        started_ms: data["started_ms"].as_u64(),
        ended_ms: data["ended_ms"].as_u64().unwrap_or_else(now_ms),
    };
    crate::owed::on_turn_end(core, end);
}

/// How the owner hears an answer to a routine's launch (its `notify`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Notify {
    /// Unread only when it asks for attention (`mail reply --attention`).
    #[default]
    Attention,
    /// Always unread.
    Always,
    /// Always read.
    Never,
}

/// What a new conversation of a bot is: its thread's fields and labels are set from it.
#[derive(Clone, Debug, Default)]
pub struct ThreadRoute {
    pub bot: String,
    /// direct, task, routine or ask.
    pub kind: String,
    pub item: Option<String>,
    pub routine: Option<String>,
    /// Who asked (`ask`): `bot:qa#th4`.
    pub from: Option<String>,
}

/// Opens a bot's conversation: a new thread with its route (for the bots' runtime and routines).
pub fn open_thread(core: &Arc<Core>, route: ThreadRoute) -> Result<Thread, RpcError> {
    core.mail.change(core, |book| Ok(book.open(&route, now_ms())))
}

/// Mail from the owner to `to` in `thread` (a routine's launch); `notify` says how the
/// owner hears its answer.
pub fn send_as_owner(
    core: &Arc<Core>,
    to: &str,
    thread: &str,
    text: &str,
    notify: Notify,
) -> Result<Message, RpcError> {
    let send =
        super::Send { from: super::OWNER, to, text, within: Some(thread), labels: Default::default(), new: false };
    core.mail.change(core, |book| {
        let (mut message, mut change) = book.send(send, now_ms())?;
        message.notify = Some(notify);
        change.messages.iter_mut().filter(|m| m.id == message.id).for_each(|m| m.notify = Some(notify));
        Ok((message, change))
    })
}

async fn ask_owner(core: Arc<Core>, id: u32) {
    if !crate::platform::foreground_tracks_jobs() {
        return;
    }
    let pgid = core.foreground(id).await;
    if pgid <= 0 {
        return; // no answer: what was known stays known
    }
    let (front, reader) = (crate::foreground::about(pgid), crate::foreground::agent(pgid));
    let mut st = core.lock();
    let Some(t) = st.reg.terminals.get_mut(&id).filter(|t| t.is_live()) else { return };
    let shell = |f: &crate::foreground::Foreground| Some(f.pid as u32) == t.pid && crate::foreground::shell_root(f);
    let owner = front.filter(|f| t.status.is_some() && !shell(f)).map(|f| Owner {
        front: f.pid,
        agent: reader.0,
        started: reader.1,
    });
    // Saved at once: a core that dies right after must not wake up to the agent before.
    if std::mem::replace(&mut t.reporter, owner) != owner {
        core.save(&st);
        drop(st);
        core.changed.notify_waiters();
    }
}

/// Before the core stops or hands over: no more deliveries, and a message
/// being typed is finished (its Enter too) and recorded, or, if nothing of it
/// was typed yet (waiting for its turn, a person's draft, its agent), put back.
/// The next core then neither types it twice nor calls it `again`: only a
/// crash leaves a message half typed. A paste already in waits out its
/// terminal's pause before the Enter, however long a template made it.
pub async fn stop(core: &Core) {
    core.mail.stopping.store(true, Ordering::SeqCst);
    let gap = core.lock().reg.terminals.values().filter_map(|t| t.paste_gap_ms).max().unwrap_or(0);
    let deadline = Instant::now() + Duration::from_secs(10) + Duration::from_millis(gap);
    while !lock(&core.mail.typing).is_empty() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn round(core: &Arc<Core>) {
    if core.mail.stopping.load(Ordering::SeqCst) {
        return;
    }
    // Items' outbox first, before mail's lock (items -> mail).
    crate::items::live::drain(core);
    let seen = {
        let mut st = core.lock();
        let mut guessed = false;
        let seen: Vec<Seen> = st
            .reg
            .terminals
            .values_mut()
            .map(|t| {
                // A status from before any report was seen (a core before this one kept
                // none): whoever reads the terminal once looked at, unless a shell.
                if t.reporter.is_none()
                    && t.status.is_some()
                    && t.agent != 0
                    && !super::shell_in_front(t)
                    && let Some(f) = &t.foreground
                {
                    t.reporter = Some(Owner { front: f.pid, agent: t.agent, started: t.agent_started });
                    guessed = true;
                }
                Seen::of(t, t.reporter)
            })
            .collect();
        if guessed {
            core.save(&st);
        }
        seen
    };
    let now = now_ms();
    crate::owed::act(core, &core.mail.read(|book| crate::owed::tick(book, now)));
    let typing = lock(&core.mail.typing).clone();
    let planned = core.mail.change(core, |book| {
        // Under the book's lock, then the core's (never the other way round).
        let st = core.lock();
        let (known, why) = (|bot: &str| crate::bots::known(&st, bot), |c: &str| crate::bots::why(&st, c));
        let plan = book.plan(&seen, &typing, &super::Bots { known: &known, why: &why }, now_ms());
        drop(st);
        Ok(((plan.to_type, plan.wake), plan.change))
    });
    let to_type = match planned {
        Ok((to_type, wake)) => {
            for conversation in wake {
                crate::bots::want(core, &conversation);
            }
            to_type
        }
        Err(e) => {
            let _ = writeln!(io::stderr(), "core: mail delivery: {}", e.message);
            return;
        }
    };
    for (id, message, program) in to_type {
        lock(&core.mail.typing).insert(id);
        lock(&core.mail.settled).insert(message.id.clone(), false);
        tokio::spawn(type_one(core.clone(), id, message, program));
    }
}

async fn type_one(core: Arc<Core>, id: u32, message: Message, program: Program) {
    let sender = {
        let st = core.lock();
        let t = crate::terminals::parse_id(&message.from).and_then(|f| st.reg.terminals.get(&f));
        t.map(|t| (crate::notes::who(t), t.address.clone()))
    };
    let from = sender.as_ref().map_or(message.from.clone(), |(who, _)| who.clone());
    let typing = async {
        // Mail to a bot's conversation goes only into the terminal its thread names now.
        let address = crate::terminals::address(id);
        let lead = crate::mail::parse_conversation(&message.to)
            .map(|_| core.mail.read(|b| b.terminal_of(&message.to).map(String::from)));
        if let Some(lead) = lead.filter(|lead| lead.as_deref() != Some(address.as_str())) {
            let why = format!(
                "misrouted: {} is led by {}, not {address}",
                message.to,
                lead.as_deref().unwrap_or("no terminal")
            );
            let _ = writeln!(io::stderr(), "core: mail {} {why}", message.id);
            return Err(RpcError::new("unavailable", why, ""));
        }
        if !in_front(&core, id, program).await {
            return Err(RpcError::new("unavailable", "its agent is not in front", ""));
        }
        // Answered or read while it waited (the agent found it in its mailbox): typed, the
        // agent would get it twice. Asked again under the lock right before typing.
        let settled = || {
            let settled = lock(&core.mail.settled).get(&message.id).copied().unwrap_or(false)
                || core.mail.read(|b| b.message(&message.id).is_some_and(|m| !m.state.open()));
            settled.then(|| RpcError::new("settled", "its recipient already answered or read it", ""))
        };
        if let Some(e) = settled() {
            return Err(e);
        }
        // Asked again under the lock right before typing: still the agent it was planned for, and still owed.
        core.send_checked(id, &envelope(&message, &from), &|t| {
            same_agent(t, program)?;
            match lock(&core.mail.settled).get(&message.id) {
                Some(true) => Err(RpcError::new("settled", "its recipient already answered or read it", "")),
                _ => Ok(()),
            }
        })
        .await
    };
    // A stopping core cancels it while nothing is typed yet; once typing begins, it finishes.
    let sent = crate::server::SEND_CANCELLED.scope(core.mail.stopping.clone(), typing).await;
    if sent.is_ok() {
        crash_point();
    }
    let result = core.mail.change(&core, |book| {
        Ok((
            (),
            match &sent {
                Ok(_) => book.typed(&message.id, program, now_ms()),
                Err(e) => book.untyped(&message.id, &e.message),
            },
        ))
    });
    if let Err(e) = result {
        let _ = writeln!(io::stderr(), "core: mail {}: {}", message.id, e.message);
    }
    if let Some(e) = sent.as_ref().err().filter(|e| e.kind == "settled") {
        let _ = writeln!(
            io::stderr(),
            "core: mail {} not typed into {}: {}",
            message.id,
            crate::terminals::address(id),
            e.message
        );
    }
    lock(&core.mail.settled).remove(&message.id);
    // As with send: a working agent's own wait ends, it has mail queued.
    if sent.as_ref().is_ok_and(|s| s.status.as_deref() == Some("working")) && message.from != NOTICE {
        core.lock().messages.insert(id, sender.map(|(_, address)| address));
    }
    lock(&core.mail.typing).remove(&id);
    core.changed.notify_waiters();
}

/// The agent planned for is in front now, asked of the terminal itself rather
/// than the last poll: it may have just ended, its shell or a wrapper's
/// `sleep` in its place.
async fn in_front(core: &Core, id: u32, program: Program) -> bool {
    if !crate::platform::foreground_tracks_jobs() || program.front == 0 {
        return true;
    }
    let front = core.foreground(id).await;
    front == program.front
        && (program.agent == 0
            || super::same_process(crate::foreground::agent(front), (program.agent, program.agent_started)))
}

fn same_agent(t: &Terminal, planned: Program) -> Result<(), RpcError> {
    let owner = Owner { front: planned.front, agent: planned.agent, started: planned.agent_started };
    let now = Seen::of(t, Some(owner).filter(|o| o.front != 0));
    match (now.not_ready, now.program) {
        (None, Some(p)) if p == planned => Ok(()),
        (why, _) => Err(RpcError::new("unavailable", why.unwrap_or("its agent changed before typing"), "")),
    }
}

/// Debug builds (tests) only: the core dies right after typing, before it records the delivery.
fn crash_point() {
    #[cfg(debug_assertions)]
    if let Some(path) = crate::legacy::var_os("QC_MAIL_CRASH_AFTER_TYPING")
        && std::fs::remove_file(&path).is_ok()
    {
        std::process::abort();
    }
}
