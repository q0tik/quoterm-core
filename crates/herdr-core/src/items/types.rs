//! Items' params and results: API types and CLI arguments at once. Every long
//! text has a `-file` twin the CLI reads (a file, or `-` for stdin).
use super::{Answer, Asked, Event, Link, Origin, Question, Status};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemAddParams {
    /// One line, at most 200 characters.
    #[arg(long)]
    pub title: String,
    /// Markdown, at most 20 000 characters.
    #[arg(long, conflicts_with = "description_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub description_file: Option<PathBuf>,
    /// When it can be closed.
    #[arg(long, conflicts_with = "done_means_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_means: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub done_means_file: Option<PathBuf>,
    /// planned (the default) or in-progress.
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The message (`m42`) or thread (`th7`) it comes from: its mail goes in that thread.
    #[arg(long = "in", value_name = "ID")]
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// The owner adds it for a bot (`cto`): it gets its own task conversation.
    #[arg(long, value_name = "ID")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// Links: a URL (http, https) or a line of text (`PR #7`, a path, a branch).
    #[arg(long = "link", value_name = "REF")]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemListParams {
    /// Whose: a terminal (`t7`, a name), a bot's conversation (`bot:cto#th13`) or every one of a bot (`bot:cto`).
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Everyone's (an agent sees its own by default, the owner everyone's).
    #[arg(long)]
    #[serde(default)]
    pub everyone: bool,
    /// Only these statuses (overrides --all and --closed-days).
    #[arg(long, value_delimiter = ',')]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<String>,
    /// Every closed item too, however old.
    #[arg(long)]
    #[serde(default)]
    pub all: bool,
    /// Closed items of the last N days (default 7; 0: none).
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_days: Option<u32>,
    /// Only items waiting for the owner (= --status needs-you).
    #[arg(long)]
    #[serde(default)]
    pub needs_you: bool,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
