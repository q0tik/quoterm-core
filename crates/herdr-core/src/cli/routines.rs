//! `hc routines …`: bots' routines (bots.md §6). Printing is C3's to refine.

use super::*;
use crate::routines::*;

#[derive(Subcommand)]
pub(super) enum RoutinesCmd {
    /// Run a routine now: hc routines run cto/weekly-audit.
    Run(RoutineRunParams),
}

pub(super) fn routines(
    params: RoutinesListParams,
    action: Option<RoutinesCmd>,
    call: impl Fn(&str, Value) -> Result<Value, RpcError>,
) -> Result<Out, RpcError> {
    Ok(match action {
        None => {
            let r = call("routines.list", to(&params))?;
            let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("-").to_string();
            let lines: Vec<String> = r["routines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| format!("{}/{} {}", s(t, "bot"), s(t, "name"), s(t, "every")))
                .collect();
            let human = if lines.is_empty() { "no routines".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        Some(RoutinesCmd::Run(p)) => {
            let r = call("routines.run", to(&p))?;
            let human = format!("{} ran: {} in {}", s_or(&r, "routine"), s_or(&r, "message"), s_or(&r, "thread"));
            Out { human, json: r }
        }
    })
}

fn s_or(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("?").to_string()
}
