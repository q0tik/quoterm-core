//! Answers owed when a turn ends (bots.md §3.6). A stub until C2 fills it:
//! the signatures are frozen (§11.7), the bodies decide nothing yet.
use crate::mail::Book;
use crate::runtime::Core;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A turn that ended in a terminal, as the delivery loop heard it.
pub struct TurnEnd {
    pub terminal: u32,
    /// The mailbox, not the terminal: bot:cto#th12 for a bot's conversation, else t7.
    pub address: String,
    pub ended_on: String,
    pub started_ms: Option<u64>,
    pub ended_ms: u64,
}

/// What to do with a message (by id).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Owe(String),
    Retype(String),
    Forget(String),
    NotifySender(String),
}

/// `hc mail digest`: what has waited for the owner more than a day.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct Digest {
    pub since_ms: u64,
    pub bots: Vec<DigestBot>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct DigestBot {
    pub bot: String,
    /// Its messages to the owner the owner has not read.
    pub to_owner_unread: Vec<String>,
    /// Messages to it it forgot to answer.
    pub forgotten: Vec<String>,
    /// Items waiting for the owner (empty until items are merged).
    pub needs_you: Vec<String>,
}

/// What the end of a turn owes (pure).
pub fn decide(_book: &Book, _end: &TurnEnd, _now: u64) -> Vec<Action> {
    Vec::new()
}

/// Called from the delivery loop only, with no lock held: takes the book itself.
pub fn on_turn_end(_core: &Arc<Core>, _end: TurnEnd) {}

/// Owed messages forgotten after 10 minutes (each delivery round).
pub fn tick(_book: &Book, _now: u64) -> Vec<Action> {
    Vec::new()
}

/// Carries out actions, each in its own change of the mail book (no lock held when called).
pub fn act(core: &Arc<Core>, actions: &[Action]) {
    let _ = (core, actions);
}

pub fn digest(_book: &Book, now: u64) -> Digest {
    Digest { since_ms: now.saturating_sub(24 * 3600 * 1000), bots: Vec::new() }
}