pub struct ItemShowParams {
    /// The item (`i12` or `12`).
    pub id: String,
    /// Only events after this one (`e41`).
    #[arg(long, value_name = "EVENT")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemSetParams {
    pub id: String,
    /// Write only if the item is still at this version.
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// An empty one clears it.
    #[arg(long, conflicts_with = "description_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub description_file: Option<PathBuf>,
    #[arg(long, conflicts_with = "done_means_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_means: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub done_means_file: Option<PathBuf>,
    /// planned, in-progress, waiting (with --note), needs-you (with --comment or an open question),
    /// done or cancelled (with --reason). A closed item reopens as planned or in-progress.
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Waiting: what for. Done: the outcome. One line, at most 200 characters.
    #[arg(long, conflicts_with = "note_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub note_file: Option<PathBuf>,
    /// Cancelled: why.
    #[arg(long, conflicts_with = "reason_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub reason_file: Option<PathBuf>,
    /// A comment written with it, before the status.
    #[arg(long, conflicts_with = "comment_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub comment_file: Option<PathBuf>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemCommentParams {
    pub id: String,
    /// At most 16 KiB.
    #[arg(long, conflicts_with = "text_file", default_value = "", hide_default_value = true)]
    #[serde(default)]
    pub text: String,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub text_file: Option<PathBuf>,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemAskParams {
    pub id: String,
    /// What the owner should know first (`--comment` on the command line).
    #[arg(long = "comment", conflicts_with = "context_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[arg(long = "comment-file", value_name = "FILE")]
    #[serde(skip)]
    pub context_file: Option<PathBuf>,
    /// The questions, at most 5.
    #[arg(skip)]
    #[serde(default)]
    pub questions: Vec<Asked>,
    /// A question (one line); the --option and --recommended after it are its own.
    #[arg(long = "ask", value_name = "QUESTION", required = true)]
    #[serde(skip)]
    pub ask: Vec<String>,
    /// A choice of the last --ask: "LABEL" or "LABEL | DETAIL" (at most 8).
    #[arg(long = "option", value_name = "LABEL[ | DETAIL]")]
    #[serde(skip)]
    pub option: Vec<String>,
    /// The choice of the last --ask you suggest (from 1).
    #[arg(long = "recommended", value_name = "N")]
    #[serde(skip)]
    pub recommended: Vec<u32>,
    /// Withdraw the item's open questions (else they stay open).
    #[arg(long)]
    #[serde(default)]
    pub replace: bool,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemAnswerParams {
    pub id: String,
    /// One answer per question.
    #[arg(skip)]
    #[serde(default)]
    pub answers: Vec<Answer>,
    /// A question (`q1`); the --pick and --text after it answer it.
    #[arg(long = "question", value_name = "QN", required = true)]
    #[serde(skip)]
    pub question: Vec<String>,
    /// The choice (from 1).
    #[arg(long, value_name = "N")]
    #[serde(skip)]
    pub pick: Vec<u32>,
    /// Your own answer.
    #[arg(long, value_name = "TEXT")]
    #[serde(skip)]
    pub text: Vec<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub text_file: Vec<PathBuf>,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemLinkParams {
    pub id: String,
    /// URLs (http, https) or lines of text (`PR #7`).
    #[arg(required = true, value_name = "REF")]
    pub refs: Vec<String>,
    /// Remove them instead.
    #[arg(long)]
    #[serde(default)]
    pub remove: bool,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemDoneParams {
    pub id: String,
    /// The outcome, one line.
    #[arg(long, conflicts_with = "note_file")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub note_file: Option<PathBuf>,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ItemCancelParams {
    pub id: String,
    /// Why, one line.
    #[arg(long, conflicts_with = "reason_file", default_value = "", hide_default_value = true)]
    #[serde(default)]
    pub reason: String,
    #[arg(long, value_name = "FILE")]
    #[serde(skip)]
    pub reason_file: Option<PathBuf>,
    #[arg(long, value_name = "N")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<u32>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

/// An item's agent as read now.
#[derive(Serialize, JsonSchema, Clone, Debug)]
pub struct AgentView {
    /// `t7`, or a bot's conversation (`bot:cto#th13`).
    pub address: String,
    /// `t7 release`, or a bot's name.
    pub name: String,
    /// Mail can still reach it: its terminal runs, or its bot is there (asleep counts).
    pub live: bool,
    /// The bot (`cto`), for a bot's items only.
    pub bot: Option<String>,
}

/// The last event worth showing, as one line.
#[derive(Serialize, JsonSchema, Clone, Debug)]
pub struct LastEvent {
    pub id: String,
    pub kind: String,
    pub by: String,
    pub at_ms: u64,
    pub text: String,
}

#[derive(Serialize, JsonSchema, Clone, Debug)]
pub struct ItemSummary {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub note: Option<String>,
    pub agent: AgentView,
    pub version: u32,
    pub open_questions: usize,
    pub links: usize,
    /// The owner's last mail to it bounced: its agent left after it was sent.
    pub returned: bool,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub closed_ms: Option<u64>,
    pub last_event: LastEvent,
}

#[derive(Serialize, JsonSchema, Clone, Debug)]
pub struct ItemView {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub done_means: Option<String>,
    pub status: Status,
    pub note: Option<String>,
    pub agent: AgentView,
    pub origin: Origin,
    /// Its mail's thread: `--in`, or set by its first mail.
    pub thread: Option<String>,
    pub version: u32,
    pub questions: Vec<Question>,
    pub links: Vec<Link>,
    pub returned: bool,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub closed_ms: Option<u64>,
    pub last_event: LastEvent,
}

/// The mail a write of the owner's made: `owed` (not yet made, it will be),
/// a mail state (queued, delivering, delivered, read, bounced) or `none` (why: none could go).
#[derive(Serialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct MailRef {
    pub id: Option<String>,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    pub why: Option<String>,
}

#[derive(Serialize, JsonSchema, Clone, Debug)]
pub struct EventView {
    #[serde(flatten)]
    pub event: Event,
    /// The write it is part of (its first event's id).
    pub write: String,
    /// On a write's first event, when the write sent mail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<MailRef>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemAddResult {
    pub item: ItemView,
    pub events: Vec<EventView>,
    /// A bot's item: its task conversation (`bot:cto#th13`).
    pub conversation: Option<String>,
    /// A bot's item: the terminal leading its conversation, if one is up.
    pub terminal: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemListResult {
    pub items: Vec<ItemSummary>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemShowResult {
    pub item: ItemView,
    pub events: Vec<EventView>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemWriteResult {
    pub item: ItemView,
    /// What this call wrote (none: nothing changed).
    pub events: Vec<EventView>,
    /// The owner's writes: the mail its agent gets. Null for an agent's.
    pub mail: Option<MailRef>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemAskResult {
    pub item: ItemView,
    pub events: Vec<EventView>,
    /// The questions asked (`q2`).
    pub questions: Vec<String>,
    pub mail: Option<MailRef>,
}

#[derive(Serialize, JsonSchema)]
pub struct ItemAnswerResult {
    pub item: ItemView,
    pub events: Vec<EventView>,
    pub mail: Option<MailRef>,
    /// Every question named was already answered: this is that answer's mail, nothing new was written.
    pub duplicate: bool,
}
