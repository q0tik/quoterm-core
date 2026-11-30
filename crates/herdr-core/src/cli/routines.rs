//! `hc routines …`: bots' routines (bots.md §6), and starting the core at login for them.

use super::*;
use crate::routines::*;

#[derive(Subcommand)]
pub(super) enum RoutinesCmd {
    /// Run a routine now, whatever its schedule: hc routines run cto/weekly-audit.
    Run(RoutineRunParams),
    /// Start the core when you log in, so routines run with Quoterm closed (macOS): on, off or status.
    Login {
        #[arg(value_enum)]
        action: Login,
        /// Show the LaunchAgent and the launchctl commands; change nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Login {
    On,
    Off,
    Status,
}

/// One routine as a line: name, schedule, next run, last run.
fn line(r: &Value) -> String {
    let offset = crate::platform::utc_offset_secs;
    let at = |v: &Value| v.as_u64().map_or("-".into(), |ms| schedule::local_text(ms, &offset));
    let name = format!("{}/{}", r["bot"].as_str().unwrap_or("?"), r["name"].as_str().unwrap_or("?"));
    if let Some(e) = r["error"].as_str() {
        return format!("{name:<28} (broken: {e})");
    }
    let when = match (r["every"].as_str(), r["on"].as_str()) {
        (Some(every), _) => every.to_string(),
        (None, Some(on)) if r["once_ms"].is_null() => format!("on {on}"),
        _ => format!("once {}", at(&r["once_ms"])),
    };
    let off = if r["enabled"] == false { " (off)" } else { "" };
    let last = &r["last"];
    let last = match (last["message"].as_str(), last["skipped"].as_str()) {
        (None, _) => "never ran".to_string(),
        (Some(m), Some(why)) => format!("last {} skipped ({why}) {m}", at(&last["at_ms"])),
        (Some(m), None) => format!("last {} {m} {}", at(&last["at_ms"]), last["state"].as_str().unwrap_or("?")),
    };
    format!("{name:<28} {when}{off}  next {}  {last}", at(&r["next_ms"]))
}

pub(super) fn routines(
    params: RoutinesListParams,
    action: Option<RoutinesCmd>,
    call: impl Fn(&str, Value) -> Result<Value, RpcError>,
) -> Result<Out, RpcError> {
    Ok(match action {
        None => {
            let r = call("routines.list", to(&params))?;
            let lines: Vec<String> = r["routines"].as_array().into_iter().flatten().map(line).collect();
            let human = if lines.is_empty() { "no routines".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        Some(RoutinesCmd::Run(p)) => {
            let r = call("routines.run", to(&p))?;
            let s = |k: &str| r[k].as_str().unwrap_or("?").to_string();
            Out { human: format!("sent {} to {} in {}", s("message"), s("routine"), s("thread")), json: r }
        }
        Some(RoutinesCmd::Login { action, dry_run }) => {
            let set = match action {
                Login::On => Some(true),
                Login::Off => Some(false),
                Login::Status => None,
            };
            // Local: whether a core runs does not matter.
            let r = crate::platform::login_agent(&Paths::from_env()?, set, dry_run)?;
            let human = if dry_run {
                let commands: Vec<&str> =
                    r["commands"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                format!(
                    "dry run, nothing changed; would run:\n  {}\n{}",
                    commands.join("\n  "),
                    r["contents"].as_str().unwrap_or("")
                )
            } else {
                let state = match (r["installed"] == true, r["loaded"] == true) {
                    (true, true) => "on",
                    (true, false) => "on (from the next login)",
                    _ => "off",
                };
                format!("start the core at login: {state} ({})", r["plist"].as_str().unwrap_or("?"))
            };
            Out { human, json: r }
        }
    })
}
