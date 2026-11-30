use super::mail::mailbox_of;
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
    let by = mailbox_of(core, p.caller.as_deref())?;
    if let Some(bot) = adder(&by, p.bot.as_deref(), p.within.as_deref())? {
        if !crate::bots::known(&core.lock(), bot) {
            return Err(RpcError::new("not_found", format!("no bot {bot:?}"), format!("see `{CLI} bots`")));
        }
        live::check_add(&p)?;
        let terminal = p.caller.as_deref().and_then(crate::terminals::parse_id).map(crate::terminals::address);
        return bot_task(core, bot, &by, terminal.filter(|_| by != OWNER).as_deref(), &p);
    }
    let thread = p.within.as_deref().map(|w| thread_of(core, w)).transpose()?;
    let terminal = (by != OWNER).then(|| by.clone());
    let to = Adding { agent: by.clone(), thread, terminal, within: p.within.clone() };
    live::add(core, &by, &to, &p)
}

/// A bot's item: the bots layer makes its task conversation around it (bots.md §3.4).
fn bot_task(
    _core: &Arc<Core>,
    bot: &str,
    _by: &str,
    _terminal: Option<&str>,
    _p: &ItemAddParams,
) -> Result<ItemAddResult, RpcError> {
    Err(RpcError::new(
        "unavailable",
        format!("items for bot:{bot} come with the bots runtime, not in this core yet"),
        "",
    ))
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
    let by = mailbox_of(core, p.caller.as_deref())?;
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
    live::set(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_comment(core: Ctx<'_>, p: ItemCommentParams) -> Result<ItemWriteResult, RpcError> {
    live::comment(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_ask(core: Ctx<'_>, p: ItemAskParams) -> Result<ItemAskResult, RpcError> {
    live::ask(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_answer(core: Ctx<'_>, p: ItemAnswerParams) -> Result<ItemAnswerResult, RpcError> {
    live::answer(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_link(core: Ctx<'_>, p: ItemLinkParams) -> Result<ItemWriteResult, RpcError> {
    live::link(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_done(core: Ctx<'_>, p: ItemDoneParams) -> Result<ItemWriteResult, RpcError> {
    live::done(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}

pub(super) async fn item_cancel(core: Ctx<'_>, p: ItemCancelParams) -> Result<ItemWriteResult, RpcError> {
    live::cancel(core, &mailbox_of(core, p.caller.as_deref())?, &p)
}
