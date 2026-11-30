//! Routines' methods (bots.md §6.4). Thin: the work is in routines.rs (C3).
use super::*;
use crate::routines::{RoutineList, RoutineRun, RoutineRunParams, RoutinesListParams};

pub(super) async fn routines_list(core: Ctx<'_>, p: RoutinesListParams) -> Result<RoutineList, RpcError> {
    crate::routines::list(core, p.bot.as_deref())
}

pub(super) async fn routines_run(core: Ctx<'_>, p: RoutineRunParams) -> Result<RoutineRun, RpcError> {
    crate::routines::run(core, &p.routine)
}
