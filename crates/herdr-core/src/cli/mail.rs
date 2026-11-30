//! `hc mail …`: messages between agents and the owner (see MAIL.md).

use super::*;
use crate::mail::types::*;

/// The rules of bots' conversations, after `hc mail --help` (the manual only points here).
pub(super) const BOTS_HELP: &str = "\
Bots' conversations:
  A bot's conversation has an address, bot:cto#th12. Mail to it is typed only into
  the terminal leading it now; without one it waits (why: waking, bot_busy, paused)
  and wakes it. In that terminal you are the conversation: your mail is from
  bot:cto#th12, and mail you send without --in stays in its thread. Mail to a
  terminal that leads or once led a conversation goes to the conversation.
  hc mail ls --conversation bot:cto#th12 lists its thread and mail to or from it.

Refused, nothing kept (exit 1; an unknown bot is not_found, exit 3):
  no_conversation    bot:cto alone is only the owner's way into its direct
                     conversation: answer in one (hc mail reply), ask in a new
                     one (hc mail send bot:cto \"...\" --new), or hc item add
  direct_owner_only  direct is the owner's and its bot's alone: a worker started
                     from it reports on screen or with hc send; the bot writes to
                     others from a task
  own_conversation   a task, routine or ask writes to the owner in itself, never
                     --new: a new topic is a new task
  reserved_label     bot, conv, kind, item, routine, from, archived are the core's

The owner: hc mail nudge m42 types unanswered mail again; hc mail ack m42 --for
bot:cto#th12 says no answer is needed; hc mail digest lists what waited a day. A
routine's answer reaches the owner read unless sent with --attention.";

#[derive(Subcommand)]
pub(super) enum MailCmd {
    /// Send a message to an agent (t7, a name) or `owner`; --in m42 joins its conversation (and reads your own m42).
    Send(MailSendParams),
    /// Answer a message: it goes to its sender, in its conversation.
    Reply(MailReplyParams),
    /// Mark messages read that need no answer.
    Ack(MailAckParams),
    /// Messages with their state: yours, --mailbox owner, --thread th7, --label card=12, --all.
    Ls(MailListParams),
    /// Set a conversation's labels (card=12; key= removes).
    Label(MailLabelParams),
    /// The owner asks again: type an unanswered message into its agent once more.
    Nudge(MailNudgeParams),
    /// What has waited for the owner more than a day, by bot.
    Digest,
}

/// One message as a line: id, thread, who to whom, state, the start of its text.
fn line(m: &Value) -> String {
    let s = |k: &str| m[k].as_str().unwrap_or("?").to_string();
    let text: String = s("text").chars().take(60).map(|c| if c == '\n' { ' ' } else { c }).collect();
    format!("{} {} {} -> {} {}  {text}", s("id"), s("thread"), s("from"), s("to"), s("state"))
}

pub(super) fn mail(action: MailCmd, call: impl Fn(&str, Value) -> Result<Value, RpcError>) -> Result<Out, RpcError> {
    Ok(match action {
        MailCmd::Send(mut p) => {
            p.caller = Some(caller());
            let r = call("mail.send", to(&p))?;
            Out { human: format!("sent {}", line(&r)), json: r }
        }
        MailCmd::Reply(mut p) => {
            p.caller = Some(caller());
            (p.id, p.text) = match std::mem::take(&mut p.words).as_slice() {
                [id, text] => (Some(id.clone()), text.clone()),
                // `reply m42 < answer.txt`: an id alone takes its answer from what is piped in.
                [id] if crate::mail::message_id(id) => {
                    let piped = super::file::piped(crate::mail::MAX_TEXT).map_err(|e| match e.kind.as_str() {
                        "usage" => RpcError::new(
                            "usage",
                            format!("no answer to {id}"),
                            format!("{} mail reply {id} \"<answer>\", or pipe the answer in", crate::mail::CLI),
                        ),
                        _ => e,
                    })?;
                    (Some(id.clone()), String::from_utf8_lossy(&piped).trim_end_matches('\n').to_string())
                }
                [text] => (None, text.clone()),
                _ => (None, String::new()),
            };
            let r = call("mail.reply", to(&p))?;
            let how = if r["duplicate"] == true { "already answered, nothing new sent:" } else { "sent" };
            Out { human: format!("{how} {}", line(&r["message"])), json: r }
        }
        MailCmd::Ack(mut p) => {
            p.caller = Some(caller());
            let r = call("mail.ack", to(&p))?;
            let lines: Vec<String> = r["messages"].as_array().into_iter().flatten().map(line).collect();
            Out { human: lines.join("\n"), json: r }
        }
        MailCmd::Ls(mut p) => {
            p.caller = Some(caller());
            let r = call("mail.list", to(&p))?;
            let lines: Vec<String> = r["messages"].as_array().into_iter().flatten().map(line).collect();
            let human = if lines.is_empty() { "no messages".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        MailCmd::Nudge(mut p) => {
            p.caller = Some(caller());
            let r = call("mail.nudge", to(&p))?;
            Out { human: format!("nudged {}", line(&r)), json: r }
        }
        MailCmd::Digest => {
            let r = call("mail.digest", json!({}))?;
            let lines: Vec<String> = r["bots"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| {
                    let n = |k: &str| b[k].as_array().map_or(0, Vec::len);
                    let bot = b["bot"].as_str().unwrap_or("?");
                    let (unread, forgotten, needs) = (n("to_owner_unread"), n("forgotten"), n("needs_you"));
                    format!("{bot}: {unread} unread, {forgotten} forgotten, {needs} need you")
                })
                .collect();
            let human = if lines.is_empty() { "nothing waits for you".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        MailCmd::Label(p) => {
            let r = call("mail.label", to(&p))?;
            Out { human: format!("{} {}", r["id"].as_str().unwrap_or("?"), r["labels"]), json: r }
        }
    })
}
