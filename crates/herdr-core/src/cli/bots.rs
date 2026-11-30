//! `hc bots …`: bots and their conversations (bots.md). Printing is C1b's to refine.

use super::*;
use crate::bots::types::*;

#[derive(Subcommand)]
pub(super) enum BotsCmd {
    /// One bot with its conversations and routines.
    Show(BotParams),
    /// Wake a bot's conversation: hc bots wake cto th12.
    Wake(ConversationParams),
    /// Restart a bot's conversation with a fresh agent.
    Restart(ConversationParams),
}

/// One conversation as a line: address, kind, state, terminal.
fn conversation(c: &Value) -> String {
    let s = |k: &str| c[k].as_str().unwrap_or("-").to_string();
    format!("  {} {} {} {}", s("address"), s("kind"), s("state"), s("terminal"))
}

fn bot(b: &Value) -> String {
    let s = |k: &str| b[k].as_str().unwrap_or("").to_string();
    let mut lines = vec![format!("{:<16} {}", s("id"), s("name"))];
    lines.extend(b["conversations"].as_array().into_iter().flatten().map(conversation));
    lines.join("\n")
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
            Out { human: conversation(&r).trim().into(), json: r }
        }
        Some(BotsCmd::Restart(p)) => {
            let r = call("bots.restart", to(&p))?;
            Out { human: conversation(&r).trim().into(), json: r }
        }
    })
}
