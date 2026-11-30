//! `bots.*`: bots and their conversations (see BOTS.md).

use super::*;
use crate::bots::live::{Conv, conversations, sleep, wake_one};
use crate::bots::types::*;
use crate::mail::{Book, OWNER, Stage};

fn not_found(bot: &str) -> RpcError {
    RpcError::new("not_found", format!("no bot {bot:?}"), "see hc bots")
}

/// One bot as `hc bots` shows it, from its file, the book and the terminals.
fn view(core: &Core, book: &Book, id: &str) -> BotView {
    let file = crate::bots::read(&core.paths, id);
    let dir = crate::bots::dir(&core.paths).join(id);
    let avatar = dir.join("avatar.png");
    let paused = file.as_ref().is_ok_and(|b| b.paused);
    let st = core.lock();
    let mut conversations: Vec<ConversationView> = book
        .threads()
        .filter(|t| t.bot.as_deref() == Some(id) && t.labels.get("archived").is_none_or(|a| a != "1"))
        .map(|t| {
            let address = crate::bots::address(id, &t.id);
            let terminal = t
                .terminal
                .as_deref()
                .and_then(crate::terminals::parse_id)
                .and_then(|n| st.reg.terminals.get(&n))
                .filter(|t| t.is_live());
            let ours = |m: &&crate::mail::Message| m.thread == t.id || m.to == address || m.from == address;
            let mine: Vec<&crate::mail::Message> = book.messages().filter(ours).collect();
            let settled = |m: &crate::mail::Message| matches!(m.state, Stage::Read | Stage::Answered | Stage::Bounced);
            let owed = mine.iter().filter(|m| m.to == address && m.owed_ms.is_some() && !settled(m)).count();
            ConversationView {
                thread: t.id.clone(),
                kind: t.kind.clone().unwrap_or_default(),
                address: address.clone(),
                item: t.item.clone().or_else(|| t.labels.get("item").cloned()),
                routine: t.routine.clone(),
                from: t.labels.get("from").cloned(),
                terminal: terminal.map(|t| t.address.clone()),
                state: crate::bots::state(terminal.is_some(), paused, crate::bots::why(&st, &address)).into(),
                status: terminal.and_then(|t| t.status.as_ref().map(|s| s.state.clone())),
                turns: t
                    .terminals
                    .iter()
                    .filter_map(|a| st.reg.terminals.get(&crate::terminals::parse_id(a)?))
                    .map(|t| t.turn)
                    .sum(),
                unread: mine.iter().filter(|m| m.to == OWNER && !settled(m)).count(),
                owed,
                at_ms: mine.iter().map(|m| m.created_ms).max().unwrap_or(t.created_ms),
            }
        })
        .collect();
    conversations.sort_by_key(|c| std::cmp::Reverse(c.at_ms));
    let owed_to = |forgotten: bool| {
        book.messages()
            .filter(|m| crate::bots::split(&m.to).is_some_and(|(b, _)| b == id))
            .filter(|m| m.owed_ms.is_some() && (!forgotten || m.forgotten_ms.is_some()))
            .filter(|m| !matches!(m.state, Stage::Read | Stage::Answered | Stage::Bounced))
            .count()
    };
    BotView {
        id: id.into(),
        name: file.as_ref().map_or_else(|_| id.to_string(), |b| b.name.clone()),
        description: file.as_ref().map(|b| b.description.clone()).unwrap_or_default(),
        dir: dir.display().to_string(),
        avatar: avatar.is_file().then(|| avatar.display().to_string()),
        agent: file.as_ref().ok().and_then(|b| b.agent.clone()),
        model: file.as_ref().ok().and_then(|b| b.model.clone()),
        account: file.as_ref().ok().and_then(|b| b.account.clone()),
        paused,
        error: file.as_ref().err().cloned(),
        live: conversations.iter().filter(|c| c.state == "live" && c.kind != "direct").count(),
        max_live: crate::bots::MAX_LIVE,
        owed: owed_to(false),
        forgotten: owed_to(true),
        conversations,
        routines: None,
    }
}

pub(super) async fn bots_list(core: Ctx<'_>, _: Empty) -> Result<BotsResult, RpcError> {
    let ids = crate::bots::ids(&core.paths);
    let bots = core.mail.read(|book| ids.iter().map(|id| view(core, book, id)).collect());
    Ok(BotsResult { bots })
}

pub(super) async fn bots_show(core: Ctx<'_>, p: BotParams) -> Result<BotView, RpcError> {
    if !crate::bots::ids(&core.paths).contains(&p.bot) {
        return Err(not_found(&p.bot));
    }
    let mut bot = core.mail.read(|book| view(core, book, &p.bot));
    let routines = crate::routines::list(core, Some(&p.bot))?;
    let routines = serde_json::to_value(routines).map_err(|e| RpcError::internal(e.to_string()))?;
    bot.routines = Some(routines["routines"].as_array().cloned().unwrap_or_default());
    Ok(bot)
}

/// The conversation as the book has it now.
fn conversation(core: &Core, bot: &str, thread: &str) -> Result<Conv, RpcError> {
    if !crate::bots::ids(&core.paths).iter().any(|b| b == bot) {
        return Err(not_found(bot));
    }
    core.mail.read(conversations).into_iter().find(|c| c.bot == bot && c.thread == thread).ok_or_else(|| {
        RpcError::new("not_found", format!("{bot} has no conversation {thread:?}"), format!("see hc bots show {bot}"))
    })
}

fn observed(core: &Core, bot: &str, thread: &str) -> Result<ConversationView, RpcError> {
    core.mail
        .read(|book| view(core, book, bot))
        .conversations
        .into_iter()
        .find(|c| c.thread == thread)
        .ok_or_else(|| RpcError::new("not_found", format!("{bot} has no conversation {thread:?}"), ""))
}

pub(super) async fn bots_wake(core: Ctx<'_>, p: ConversationParams) -> Result<ConversationView, RpcError> {
    let c = conversation(core, &p.bot, &p.thread)?;
    // Asked for by name: try now, whatever failed before.
    core.lock().bots.failed.remove(&crate::bots::address(&p.bot, &p.thread));
    {
        let _one = core.bots_wanted.work.lock().await;
        wake_one(core, &c, false).await?;
    }
    core.flush_observed().await?;
    observed(core, &p.bot, &p.thread)
}

/// Starts a conversation over: a fresh agent, no resume. On `direct`, a new
/// direct conversation; the old one is archived (`archived=1`).
pub(super) async fn bots_restart(core: Ctx<'_>, p: ConversationParams) -> Result<ConversationView, RpcError> {
    let c = conversation(core, &p.bot, &p.thread)?;
    core.lock().bots.failed.remove(&crate::bots::address(&p.bot, &p.thread));
    let _one = core.bots_wanted.work.lock().await;
    let thread = if c.kind == "direct" {
        sleep(core, &c).await;
        let route = crate::mail::live::ThreadRoute {
            bot: p.bot.clone(),
            kind: "direct".into(),
            item: None,
            routine: None,
            from: None,
        };
        let new = crate::mail::live::open_thread(core, route)?;
        let archived = BTreeMap::from([("archived".to_string(), "1".to_string())]);
        core.mail.change(core, |book| book.label(&c.thread, &archived))?;
        new.id
    } else {
        c.thread.clone()
    };
    let fresh = conversation(core, &p.bot, &thread)?;
    wake_one(core, &fresh, true).await?;
    drop(_one);
    core.flush_observed().await?;
    observed(core, &p.bot, &thread)
}
