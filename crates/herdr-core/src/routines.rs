//! A bot's routines: `routines/<name>.md` in its folder, run on schedule as
//! mail into the routine's conversation (bots.md §6). A stub until C3 fills it:
//! the signatures and shapes are frozen (§11.3, §11.7).
use crate::rpc::RpcError;
use crate::runtime::Core;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub mod live;

#[derive(clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct RoutinesListParams {
    /// One bot's routines (`cto`).
    #[arg(long)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
pub struct RoutineRunParams {
    /// `bot/name` (`cto/weekly-audit`).
    pub routine: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineList {
    pub routines: Vec<Routine>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct Routine {
    pub bot: String,
    pub name: String,
    /// hourly, daily HH:MM, weekdays HH:MM, weekly mon..sun HH:MM or 5 cron fields.
    pub every: Option<String>,
    pub once_ms: Option<u64>,
    pub enabled: bool,
    /// once or skip.
    pub missed: String,
    pub fresh: bool,
    /// attention, always or never.
    pub notify: String,
    /// Its conversation, once it ran.
    pub thread: Option<String>,
    pub next_ms: Option<u64>,
    pub last: Option<RoutineLast>,
    /// Why its file can't be read, if so.
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineLast {
    pub message: String,
    pub at_ms: u64,
    pub state: String,
    pub owed: bool,
    /// null, missed, check or paused.
    pub skipped: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
pub struct RoutineRun {
    /// `cto/weekly-audit`.
    pub routine: String,
    /// The launch message.
    pub message: String,
    pub thread: String,
}

pub fn list(_core: &Arc<Core>, _bot: Option<&str>) -> Result<RoutineList, RpcError> {
    Ok(RoutineList::default())
}

pub fn run(_core: &Arc<Core>, routine: &str) -> Result<RoutineRun, RpcError> {
    Err(RpcError::new("not_found", format!("no routine {routine:?}"), format!("see `{} routines`", crate::mail::CLI)))
}
