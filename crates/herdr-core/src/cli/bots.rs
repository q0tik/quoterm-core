//! `hc bots …`: bots and their conversations (see BOTS.md).

use super::*;
use crate::bots::types::*;

#[derive(Subcommand)]
pub(super) enum BotsCmd {
    /// One bot, with its conversations and routines.
    Show(BotParams),
    /// Wake a conversation now (bot, thread): its terminal starts if it has none.
    Wake(ConversationParams),
    /// Start a conversation over (bot, thread); on direct, a new direct conversation, the old one archived.
    Restart(ConversationParams),
}

/// One conversation as a line: thread, kind, state, terminal, owed.
fn conversation(c: &Value) -> String {
    let s = |k: &str| c[k].as_str().unwrap_or("-").to_string();
    let owed = c["owed"].as_u64().unwrap_or(0);
    let owed = if owed > 0 { format!("  owed {owed}") } else { String::new() };
    format!("  {} {} {} {}{owed}", s("address"), s("kind"), s("state"), s("terminal"))
}

fn bot(b: &Value) -> String {
    let s = |k: &str| b[k].as_str().unwrap_or("").to_string();
    let mut head = format!("{} {}  live {}/{}", s("id"), s("name"), b["live"], b["max_live"]);
    if b["paused"] == true {
        head.push_str("  paused");
    }
    if let Some(error) = b["error"].as_str() {
        head.push_str(&format!("  error: {error}"));
    }
    let lines = b["conversations"].as_array().into_iter().flatten().map(conversation);
    std::iter::once(head).chain(lines).collect::<Vec<_>>().join("\n")
}

pub(super) fn bots(
    action: Option<BotsCmd>,
    call: impl Fn(&str, Value) -> Result<Value, RpcError>,
) -> Result<Out, RpcError> {
    Ok(match action {
        None => {
            let r = call("bots.list", json!({}))?;
            let lines: Vec<String> = r["bots"].as_array().into_iter().flatten().map(bot).collect();
            let human = if lines.is_empty() { "no bots".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        Some(BotsCmd::Show(p)) => {
            let r = call("bots.show", to(&p))?;
            Out { human: bot(&r), json: r }
        }
        Some(BotsCmd::Wake(p)) => {
            let r = call("bots.wake", to(&p))?;
            Out { human: conversation(&r).trim_start().into(), json: r }
        }
        Some(BotsCmd::Restart(p)) => {
            let r = call("bots.restart", to(&p))?;
            Out { human: conversation(&r).trim_start().into(), json: r }
        }
    })
}
