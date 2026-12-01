//! Bots' params and results: API types and CLI arguments at once (shapes: docs/plans/bots.md §11.3).
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
pub struct BotParams {
    /// The bot's id (its folder under bots/).
    pub bot: String,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
pub struct ConversationParams {
    /// The bot's id.
    pub bot: String,
    /// The conversation's thread (`th12`).
    pub thread: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
pub struct BotsResult {
    pub bots: Vec<BotView>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
pub struct BotView {
    pub id: String,
    /// Display name (`name` in bot.md), or the id when bot.md can't be read.
    pub name: String,
    pub description: String,
    pub dir: String,
    /// `avatar.png` in its folder, if there is one.
    pub avatar: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub account: Option<String>,
    pub paused: bool,
    /// Why bot.md can't be used: the bot is listed but never started.
    pub error: Option<String>,
    /// Live conversations besides `direct` (which is outside the limit), and the limit.
    pub live: usize,
    pub max_live: usize,
    /// Messages to its conversations still owed an answer, and those of them forgotten.
    pub owed: usize,
    pub forgotten: usize,
    pub conversations: Vec<ConversationView>,
    /// Its routines (`qc bots show` only), as `qc routines` gives them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routines: Option<Vec<serde_json::Value>>,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
pub struct ConversationView {
    pub thread: String,
    /// direct, task, routine or ask.
    pub kind: String,
    /// `bot:cto#th12`: where its mail goes.
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<String>,
    /// Who asked (`ask` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The live terminal leading it, or null.
    pub terminal: Option<String>,
    /// live, asleep, waking, busy (waits for room among the bot's live conversations) or paused.
    pub state: String,
    /// Its terminal's status word while live.
    pub status: Option<String>,
    /// Turns its terminals took that the core still remembers.
    pub turns: u64,
    /// Its messages to the owner the owner has not read.
    pub unread: usize,
    /// Messages to it still owed an answer.
    pub owed: usize,
    /// Its last activity: the newest message, else when it began.
    pub at_ms: u64,
}
