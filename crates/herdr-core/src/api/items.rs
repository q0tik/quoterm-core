use super::mail::me;
use super::*;
use crate::items::types::*;
use crate::items::{Adding, Filter, Status, adder, bot_of, live};
use crate::mail::{CLI, OWNER};

/// `--in m42` or `th7`: the thread an item's mail goes in.
fn thread_of(core: &Core, within: &str) -> Result<String, RpcError> {
    let found = core.mail.read(|b| match b.message(within) {
        Some(m) => Some(m.thread.clone()),
        None => b.thread(within).map(|t| t.id.clone()),
    });
    found.ok_or_else(|| {
        RpcError::new("not_found", format!("no message or thread {within:?}"), format!("see `{CLI} mail ls`"))
    })
}

pub(super) async fn item_add(core: Ctx<'_>, p: ItemAddParams) -> Result<ItemAddResult, RpcError> {
    let by = me(core, p.caller.as_deref())?;
    if let Some(bot) = adder(&by, p.bot.as_deref(), p.within.as_deref())? {
        if !crate::bots::known(&core.lock(), bot) {
            return Err(RpcError::new("not_found", format!("no bot {bot:?}"), format!("see `{CLI} bots`")));
        }
        live::check_add(&p)?;
        let terminal = p.caller.as_deref().and_then(crate::terminals::parse_id).map(crate::terminals::address);
        return bot_task(core, bot, &by, terminal.filter(|_| by != OWNER).as_deref(), &p).await;
    }
    let thread = p.within.as_deref().map(|w| thread_of(core, w)).transpose()?;
    let terminal = (by != OWNER).then(|| by.clone());
    let to = Adding { agent: by.clone(), thread, terminal, within: p.within.clone() };
    live::add(core, &by, &to, &p)
}

/// A bot's item, in three steps that each take their own lock (bots.md §3.4):
/// its task conversation (bots), the item naming it (items), the thread's
/// `item=` label and, unless planned, waking it (bots). A crash between them is
/// repaired at start (`live::restore_bots`).
async fn bot_task(
    core: &Arc<Core>,
    bot: &str,
    by: &str,
    terminal: Option<&str>,
    p: &ItemAddParams,
) -> Result<ItemAddResult, RpcError> {
    let thread = crate::bots::live::open_task(core, bot)?;
    let conversation = crate::bots::address(bot, &thread.id);
    let task = live::BotTask { by, conversation: &conversation, thread: &thread.id, terminal };
    let mut r = live::add_bot(core, task, p)?;
    let planned = r.item.status == Status::Planned;
    r.terminal = crate::bots::live::task_added(core, &thread.id, &r.item.id, planned)?;
    if r.terminal.is_none() && !planned {
        r.terminal = woken(core, &conversation).await;
    }
    Ok(r)
}

/// The terminal a woken conversation gets, once it has one; none while its bot
/// is busy or paused, or after a few seconds.
async fn woken(core: &Arc<Core>, conversation: &str) -> Option<String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let changed = core.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        let lead = core.mail.read(|b| b.terminal_of(conversation).map(String::from));
        // Some(found or not): settled; None: wait for the next change.
        let settled = {
            let st = core.lock();
            let live = |t: &String| {
                crate::terminals::parse_id(t).and_then(|id| st.reg.terminals.get(&id)).is_some_and(|t| t.is_live())
            };
            match lead.filter(live) {
                Some(t) => Some(Some(t)),
                None if matches!(crate::bots::why(&st, conversation), Some("bot_busy" | "paused")) => Some(None),
                None => None,
            }
        };
        if let Some(found) = settled {
            return found;
        }
        if tokio::time::timeout_at(deadline, changed).await.is_err() {
            return None;
        }
    }
}

/// `--agent`: a terminal (an address, or a name: whoever has it now, else the
/// latest that had it), a bot's conversation, or every conversation of a bot.
fn agent_filter(core: &Core, agent: &str) -> Result<String, RpcError> {
    if let Some(bot) = agent.strip_prefix("bot:") {
        return Ok(if bot.contains('#') { agent.to_string() } else { format!("bot:{bot}#") });
    }
    if agent.contains('/') {
        return Err(RpcError::invalid_params(format!("{agent:?} is on another machine: items stay on this one")));
    }
    let st = core.lock();
    Ok(crate::terminals::address(st.reg.resolve(agent)?))
}

pub(super) async fn item_list(core: Ctx<'_>, p: ItemListParams) -> Result<ItemListResult, RpcError> {
    let by = me(core, p.caller.as_deref())?;
    let agent = match (&p.agent, p.everyone) {
        (Some(a), _) => Some(agent_filter(core, a)?),
        (None, true) => None,
        (None, false) if by == OWNER => None,
        // A bot's own items are every conversation's of that bot.
        (None, false) => Some(bot_of(&by).map_or_else(|| by.clone(), |bot| format!("bot:{bot}#"))),
    };
    let mut statuses = Vec::new();
    for s in &p.status {
        statuses.push(Status::parse(s).ok_or_else(|| RpcError::invalid_params(format!("no status {s:?}")))?);
    }
    if p.needs_you {
        statuses.push(Status::NeedsYou);
    }
    let closed_days = p.closed_days.unwrap_or(crate::items::CLOSED_DAYS);
    Ok(live::list(core, &Filter { agent, statuses, all: p.all, closed_days }))
}

pub(super) async fn item_show(core: Ctx<'_>, p: ItemShowParams) -> Result<ItemShowResult, RpcError> {
    live::show(core, &p)
}

pub(super) async fn item_set(core: Ctx<'_>, p: ItemSetParams) -> Result<ItemWriteResult, RpcError> {
    live::set(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_comment(core: Ctx<'_>, p: ItemCommentParams) -> Result<ItemWriteResult, RpcError> {
    live::comment(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_ask(core: Ctx<'_>, p: ItemAskParams) -> Result<ItemAskResult, RpcError> {
    live::ask(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_answer(core: Ctx<'_>, p: ItemAnswerParams) -> Result<ItemAnswerResult, RpcError> {
    live::answer(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_link(core: Ctx<'_>, p: ItemLinkParams) -> Result<ItemWriteResult, RpcError> {
    live::link(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_done(core: Ctx<'_>, p: ItemDoneParams) -> Result<ItemWriteResult, RpcError> {
    live::done(core, &me(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_cancel(core: Ctx<'_>, p: ItemCancelParams) -> Result<ItemWriteResult, RpcError> {
    live::cancel(core, &me(core, p.caller.as_deref())?, &p)
}
