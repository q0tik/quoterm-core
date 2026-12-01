//! The bots task: wakes conversations that mail waits for, puts quiet ones to
//! sleep, and keeps the bots registry fresh. Locks are taken one at a time,
//! never nested: the mail book, then (released) the core (docs/plans/bots.md §11.7).

use super::{Lead, Room, address, split};
use crate::mail::{Book, Stage, Thread};
use crate::rpc::RpcError;
use crate::runtime::{Core, now_ms};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

/// How often the task looks even when nothing asks it to.
const TICK: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

/// `QC_BOT_SLEEP_MS` / `QC_BOT_EVICT_MS` shorten the waits (tests).
fn ms(var: &str, default: u64) -> u64 {
    crate::legacy::var(var).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// One bot conversation as the book has it.
#[derive(Debug, Clone)]
pub(crate) struct Conv {
    pub bot: String,
    pub thread: String,
    pub kind: String,
    pub terminal: Option<String>,
    pub resume: Option<String>,
    /// Mail never typed yet waits for it: that wakes it (mail taken back from
    /// a terminal that went to sleep waits for the next wake instead).
    pub new_mail: bool,
    /// Any mail to it queued or being typed: that keeps it awake.
    pub mail_waiting: bool,
}

pub(crate) fn conversations(book: &Book) -> Vec<Conv> {
    let mut by_address: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for m in book.messages() {
        // Forgotten mail waits for the owner's nudge: it neither wakes nor keeps awake, nor does a notice wake.
        if split(&m.to).is_some() && matches!(m.state, Stage::Queued | Stage::Delivering) && m.forgotten_ms.is_none() {
            let e = by_address.entry(m.to.clone()).or_default();
            e.0 |= m.state == Stage::Queued && m.attempts == 0 && m.from != crate::mail::NOTICE;
            e.1 = true;
        }
    }
    book.threads()
        .filter(|t| t.labels.get("archived").is_none_or(|a| a != "1"))
        .filter_map(|t| {
            let (bot, kind) = (t.bot.clone()?, t.kind.clone()?);
            let (new_mail, mail_waiting) = by_address.get(&address(&bot, &t.id)).copied().unwrap_or_default();
            Some(Conv {
                bot,
                thread: t.id.clone(),
                kind,
                terminal: t.terminal.clone(),
                resume: t.resume.clone(),
                new_mail,
                mail_waiting,
            })
        })
        .collect()
}

/// Runs for as long as the core does.
pub async fn run(core: Arc<Core>) {
    loop {
        let due = core.bots_wanted.due.notified();
        tokio::pin!(due);
        due.as_mut().enable();
        tick(&core).await;
        tokio::select! {
            _ = due => {}
            _ = tokio::time::sleep(TICK) => {}
        }
    }
}

/// One round: forget dead bindings, sleep the quiet, wake what is wanted.
pub(crate) async fn tick(core: &Arc<Core>) {
    let _one = core.bots_wanted.work.lock().await;
    let registry = super::scan(&core.paths);
    core.lock().bots.bots = registry.bots;
    if core.lock().stopping || core.restart.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let wants = std::mem::take(&mut *core.bots_wanted.queue.lock().unwrap_or_else(|p| p.into_inner()));
    let convs = core.mail.read(conversations);
    // Bindings whose terminal is gone: the conversation sleeps (its resume kept).
    for c in &convs {
        if let Some(t) = &c.terminal
            && live_id(core, t).is_none()
        {
            // An agent that ended at once failed to start: wait before the next try, and
            // never resume the same way again.
            let quick = ended_at_once(core, t);
            let resume = if quick { None } else { resume_of(core, t).or_else(|| c.resume.clone()) };
            unbind(core, &c.thread, resume);
            failed(core, c, t, quick);
        }
    }
    let now = now_ms();
    for thread in super::sleepers(&leads(core, &convs, None), now, ms("QC_BOT_SLEEP_MS", super::SLEEP_AFTER_MS)) {
        if let Some(c) = convs.iter().find(|c| c.thread == thread) {
            sleep(core, c).await;
        }
    }
    let convs = core.mail.read(conversations);
    let mut wake: Vec<&Conv> = convs.iter().filter(|c| c.new_mail && c.terminal.is_none()).collect();
    for want in &wants.wake {
        if let Some(c) = convs.iter().find(|c| address(&c.bot, &c.thread) == *want)
            && !wake.iter().any(|w| w.thread == c.thread)
        {
            wake.push(c);
        }
    }
    for c in wake {
        if let Err(e) = wake_one(core, c, wants.fresh.contains(&address(&c.bot, &c.thread))).await {
            let _ =
                writeln!(std::io::stderr(), "core: bots: cannot wake {}: {}", address(&c.bot, &c.thread), e.message);
        }
    }
}

/// Whether a terminal that ended did so within `QUICK_EXIT_MS` of its program's start.
fn ended_at_once(core: &Core, address: &str) -> bool {
    let Some(id) = crate::terminals::parse_id(address) else { return false };
    let st = core.lock();
    st.reg.terminals.get(&id).is_some_and(|t| {
        let started = t.program_started_ms.unwrap_or(t.created_ms);
        t.finished_ms.is_some_and(|end| end.saturating_sub(started) < super::QUICK_EXIT_MS)
    })
}

/// Counts a failed start (or clears the count after a terminal that lived).
fn failed(core: &Core, c: &Conv, terminal: &str, quick: bool) {
    let conversation = address(&c.bot, &c.thread);
    let mut st = core.lock();
    if !quick {
        st.bots.failed.remove(&conversation);
        return;
    }
    let failures = st.bots.failed.get(&conversation).map_or(0, |f| f.0) + 1;
    let wait = super::backoff(failures);
    st.bots.failed.insert(conversation.clone(), (failures, now_ms() + wait));
    let _ = writeln!(
        std::io::stderr(),
        "core: bots: {conversation}: its agent in {terminal} ended as it started ({failures} in a row); next try in {} s",
        wait / 1000
    );
}

fn live_id(core: &Core, address: &str) -> Option<u32> {
    let id = crate::terminals::parse_id(address)?;
    core.lock().reg.terminals.get(&id).filter(|t| t.is_live()).map(|t| t.id())
}

/// The command a terminal's program last asked to be resumed with, as a thread keeps it.
fn resume_of(core: &Core, address: &str) -> Option<String> {
    let id = crate::terminals::parse_id(address)?;
    let st = core.lock();
    let (argv, cwd) = st.reg.terminals.get(&id)?.resume.as_ref()?.command()?;
    Some(json!({"argv": argv, "cwd": cwd}).to_string())
}

/// The live conversations, of every bot or one, as sleep and the limit see them.
fn leads(core: &Core, convs: &[Conv], bot: Option<&str>) -> Vec<Lead> {
    let st = core.lock();
    convs
        .iter()
        .filter(|c| bot.is_none_or(|b| b == c.bot))
        .filter_map(|c| {
            let id = crate::terminals::parse_id(c.terminal.as_deref()?)?;
            let t = st.reg.terminals.get(&id).filter(|t| t.is_live())?;
            let word = t.status.as_ref().map(|s| s.state.as_str());
            let quiet_since = matches!(word, Some("idle" | "done")).then_some(t.status_ms).flatten();
            let children = st.reg.terminals.values().any(|k| k.is_live() && k.parent.as_deref() == Some(&t.address));
            Some(Lead {
                thread: c.thread.clone(),
                kind: c.kind.clone(),
                quiet_since,
                mail_waiting: c.mail_waiting,
                children,
            })
        })
        .collect()
}

/// Records why a conversation's mail waits (None: it no longer does); a new
/// reason is announced as its state.
fn set_why(core: &Core, conversation: &str, why: Option<&'static str>) {
    let mut st = core.lock();
    let changed = match why {
        Some(why) => st.bots.waiting.insert(conversation.into(), why) != Some(why),
        None => {
            st.bots.waiting.remove(conversation);
            false
        }
    };
    if changed {
        let (bot, thread) = split(conversation).unwrap_or_default();
        let state = super::state(false, false, why);
        let data = json!({"bot": bot, "thread": thread, "address": conversation, "state": state, "terminal": null});
        core.bots_event(&mut st, data);
    }
}

fn event(core: &Core, c: &Conv, state: &str, terminal: Option<&str>) {
    let mut st = core.lock();
    let data = json!({"bot": c.bot, "thread": c.thread, "address": address(&c.bot, &c.thread), "state": state, "terminal": terminal});
    core.bots_event(&mut st, data);
}

fn unbind(core: &Core, thread: &str, resume: Option<String>) {
    let unbound = core.mail.change(core, |book| Ok(((), book.unbind(thread, resume, now_ms()))));
    if let Err(e) = unbound {
        let _ = writeln!(std::io::stderr(), "core: bots: cannot unbind {thread}: {}", e.message);
    }
}

/// Ends the conversation's terminal and keeps how to resume it in its thread.
pub(crate) async fn sleep(core: &Arc<Core>, c: &Conv) {
    let Some(terminal) = &c.terminal else { return };
    let resume = resume_of(core, terminal).or_else(|| c.resume.clone());
    // Unbound first: mail for it waits from now on instead of meeting a dying terminal.
    unbind(core, &c.thread, resume);
    if let Some(id) = live_id(core, terminal) {
        core.lock().killing.insert(id);
        core.kill(&[id]).await;
    }
    event(core, c, "asleep", None);
}

/// Starts a terminal for a conversation that has none, if its bot can have
/// one now. `fresh`: never resumed, and a live terminal is put to sleep first.
pub(crate) async fn wake_one(core: &Arc<Core>, c: &Conv, fresh: bool) -> Result<(), RpcError> {
    let conversation = address(&c.bot, &c.thread);
    if fresh && c.terminal.is_some() {
        sleep(core, c).await;
    } else if c.terminal.as_deref().is_some_and(|t| live_id(core, t).is_some()) {
        return Ok(());
    }
    let retry_at = core.lock().bots.failed.get(&conversation).map(|f| f.1);
    if retry_at.is_some_and(|at| at > now_ms()) {
        set_why(core, &conversation, Some("waking"));
        return Ok(());
    }
    let bot = super::read(&core.paths, &c.bot).map_err(|e| RpcError::new("invalid_bot", e, "see qc bots"))?;
    if bot.paused {
        set_why(core, &conversation, Some("paused"));
        return Ok(());
    }
    let convs = core.mail.read(conversations);
    match super::room(
        &leads(core, &convs, Some(&c.bot)),
        &c.kind,
        now_ms(),
        ms("QC_BOT_EVICT_MS", super::EVICT_AFTER_MS),
    ) {
        Room::Free => {}
        Room::Evict(thread) => {
            if let Some(quiet) = convs.iter().find(|q| q.thread == thread) {
                sleep(core, quiet).await;
            }
        }
        Room::Busy => {
            set_why(core, &conversation, Some("bot_busy"));
            return Ok(());
        }
    }
    set_why(core, &conversation, Some("waking"));
    let resume = c.resume.as_deref().filter(|_| !fresh).and_then(|r| serde_json::from_str::<serde_json::Value>(r).ok());
    let (argv, cwd) = match &resume {
        Some(r) => (
            r["argv"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect(),
            r["cwd"].as_str().map(String::from).unwrap_or_else(|| bot.cwd.display().to_string()),
        ),
        None => (vec!["sh".into(), "-c".into(), bot.template.command.clone()], bot.cwd.display().to_string()),
    };
    let dir = super::dir(&core.paths).join(&c.bot);
    let mut params = json!({
        "argv": argv,
        "cwd": cwd,
        "no_parent": true,
        "labels": {"bot": c.bot, "conv": c.thread, "kind": c.kind},
    });
    for (name, value) in
        [("QC_BOT", c.bot.clone()), ("QC_BOT_DIR", dir.display().to_string()), ("QC_CONV", c.thread.clone())]
    {
        for key in crate::legacy::both(name) {
            params["env"][key] = value.clone().into();
        }
    }
    let call = crate::api::Call { core, conn: None, plain: None };
    let started = Box::pin(crate::api::dispatch(&call, "terminal.run", params)).await;
    let started = match started {
        Ok(started) => started,
        Err(e) => {
            set_why(core, &conversation, None);
            event(core, c, "asleep", None);
            return Err(e);
        }
    };
    let terminal = started["address"].as_str().unwrap_or_default().to_string();
    let id = crate::terminals::parse_id(&terminal).ok_or_else(|| RpcError::internal("no terminal address"))?;
    {
        let mut st = core.lock();
        if let Some(t) = st.reg.terminals.get_mut(&id) {
            t.submit = bot.template.submit.clone();
            t.stop = bot.template.stop.clone();
            t.paste_gap_ms = bot.template.paste_gap_ms;
            core.save(&st);
        }
    }
    // A fresh agent hears who it is and which conversation it leads before any mail.
    if resume.is_none() {
        let text = crate::templates::first_message(&bot.template, &introduction(core, c));
        let first = core.first_message(id, bot.template.ready_when_quiet, &text, None).await;
        if !first.sent {
            let _ = writeln!(
                std::io::stderr(),
                "core: bots: {conversation} in {terminal}: introduction not sent: {}",
                first.reason.unwrap_or_default()
            );
        }
    }
    let bound = core.mail.change(core, |book| Ok(((), book.bind(&c.thread, &terminal, now_ms()))));
    set_why(core, &conversation, None);
    bound?;
    event(core, c, "live", Some(&terminal));
    Ok(())
}

/// What a fresh agent is told about its conversation, after bot.md's body.
fn introduction(core: &Core, c: &Conv) -> String {
    let thread = core.mail.read(|book| book.thread(&c.thread).cloned());
    let attr = |k: &str| thread.as_ref().and_then(|t: &Thread| t.labels.get(k).cloned());
    let mut tag = format!("<qc conversation=\"{}\" kind=\"{}\"", address(&c.bot, &c.thread), c.kind);
    if let Some(item) = attr("item") {
        tag.push_str(&format!(" item=\"{item}\" show=\"{} item show {item}\"", crate::mail::CLI));
    }
    for key in ["routine", "from"] {
        if let Some(v) = attr(key) {
            tag.push_str(&format!(" {key}=\"{v}\""));
        }
    }
    // A direct conversation started over points to the one before it.
    let previous = core.mail.read(|book| {
        book.threads()
            .filter(|t| t.bot.as_deref() == Some(c.bot.as_str()) && t.kind.as_deref() == Some("direct"))
            .filter(|t| t.id != c.thread && t.labels.get("archived").is_some_and(|a| a == "1"))
            .max_by_key(|t| t.created_ms)
            .map(|t| t.id.clone())
    });
    if let Some(previous) = previous.filter(|_| c.kind == "direct") {
        tag.push_str(&format!(" previous=\"{} mail ls --thread {previous}\"", crate::mail::CLI));
    }
    format!(
        "{tag} history=\"{} mail ls --thread {}\">You lead this conversation. Its mail is typed in here; \
         answer each message with {} mail reply.</qc>",
        crate::mail::CLI,
        c.thread,
        crate::mail::CLI
    )
}

/// Step 1 of `item add` for a bot: its task conversation, before the item is
/// written (step 2, items), so the item can name it.
pub fn open_task(core: &Arc<Core>, bot: &str) -> Result<Thread, RpcError> {
    if !super::known(&core.lock(), bot) {
        return Err(RpcError::new("not_found", format!("no bot {bot:?}"), "see qc bots"));
    }
    // Read fresh: a bot made or broken since the last round.
    super::read(&core.paths, bot).map_err(|e| RpcError::new("invalid_bot", format!("{bot}: {e}"), "see qc bots"))?;
    let route =
        crate::mail::live::ThreadRoute { bot: bot.into(), kind: "task".into(), item: None, routine: None, from: None };
    crate::mail::live::open_thread(core, route)
}

/// Step 3: the item is written; its thread is labelled `item=` and, unless the
/// item is only planned, its conversation is woken. Returns the terminal
/// leading it if one already does (the wake itself happens in the bots task).
pub fn task_added(core: &Arc<Core>, thread: &str, item: &str, planned: bool) -> Result<Option<String>, RpcError> {
    let labels = BTreeMap::from([("item".to_string(), item.to_string())]);
    let labelled = core.mail.change(core, |book| book.label(thread, &labels))?;
    let conversation = labelled.address().ok_or_else(|| RpcError::internal(format!("{thread} is no bot's")))?;
    if !planned {
        super::want(core, &conversation);
    }
    Ok(core.mail.read(|book| book.terminal_of(&conversation).map(String::from)).filter(|t| live_id(core, t).is_some()))
}

/// At start: task threads that a crash left between `item add`'s steps get
/// their label (the item exists) or are archived (it never did). `items` maps
/// a thread to the item that names it.
pub fn restore_tasks(core: &Arc<Core>, items: &BTreeMap<String, String>) {
    let threads: Vec<super::TaskThread> = core.mail.read(|book| {
        book.threads()
            .filter(|t| t.bot.is_some() && t.kind.as_deref() == Some("task"))
            .filter(|t| t.labels.get("archived").is_none_or(|a| a != "1"))
            .map(|t| super::TaskThread {
                thread: t.id.clone(),
                item: t.item.clone().or_else(|| t.labels.get("item").cloned()),
                created_ms: t.created_ms,
            })
            .collect()
    });
    for repair in super::repair(&threads, items, now_ms()) {
        let (thread, labels) = match repair {
            super::Repair::Label { thread, item } => (thread, BTreeMap::from([("item".to_string(), item)])),
            super::Repair::Archive(thread) => (thread, BTreeMap::from([("archived".to_string(), "1".to_string())])),
        };
        if let Err(e) = core.mail.change(core, |book| book.label(&thread, &labels)) {
            let _ = writeln!(std::io::stderr(), "core: bots: cannot repair {thread}: {}", e.message);
        }
    }
}
