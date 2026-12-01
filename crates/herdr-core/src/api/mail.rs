use super::*;
use crate::mail::types::*;
use crate::mail::{Filter, Message, OWNER, Route, Send, Thread};

/// Whose mail a caller handles. In a terminal, that terminal's agent, and only
/// while one reports status there; outside every terminal (a person's shell,
/// a script, the app), the owner. A terminal is never the owner.
pub(super) fn mailbox_of(core: &Core, caller: Option<&str>) -> Result<String, RpcError> {
    let Some(caller) = caller.filter(|c| !c.starts_with("ppid:")) else { return Ok(OWNER.into()) };
    if caller.contains('/') {
        return Err(RpcError::invalid_params("mail stays on one machine: send from a terminal here"));
    }
    let st = core.lock();
    match crate::terminals::parse_id(caller).and_then(|id| st.reg.terminals.get(&id)) {
        Some(t) if t.status.is_some() && !crate::mail::shell_in_front(t) => Ok(t.address.clone()),
        Some(t) => Err(RpcError::new(
            "not_an_agent",
            format!("{} has no agent reporting status now, so it has no mailbox", t.address),
            format!(
                "mail is for agents and the owner; to act as the owner, run it outside {} terminals \
                 (env -u QC_TERMINAL_ID -u HC_TERMINAL_ID {} mail ...)",
                crate::mail::CLI,
                crate::mail::CLI
            ),
        )),
        None => Err(RpcError::new("not_found", format!("no terminal {caller:?} here"), "")),
    }
}

/// The caller's mailbox: a terminal leading (or that led) a bot's conversation is that conversation.
pub(super) fn me(core: &Core, caller: Option<&str>) -> Result<String, RpcError> {
    let mailbox = mailbox_of(core, caller)?;
    Ok(core.mail.read(|book| book.mailbox(&mailbox)))
}

/// A terminal here (live or not, by address), a bot's conversation as written, or the
/// owner: an address fixed now, never looked up again. Called under the book's lock.
fn recipient(core: &Core, book: &crate::mail::Book, to: &str) -> Result<(String, bool), RpcError> {
    if to == OWNER || crate::mail::parse_conversation(to).is_some() {
        return Ok((to.into(), true));
    }
    let local = crate::addr::local(to, &core.info.id, &core.info.name)?;
    let st = core.lock();
    match st.reg.resolve(local) {
        Ok(id) => {
            let t = &st.reg.terminals[&id];
            Ok((t.address.clone(), t.is_live()))
        }
        // A removed terminal that led a bot's conversation still finds it.
        Err(_) if book.conversation_of(local).is_some() => Ok((local.into(), false)),
        Err(e) => Err(e),
    }
}

/// A refusal is counted in core.log, kind by kind (bots.md §8.4).
fn counted(e: RpcError, from: &str, to: &str) -> RpcError {
    if crate::mail::REFUSALS.contains(&e.kind.as_str()) {
        let _ = writeln!(std::io::stderr(), "core: mail refused {}: {from} -> {to}", e.kind);
    }
    e
}

/// A mailbox to list: the owner's, a terminal's (removed ones too, by address).
fn mailbox(core: &Core, name: &str) -> Result<String, RpcError> {
    if name == OWNER || crate::terminals::id_shaped(name) {
        return Ok(name.into());
    }
    let st = core.lock();
    let id = st.reg.resolve(crate::addr::local(name, &core.info.id, &core.info.name)?)?;
    Ok(crate::terminals::address(id))
}

pub(super) async fn mail_send(core: Ctx<'_>, p: MailSendParams) -> Result<Message, RpcError> {
    let from = mailbox_of(core, p.caller.as_deref())?;
    let labels = labels(&p.labels);
    crate::mail::reserved(&labels)?;
    core.mail.change(core, |book| {
        let (to, to_live) = recipient(core, book, &p.to)?;
        let known = |bot: &str| crate::bots::known(&core.lock(), bot);
        let route = Route { from: &from, to: &to, to_live, within: p.within.as_deref(), new: p.new };
        let routed = book.route(&route, &known, now_ms()).map_err(|e| counted(e, &book.mailbox(&from), &to))?;
        let send = Send {
            from: &routed.from,
            to: &routed.to,
            text: &p.text,
            within: routed.within.as_deref(),
            labels: labels.clone(),
            new: p.new,
        };
        book.send_in(send, routed.open, now_ms())
    })
}

pub(super) async fn mail_reply(core: Ctx<'_>, p: MailReplyParams) -> Result<MailReplyResult, RpcError> {
    let caller = me(core, p.caller.as_deref())?;
    core.mail.change(core, |book| {
        let (message, duplicate, change) =
            book.reply(&caller, p.id.as_deref(), &p.text, p.again, p.attention, now_ms())?;
        Ok((MailReplyResult { duplicate, message }, change))
    })
}

pub(super) async fn mail_ack(core: Ctx<'_>, p: MailAckParams) -> Result<MailMessagesResult, RpcError> {
    let caller = match (me(core, p.caller.as_deref())?, p.on_behalf) {
        (caller, None) => caller,
        (owner, Some(mailbox)) if owner == OWNER => mailbox,
        (_, Some(_)) => return Err(owner_only("acks for another mailbox")),
    };
    let messages = core.mail.change(core, |book| book.ack(&caller, &p.ids, now_ms()))?;
    Ok(MailMessagesResult { messages })
}

pub(super) async fn mail_list(core: Ctx<'_>, p: MailListParams) -> Result<MailListResult, RpcError> {
    let mailbox = match (&p.mailbox, p.all || p.id.is_some() || p.thread.is_some() || p.conversation.is_some()) {
        (Some(name), _) => Some(mailbox(core, name)?),
        (None, true) => None,
        (None, false) => Some(me(core, p.caller.as_deref())?),
    };
    let labels = labels(&p.labels);
    let (thread, conversation) = (p.thread, p.conversation);
    let filter = Filter { id: p.id, mailbox, thread, conversation, labels, states: p.state };
    let (messages, threads) = core.mail.read(|book| book.list(&filter));
    Ok(MailListResult { messages, threads })
}

pub(super) async fn mail_label(core: Ctx<'_>, p: MailLabelParams) -> Result<Thread, RpcError> {
    let labels = labels(&p.labels);
    crate::mail::reserved(&labels)?;
    core.mail.change(core, |book| book.label(&p.thread, &labels))
}

fn owner_only(what: &str) -> RpcError {
    RpcError::new(
        "owner_only",
        format!("only the owner {what}"),
        format!("run it outside {} terminals, as the owner", crate::mail::CLI),
    )
}

pub(super) async fn mail_nudge(core: Ctx<'_>, p: MailNudgeParams) -> Result<Message, RpcError> {
    if me(core, p.caller.as_deref())? != OWNER {
        return Err(owner_only("asks again"));
    }
    let m = core.mail.change(core, |book| book.nudge(&p.id, now_ms()))?;
    // Asked again, it is typed once more: a sleeping conversation wakes for it.
    if crate::bots::split(&m.to).is_some() {
        crate::bots::want(core, &m.to);
    }
    Ok(m)
}

pub(super) async fn mail_digest(core: Ctx<'_>, _: Empty) -> Result<crate::owed::Digest, RpcError> {
    let mut digest = core.mail.read(|book| crate::owed::digest(book, now_ms()));
    core.items.read(|book| crate::items::needs_you(&mut digest, book));
    Ok(digest)
}
