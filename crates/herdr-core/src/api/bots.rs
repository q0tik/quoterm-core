//! Bots' methods (bots.md §11.4). Stubs until C1b fills them.
use super::*;
use crate::bots::types::{BotParams, BotView, BotsResult, ConversationParams, ConversationView};

fn no_bot(bot: &str) -> RpcError {
    RpcError::new("not_found", format!("no bot {bot:?}"), format!("see `{} bots`", crate::mail::CLI))
}

pub(super) async fn bots_list(_core: Ctx<'_>, _: Empty) -> Result<BotsResult, RpcError> {
    Ok(BotsResult { bots: Vec::new() })
}

pub(super) async fn bots_show(_core: Ctx<'_>, p: BotParams) -> Result<BotView, RpcError> {
    Err(no_bot(&p.bot))
}

pub(super) async fn bots_wake(_core: Ctx<'_>, p: ConversationParams) -> Result<ConversationView, RpcError> {
    Err(no_bot(&p.bot))
}

pub(super) async fn bots_restart(_core: Ctx<'_>, p: ConversationParams) -> Result<ConversationView, RpcError> {
    Err(no_bot(&p.bot))
}
